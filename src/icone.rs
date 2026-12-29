//! O icone do Glass Total, desenhado por conta: o build.rs grava no exe e o painel usa na janela.

type P = (f32, f32);
/// Distancia ate um retangulo de cantos redondos; negativa por dentro.
fn slab(p: P, c: P, half: P, r: f32, n: f32) -> f32 {
    let q = ((p.0 - c.0).abs() - half.0 + r, (p.1 - c.1).abs() - half.1 + r);
    let (x, y) = (q.0.max(0.0), q.1.max(0.0));
    (x.powf(n) + y.powf(n)).powf(1.0 / n) + q.0.max(q.1).min(0.0) - r
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] { let t = t.clamp(0.0, 1.0); [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }
/// O degrade do fundo: violeta, rosa e ambar na diagonal.
fn sky(p: P) -> [f32; 3] {
    let t = (p.0 * 0.45 + p.1 * 0.75) / 1.2;
    let (a, b, c) = ([0.36, 0.22, 1.0], [1.0, 0.27, 0.52], [1.0, 0.69, 0.22]);
    if t < 0.52 { mix(a, b, t / 0.52) } else { mix(b, c, (t - 0.52) / 0.48) }
}

/// RGBA (sem multiplicar pelo alfa) de `n` por `n` pixels.
pub fn draw(n: u32) -> Vec<u8> {
    let small = n <= 24;
    let px = 1.0 / n as f32;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n { for x in 0..n {
        let p = ((x as f32 + 0.5) * px, (y as f32 + 0.5) * px);
        let on = |d: f32| (0.5 - d / px).clamp(0.0, 1.0);
        let body = slab(p, (0.5, 0.5), (0.47, 0.47), 0.27, 2.8);
        let mut c = sky(p);
        let add = |c: [f32; 3], to: [f32; 3], a: f32| mix(c, to, a);
        // Luz de cima e a beirada clara do vidro.
        c = add(c, [1.0; 3], (0.30 - p.1).max(0.0) * 0.55);
        if !small { c = add(c, [1.0; 3], (1.0 - (body + 0.012).abs() / 0.014).clamp(0.0, 1.0) * (0.75 - p.1 * 0.6)); }
        // A placa de vidro: borra o fundo (cor do meio, mais escura) e tem borda propria.
        let (mid, half, r) = if small { ((0.5, 0.63), (0.31, 0.215), 0.09) } else { ((0.5, 0.625), (0.30, 0.205), 0.085) };
        let pane = slab(p, mid, half, r, 2.4);
        if !small { c = add(c, [0.18, 0.03, 0.22], (1.0 - (pane - 0.015).max(0.0) / 0.075).clamp(0.0, 1.0).powi(2) * 0.38 * (1.0 - on(pane))); }
        let frost = mix(sky((0.5, 0.35 + p.1 * 0.3)), [0.10, 0.05, 0.20], 0.62);
        c = add(c, frost, on(pane) * 0.86);
        if !small {
            // Um reflexo diagonal atravessa a placa.
            let s = p.0 + p.1 * 0.55;
            c = add(c, [1.0; 3], on(pane) * (0.17 * on((s - 0.70).abs() - 0.075) + 0.12 * on((s - 0.865).abs() - 0.026)));
            c = add(c, [1.0; 3], on(pane) * on(-pane - 0.013) * (0.95 - (p.1 - 0.42) * 1.6).clamp(0.25, 1.0));
        }
        // A barra, em cima de tudo.
        let bar = slab(p, (0.5, 0.265), (0.31, if small { 0.075 } else { 0.068 }), 0.07, 2.0);
        if !small { c = add(c, [0.18, 0.03, 0.22], (1.0 - bar.max(0.0) / 0.05).clamp(0.0, 1.0).powi(2) * 0.28); }
        c = add(c, [1.0; 3], on(bar) * 0.97);
        if n >= 40 { for (i, k) in [[0.36, 0.22, 1.0], [1.0, 0.27, 0.52], [1.0, 0.62, 0.15]].into_iter().enumerate() {
            let q = (p.0 - (0.255 + i as f32 * 0.085), p.1 - 0.265);
            c = add(c, k, on((q.0 * q.0 + q.1 * q.1).sqrt() - 0.026));
        } }
        for v in c { out.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8); }
        out.push((on(body) * 255.0 + 0.5) as u8);
    } }
    out
}
