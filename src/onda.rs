//! A barra recolhida reage ao som: no lugar do risco fino, uma onda, barrinhas ou um pulso. Com silencio, o risco volta.
use crate::{capsula::mix, config::{Rgb, Skin}, desenho::{area, Pen}};
use std::f32::consts::{PI, TAU};

/// O tamanho da janela, em unidades; ela encosta na beirada da tela.
pub const SIZE: (f32, f32) = (260.0, 48.0);
/// O meio do risco da capsula, contado da beirada.
const REST: f32 = 8.5;
/// Este tempo sem som, e o risco volta.
const HOLD: f32 = 1.2;

/// O som, alisado para os olhos.
#[derive(Clone, Copy, Default, Debug)]
pub struct Ear { pub bands: [f32; 8], /** de 0, silencio, a 1 */ pub loud: f32, pub time: f32, left: f32 }
impl Ear {
    pub fn step(&mut self, now: [f32; 8], dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        for (a, b) in self.bands.iter_mut().zip(now) { *a += (b - *a) * (1.0 - (-dt * if b > *a { 26.0 } else { 8.0 }).exp()); if *a < 0.003 { *a = 0.0; } }
        self.left = if now.iter().any(|v| *v > 0.12) { HOLD } else { (self.left - dt).max(0.0) };
        let to = if self.left > 0.0 { 1.0 } else { 0.0 };
        self.loud += (to - self.loud) * (1.0 - (-dt * 6.0).exp());
        if (self.loud - to).abs() < 0.01 { self.loud = to; }
        // Dez minutos: o bastante para nao se ver a volta, e pouco para a conta nao perder precisao.
        self.time = if self.loud > 0.0 { (self.time + dt) % (200.0 * PI) } else { 0.0 };
    }
}
/// O som em um ponto da largura, de 0 (graves) a 1 (agudos).
fn at(b: &[f32; 8], u: f32) -> f32 { let x = u.clamp(0.0, 1.0) * 7.0; let i = (x as usize).min(6); mix(b[i], b[i + 1], x - i as f32) }
/// A onda: os pontos, com a altura contada da beirada da tela.
fn wave(e: &Ear, shift: f32) -> Vec<(f32, f32)> {
    let (wide, mid) = (mix(120.0, 210.0, e.loud), REST + 11.0 * e.loud);
    let (low, high) = (e.bands[0].max(e.bands[1]), (e.bands[4] + e.bands[5] + e.bands[6]) / 3.0);
    (0..=DOTS).map(|i| {
        let u = i as f32 / DOTS as f32;
        // As pontas ficam paradas.
        let calm = (u * PI).sin().max(0.0).powf(1.3) * e.loud;
        let y = low * 12.0 * (u * TAU * 1.25 + e.time * 5.0 + shift).sin() + high * 5.0 * (u * TAU * 3.5 - e.time * 8.0 + shift).sin();
        ((SIZE.0 - wide) / 2.0 + wide * u, mid + y * calm)
    }).collect()
}
/// As barrinhas: onde cada uma comeca, e a altura.
fn bars(e: &Ear) -> Vec<(f32, f32)> {
    const N: usize = 24;
    (0..N).map(|i| {
        let u = i as f32 / (N - 1) as f32;
        let h = at(&e.bands, u) * (0.72 + 0.28 * (i as f32 * 2.1 + e.time * 9.0).sin());
        (SIZE.0 / 2.0 - (N as f32 * 8.0 - 3.0) / 2.0 + i as f32 * 8.0, 5.0 + 30.0 * h * e.loud)
    }).collect()
}
/// As cores ao longo da largura: as do tema, misturadas com branco, para aparecer sobre um app escuro ou claro.
fn tones(k: &Skin) -> [Rgb; 4] { k.style.colors.map(|c| c.map(|v| (v as f32 * 0.72 + 255.0 * 0.28) as u8)) }
/// A cor em um ponto da largura.
fn tone(t: &[Rgb; 4], u: f32) -> Rgb {
    let x = u.clamp(0.0, 1.0) * 3.0;
    let i = (x as usize).min(2);
    std::array::from_fn(|n| mix(t[i][n] as f32, t[i + 1][n] as f32, x - i as f32) as u8)
}
/// Meia volta de uma borda de cantos redondos (`r`), da ponta esquerda a direita: a distancia ate o meio dela. `u`: de 0 a 1.
/// Os cantos levam uma parte fixa dos pontos, para ficarem lisos tambem em uma barra de ponta a ponta.
fn edge(u: f32, w: f32, h: f32, r: f32) -> (f32, f32) {
    let r = r.min(h / 2.0).min(w / 2.0);
    let (x, y) = (w / 2.0 - r, h / 2.0 - r);
    let (v, side) = (1.0 - (2.0 * u - 1.0).abs(), if u < 0.5 { -1.0 } else { 1.0 });
    let q = if v < 0.06 { (x + r, y * v / 0.06) }
        else if v < 0.46 { let a = (v - 0.06) / 0.4 * PI / 2.0; (x + r * a.cos(), y + r * a.sin()) }
        else { (x * (1.0 - (v - 0.46) / 0.54), y + r) };
    (side * q.0, q.1)
}
/// O que nasce do desenho: um aviso ou a barra inteira. `grow`: de 0, o desenho solto, a 1, a borda do que nasce; no aviso passa um pouco
/// de 1, no impulso. `seen`: quanto dele ja se ve. `size`, `gap` e `round`: o tamanho, a folga ate a beirada da tela e os cantos, nas unidades da barra.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Birth { pub grow: f32, pub seen: f32, pub size: (f32, f32), pub gap: f32, pub round: f32 }
impl Birth {
    /// O aviso, redondo.
    pub fn sign((grow, seen): (f32, f32), size: (f32, f32)) -> Birth { Birth { grow, seen, size, gap: GAP, round: size.1 / 2.0 } }
    /// A barra que se abre enquanto isto esta na tela. `p`: quanto ela ja abriu; `glow`: o mouse chegou, e o desenho comeca a se abrir.
    pub fn open(from: Option<Birth>, p: f32, glow: f32, size: (f32, f32), gap: f32, round: f32) -> Option<Birth> {
        if p <= 0.0 && glow <= 0.0 { return from; }
        let b = from.unwrap_or(Birth { grow: 0.0, seen: 0.0, size, gap, round });
        let start = b.grow.max(0.05 * glow);
        let m = |a: f32, b: f32| mix(a, b, p);
        Some(Birth { grow: m(start, 1.0), seen: b.seen.max(soft((p - 0.15) / 0.6)), size: (m(b.size.0, size.0), m(b.size.1, size.1)), gap: m(b.gap, gap), round: m(b.round, round) })
    }
}
/// Quanto da borda se ve com a barra aberta ate `p`: no fim ela se apaga sobre a borda da barra.
pub fn leave(p: f32) -> f32 { 1.0 - soft((p - 0.6) / 0.38) }
fn soft(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// A folga entre a beirada da tela e o aviso.
pub const GAP: f32 = 8.0;
/// O tamanho da janela, com lugar para a barra aberta (`bar`: largura e ate onde ela vai, da beirada), o maior aviso e o brilho. `k`: a escala do aviso em relacao a da barra.
pub fn room(k: f32, bar: (f32, f32)) -> (f32, f32) {
    let b = crate::sinal::PILL;
    (SIZE.0.max(b.0 * k * 1.08 + 24.0).max(bar.0 + 24.0), SIZE.1.max(b.1 * k * 1.08 + 2.0 * GAP + 6.0).max(bar.1 + 8.0))
}
const DOTS: usize = 120;
/// As duas linhas da onda, no caminho ate a borda: a da frente vira a metade de cima, e a de tras, a de baixo.
fn lines(e: &Ear, b: Birth) -> [Vec<(f32, f32)>; 2] {
    let (w, h) = (b.size.0 + 2.0, b.size.1 + 2.0);
    let mid = b.gap + b.size.1 / 2.0;
    [(0.0, 1.0), (1.4, -1.0)].map(|(shift, side)| wave(e, shift).into_iter().enumerate().map(|(i, v)| {
        let q = edge(i as f32 / DOTS as f32, w, h, b.round + 1.0);
        (mix(v.0, SIZE.0 / 2.0 + q.0, b.grow), mix(v.1, mid + side * q.1, b.grow))
    }).collect())
}
/// `look`: posicao em WAVES. `size`: o da janela. `birth`: o aviso que esta saindo daqui.
pub fn draw(p: &mut Pen, look: u8, top: bool, e: &Ear, k: &Skin, size: (f32, f32), birth: Option<Birth>) {
    let b = birth.unwrap_or(Birth { grow: 0.0, seen: 0.0, size: SIZE, gap: GAP, round: 0.0 });
    let (m, f) = (b.grow, b.grow.clamp(0.0, 1.0));
    let (t, far) = (tones(k), 1.0 - f);
    // As contas sao feitas da beirada para dentro; aqui viram pontos da janela.
    let at = |v: (f32, f32)| (v.0 + (size.0 - SIZE.0) / 2.0, if top { v.1 } else { size.1 - v.1 });
    let put = |v: &[(f32, f32)]| -> Vec<(f32, f32)> { v.iter().map(|v| at(*v)).collect() };
    // O vidro escuro por tras da borda some quando o aviso aparece inteiro, com o vidro dele.
    let glass = f * 0.95 * (1.0 - b.seen);
    let halo = |p: &mut Pen, v: &[(f32, f32)], a: f32| for (w, x) in [(9.0, 0.10), (5.5, 0.18)] { p.path(v, Some(w), t, x * a); };
    // Fino, tudo e redondo; os cantos chegam ao lugar com o tamanho.
    let ring = |w: f32, h: f32, mid: f32| -> Vec<(f32, f32)> {
        let half = |s: f32| (0..=DOTS).map(move |i| { let q = edge(i as f32 / DOTS as f32, w, h, mix(h / 2.0, b.round + 1.0, f)); (SIZE.0 / 2.0 + q.0, mid + s * q.1) });
        half(1.0).chain(half(-1.0).rev()).map(at).collect()
    };
    let mid = mix(REST, b.gap + b.size.1 / 2.0, f);
    let to = (b.size.0 + 2.0, b.size.1 + 2.0);
    match look {
        2 => {
            let all = bars(e);
            let n = (all.len() - 1) as f32;
            let r = ring(mix(190.0, to.0, m), mix(8.0, to.1, m), mid);
            p.path(&r, None, [k.bg; 4], glass);
            halo(p, &r, f);
            p.path(&r, Some(2.2), t, f);
            // Em silencio, quem se abre e o risco.
            let (calm, a) = if birth.is_some() { (1.0 - e.loud, e.loud * (1.0 - f * 1.3).max(0.0)) } else { (0.0, 1.0) };
            if calm > 0.0 { p.path(&ring(mix(120.0, to.0, m), mix(5.0, to.1, m), mid), None, t, calm * (1.0 - f * 1.3).max(0.0)); }
            if a > 0.0 { for (i, (x, h)) in all.into_iter().enumerate() {
                let x = mix(x, SIZE.0 / 2.0 + (i as f32 / n - 0.5) * (to.0 - 40.0) - 2.5, f);
                // Logo no comeco elas se ajeitam dentro da borda, para as pontas nao passarem dela.
                let (held, h) = ((f * 3.0).min(1.0), mix(h, to.1 - 8.0, f));
                let h = mix(h, h.min(mix(8.0, to.1, m) - 4.0), held);
                let from = mix(REST - 2.5, mid - h / 2.0, held);
                let c = tone(&t, i as f32 / n);
                let r = |m: f32| { let (a, b) = (at((x - m, from - m)), at((x, from + h + m)).1); area(a.0, a.1.min(b), 5.0 + 2.0 * m, (a.1 - b).abs()) };
                p.fill(r(2.5), 5.0, c, 0.16 * a);
                p.fill(r(0.0), 2.5, c, 0.95 * a);
            } }
        }
        3 => {
            let hit = e.bands[0].max(e.bands[1]) * e.loud;
            let (w, h) = (mix(120.0 + 70.0 * hit, to.0, m), mix(5.0 + 6.0 * hit, to.1, m));
            // Com o som forte ele desce um pouco, para a beirada da tela nao cortar o brilho.
            let mid = mid + 3.5 * hit * far;
            for x in [6.0, 4.0, 2.0] { p.path(&ring(w + 2.0 * x * (0.4 + 0.6 * hit), h + 2.0 * x * (0.4 + 0.6 * hit), mid), None, t, (0.06 + 0.12 * hit) * far); }
            let r = ring(w, h, mid);
            p.path(&r, None, t, (0.6 + 0.4 * hit) * (1.0 - f * f * (3.0 - 2.0 * f)));
            p.path(&r, None, [k.bg; 4], glass);
            halo(p, &r, f);
            p.path(&r, Some(2.2), t, f);
        }
        _ => {
            let [a, c] = lines(e, b).map(|v| put(&v));
            if f > 0.0 { p.path(&a.iter().chain(c.iter().rev()).copied().collect::<Vec<_>>(), None, [k.bg; 4], glass); }
            halo(p, &c, f);
            p.path(&c, Some(mix(2.0, 2.2, f)), t, mix(0.35, 1.0, f));
            halo(p, &a, 1.0);
            p.path(&a, Some(mix(3.0, 2.2, f)), t, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn heard(b: [f32; 8], secs: f32) -> Ear { let mut e = Ear::default(); for _ in 0..(secs * 60.0) as i32 { e.step(b, 1.0 / 60.0); } e }
    #[test]
    fn com_silencio_volta_ao_risco() {
        let mut e = heard([0.8; 8], 1.5);
        assert!(e.loud == 1.0 && e.time > 1.0);
        for _ in 0..30 { e.step([0.0; 8], 1.0 / 60.0); }
        assert_eq!(e.loud, 1.0, "uma pausa curta na musica nao apaga");
        for _ in 0..180 { e.step([0.0; 8], 1.0 / 60.0); }
        assert!(e.loud == 0.0 && e.time == 0.0 && e.bands == [0.0; 8]);
        assert_eq!(heard([0.05; 8], 2.0).loud, 0.0, "um chiado nao acende");
        let w = wave(&e, 0.0);
        assert!(w.iter().all(|p| p.1 == REST) && (w[DOTS].0 - w[0].0 - 120.0).abs() < 0.01, "o mesmo risco da capsula");
    }
    #[test]
    fn a_onda_vira_a_borda_do_aviso() {
        let e = heard([0.8; 8], 2.0);
        let size = (300.0, 60.0);
        let at = |grow| lines(&e, Birth::sign((grow, 0.0), size));
        assert_eq!(at(0.0)[0], wave(&e, 0.0), "antes do aviso, a onda de sempre");
        let [a, b] = at(1.0);
        let span = |v: &[(f32, f32)], n: fn(&(f32, f32)) -> f32| v.iter().map(n).fold((f32::MAX, f32::MIN), |s, x| (s.0.min(x), s.1.max(x)));
        let (all, near) = ([a.clone(), b.clone()].concat(), |x: f32, y: f32| (x - y).abs() < 0.1);
        let (x, y) = (span(&all, |p| p.0), span(&all, |p| p.1));
        assert!(near(x.1 - x.0, 302.0) && near(y.0, GAP - 1.0) && near(y.1, GAP + 61.0), "{x:?} {y:?}");
        assert!(near(a[0].0, b[0].0) && near(a[0].1, b[0].1) && near(a[DOTS].1, b[DOTS].1), "as duas linhas se fecham nas pontas");
        // No impulso, a borda e o brilho ainda cabem.
        let r = room(1.0, (0.0, 0.0));
        for v in lines(&e, Birth::sign((1.06, 0.5), crate::sinal::PILL)) { for (x, y) in v { assert!(x > SIZE.0 / 2.0 - r.0 / 2.0 + 4.0 && y > 1.0 && y < r.1 - 4.0, "{x} {y}"); } }
    }
    #[test]
    fn a_onda_vira_a_barra_sem_salto() {
        let e = heard([0.8; 8], 2.0);
        let (size, gap, round) = ((1600.0, 48.0), 10.0, 16.0);
        for from in [None, Some(Birth::sign((1.0, 1.0), (300.0, 60.0)))] {
            let at = |p: f32| Birth::open(from, p, 0.0, size, gap, round);
            assert_eq!(at(0.0), from);
            let first = at(0.0005).unwrap();
            assert!(from.is_none_or(|b| (b.grow - first.grow).abs() < 0.01 && (b.size.0 - first.size.0).abs() < 1.0));
            assert_eq!(at(1.0), Some(Birth { grow: 1.0, seen: 1.0, size, gap, round }));
            let mut was = lines(&e, first);
            for i in 1..=200 {
                let l = lines(&e, at(i as f32 / 200.0).unwrap());
                for (a, b) in was.iter().flatten().zip(l.iter().flatten()) { assert!((a.0 - b.0).abs() < 8.0 && (a.1 - b.1).abs() < 2.0, "{a:?} {b:?}"); }
                was = l;
            }
            // No fim, a borda da barra, com os cantos dela.
            let (all, r) = (was.concat(), room(1.0, (size.0, gap + size.1)));
            assert!(all.iter().all(|p| (p.0 - SIZE.0 / 2.0).abs() <= 801.1 && p.1 >= 8.9 && p.1 <= 59.1) && r.0 >= 1604.0 && r.1 >= 64.0);
            assert!(all.iter().all(|p| { let (x, y) = ((p.0 - SIZE.0 / 2.0).abs() - 784.0, (p.1 - 34.0).abs() - 8.0); x < 0.0 || y < 0.0 || (x.hypot(y) - 17.0).abs() < 0.2 }));
        }
        assert!(leave(0.5) == 1.0 && leave(1.0) == 0.0);
    }
    #[test]
    fn cabe_na_janela() {
        for t in 0..200 {
            let e = Ear { time: t as f32 * 0.13, ..heard([1.0; 8], 2.0) };
            for s in [0.0, 1.4] { for (x, y) in wave(&e, s) { assert!((5.0..SIZE.0 - 5.0).contains(&x) && (1.0..SIZE.1 - 5.0).contains(&y), "{x} {y}"); } }
            for (x, h) in bars(&e) { assert!(x > 3.0 && x < SIZE.0 - 8.0 && h + REST < SIZE.1 - 3.0); }
        }
    }
    #[test]
    fn grave_de_um_lado_agudo_do_outro() {
        let b = bars(&heard([1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1.5));
        assert!(b[1].1 > 20.0 && b[22].1 < 6.0);
    }
}
