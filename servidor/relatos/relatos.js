// Recebe os relatos de problema do Glass Total e os mostra so a quem tem a senha. Segredos: ADMIN e SAL.
import painel from './painel.html';

const BODY = 64 * 1024, TEXT = 20000, PER_DAY = 5, ALL_DAY = 300, KEEP = 2000;
const json = (v, status = 200) => new Response(JSON.stringify(v), { status, headers: { 'content-type': 'application/json; charset=utf-8', 'x-content-type-options': 'nosniff', 'cache-control': 'no-store' } });
const fail = (status, erro) => json({ erro }, status);
const sha = async s => [...new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s)))].map(x => x.toString(16).padStart(2, '0')).join('');
const day = () => Math.floor(Date.now() / 864e5);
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
/// Soma um e diz se ainda cabe. Uma conta so, no banco: dois envios juntos nao passam do limite.
const fits = async (env, quem, max) => (await env.DB.prepare('INSERT INTO relatos_dia (quem, dia, n) VALUES (?, ?, 1) ON CONFLICT (quem, dia) DO UPDATE SET n = n + 1 WHERE n < ?').bind(quem, day(), max).run()).meta.changes === 1;

async function receive(req, env) {
  const v = await body(req);
  const app = String(v?.app ?? ''), versao = String(v?.version ?? ''), texto = typeof v?.text === 'string' ? v.text.trim() : '';
  if (!['glass-total', 'glass-total-app'].includes(app) || !/^\d{1,4}\.\d{1,4}\.\d{1,4}$/.test(versao) || !texto || texto.length > TEXT) return fail(400, 'relato em formato inesperado');
  if (!env.SAL) return fail(503, 'serviço sem configuração');
  await env.DB.prepare('DELETE FROM relatos_dia WHERE dia < ?').bind(day()).run();
  if (!await fits(env, await sha(`${env.SAL}|${day()}|${req.headers.get('cf-connecting-ip') ?? ''}`), PER_DAY) || !await fits(env, 'todos', ALL_DAY)) return fail(429, 'muitos relatos hoje; tente amanhã');
  await env.DB.prepare('INSERT INTO relatos (id, app, versao, texto, criado) VALUES (?, ?, ?, ?, ?)').bind(crypto.randomUUID(), app, versao, texto, Date.now()).run();
  await env.DB.prepare('DELETE FROM relatos WHERE id IN (SELECT id FROM relatos ORDER BY criado DESC LIMIT -1 OFFSET ?)').bind(KEEP).run();
  return json({ ok: true }, 201);
}
/// `null`: o endereco nao e dos relatos.
export async function relatos(req, env) {
  const p = new URL(req.url).pathname, m = req.method;
  if (m === 'POST' && p === '/v1/relatos') return receive(req, env);
  if (m === 'GET' && p === '/relatos') return new Response(painel, { headers: { 'content-type': 'text/html; charset=utf-8', 'x-content-type-options': 'nosniff', 'referrer-policy': 'no-referrer', 'cache-control': 'no-store',
    'content-security-policy': "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'" } });
  const one = /^\/v1\/relatos\/([0-9a-f-]{36})$/.exec(p);
  if (!(m === 'GET' && p === '/v1/relatos') && !(m === 'DELETE' && one)) return null;
  if (!await admin(req, env)) return fail(401, 'senha errada');
  if (one) return (await env.DB.prepare('DELETE FROM relatos WHERE id = ?').bind(one[1]).run()).meta.changes ? json({ ok: true }) : fail(404, 'não existe');
  const { results } = await env.DB.prepare('SELECT * FROM relatos ORDER BY criado DESC LIMIT 100').all();
  return json({ itens: results });
}
export default { async fetch(req, env) { try { return await relatos(req, env) ?? fail(404, 'não existe'); } catch { return fail(500, 'algo deu errado; tente de novo'); } } };
