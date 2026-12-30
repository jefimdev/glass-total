// Confere um tema vindo de fora e monta outro so com o que e conhecido. O que sobra e jogado fora.
// As faixas sao as mesmas de `sane` em src/tema.rs; o app confere tudo de novo ao receber.
const bad = m => { throw new Error(m); };
const num = (a, b) => v => typeof v === 'number' && Number.isFinite(v) ? Math.min(b, Math.max(a, v)) : bad('número inválido');
const int = (a, b) => v => Number.isInteger(v) ? num(a, b)(v) : bad('número inválido');
const bool = v => typeof v === 'boolean' ? v : bad('valor inválido');
const list = (f, n, exact) => v => Array.isArray(v) && (exact ? v.length === n : v.length <= n) ? v.map(f) : bad('lista inválida');
const obj = f => v => v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(f).map(([k, g]) => [k, Object.hasOwn(v, k) ? g(v[k]) : bad(`falta ${k}`)])) : bad('formato inválido');
const rgb = list(int(0, 255), 3, true);
const font = v => typeof v === 'string' && v.trim() && [...v].length <= 64 && /^[\p{L}\p{N} \-_.,&'()+]+$/u.test(v) ? v : 'Segoe UI Variable Display';
const kind = v => typeof v === 'string' && /^[A-Za-z]{1,24}$/.test(v) ? v : bad('widget inválido');
const u = num(0, 1);
const style = obj({
  colors: list(rgb, 4, true), border: num(0, 16), border_opacity: u, mode: int(0, 5), speed: num(0, 5), repeat: int(1, 8), radius: num(-1, 60), shape: num(2, 8), offset: num(-20, 20),
  glow: u, glow_size: num(2, 90), breathe: u, inner: u, inner_size: num(2, 120), bevel: u, prism: u, sheen: u, sheen_width: num(5, 400), sheen_angle: num(-90, 90), sheen_every: num(0.5, 30),
  mouse: u, mouse_radius: num(20, 500), mouse_inside: u, mouse_color: rgb, liquid: num(0, 8), waves: int(1, 30), sparks: u, grain: u, tint: u, tint_color: rgb });
const skin = obj({ radius: num(0, 60), blur: u, bg: rgb, bg_opacity: u, fg: rgb, accent: rgb, font, style });
const theme = obj({
  glass_total: v => v === 1 ? 1 : bad('versão do tema desconhecida'), bar: skin, menu: skin, more: v => v === null ? null : list(skin, 2, true)(v), peek: skin, hub: skin, same: list(bool, 2, true),
  screens: list(skin, 16), piece: skin, pieces: list(v => Array.isArray(v) && v.length === 2 ? [kind(v[0]), skin(v[1])] : bad('widget inválido'), 64), layer: list(style, 4, true),
  terminal: obj({ bg: rgb, fg: rgb, cursor: rgb, ansi: list(rgb, 16, true) }) });
const lum = c => { const [r, g, b] = c.map(v => (v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
export const contrast = (a, b) => { const [x, y] = [lum(a), lum(b)]; return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
export function clean(v) {
  const t = theme(v);
  for (const k of [t.bar, t.menu, t.peek, t.hub, t.piece]) if (contrast(k.bg, k.fg) < 3) bad('o texto some no fundo: escolha cores mais diferentes');
  return t;
}
/// Nome do tema ou apelido: letras, numeros, espaco, - e _.
export function label(v, max) {
  const s = typeof v === 'string' ? v.normalize('NFC').trim().replace(/ +/g, ' ') : '';
  return [...s].length >= 2 && [...s].length <= max && /^[\p{L}\p{N} \-_]+$/u.test(s) ? s : bad('use de 2 a ' + max + ' letras, números, espaço, - ou _');
}
