// A galeria de temas: um Worker da Cloudflare com um banco D1. Segredos: ADMIN (a senha de quem aprova) e SAL.
import { clean, label } from './tema.js';
import painel from './painel.html';

const PAGE = 24, BODY = 256 * 1024, PER_DAY = 5, QUEUE = 500, REPORTS = 3;
const headers = { 'content-type': 'application/json; charset=utf-8', 'x-content-type-options': 'nosniff', 'cache-control': 'no-store' };
const json = (v, status = 200, more = {}) => new Response(JSON.stringify(v), { status, headers: { ...headers, ...more } });
const fail = (status, erro) => json({ erro }, status);
const hex = b => [...new Uint8Array(b)].map(x => x.toString(16).padStart(2, '0')).join('');
const sha = async s => hex(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s)));
const day = () => Math.floor(Date.now() / 864e5);
const plain = s => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
const who = (req, env) => sha(`${env.SAL}|${day()}|${req.headers.get('cf-connecting-ip') ?? ''}`);
// Compara os resumos, que tem sempre o mesmo tamanho: o tempo nao conta nada sobre a senha.
const admin = async (req, env) => { const t = (req.headers.get('authorization') ?? '').replace(/^Bearer /, ''); return !!env.ADMIN && env.ADMIN.length >= 24 && await sha(`${env.SAL}|${t}`) === await sha(`${env.SAL}|${env.ADMIN}`); };
/// Verdadeiro so na primeira vez que esta pessoa faz isto hoje.
const first = async (env, quem, acao, tema) => (await env.DB.prepare('INSERT OR IGNORE INTO marcas (quem, acao, tema, dia) VALUES (?, ?, ?, ?)').bind(quem, acao, tema, day()).run()).meta.changes === 1;
/// Le o corpo sem passar do limite, mesmo que o tamanho anunciado minta.
async function body(req) {
  const parts = []; let n = 0;
  for await (const p of req.body ?? []) { n += p.length; if (n > BODY) return null; parts.push(p); }
  const all = new Uint8Array(n); let at = 0;
  for (const p of parts) { all.set(p, at); at += p.length; }
  try { return JSON.parse(new TextDecoder().decode(all)); } catch { return null; }
}
const show = r => ({ id: r.id, nome: r.nome, autor: r.autor, usos: r.usos, tema: JSON.parse(r.tema) });

async function list(url, env) {
  const q = url.searchParams, page = Math.min(200, Math.max(0, parseInt(q.get('pagina') ?? '0', 10) || 0));
  const order = q.get('ordem') === 'novos' ? 'criado DESC, id' : 'usos DESC, id';
  const find = plain((q.get('busca') ?? '').slice(0, 40)).replace(/[\\%_]/g, '\\$&');
  const { results } = await env.DB.prepare(`SELECT id, nome, autor, usos, tema FROM temas WHERE estado = 'no_ar' ${find ? "AND busca LIKE ? ESCAPE '\\'" : ''} ORDER BY ${order} LIMIT ? OFFSET ?`)
    .bind(...(find ? [`%${find}%`] : []), PAGE + 1, page * PAGE).all();
  return json({ itens: results.slice(0, PAGE).map(show), mais: results.length > PAGE }, 200, { 'cache-control': 'public, max-age=60' });
}
async function publish(req, env) {
  const v = await body(req);
  if (!v) return fail(400, 'não consegui ler o tema');
  let nome, autor, tema;
  try { nome = label(v.nome, 34); autor = label(v.autor, 24); tema = clean(v.tema); } catch (e) { return fail(400, e.message); }
  const quem = await who(req, env);
  await env.DB.prepare('DELETE FROM marcas WHERE dia < ?').bind(day() - 1).run();
  const sent = await env.DB.prepare("SELECT COUNT(*) AS n FROM marcas WHERE quem = ? AND acao = 'publicar'").bind(quem).first('n');
  if (sent >= PER_DAY) return fail(429, 'você já enviou vários temas hoje; tente amanhã');
  if (await env.DB.prepare("SELECT COUNT(*) AS n FROM temas WHERE estado = 'fila'").first('n') >= QUEUE) return fail(503, 'a fila de aprovação está cheia; tente mais tarde');
  const id = crypto.randomUUID(), chave = hex(crypto.getRandomValues(new Uint8Array(24)));
  await first(env, quem, 'publicar', id);
  await env.DB.prepare('INSERT INTO temas (id, nome, autor, busca, tema, criado, chave) VALUES (?, ?, ?, ?, ?, ?, ?)').bind(id, nome, autor, plain(`${nome} ${autor}`), JSON.stringify(tema), Date.now(), await sha(chave)).run();
  // A chave fica no PC de quem publicou: com ela, a pessoa tira o proprio tema do ar.
  return json({ id, chave, estado: 'fila' }, 202);
}
async function act(req, env, id, what) {
  const db = env.DB;
  if (what === 'aprovar' || what === 'recusar') {
    if (!await admin(req, env)) return fail(401, 'senha errada');
    const r = await db.prepare('UPDATE temas SET estado = ?, denuncias = 0 WHERE id = ?').bind(what === 'aprovar' ? 'no_ar' : 'recusado', id).run();
    return r.meta.changes ? json({ ok: true }) : fail(404, 'tema não encontrado');
  }
  if (what === 'tirar') {
    const v = await body(req);
    const r = await db.prepare('DELETE FROM temas WHERE id = ? AND chave = ?').bind(id, await sha(String(v?.chave ?? ''))).run();
    return r.meta.changes ? json({ ok: true }) : fail(403, 'esse tema não é seu');
  }
  if (!await db.prepare("SELECT 1 AS n FROM temas WHERE id = ? AND estado = 'no_ar'").bind(id).first('n')) return fail(404, 'tema não encontrado');
  if (await first(env, await who(req, env), what, id)) {
    if (what === 'uso') await db.prepare('UPDATE temas SET usos = usos + 1 WHERE id = ?').bind(id).run();
    // Com tres denuncias, o tema sai do ar e volta para a fila.
    else await db.prepare("UPDATE temas SET denuncias = denuncias + 1, estado = CASE WHEN denuncias + 1 >= ? THEN 'fila' ELSE estado END WHERE id = ?").bind(REPORTS, id).run();
  }
  return json({ ok: true });
}
export default {
  async fetch(req, env) {
    try {
      const url = new URL(req.url), p = url.pathname, m = req.method;
      if (m === 'GET' && p === '/v1/temas') return await list(url, env);
      if (m === 'POST' && p === '/v1/temas') return await publish(req, env);
      if (m === 'GET' && p === '/v1/fila') {
        if (!await admin(req, env)) return fail(401, 'senha errada');
        const { results } = await env.DB.prepare("SELECT * FROM temas WHERE estado = 'fila' ORDER BY criado LIMIT 50").all();
        return json({ itens: results.map(r => ({ ...show(r), denuncias: r.denuncias })) });
      }
      const a = /^\/v1\/temas\/([0-9a-f-]{36})\/(uso|denuncia|tirar|aprovar|recusar)$/.exec(p);
      if (m === 'POST' && a) return await act(req, env, a[1], a[2]);
      if (m === 'GET' && p === '/aprovar') return new Response(painel, { headers: { 'content-type': 'text/html; charset=utf-8', 'x-content-type-options': 'nosniff', 'referrer-policy': 'no-referrer', 'cache-control': 'no-store',
        'content-security-policy': "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'" } });
      return fail(404, 'não existe');
    } catch { return fail(500, 'algo deu errado; tente de novo'); }
  },
};
