//! O desenho do cartao da semana: 1080 x 1920, em memoria, sem janela nem placa de video. Quem chama ja traz os textos traduzidos.
//! O essencial fica longe das beiradas que o TikTok e os stories cobrem com botoes.
use ab_glyph::{Font as _, FontVec, GlyphId, PxScale, ScaleFont as _};
use std::{path::PathBuf, sync::OnceLock};

pub const W: usize = 1080;
pub const H: usize = 1920;
type V3 = [f32; 3];
/// As cores para baixar, e quanto cada uma gira a partir do roxo, em graus.
pub const COLORS: [(&str, f32); 4] = [("Roxo", 0.0), ("Azul", -58.0), ("Vermelho", 72.0), ("Verde", -145.0)];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sign { Owl, Sun, Compass, Pad, Again, Chat, Pen, Calendar, Star }
/// Um quadro de pontos com alfa ja multiplicado, em RGBA.
#[derive(Clone, PartialEq, Debug)]
pub struct Icon { pub w: usize, pub h: usize, pub px: Vec<u8> }
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Poster {
    pub title: String, pub dates: String, /** "Dados de exemplo", so na previa */ pub tag: String,
    /** o titulo do bloco, o nome e o motivo */ pub kind: Option<(Sign, [String; 3])>,
    /** o titulo do bloco; nome, artista e quantas vezes */ pub songs: (String, Vec<[String; 3]>),
    /** o titulo do bloco; nome, tempo escrito, parte do maior e icone */ pub apps: (String, Vec<(String, String, f32, Option<Icon>)>),
    /** o titulo do bloco, o total, o dia mais ativo; cada dia: nome, tempo escrito e parte do maior */ pub time: Option<([String; 3], Vec<(String, String, f32)>)>,
    pub foot: [String; 2], /** posicao em COLORS */ pub color: u8, /** a forca do brilho, de 0 a 1 */ pub shine: f32,
}

// ---- cores

/// Gira a cor sem mudar o quanto ela e clara (OKLab): o roxo vira azul, vermelho ou verde com o mesmo peso.
fn turn(c: V3, deg: f32) -> V3 {
    let c = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    if deg == 0.0 { return c.map(out); }
    let m = |m: [V3; 3], v: V3| -> V3 { std::array::from_fn(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2]) };
    let l = m([[0.412_221_46, 0.536_332_55, 0.051_445_995], [0.211_903_5, 0.680_699_5, 0.107_396_96], [0.088_302_46, 0.281_718_85, 0.629_978_7]], c).map(f32::cbrt);
    let [l, a, b] = m([[0.210_454_26, 0.793_617_8, -0.004_072_047], [1.977_998_5, -2.428_592_2, 0.450_593_7], [0.025_904_037, 0.782_771_77, -0.808_675_77]], l);
    let (s, k) = deg.to_radians().sin_cos();
    let (a, b) = (a * k - b * s, a * s + b * k);
    // Fora do que a tela mostra, perde um pouco de cor ate caber.
    for n in (0..=50).rev() {
        let t = n as f32 / 50.0;
        let q = m([[1.0, 0.396_337_78, 0.215_803_76], [1.0, -0.105_561_346, -0.063_854_17], [1.0, -0.089_484_18, -1.291_485_5]], [l, a * t, b * t]).map(|v| v * v * v);
        let r = m([[4.076_741_7, -3.307_711_6, 0.230_969_94], [-1.268_438, 2.609_757_4, -0.341_319_38], [-0.004_196_086_3, -0.703_418_6, 1.707_614_7]], q);
        if n == 0 || r.iter().all(|v| (-0.002..=1.002).contains(v)) { return r.map(out); }
    }
    unreachable!()
}
fn out(v: f32) -> f32 { let v = v.clamp(0.0, 1.0); if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 } }
fn hex(c: u32) -> V3 { [(c >> 16) as u8, (c >> 8) as u8, c as u8].map(|v| v as f32 / 255.0) }
fn mix(a: V3, b: V3, t: f32) -> V3 { let t = t.clamp(0.0, 1.0); std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) }
fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
const WHITE: V3 = [1.0; 3];

// ---- letras

