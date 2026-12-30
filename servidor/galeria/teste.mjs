// node --test servidor/galeria/teste.mjs   (sem instalar nada: um banco na memoria faz o papel do D1)
import test from 'node:test';
import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import { readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
registerHooks({ load: (url, ctx, next) => url.endsWith('.html') ? { format: 'module', shortCircuit: true, source: `export default ${JSON.stringify(readFileSync(new URL(url), 'utf8'))}` } : next(url, ctx) });
const { default: app } = await import('./galeria.js');

function d1() {
  const db = new DatabaseSync(':memory:');
  db.exec(readFileSync(new URL('esquema.sql', import.meta.url), 'utf8'));
  const st = (sql, a = []) => ({ bind: (...b) => st(sql, b), run: async () => ({ meta: { changes: Number(db.prepare(sql).run(...a).changes) } }), all: async () => ({ results: db.prepare(sql).all(...a) }), first: async c => db.prepare(sql).get(...a)?.[c] ?? null });
  return { prepare: st };
}
const style = { colors: [[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]], border: 2, border_opacity: 0.9, mode: 1, speed: 1, repeat: 1, radius: -1, shape: 2, offset: 0, glow: 0.4, glow_size: 22, breathe: 0.2, inner: 0.1, inner_size: 16, bevel: 0.3, prism: 0, sheen: 0.1, sheen_width: 60, sheen_angle: 20, sheen_every: 7, mouse: 0.8, mouse_radius: 130, mouse_inside: 0.1, mouse_color: [255, 255, 255], liquid: 0, waves: 6, sparks: 0, grain: 0, tint: 0, tint_color: [16, 16, 32] };
const skin = { radius: 16, blur: 1, bg: [18, 16, 28], bg_opacity: 0.5, fg: [244, 241, 255], accent: [139, 92, 255], font: 'Segoe UI', style };
const theme = () => structuredClone({ glass_total: 1, bar: skin, menu: skin, more: [skin, skin], peek: skin, hub: skin, same: [true, false], screens: [], piece: skin, pieces: [['Relogio', skin]], layer: [style, style, style, style], terminal: { bg: [0, 0, 0], fg: [255, 255, 255], cursor: [9, 9, 9], ansi: Array(16).fill([1, 1, 1]) } });
const start = () => {
  const env = { DB: d1(), ADMIN: 'uma-senha-bem-comprida-de-teste', SAL: 'sal' };
  return async (method, path, { ip = '1.1.1.1', data, raw, key } = {}) => {
    const r = await app.fetch(new Request('https://g.test' + path, { method, body: raw ?? (data && JSON.stringify(data)), headers: { 'cf-connecting-ip': ip, ...(key && { authorization: 'Bearer ' + key }) } }), env);
    return { status: r.status, v: r.headers.get('content-type').includes('json') ? await r.json() : await r.text() };
  };
};
const KEY = 'uma-senha-bem-comprida-de-teste';
const send = (go, more = {}, ip) => go('POST', '/v1/temas', { ip, data: { nome: 'Maré Alta', autor: 'ana', tema: theme(), ...more } });

test('so aparece depois de aprovado, e a busca ignora acentos', async () => {
  const go = start(), r = await send(go);
  assert.equal(r.status, 202);
  assert.equal((await go('GET', '/v1/temas')).v.itens.length, 0);
  for (const key of [undefined, 'errada', '']) { assert.equal((await go('GET', '/v1/fila', { key })).status, 401); assert.equal((await go('POST', `/v1/temas/${r.v.id}/aprovar`, { key })).status, 401); }
  assert.equal((await go('GET', '/v1/fila', { key: KEY })).v.itens.length, 1);
  await go('POST', `/v1/temas/${r.v.id}/aprovar`, { key: KEY });
  const [i] = (await go('GET', '/v1/temas?busca=mare')).v.itens;
  assert.deepEqual([i.nome, i.autor, i.usos, i.tema], ['Maré Alta', 'ana', 0, theme()]);
  assert.ok(!('chave' in i));
  assert.equal((await go('GET', '/v1/temas?busca=%25')).v.itens.length, 0, '% e texto comum');
});
test('tema estranho nao entra, e campo desconhecido some', async () => {
  const go = start(), t = theme();
  t.bar.radius = 9e9; t.bar.font = '\\\\pc\\x.ttf'; t.extra = 'x'; t.bar.style.script = '<script>'; 
  const r = await send(go, { tema: t });
  const [q] = (await go('GET', '/v1/fila', { key: KEY })).v.itens;
  assert.deepEqual([r.status, q.tema.bar.radius, q.tema.bar.font, 'extra' in q.tema, 'script' in q.tema.bar.style], [202, 60, 'Segoe UI Variable Display', false, false]);
  const no = async (more, why) => assert.equal((await send(go, more, '2.2.2.2')).status, 400, why);
  await no({ tema: {} }, 'vazio'); await no({ tema: null }, 'nulo'); await no({ nome: '<b>x</b>' }, 'html no nome'); await no({ autor: 'a\u202Eb' }, 'marca invisivel');
  const same = theme(); same.menu.fg = same.menu.bg; await no({ tema: same }, 'texto invisivel');
  const many = theme(); many.pieces = Array(65).fill(['Relogio', skin]); await no({ tema: many }, 'widgets demais');
  assert.equal((await go('POST', '/v1/temas', { raw: 'x'.repeat(300 * 1024) })).status, 400);
});
test('limites: envios, usos e denuncias', async () => {
  const go = start(), ids = [];
  for (let i = 0; i < 5; i++) ids.push((await send(go)).v);
  assert.equal((await send(go)).status, 429);
  assert.equal((await send(go, {}, '9.9.9.9')).status, 202);
  const { id, chave } = ids[0], at = w => `/v1/temas/${id}/${w}`;
  assert.equal((await go('POST', at('uso'))).status, 404, 'ainda na fila');
  await go('POST', at('aprovar'), { key: KEY });
  await go('POST', at('uso')); await go('POST', at('uso')); await go('POST', at('uso'), { ip: '3.3.3.3' });
  assert.equal((await go('GET', '/v1/temas')).v.itens[0].usos, 2);
  for (const ip of ['1.1.1.1', '1.1.1.1', '3.3.3.3']) await go('POST', at('denuncia'), { ip });
  assert.equal((await go('GET', '/v1/temas')).v.itens.length, 1);
  await go('POST', at('denuncia'), { ip: '4.4.4.4' });
  assert.equal((await go('GET', '/v1/temas')).v.itens.length, 0, 'tres pessoas: volta para a fila');
  assert.equal((await go('POST', at('tirar'), { data: { chave: 'x' } })).status, 403);
  assert.equal((await go('POST', at('tirar'), { data: { chave } })).status, 200);
  assert.equal((await go('GET', '/aprovar')).status, 200);
});
