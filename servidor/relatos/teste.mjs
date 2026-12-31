// node --test servidor/relatos/teste.mjs   (sem instalar nada: um banco na memoria faz o papel do D1)
import { createHash } from 'node:crypto';
import test from 'node:test';
import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import { readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
registerHooks({ load: (url, ctx, next) => url.endsWith('.html') ? { format: 'module', shortCircuit: true, source: `export default ${JSON.stringify(readFileSync(new URL(url), 'utf8'))}` } : next(url, ctx) });
const { default: app } = await import('./relatos.js');
const KEY = 'uma-senha-bem-comprida-de-teste';
function start(more = {}) {
  const db = new DatabaseSync(':memory:');
  db.exec(readFileSync(new URL('esquema.sql', import.meta.url), 'utf8'));
  const st = (sql, a = []) => ({ bind: (...b) => st(sql, b), run: async () => ({ meta: { changes: Number(db.prepare(sql).run(...a).changes) } }), all: async () => ({ results: db.prepare(sql).all(...a) }) });
  const env = { DB: { prepare: st }, ADMIN: createHash('sha256').update('glass-total|' + KEY).digest('hex'), SAL: 'sal', ...more };
  const go = async (method, path, { ip = '1.1.1.1', data, raw, key } = {}) => {
    const r = await app.fetch(new Request('https://g.test' + path, { method, body: raw ?? (data && JSON.stringify(data)), headers: { 'cf-connecting-ip': ip, ...(key && { authorization: 'Bearer ' + key }) } }), env);
    return { status: r.status, v: r.headers.get('content-type').includes('json') ? await r.json() : await r.text() };
  };
  return { go, db };
}
// O mesmo corpo que src/relato.rs monta.
const report = (text = 'A barra sumiu') => ({ app: 'glass-total-app', version: '0.18.3', text });

test('so quem tem a senha le e apaga', async () => {
  const { go, db } = start();
  assert.equal((await go('POST', '/v1/relatos', { data: report() })).status, 201);
  for (const key of [undefined, 'errada']) assert.equal((await go('GET', '/v1/relatos', { key })).status, 401);
  const [i] = (await go('GET', '/v1/relatos', { key: KEY })).v.itens;
  assert.deepEqual([i.texto, i.versao, i.app], ['A barra sumiu', '0.18.3', 'glass-total-app']);
  assert.ok(!JSON.stringify([db.prepare('SELECT * FROM relatos').all(), db.prepare('SELECT * FROM relatos_dia').all()]).includes('1.1.1.1'), 'sem IP');
  assert.equal((await go('DELETE', `/v1/relatos/${i.id}`)).status, 401);
  assert.equal((await go('DELETE', `/v1/relatos/${i.id}`, { key: KEY })).status, 200);
  assert.equal((await go('GET', '/v1/relatos', { key: KEY })).v.itens.length, 0);
  assert.equal((await start({ ADMIN: 'curta' }).go('GET', '/v1/relatos', { key: 'curta' })).status, 401);
});
test('recusa o que nao e um relato', async () => {
  const { go } = start();
  for (const data of [{}, null, report(''), report('x'.repeat(20001)), { ...report(), app: 'outro' }, { ...report(), version: '<b>' }, { ...report(), text: { a: 1 } }]) assert.equal((await go('POST', '/v1/relatos', { data })).status, 400);
  assert.equal((await go('POST', '/v1/relatos', { raw: 'x'.repeat(70000) })).status, 400);
  assert.equal((await go('GET', '/outra')).status, 404);
  assert.equal((await go('GET', '/relatos')).status, 200);
});
test('limites por pessoa e do dia', async () => {
  const { go, db } = start();
  for (let i = 0; i < 5; i++) assert.equal((await go('POST', '/v1/relatos', { data: report() })).status, 201);
  assert.equal((await go('POST', '/v1/relatos', { data: report() })).status, 429);
  assert.equal((await go('POST', '/v1/relatos', { data: report(), ip: '2.2.2.2' })).status, 201);
  db.exec("UPDATE relatos_dia SET n = 300 WHERE quem = 'todos'");
  assert.equal((await go('POST', '/v1/relatos', { data: report(), ip: '3.3.3.3' })).status, 429);
  db.exec('UPDATE relatos_dia SET dia = dia - 1');
  assert.equal((await go('POST', '/v1/relatos', { data: report() })).status, 201, 'no dia seguinte');
});