#[derive(Clone, Copy)]
enum Face { Plain = 0, Half = 1, Bold = 2, Black = 3 }
/// A primeira que existir em cada lista. As letras de outras escritas so sao lidas se alguma aparecer.
const FILES: [&[&str]; 4] = [&["segoeui.ttf", "arial.ttf"], &["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"], &["segoeuib.ttf", "arialbd.ttf"], &["seguibl.ttf", "segoeuib.ttf", "ariblk.ttf", "arialbd.ttf"]];
const OTHERS: [(&str, u32); 8] = [("YuGothB.ttc", 1), ("YuGothR.ttc", 1), ("malgunbd.ttf", 0), ("msyhbd.ttc", 1), ("msjhbd.ttc", 1), ("LeelUIsb.ttf", 0), ("Nirmala.ttf", 0), ("seguisym.ttf", 0)];
fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("GLASS_TOTAL_LETRAS") { return d.into(); }
    PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into())).join("Fonts")
}
fn face(f: Face) -> Option<&'static FontVec> {
    static ALL: [OnceLock<Option<FontVec>>; 4] = [const { OnceLock::new() }; 4];
    ALL[f as usize].get_or_init(|| FILES[f as usize].iter().find_map(|n| FontVec::try_from_vec(std::fs::read(dir().join(n)).ok()?).ok())).as_ref()
}
fn other(c: char) -> Option<&'static FontVec> {
    static ALL: [OnceLock<Option<FontVec>>; 8] = [const { OnceLock::new() }; 8];
    OTHERS.iter().zip(&ALL).find_map(|((n, i), o)| o.get_or_init(|| FontVec::try_from_vec_and_index(std::fs::read(dir().join(n)).ok()?, *i).ok()).as_ref().filter(|f| f.glyph_id(c).0 != 0))
}
/// Cada letra no lugar: a fonte, o desenho, onde comeca e quanto anda.
struct Line { glyphs: Vec<(&'static FontVec, GlyphId, f32)>, wide: f32, size: f32 }
fn scale(f: &FontVec, size: f32) -> PxScale { PxScale::from(size * f.height_unscaled() / f.units_per_em().unwrap_or(1000.0)) }
fn line(t: &str, f: Face, size: f32, tight: f32) -> Line {
    let mut l = Line { glyphs: Vec::new(), wide: 0.0, size };
    let Some(main) = face(f) else { return l };
    let mut last: Option<(*const FontVec, GlyphId)> = None;
    for c in t.chars().filter(|c| !c.is_control() && !matches!(*c as u32, 0xFE00..=0xFE0F | 0x200B..=0x200F)) {
        let id = main.glyph_id(c);
        // Um emoji ou uma escrita que o PC nao tem: pula, em vez de mostrar um quadrado.
        let (font, id) = if id.0 != 0 || c == ' ' { (main, id) } else if let Some(o) = other(c) { (o, o.glyph_id(c)) } else { continue };
        let s = font.as_scaled(scale(font, size));
        if let Some((p, g)) = last { if std::ptr::eq(p, font) { l.wide += s.kern(g, id); } }
        l.glyphs.push((font, id, l.wide));
        l.wide += s.h_advance(id) + tight;
        last = Some((font, id));
    }
    l
}
/// O texto que cabe em `room`, com reticencias se for preciso.
fn cut(t: &str, f: Face, size: f32, tight: f32, room: f32) -> Line {
    let all = line(t, f, size, tight);
    if all.wide <= room { return all; }
    let mut c: Vec<char> = t.chars().collect();
    while c.pop().is_some() {
        let l = line(&format!("{}…", c.iter().collect::<String>().trim_end()), f, size, tight);
        if l.wide <= room { return l; }
    }
    line("", f, size, tight)
}

// ---- a tela

struct Canvas { px: Vec<V3>, rot: f32 }
#[derive(Clone, Copy)]
struct Box4 { x: f32, y: f32, w: f32, h: f32 }
const fn bx(x: f32, y: f32, w: f32, h: f32) -> Box4 { Box4 { x, y, w, h } }
/// Distancia ate a beirada de um retangulo redondo; negativa por dentro.
fn slab(b: Box4, r: f32, x: f32, y: f32) -> f32 {
    let (qx, qy) = ((x - b.x - b.w / 2.0).abs() - b.w / 2.0 + r, (y - b.y - b.h / 2.0).abs() - b.h / 2.0 + r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}
impl Canvas {
    fn c(&self, c: u32) -> V3 { turn(hex(c), self.rot) }
    fn put(&mut self, x: i32, y: i32, c: V3, a: f32) { if a > 0.0 && (0..W as i32).contains(&x) && (0..H as i32).contains(&y) { let p = &mut self.px[y as usize * W + x as usize]; *p = mix(*p, c, a); } }
    /// Pinta os pontos de `b`, com folga `grow`; `f` da a cor e o alfa pela posicao.
    fn each(&mut self, b: Box4, grow: f32, f: impl Fn(f32, f32) -> (V3, f32)) {
        for y in (b.y - grow).floor().max(0.0) as i32..((b.y + b.h + grow).ceil() as i32).min(H as i32) { for x in (b.x - grow).floor().max(0.0) as i32..((b.x + b.w + grow).ceil() as i32).min(W as i32) {
            let (c, a) = f(x as f32 + 0.5, y as f32 + 0.5);
            self.put(x, y, c, a);
        } }
    }
    fn round(&mut self, b: Box4, r: f32, f: impl Fn(f32, f32) -> (V3, f32)) { let r = r.min(b.w / 2.0).min(b.h / 2.0); self.each(b, 1.0, |x, y| { let (c, a) = f((x - b.x) / b.w, (y - b.y) / b.h); (c, a * (0.5 - slab(b, r, x, y)).clamp(0.0, 1.0)) }); }
    fn edge(&mut self, b: Box4, r: f32, c: V3, a: f32) { self.each(b, 1.0, |x, y| (c, a * (1.0 - (slab(b, r, x, y) + 0.5).abs()).clamp(0.0, 1.0))); }
    fn glow(&mut self, b: Box4, r: f32, reach: f32, c: V3, a: f32) { self.each(b, reach * 3.0, |x, y| { let d = slab(b, r, x, y); (c, if d < -1.0 { 0.0 } else { a * (-(d.max(0.0) / reach).powi(2) * 1.4).exp() }) }); }
    /// `y`: a linha de base.
    fn line(&mut self, l: &Line, x: f32, y: f32, c: V3, a: f32) {
        for (f, id, at) in &l.glyphs {
            let g = id.with_scale_and_position(scale(f, l.size), ab_glyph::point(x + at, y));
            let Some(o) = f.outline_glyph(g) else { continue };
            let m = o.px_bounds().min;
            o.draw(|gx, gy, v| self.put(m.x as i32 + gx as i32, m.y as i32 + gy as i32, c, v.min(1.0) * a));
        }
    }
    fn left(&mut self, t: &str, f: Face, size: f32, x: f32, y: f32, room: f32, c: V3) -> f32 { let l = cut(t, f, size, 0.0, room); self.line(&l, x, y, c, 1.0); l.wide }
    fn right(&mut self, t: &str, f: Face, size: f32, x: f32, y: f32, room: f32, c: V3) -> f32 { let l = cut(t, f, size, 0.0, room); self.line(&l, x - l.wide, y, c, 1.0); l.wide }
    fn mid(&mut self, t: &str, f: Face, size: f32, x: f32, y: f32, room: f32, c: V3) { let l = cut(t, f, size, 0.0, room); self.line(&l, x - l.wide / 2.0, y, c, 1.0); }
    fn icon(&mut self, i: &Icon, b: Box4) {
        if i.w == 0 || i.h == 0 || i.px.len() < i.w * i.h * 4 { return; }
        // A media dos pontos que caem em cada um daqui: um icone grande nao serrilha ao diminuir.
        let (kx, ky) = (i.w as f32 / b.w, i.h as f32 / b.h);
        for y in 0..b.h as usize { for x in 0..b.w as usize {
            let (mut s, mut n) = ([0.0f32; 4], 0.0);
            let span = |v: usize, k: f32, max: usize| { let a = ((v as f32 * k) as usize).min(max - 1); a..(((v + 1) as f32 * k).ceil() as usize).clamp(a + 1, max) };
            for v in span(y, ky, i.h) { for u in span(x, kx, i.w) { let p = &i.px[(v * i.w + u) * 4..][..4]; for k in 0..4 { s[k] += p[k] as f32; } n += 255.0; } }
            let s = s.map(|v| v / n);
            if s[3] > 0.0 { self.put((b.x as usize + x) as i32, (b.y as usize + y) as i32, [s[0], s[1], s[2]].map(|v| (v / s[3]).min(1.0)), s[3]); }
        } }
    }
    /// Um traco com as pontas redondas por todos os pontos de cada linha.
    fn strokes(&mut self, all: &[Vec<(f32, f32)>], b: Box4, thick: f32, c: V3) {
        let k = b.w / 24.0;
        let seg: Vec<[f32; 4]> = all.iter().flat_map(|l| l.windows(2).map(|w| [b.x + w[0].0 * k, b.y + w[0].1 * k, b.x + w[1].0 * k, b.y + w[1].1 * k])).collect();
        self.each(b, 2.0, |x, y| {
            let d = seg.iter().map(|s| { let (px, py, vx, vy) = (x - s[0], y - s[1], s[2] - s[0], s[3] - s[1]); let t = ((px * vx + py * vy) / (vx * vx + vy * vy).max(1e-6)).clamp(0.0, 1.0); (px - vx * t).hypot(py - vy * t) }).fold(f32::MAX, f32::min);
            (c, (thick * k / 2.0 + 0.5 - d).clamp(0.0, 1.0))
        });
    }
}

// ---- os sinais dos perfis, em um quadro de 24 x 24

fn arc(x: f32, y: f32, r: f32, from: f32, to: f32) -> Vec<(f32, f32)> { (0..=24).map(|i| { let g = (from + (to - from) * i as f32 / 24.0).to_radians(); (x + r * g.cos(), y + r * g.sin()) }).collect() }
fn pad(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<(f32, f32)> {
    let mut v: Vec<(f32, f32)> = [(x + w - r, y + r, 270.0), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 90.0), (x + r, y + r, 180.0)].into_iter().flat_map(|(x, y, g)| arc(x, y, r, g, g + 90.0)).collect();
    v.push(v[0]);
    v
}
fn sign(s: Sign) -> Vec<Vec<(f32, f32)>> {
    match s {
        Sign::Owl => {
            let mut body = vec![(5.0, 13.0), (5.0, 4.0), (6.8, 5.2), (9.2, 5.9), (12.0, 6.0), (14.8, 5.9), (17.2, 5.2), (19.0, 4.0), (19.0, 13.0)];
            body.extend(arc(12.0, 13.0, 7.0, 0.0, 180.0));
            vec![body, arc(9.0, 10.5, 2.2, 0.0, 360.0), arc(15.0, 10.5, 2.2, 0.0, 360.0), vec![(11.2, 13.5), (12.0, 14.8), (12.8, 13.5)], vec![(9.0, 21.4), (11.0, 21.4)], vec![(13.0, 21.4), (15.0, 21.4)]]
        }
        Sign::Sun => std::iter::once(arc(12.0, 12.0, 4.0, 0.0, 360.0)).chain((0..8).map(|i| { let g = (i as f32 * 45.0).to_radians(); vec![(12.0 + 7.2 * g.cos(), 12.0 + 7.2 * g.sin()), (12.0 + 9.2 * g.cos(), 12.0 + 9.2 * g.sin())] })).collect(),
        Sign::Compass => vec![arc(12.0, 12.0, 9.0, 0.0, 360.0), vec![(15.5, 8.5), (13.5, 13.5), (8.5, 15.5), (10.5, 10.5), (15.5, 8.5)]],
        Sign::Pad => vec![pad(3.0, 7.0, 18.0, 11.0, 5.0), vec![(8.0, 10.0), (8.0, 15.0)], vec![(5.5, 12.5), (10.5, 12.5)], vec![(16.0, 11.0), (16.0, 11.1)], vec![(18.0, 14.0), (18.0, 14.1)]],
        Sign::Again => {
            let (mut a, mut b) = (vec![(4.0, 11.0)], vec![(20.0, 13.0)]);
            a.extend(arc(7.0, 9.0, 3.0, 180.0, 270.0)); a.push((20.0, 6.0));
            b.extend(arc(17.0, 15.0, 3.0, 0.0, 90.0)); b.push((4.0, 18.0));
            vec![a, b, vec![(17.0, 3.0), (20.0, 6.0), (17.0, 9.0)], vec![(7.0, 21.0), (4.0, 18.0), (7.0, 15.0)]]
        }
        Sign::Chat => vec![vec![(4.0, 5.0), (20.0, 5.0), (20.0, 16.0), (11.0, 16.0), (6.0, 20.0), (6.0, 16.0), (4.0, 16.0), (4.0, 5.0)], vec![(8.0, 9.0), (16.0, 9.0)], vec![(8.0, 12.0), (13.0, 12.0)]],
        Sign::Pen => vec![vec![(4.0, 20.0), (5.0, 16.0), (16.0, 5.0), (19.0, 8.0), (8.0, 19.0), (4.0, 20.0)], vec![(14.0, 7.0), (17.0, 10.0)]],
        Sign::Calendar => vec![pad(4.0, 5.0, 16.0, 15.0, 2.0), vec![(4.0, 10.0), (20.0, 10.0)], vec![(8.0, 3.0), (8.0, 7.0)], vec![(16.0, 3.0), (16.0, 7.0)], vec![(9.0, 15.0), (11.0, 17.0), (15.0, 13.0)]],
        Sign::Star => vec![(0..=10).map(|i| { let (g, r) = ((i as f32 * 36.0 - 90.0).to_radians(), if i % 2 == 0 { 9.0 } else { 4.2 }); (12.0 + r * g.cos(), 12.5 + r * g.sin()) }).collect()],
    }
}

// ---- o titulo em chama: a conta do estilo Chama de `palco.hlsl`, com o tempo parado

fn chance(x: f32, y: f32) -> f32 { let v = (x as f64 * 127.1 + y as f64 * 311.7).sin() * 43758.5453; (v - v.floor()) as f32 }
fn noise(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (f, g) = (x - i, y - j);
    let (f, g) = (f * f * (3.0 - 2.0 * f), g * g * (3.0 - 2.0 * g));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(chance(i, j), chance(i + 1.0, j), f), l(chance(i, j + 1.0), chance(i + 1.0, j + 1.0), f), g)
}
/// A distancia ao quadrado ate o ponto marcado mais proximo (Felzenszwalb e Huttenlocher), linhas e depois colunas.
fn far(on: &[bool], w: usize, h: usize) -> Vec<f32> {
    fn pass(f: &[f32], d: &mut [f32], v: &mut Vec<usize>, z: &mut Vec<f32>) {
        (v.clear(), z.clear());
        for q in 0..f.len() {
            if f[q] > 1e11 { continue; }
            loop {
                let Some(&p) = v.last() else { v.push(q); z.push(f32::MIN); break };
                let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2 * (q - p)) as f32;
                if s <= *z.last().unwrap() { v.pop(); z.pop(); } else { v.push(q); z.push(s); break; }
            }
        }
        let mut k = 0;
        for (q, d) in d.iter_mut().enumerate() {
            if v.is_empty() { *d = 1e12; continue; }
            while k + 1 < v.len() && z[k + 1] < q as f32 { k += 1; }
            *d = (q as f32 - v[k] as f32).powi(2) + f[v[k]];
        }
    }
    let mut a: Vec<f32> = on.iter().map(|o| if *o { 0.0 } else { 1e12 }).collect();
    let (mut v, mut z) = (Vec::new(), Vec::new());
    let mut d = vec![0.0; w.max(h)];
    for r in a.chunks_exact_mut(w) { pass(&r.to_vec(), &mut d[..w], &mut v, &mut z); r.copy_from_slice(&d[..w]); }
    for x in 0..w {
        let c: Vec<f32> = (0..h).map(|y| a[y * w + x]).collect();
        pass(&c, &mut d[..h], &mut v, &mut z);
        for y in 0..h { a[y * w + x] = d[y]; }
    }
    a
}
fn soft(a: &[f32], w: usize, h: usize, s: f32) -> Vec<f32> {
    let n = (s * 3.0).ceil() as i32;
    let k: Vec<f32> = (-n..=n).map(|i| (-(i * i) as f32 / (2.0 * s * s)).exp()).collect();
    let sum: f32 = k.iter().sum();
    let run = |a: &[f32], across: bool| -> Vec<f32> { (0..w * h).map(|i| { let (x, y) = ((i % w) as i32, (i / w) as i32); k.iter().enumerate().map(|(j, k)| { let o = j as i32 - n; let (x, y) = if across { ((x + o).clamp(0, w as i32 - 1), y) } else { (x, (y + o).clamp(0, h as i32 - 1)) }; a[y as usize * w + x as usize] * k }).sum::<f32>() / sum }).collect() };
    run(&run(a, true), false)
}
/// O titulo, com o meio em (`cx`, `cy`) e ate `room` de largura.
fn flame(k: &mut Canvas, t: &str, cx: f32, cy: f32, room: f32) {
    // O quadro em que a conta foi feita, no tamanho daqui; `Z`: pontos do calculo por ponto da tela.
    const U: f32 = 0.857;
    const Z: usize = 2;
    const T: f32 = 3.1;
    const BEAT: f32 = 0.35;
    const PX: f32 = 1.764;
    const SIZE: (f32, f32) = (907.0, 272.0);
    let z = Z as f32 * U;
    let mut size = 118.0;
    let mut l = line(t, Face::Black, size * z, 0.0);
    if l.wide > room * Z as f32 { size = (size * room * Z as f32 / l.wide * 0.995).max(56.0); l = cut(t, Face::Black, size * z, 0.0, room * Z as f32); }
    if l.glyphs.is_empty() { return; }
    let (w, h) = ((room as usize + 130) * Z, 300 * Z);
    let mut on = vec![false; w * h];
    let (x0, base) = ((w as f32 - l.wide) / 2.0, h as f32 / 2.0 + size * z * 0.355);
    for (f, id, at) in &l.glyphs {
        let Some(o) = f.outline_glyph(id.with_scale_and_position(scale(f, l.size), ab_glyph::point(x0 + at, base))) else { continue };
        let m = o.px_bounds().min;
        o.draw(|gx, gy, v| { let (x, y) = (m.x as i32 + gx as i32, m.y as i32 + gy as i32); if v > 0.5 && (0..w as i32).contains(&x) && (0..h as i32).contains(&y) { on[y as usize * w + x as usize] = true; } });
    }
    // As letras engordam um pouco, com os cantos redondos.
    let fat = far(&on, w, h);
    let on: Vec<bool> = fat.iter().map(|d| d.sqrt() < 1.6 * z).collect();
    let off: Vec<bool> = on.iter().map(|o| !o).collect();
    let (inner, outer) = (far(&off, w, h), far(&on, w, h));
    let sd: Vec<f32> = soft(&inner.iter().zip(&outer).map(|(i, o)| i.sqrt() - o.sqrt()).collect::<Vec<_>>(), w, h, 0.7).into_iter().map(|v| v / z).collect();
    let high = soft(&sd.iter().map(|d| (1.0 - (1.0 - d.clamp(0.0, 13.0) / 13.0).powi(2)).max(0.0).sqrt() * 13.0).collect::<Vec<_>>(), w, h, 2.5 * z);
    let at = |v: &[f32], x: f32, y: f32| { let (x, y) = (x.clamp(0.0, w as f32 - 1.001), y.clamp(0.0, h as f32 - 1.001)); let (i, j) = (x as usize, y as usize); let (f, g) = (x - i as f32, y - j as f32); let r = |j: usize| v[j * w + i] * (1.0 - f) + v[j * w + i + 1] * f; r(j) * (1.0 - g) + r(j + 1) * g };
    let field = |x: f32, y: f32| at(&sd, x * z + w as f32 / 2.0, y * z + h as f32 / 2.0);
    let (front, side, back) = (k.c(0xEC5CF4), k.c(0x7038FF), k.c(0x1A0B2E));
    let (pale, clear, hot) = (mix(front, WHITE, 0.72), mix(front, WHITE, 0.35), mix(side, WHITE, 0.08).map(|v| v * 1.25));
    // O rastro de calor: desce de um lado do nome e sobe do outro.
    let heat = |x: f32, y: f32| -> (V3, f32) {
        let (ux, uy) = (x / SIZE.0 + 0.5, y / SIZE.1 + 0.5);
        let way = ((ux * 4.4 + T * 0.32).sin() * 2.6).clamp(-1.0, 1.0);
        let lick = if way > 0.0 { 0.78 } else { 1.0 } * (0.65 + 0.7 * noise(ux * 16.0, T * 0.9) + 0.25 * BEAT);
        let mut v = 0.0f32;
        for i in 0..64 {
            let s = i as f32 / 64.0;
            let e = field(x - 0.05 * s * s * (T * 0.5 + uy * 3.0).sin() * SIZE.0, y - way * s * 0.34 * lick * SIZE.1) * PX;
            if e > -4.0 { v = v.max(smooth(-4.0, 3.0, e) * (1.0 - s + e.clamp(0.0, 3.4 * lick) / (163.0 * lick))); }
        }
        let v = (v * (0.94 + 0.12 * noise(ux * 9.0 + T, uy * 9.0 + T))).clamp(0.0, 1.0);
        let c = front.map(|c| c * smooth(0.0, 0.32, v));
        let c = mix(mix(c, pale, smooth(0.30, 0.52, v)), hot, smooth(0.52, 0.68, v));
        (mix(c, hot.map(|v| v * 0.12), smooth(0.76, 0.98, v)), smooth(0.02, 0.5, v))
    };
    let point = |px: usize, py: usize| -> [f32; 4] {
        let (x, y) = ((px as f32 - w as f32 / 2.0) / z, (py as f32 - h as f32 / 2.0) / z);
        let i = py * w + px;
        let d = sd[i] * PX;
        let side_of = |a: usize, b: usize| (high[a] - high[b]) * z * 0.45;
        let (mut nx, mut ny) = if sd[i] > -2.0 && px > 0 && py > 0 && px + 1 < w && py + 1 < h { (side_of(i - 1, i + 1), side_of(i - w, i + w)) } else { (0.0, 0.0) };
        let len = nx.hypot(ny).max(0.97) / 0.97;
        (nx, ny) = (nx / len, ny / len);
        let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
        let rim = (1.0 - nz).powf(2.6);
        let bend = -(1.0 - nz).powf(1.3) * 34.0;
        let cover = smooth(-0.4, 0.4, sd[i]);
        let (hc, ha) = heat(x + nx * bend * 0.9 * cover, y + ny * bend * 0.9 * cover);
        let mut c = hc.map(|v| v * ha);
        if d > 1.0 {
            let (ux, uy) = ((x + nx * bend * 0.7) / SIZE.0 + 0.5, (y + ny * bend * 0.7) / SIZE.1 + 0.5);
            let n = noise(ux * 26.0 + 1.6 * noise(ux * 9.0 + T * 0.3, uy * 9.0 + T * 0.3), uy * 5.0 + T * 0.8) * 0.65 + noise(ux * 48.0, uy * 11.0 + T * 1.5) * 0.35;
            let n = n * (0.72 + 0.55 * (0.5 + y / 90.0).clamp(0.0, 1.0) + 0.2 * BEAT);
            let tongue = mix(side.map(|v| v * 1.1), clear, smooth(0.5, 0.78, n));
            let low = (nx * 0.3304 + ny * 0.9439).clamp(0.0, 1.0).powf(2.2);
            let gleam = smooth(0.5, 0.74, -ny * (1.0 + nz) - nx * 0.5) * 0.16;
            let bright = mix(front, WHITE, 0.45);
            let inside: V3 = std::array::from_fn(|j| hc[j] * ha * 0.62 + back[j] * 0.35 * (1.0 - ha) + front[j] * 0.13 + tongue[j] * smooth(0.38, 0.72, n) * 0.58 + rim * bright[j] * 0.45 + low * side[j] * 0.45 + gleam);
            c = mix(c, inside, smooth(1.0, 5.0, d));
        }
        let (wire, halo) = ((-d * d / 9.0).exp() * 0.95, (-d.abs() / 15.0).exp() * 0.35 * (1.0 + BEAT));
        let c: V3 = std::array::from_fn(|j| (c[j] + pale[j] * wire + front[j] * halo).clamp(0.0, 1.0));
        let a = ha.max(smooth(-1.0, 2.0, d)).max(c[0]).max(c[1]).max(c[2]).clamp(0.0, 1.0);
        [c[0], c[1], c[2], a]
    };
    // Cada linha de execucao faz uma faixa.
    let n = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 6);
    let mut px = vec![[0.0f32; 4]; w * h];
    std::thread::scope(|s| for (i, part) in px.chunks_mut(h.div_ceil(n) * w).enumerate() {
        let (point, first) = (&point, i * h.div_ceil(n));
        s.spawn(move || for (j, p) in part.iter_mut().enumerate() { *p = point(j % w, first + j / w); });
    });
    for y in 0..h / Z { for x in 0..w / Z {
        let mut s = [0.0f32; 4];
        for j in 0..Z { for i in 0..Z { let p = px[(y * Z + j) * w + x * Z + i]; for c in 0..4 { s[c] += p[c] / (Z * Z) as f32; } } }
        if s[3] > 0.0 { k.put(cx as i32 - (w / Z / 2) as i32 + x as i32, cy as i32 - (h / Z / 2) as i32 + y as i32, [s[0], s[1], s[2]].map(|v| (v / s[3]).min(1.0)), s[3]); }
    } }
}

