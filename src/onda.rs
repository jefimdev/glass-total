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
    (0..=70).map(|i| {
        let u = i as f32 / 70.0;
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
/// A cor em um ponto da largura: as do tema, misturadas com branco, para aparecer sobre um app escuro ou claro.
fn tone(k: &Skin, u: f32) -> Rgb {
    let c = k.style.colors;
    let x = u.clamp(0.0, 1.0) * 3.0;
    let i = (x as usize).min(2);
    std::array::from_fn(|n| (mix(c[i][n] as f32, c[i + 1][n] as f32, x - i as f32) * 0.72 + 255.0 * 0.28) as u8)
}
/// `look`: posicao em WAVES.
pub fn draw(p: &mut Pen, look: u8, top: bool, e: &Ear, k: &Skin) {
    let y = |v: f32| if top { v } else { SIZE.1 - v };
    match look {
        2 => for (x, h) in bars(e) {
            let c = tone(k, x / SIZE.0);
            let r = |m: f32| { let a = y(REST - 2.5 - m); let b = y(REST - 2.5 + h + m); area(x - m, a.min(b), 5.0 + 2.0 * m, (a - b).abs()) };
            p.fill(r(2.5), 5.0, c, 0.16);
            p.fill(r(0.0), 2.5, c, 0.95);
        },
        3 => {
            let b = e.bands[0].max(e.bands[1]) * e.loud;
            let (w, h) = (120.0 + 70.0 * b, 5.0 + 6.0 * b);
            let r = |m: f32| area((SIZE.0 - w) / 2.0 - m, y(REST) - h / 2.0 - m, w + 2.0 * m, h + 2.0 * m);
            for m in [6.0, 4.0, 2.0] { p.fill(r(m * (0.4 + 0.6 * b)), 20.0, tone(k, 0.5), 0.06 + 0.12 * b); }
            p.fill(r(0.0), 20.0, tone(k, 0.5), 0.6 + 0.4 * b);
        }
        _ => for (shift, wide, a) in [(1.4, 2.0, 0.35), (0.0, 9.0, 0.10), (0.0, 5.5, 0.18), (0.0, 3.0, 1.0)] {
            for v in wave(e, shift).windows(2) { p.line((v[0].0, y(v[0].1)), (v[1].0, y(v[1].1)), wide, tone(k, v[0].0 / SIZE.0), a); }
        },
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
        assert!(w.iter().all(|p| p.1 == REST) && (w[70].0 - w[0].0 - 120.0).abs() < 0.01, "o mesmo risco da capsula");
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
