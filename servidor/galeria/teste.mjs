// node --test servidor/galeria/teste.mjs   (sem instalar nada: um banco na memoria faz o papel do D1)
import { createHash } from 'node:crypto';
import test from 'node:test';
import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import { readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
registerHooks({ load: (url, ctx, next) => url.endsWith('.html') ? { format: 'module', shortCircuit: true, source: `export default ${JSON.stringify(readFileSync(new URL(url), 'utf8'))}` } : next(url, ctx) });
const { default: app } = await import('./galeria.js');

function d1() {
  const db = new DatabaseSync(':memory:');
  for (const f of ['esquema.sql', '../relatos/esquema.sql']) db.exec(readFileSync(new URL(f, import.meta.url), 'utf8'));
  const st = (sql, a = []) => ({ bind: (...b) => st(sql, b), run: async () => ({ meta: { changes: Number(db.prepare(sql).run(...a).changes) } }), all: async () => ({ results: db.prepare(sql).all(...a) }), first: async c => db.prepare(sql).get(...a)?.[c] ?? null });
  return { prepare: st };
}
const style = { colors: [[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]], border: 2, border_opacity: 0.9, mode: 1, speed: 1, repeat: 1, radius: -1, shape: 2, offset: 0, glow: 0.4, glow_size: 22, breathe: 0.2, inner: 0.1, inner_size: 16, bevel: 0.3, prism: 0, sheen: 0.1, sheen_width: 60, sheen_angle: 20, sheen_every: 7, mouse: 0.8, mouse_radius: 130, mouse_inside: 0.1, mouse_color: [255, 255, 255], liquid: 0, waves: 6, sparks: 0, grain: 0, tint: 0, tint_color: [16, 16, 32] };
const skin = { radius: 16, blur: 1, bg: [18, 16, 28], bg_opacity: 0.5, fg: [244, 241, 255], accent: [139, 92, 255], font: 'Segoe UI', style };
const theme = () => structuredClone({ glass_total: 1, bar: skin, menu: skin, more: [skin, skin], peek: skin, hub: skin, same: [true, false], screens: [], piece: skin, pieces: [['Relogio', skin]], layer: [style, style, style, style], terminal: { bg: [0, 0, 0], fg: [255, 255, 255], cursor: [9, 9, 9], ansi: Array(16).fill([1, 1, 1]) } });
const start = () => {
  const env = { DB: d1(), ADMIN: createHash('sha256').update('glass-total|' + KEY).digest('hex'), SAL: 'sal' };
  return async (method, path, { ip = '1.1.1.1', data, raw, key } = {}) => {
    const r = await app.fetch(new Request('https://g.test' + path, { method, body: raw ?? (data && JSON.stringify(data)), headers: { 'cf-connecting-ip': ip, ...(key && { authorization: 'Bearer ' + key }) } }), env);
    return { status: r.status, v: r.headers.get('content-type').includes('json') ? await r.json() : await r.text() };
  };
};
const KEY = 'uma-senha-bem-comprida-de-teste';
const send = (go, more = {}, ip) => go('POST', '/v1/temas', { ip, data: { nome: 'Maré Alta', autor: 'ana', tema: theme(), ...more } });

test('so o dono ve, e aceita ou recusa', async () => {
  const go = start(), r = await send(go);
  assert.deepEqual([r.status, r.v], [202, { ok: true }]);
  await send(go, { nome: 'Outro' });
  const see = async e => (await go('GET', '/v1/temas?estado=' + e, { key: KEY })).v.itens;
  const [a, b] = await see('fila');
  assert.deepEqual([a.nome, a.autor, a.tema], ['Maré Alta', 'ana', theme()]);
  for (const key of [undefined, 'errada', '']) {
    assert.equal((await go('GET', '/v1/temas', { key })).status, 401);
    for (const w of ['aceitar', 'recusar', 'voltar']) assert.equal((await go('POST', `/v1/temas/${a.id}/${w}`, { key })).status, 401);
  }
  await go('POST', `/v1/temas/${a.id}/aceitar`, { key: KEY }); await go('POST', `/v1/temas/${b.id}/recusar`, { key: KEY });
  assert.deepEqual([(await see('fila')).length, (await see('aceito')).map(i => i.nome)], [0, ['Maré Alta']]);
  assert.equal((await go('GET', '/aprovar')).status, 200);
});
test('tema estranho nao entra, e campo desconhecido some', async () => {
  const go = start(), t = theme();
  t.bar.radius = 9e9; t.bar.font = '\\\\pc\\x.ttf'; t.extra = 'x'; t.bar.style.script = '<script>'; 
  const r = await send(go, { tema: t });
  const [q] = (await go('GET', '/v1/temas', { key: KEY })).v.itens;
  assert.deepEqual([r.status, q.tema.bar.radius, q.tema.bar.font, 'extra' in q.tema, 'script' in q.tema.bar.style], [202, 60, 'Segoe UI Variable Display', false, false]);
  const no = async (more, why) => assert.equal((await send(go, more, '2.2.2.2')).status, 400, why);
  await no({ tema: {} }, 'vazio'); await no({ tema: null }, 'nulo'); await no({ nome: '<b>x</b>' }, 'html no nome'); await no({ autor: 'a\u202Eb' }, 'marca invisivel');
  const same = theme(); same.menu.fg = same.menu.bg; await no({ tema: same }, 'texto invisivel');
  const many = theme(); many.pieces = Array(65).fill(['Relogio', skin]); await no({ tema: many }, 'widgets demais');
  assert.equal((await go('POST', '/v1/temas', { raw: 'x'.repeat(300 * 1024) })).status, 400);
});
test('cinco envios por dia para cada pessoa', async () => {
  const go = start();
  for (let i = 0; i < 5; i++) assert.equal((await send(go)).status, 202);
  assert.equal((await send(go)).status, 429);
  assert.equal((await send(go, {}, '9.9.9.9')).status, 202);
});
test('os relatos moram no mesmo servico', async () => {
  const go = start();
  assert.equal((await go('POST', '/v1/relatos', { data: { app: 'glass-total-app', version: '0.18.3', text: 'oi' } })).status, 201);
  assert.equal((await go('GET', '/v1/relatos')).status, 401);
  assert.equal((await go('GET', '/v1/relatos', { key: KEY })).v.itens[0].texto, 'oi');
  assert.equal((await go('GET', '/relatos')).status, 200);
});