// ---- o brilho: pontos finos de luz, que so clareiam e poupam as letras

struct Dice(u64);
impl Dice { fn roll(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 } }
fn sparkle(k: &mut Canvas, force: f32) {
    if force <= 0.0 { return; }
    let mut d = Dice(0x9E37_79B9_7F4A_7C15);
    let fine: Vec<f32> = (0..W * H).map(|_| { let (a, b) = (d.roll(), d.roll()); if a < 0.10 { b.powf(2.2) } else { 0.0 } }).collect();
    let dots: Vec<f32> = (0..W * H).map(|_| { let (a, b) = (d.roll(), d.roll()); if a < 0.0011 { 0.35 + 0.65 * b } else { 0.0 } }).collect();
    let (near, wide) = (soft(&dots, W, H, 0.8), soft(&dots, W, H, 2.2));
    let grey: Vec<f32> = k.px.iter().map(|p| (p[0] + p[1] + p[2]) / 3.0).collect();
    let blur = soft(&grey, W, H, 2.0);
    let busy = soft(&grey.iter().zip(&blur).map(|(a, b)| (a - b).abs()).collect::<Vec<_>>(), W, H, 2.5);
    let calm = soft(&grey, W, H, 6.0);
    for i in 0..W * H {
        let v = (fine[i] * (0.20 + 0.35 * calm[i].sqrt()) + (dots[i] + near[i] * 1.6 + wide[i] * 2.2) * 0.75) * (1.0 - 0.85 * (busy[i] / 0.035).min(1.0)) * force;
        if v <= 0.0 { continue; }
        let p = k.px[i];
        let top = p[0].max(p[1]).max(p[2]).max(0.02);
        k.px[i] = std::array::from_fn(|c| 1.0 - (1.0 - p[c]) * (1.0 - (v * (p[c] / top * 0.55 + 0.45)).min(1.0)));
    }
}

