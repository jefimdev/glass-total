// A caixa de entrada da galeria: o app envia temas para ca, e so o dono ve. Os aceitos saem em um arquivo que vai dentro da proxima versao do app.
// Um Worker da Cloudflare com um banco D1. Segredos: ADMIN (a senha do dono) e SAL.
import { clean, label } from './tema.js';
import painel from './painel.html';

const BODY = 256 * 1024, PER_DAY = 5, QUEUE = 500;
const headers = { 'content-type': 'application/json; charset=utf-8', 'x-content-type-options': 'nosniff', 'cache-control': 'no-store' };
const json = (v, status = 200, more = {}) => new Response(JSON.stringify(v), { status, headers: { ...headers, ...more } });
const fail = (status, erro) => json({ erro }, status);
const hex = b => [...new Uint8Array(b)].map(x => x.toString(16).padStart(2, '0')).join('');
const sha = async s => hex(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s)));
const day = () => Math.floor(Date.now() / 864e5);
const who = (req, env) => sha(`${env.SAL}|${day()}|${req.headers.get('cf-connecting-ip') ?? ''}`);
// Compara os resumos, que tem sempre o mesmo tamanho: o tempo nao conta nada sobre a senha.
const admin = async (req, env) => { const t = (req.headers.get('authorization') ?? '').replace(/^Bearer /, ''); return !!env.ADMIN && env.ADMIN.length >= 24 && await sha(`${env.SAL}|${t}`) === await sha(`${env.SAL}|${env.ADMIN}`); };
/// Le o corpo sem passar do limite, mesmo que o tamanho anunciado minta.
async function body(req) {
  const parts = []; let n = 0;
  for await (const p of req.body ?? []) { n += p.length; if (n > BODY) return null; parts.push(p); }
  const all = new Uint8Array(n); let at = 0;
  for (const p of parts) { all.set(p, at); at += p.length; }
  try { return JSON.parse(new TextDecoder().decode(all)); } catch { return null; }
}
const show = r => ({ id: r.id, nome: r.nome, autor: r.autor, tema: JSON.parse(r.tema) });

async function publish(req, env) {
  const v = await body(req);
  if (!v) return fail(400, 'não consegui ler o tema');
  let nome, autor, tema;
  try { nome = label(v.nome, 34); autor = label(v.autor, 24); tema = clean(v.tema); } catch (e) { return fail(400, e.message); }
  const quem = await who(req, env);
  await env.DB.prepare('DELETE FROM envios WHERE dia < ?').bind(day() - 1).run();
  const sent = await env.DB.prepare('SELECT COUNT(*) AS n FROM envios WHERE quem = ?').bind(quem).first('n');
  if (sent >= PER_DAY) return fail(429, 'você já enviou vários temas hoje; tente amanhã');
  if (await env.DB.prepare("SELECT COUNT(*) AS n FROM temas WHERE estado = 'fila'").first('n') >= QUEUE) return fail(503, 'a caixa de entrada está cheia; tente mais tarde');
  await env.DB.batch([
    env.DB.prepare('INSERT INTO envios (quem, dia) VALUES (?, ?)').bind(quem, day()),
    env.DB.prepare('INSERT INTO temas (id, nome, autor, tema, criado) VALUES (?, ?, ?, ?, ?)').bind(crypto.randomUUID(), nome, autor, JSON.stringify(tema), Date.now()),
  ]);
  return json({ ok: true }, 202);
}
export default {
  async fetch(req, env) {
    try {
      const url = new URL(req.url), p = url.pathname, m = req.method;
      if (m === 'POST' && p === '/v1/temas') return await publish(req, env);
      const a = /^\/v1\/temas\/([0-9a-f-]{36})\/(aceitar|voltar|recusar)$/.exec(p);
      if (p === '/v1/temas' && m === 'GET' || a && m === 'POST') {
        if (!await admin(req, env)) return fail(401, 'senha errada');
        if (!a) {
          const { results } = await env.DB.prepare('SELECT id, nome, autor, tema FROM temas WHERE estado = ? ORDER BY criado LIMIT 200').bind(url.searchParams.get('estado') === 'aceito' ? 'aceito' : 'fila').all();
          return json({ itens: results.map(show) });
        }
        const q = a[2] === 'recusar' ? env.DB.prepare('DELETE FROM temas WHERE id = ?').bind(a[1]) : env.DB.prepare('UPDATE temas SET estado = ? WHERE id = ?').bind(a[2] === 'aceitar' ? 'aceito' : 'fila', a[1]);
        return (await q.run()).meta.changes ? json({ ok: true }) : fail(404, 'tema não encontrado');
      }
      if (m === 'GET' && p === '/aprovar') return new Response(painel, { headers: { 'content-type': 'text/html; charset=utf-8', 'x-content-type-options': 'nosniff', 'referrer-policy': 'no-referrer', 'cache-control': 'no-store',
        'content-security-policy': "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'" } });
      return fail(404, 'não existe');
    } catch { return fail(500, 'algo deu errado; tente de novo'); }
  },
};