// ---- o cartao

const CARD: Box4 = bx(120.0, 250.0, 840.0, 1290.0);
/// Os blocos ficam entre estas duas alturas, com a mesma folga entre eles.
const ROOM: (f32, f32) = (522.0, 1462.0);
/// A altura de cada bloco ligado: perfil, musicas, apps e tempo.
fn heights(p: &Poster) -> [f32; 4] {
    let rows = |n: usize, first: f32, each: f32| if n == 0 { 0.0 } else { first + each * n as f32 };
    [if p.kind.is_some() { 196.0 } else { 0.0 }, rows(p.songs.1.len().min(4), 76.0, 49.0), rows(p.apps.1.len().min(3), 62.0, 49.0), if p.time.is_some() { 174.0 } else { 0.0 }]
}
/// RGBA, sem transparencia.
pub fn draw(p: &Poster) -> Vec<u8> {
    let mut k = Canvas { px: Vec::new(), rot: COLORS[(p.color as usize).min(COLORS.len() - 1)].1 };
    let ink = turn(hex(0xF8F0FF), k.rot);
    let (soft_ink, lilac) = (k.c(0xCBB9DD), k.c(0xE0AAFF));
    let (violet, pink, purple, deep) = (k.c(0x7C3AED), k.c(0xD946EF), k.c(0xA855F7), k.c(0x6D28D9));
    // O fundo: tres luzes em um quase preto.
    let (base, lights) = (k.c(0x0C0B20), [(0.08, 0.40, 0.50, k.c(0x3C2C86)), (0.92, 0.82, 0.45, k.c(0x8A2C68)), (0.78, 0.06, 0.48, k.c(0x5B2FB0))]);
    k.px = (0..W * H).map(|i| {
        let (x, y) = ((i % W) as f32 / W as f32, (i / W) as f32 / H as f32);
        lights.iter().fold(base, |c, &(lx, ly, r, l): &(f32, f32, f32, V3)| { let (rx, ry) = (lx.max(1.0 - lx) * 1.414 * r, ly.max(1.0 - ly) * 1.414 * r); mix(c, l, 1.0 - ((x - lx) / rx).hypot((y - ly) / ry)) })
    }).collect();
    k.glow(CARD, 38.0, 46.0, violet, 0.28);
    k.glow(CARD, 38.0, 19.0, purple, 0.45);
    // A borda que muda de cor em volta, e o vidro.
    let ring = [lilac, violet, purple, pink, purple, lilac];
    k.round(CARD, 38.0, |x, y| { let g = ((x - 0.5).atan2(0.5 - y).to_degrees() - 210.0).rem_euclid(360.0) / 72.0; let i = (g as usize).min(4); (mix(ring[i], ring[i + 1], g - i as f32), 1.0) });
    let glass = bx(CARD.x + 2.5, CARD.y + 2.5, CARD.w - 5.0, CARD.h - 5.0);
    let (g0, g1, g2) = (k.c(0x211040), k.c(0x180A2A), k.c(0x2A0F33));
    k.round(glass, 35.5, |x, y| { let t = x * 0.35 + y * 0.65; (if t < 0.5 { mix(g0, g1, t * 2.0) } else { mix(g1, g2, t * 2.0 - 1.0) }, 1.0) });
    k.round(glass, 35.5, |x, y| { let (px, py) = (x * glass.w, y * glass.h); let d = (px - 0.56 * glass.w) * 0.9397 + (py - glass.h / 2.0) * 0.342; (WHITE, 0.085 * (1.0 - (d / 56.0).abs()).clamp(0.0, 1.0)) });
    k.each(bx(glass.x, glass.y, glass.w, 40.0), 0.0, |x, y| { let d = slab(glass, 35.5, x, y); (WHITE, if d < 0.0 { 0.33 * (1.0 + d / 2.0).max(0.0) * (1.0 - (y - glass.y) / 40.0).max(0.0) } else { 0.0 }) });

    let (l, r) = (CARD.x + 38.0, CARD.x + CARD.w - 38.0);
    flame(&mut k, &p.title, CARD.x + CARD.w / 2.0, 391.0, r - l - 22.0);
    if !p.tag.is_empty() {
        let t = cut(&p.tag, Face::Plain, 19.0, 0.0, 300.0);
        let b = bx(l, 281.0, t.wide + 32.0, 38.0);
        k.edge(b, 19.0, WHITE, 0.25);
        k.line(&t, l + 16.0, 306.5, soft_ink, 1.0);
    }
    k.right(&p.dates, Face::Plain, 22.0, r, 485.0, 440.0, soft_ink);
    k.left(&p.foot[0], Face::Half, 19.5, l + 35.0, 1509.0, 300.0, ink);
    let dot = k.c(0xB266FF);
    for (x, y) in [(0.0, 0.0), (12.8, 0.0), (0.0, 12.8), (12.8, 12.8)] { k.round(bx(l + x, 1491.0 + y, 10.3, 10.3), 2.6, |_, _| (dot, 1.0)); }
    k.right(&p.foot[1], Face::Plain, 19.5, r, 1509.0, 380.0, soft_ink);

    let high = heights(p);
    let used: f32 = high.iter().sum();
    let count = high.iter().filter(|h| **h > 0.0).count();
    // Com poucos blocos, a sobra vai para cima e para baixo, e nao so para os vaos.
    let gap = if count > 1 { ((ROOM.1 - ROOM.0 - used) / (count - 1) as f32).clamp(0.0, 46.0) } else { 0.0 };
    let mut y = ROOM.0 + (ROOM.1 - ROOM.0 - used - gap * count.saturating_sub(1) as f32).max(0.0) / 2.0;
    let wide = r - l;
    for (i, h) in high.into_iter().enumerate() {
        if h == 0.0 { continue; }
        let b = bx(l, y, wide, h);
        if i == 0 { k.round(b, 22.0, |x, y| (mix(violet, pink, (x + y) / 2.0), 0.40 - 0.13 * (x + y) / 2.0)); k.edge(b, 22.0, lilac, 0.4); } else { k.round(b, 22.0, |_, _| (WHITE, 0.05)); k.edge(b, 22.0, WHITE, 0.11); }
        let (x, e) = (l + 23.0, r - 23.0);
        match i {
            0 => if let Some((s, [head, name, why])) = &p.kind {
                let c = bx(x, y + (h - 138.0) / 2.0, 138.0, 138.0);
                k.glow(c, 69.0, 17.0, pink, 0.45);
                k.round(c, 69.0, |u, v| (mix(pink, deep, (u - 0.35).hypot(v - 0.25) / 0.85), 1.0));
                k.strokes(&sign(*s), bx(c.x + 24.0, c.y + 24.0, 90.0, 90.0), 1.55, WHITE);
                let (tx, room) = (x + 163.0, e - x - 163.0);
                k.left(head, Face::Half, 21.5, tx, y + 41.0, room, lilac);
                let mut big = 50.0;
                while big > 34.0 && line(name, Face::Bold, big, -1.0).wide > room { big -= 2.0; }
                let t = cut(name, Face::Bold, big, -1.0, room);
                k.line(&t, tx, y + 94.0, ink, 1.0);
                for (n, t) in wrap(why, 21.5, room, 2).iter().enumerate() { k.left(t, Face::Plain, 21.5, tx, y + 130.0 + n as f32 * 30.0, room, mix(soft_ink, WHITE, 0.5)); }
            },
            1 => {
                k.left(&p.songs.0, Face::Half, 21.5, x, y + 34.0, e - x, lilac);
                let n = p.songs.1.len().min(4);
                // A capa de mentira acompanha o tamanho da lista.
                let s = (h - 74.0).min(198.0).max(90.0).min(h - 30.0);
                let c = if n < 3 { bx(x, y + h - s - 20.0, s, s) } else { bx(x, y + 54.0, s, s) };
                let (soft_pink, pale) = (k.c(0xFF8FB8), k.c(0xFFD6FF));
                let wheel = [violet, pink, soft_pink, purple, violet];
                k.glow(c, 20.0, 15.0, pink, 0.3);
                k.round(c, 20.0, |u, v| { let g = ((u - 0.6).atan2(0.6 - v).to_degrees() - 40.0).rem_euclid(360.0) / 90.0; let i = (g as usize).min(3); (mix(mix(wheel[i], wheel[i + 1], g - i as f32), pale, 1.0 - (u - 0.3).hypot(v - 0.25) / 0.34), 1.0) });
                note(&mut k, bx(c.x + s * 0.29, c.y + s * 0.27, s * 0.44, s * 0.44));
                let tx = x + s + 29.0;
                for (i, [name, by, times]) in p.songs.1.iter().take(n).enumerate() {
                    let m = y + 80.0 + i as f32 * 49.0 + if i == 0 { 0.0 } else { 7.0 };
                    k.left(&(i + 1).to_string(), Face::Bold, if i == 0 { 29.0 } else { 20.5 }, tx, m + if i == 0 { 10.0 } else { 7.0 }, 30.0, lilac);
                    let t = k.right(times, Face::Plain, 19.5, e, m + 6.0, 120.0, soft_ink);
                    let mut at = tx + 36.0;
                    if i > 0 {
                        let (a, b) = [(violet, lilac), (pink, soft_pink), (k.c(0x4F46E5), purple)][i - 1];
                        k.round(bx(at, m - 19.0, 37.5, 37.5), 11.0, |u, v| (mix(a, b, (u + v) / 2.0), 1.0));
                        at += 51.0;
                    }
                    let room = e - t - 16.0 - at;
                    let one = by.is_empty();
                    k.left(name, Face::Half, if i == 0 { 29.0 } else { 21.0 }, at, m + if one { 7.0 } else if i == 0 { -2.0 } else { -4.0 }, room, ink);
                    k.left(by, Face::Plain, if i == 0 { 20.0 } else { 17.5 }, at, m + if i == 0 { 22.0 } else { 16.0 }, room, soft_ink);
                }
            }
            2 => {
                k.left(&p.apps.0, Face::Half, 21.5, x, y + 34.0, e - x, lilac);
                for (i, (name, time, part, icon)) in p.apps.1.iter().take(3).enumerate() {
                    let m = y + 74.0 + i as f32 * 49.0;
                    let c = bx(x, m - 19.0, 39.0, 39.0);
                    match icon { Some(i) => k.icon(i, c), None => { k.round(c, 11.0, |_, v| (mix(purple, violet, v), 1.0)); let t: String = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(); k.mid(&t, Face::Bold, 21.0, c.x + 19.5, m + 8.0, 39.0, WHITE); } }
                    k.left(name, Face::Half, 20.5, x + 56.0, m + 7.0, 172.0, ink);
                    k.right(time, Face::Bold, 20.5, e, m + 7.0, 82.0, ink);
                    let rail = bx(x + 240.0, m - 6.0, e - 90.0 - x - 240.0, 12.0);
                    k.round(rail, 6.0, |_, _| (WHITE, 0.07));
                    k.round(Box4 { w: (rail.w * part.clamp(0.0, 1.0)).max(12.0), ..rail }, 6.0, |u, _| (mix(violet, pink, u), 1.0));
                }
            }
            _ => if let Some(([head, total, best], days)) = &p.time {
                k.left(head, Face::Half, 21.5, x, y + 43.0, 210.0, lilac);
                let t = cut(total, Face::Bold, 55.0, -1.5, 225.0);
                k.line(&t, x, y + 109.0, ink, 1.0);
                k.left(best, Face::Plain, 19.5, x, y + 145.0, 225.0, soft_ink);
                let (from, each) = (x + 251.0, (e - x - 251.0 - 36.0) / days.len().saturating_sub(1).max(1) as f32);
                let top = days.iter().position(|d| d.2 >= 1.0);
                for (i, (name, time, part)) in days.iter().enumerate() {
                    let (bar, tall) = (from + i as f32 * each, (90.0 * part.clamp(0.0, 1.0)).max(4.0));
                    let hot = top == Some(i);
                    let (a, c) = (k.c(0xF0A6FF), k.c(0x8B5CF6));
                    k.round(bar4(bar, y + 128.0, tall), 7.5, |_, v| if hot { (mix(a, pink, v), 1.0) } else { (c, 0.62) });
                    if hot { k.mid(time, Face::Half, 18.5, bar + 18.0, y + 128.0 - tall - 7.0, 90.0, ink); }
                    k.mid(name, Face::Plain, 18.5, bar + 18.0, y + 154.0, each.max(40.0), soft_ink);
                }
            },
        }
        y += h + gap;
    }
    sparkle(&mut k, p.shine.clamp(0.0, 1.5));
    k.px.iter().flat_map(|p| [p[0], p[1], p[2], 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)).collect()
}
fn bar4(x: f32, foot: f32, tall: f32) -> Box4 { bx(x, foot - tall, 36.0, tall) }
/// A nota de musica da capa de mentira.
fn note(k: &mut Canvas, b: Box4) {
    let s = b.w / 24.0;
    for (x, y) in [(6.0, 18.5), (17.0, 16.5)] { k.round(bx(b.x + (x - 3.3) * s, b.y + (y - 3.0) * s, 6.6 * s, 6.0 * s), 99.0, |_, _| (WHITE, 1.0)); }
    k.strokes(&[vec![(8.3, 18.5), (8.3, 5.4)], vec![(19.3, 16.5), (19.3, 3.4)], vec![(8.3, 5.4), (19.3, 3.4)], vec![(8.3, 7.0), (19.3, 5.0)]], b, 2.1, WHITE);
}
/// Quebra em ate `max` linhas; a ultima leva o resto, e quem desenha corta.
fn wrap(t: &str, size: f32, room: f32, max: usize) -> Vec<String> {
    let mut v = vec![String::new()];
    for w in t.split_whitespace() {
        let last = v.last_mut().unwrap();
        let next = if last.is_empty() { w.to_string() } else { format!("{last} {w}") };
        if line(&next, Face::Plain, size, 0.0).wide <= room || last.is_empty() || v.len() == max { *v.last_mut().unwrap() = next; } else { v.push(w.into()); }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lum(c: V3) -> f32 { c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11 }
    #[test]
    fn as_cores_giram_e_os_neutros_ficam() {
        let p = hex(0x7C3AED);
        assert!(turn(p, 0.0).iter().zip(p).all(|(a, b)| (a - b).abs() < 0.003));
        for (_, r) in COLORS { assert!(turn(WHITE, r).iter().all(|v| *v > 0.985), "o branco nao ganha cor"); }
        let (blue, red, green) = (turn(p, -58.0), turn(p, 72.0), turn(p, -145.0));
        assert!(blue[2] > blue[0] && red[0] > red[2] && red[0] > red[1] && green[1] > green[0] && green[1] > green[2], "{blue:?} {red:?} {green:?}");
        assert!([blue, red, green].iter().all(|c| (lum(*c) - lum(p)).abs() < 0.2));
    }
    #[test]
    fn a_distancia_confere() {
        let (w, h) = (17, 11);
        let on: Vec<bool> = (0..w * h).map(|i| i == 3 * w + 4 || i == 9 * w + 15).collect();
        for (i, d) in far(&on, w, h).iter().enumerate() {
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            let want = ((x - 4.0).powi(2) + (y - 3.0).powi(2)).min((x - 15.0).powi(2) + (y - 9.0).powi(2));
            assert_eq!(*d, want);
        }
        assert!(far(&[false; 6], 3, 2).iter().all(|d| *d > 1e11), "sem nenhum ponto, tudo fica longe");
    }
    #[test]
    fn qualquer_cartao_cabe_e_nada_quebra() {
        // Nada preenchido, textos enormes e outras escritas.
        assert_eq!(draw(&Poster::default()).len(), W * H * 4);
        let long = "Um nome comprido demais para caber 日本語 🎵 ".repeat(6);
        let p = Poster { title: long.clone(), dates: long.clone(), tag: long.clone(), kind: Some((Sign::Star, [long.clone(), long.clone(), long.clone()])), songs: (long.clone(), vec![[long.clone(), long.clone(), long.clone()]; 9]),
            apps: (long.clone(), vec![(long.clone(), long.clone(), 7.0, Some(Icon { w: 0, h: 3, px: vec![] })), (String::new(), String::new(), -1.0, Some(Icon { w: 2, h: 2, px: vec![255; 16] }))]), time: Some(([long.clone(), long.clone(), long.clone()], vec![(long.clone(), long.clone(), 1.0); 7])), foot: [long.clone(), long], color: 200, shine: 9.0 };
        let px = draw(&p);
        assert!(px.chunks_exact(4).all(|p| p[3] == 255));
        let full = heights(&p).iter().sum::<f32>();
        let most = heights(&Poster { apps: (String::new(), vec![Default::default(); 3]), ..p }).iter().sum::<f32>();
        assert!(full <= ROOM.1 - ROOM.0 && most <= ROOM.1 - ROOM.0, "{full} {most}");
    }
}
