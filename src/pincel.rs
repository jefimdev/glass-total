//! O desenho do painel novo: vidro, icones, chaves e a area de trabalho em miniatura. As cores do painel sao fixas; so a miniatura usa as do tema.
use crate::{config::*, icone, tema::Paint};
use eframe::egui::*;

type P = Pos2;
pub const BG: Color32 = Color32::from_rgb(17, 15, 27);
pub const CARD: Color32 = Color32::from_rgb(29, 26, 43);
pub const LINE: Color32 = Color32::from_rgb(48, 44, 68);
pub const INK: Color32 = Color32::from_rgb(243, 241, 251);
pub const SOFT: Color32 = Color32::from_rgb(170, 165, 192);
pub const OWN: Color32 = Color32::from_rgb(112, 94, 246);
pub fn k(c: Rgb) -> Color32 { Color32::from_rgb(c[0], c[1], c[2]) }
pub fn a(c: Color32, f: f32) -> Color32 { c.gamma_multiply(f.clamp(0.0, 1.0)) }
pub fn mix(x: Color32, y: Color32, t: f32) -> Color32 { x.lerp_to_gamma(y, t.clamp(0.0, 1.0)) }
pub fn v(x: f32, y: f32) -> Vec2 { vec2(x, y) }
/// As duas letras do painel; `ui::look` as carrega.
pub fn font(s: f32) -> FontId { FontId::new(s, FontFamily::Name("comum".into())) }
pub fn bold(s: f32) -> FontId { FontId::new(s, FontFamily::Name("forte".into())) }
pub fn boxed(l: f32, t: f32, w: f32, h: f32) -> Rect { Rect::from_min_size(pos2(l, t), vec2(w, h)) }

/// Um retangulo redondo com degrade na diagonal.
pub fn slab(p: &Painter, r: Rect, round: f32, x: Color32, y: Color32) {
    let pts = outline(r, round, 8);
    let mut m = Mesh::default();
    let at = |q: P| mix(x, y, ((q.x - r.left()) / r.width() * 0.45 + (q.y - r.top()) / r.height() * 0.55).clamp(0.0, 1.0));
    m.colored_vertex(r.center(), at(r.center()));
    for q in &pts { m.colored_vertex(*q, at(*q)); }
    let n = pts.len() as u32;
    for q in outline(r.expand(0.6), round + 0.6, 8) { m.colored_vertex(q, a(at(q), 0.0)); }
    for i in 0..n { let j = (i + 1) % n; m.add_triangle(0, 1 + i, 1 + j); m.add_triangle(1 + i, 1 + j, 1 + n + i); m.add_triangle(1 + n + i, 1 + j, 1 + n + j); }
    p.add(Shape::mesh(m));
}
pub fn outline(r: Rect, round: f32, n: usize) -> Vec<P> {
    let round = round.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut o = Vec::new();
    for (c, s) in [(pos2(r.right() - round, r.top() + round), -0.25), (pos2(r.right() - round, r.bottom() - round), 0.0), (pos2(r.left() + round, r.bottom() - round), 0.25), (pos2(r.left() + round, r.top() + round), 0.5f32)] {
        for i in 0..=n { let g = (s + 0.25 * i as f32 / n as f32) * std::f32::consts::TAU; o.push(c + v(g.cos(), g.sin()) * round); }
    }
    o
}
/// A borda viva: quatro cores que dao a volta, com brilho para fora.
pub fn alive(p: &Painter, r: Rect, round: f32, c: &[Rgb; 4], t: f32, wide: f32, glow: f32, force: f32) {
    let raw = outline(r, round, 8);
    let mut pts: Vec<P> = Vec::new();
    for i in 0..raw.len() { let (x, y) = (raw[i], raw[(i + 1) % raw.len()]); let n = (x.distance(y) / 12.0).ceil().max(1.0) as usize; for j in 0..n { pts.push(x.lerp(y, j as f32 / n as f32)); } }
    let n = pts.len();
    let color = |i: usize| { let u = ((i % n) as f32 / n as f32 * 4.0 + t * 0.5).rem_euclid(4.0); let j = u as usize % 4; mix(k(c[j]), k(c[(j + 1) % 4]), u.fract()) };
    let out = |i: usize| { let d = pts[(i + 1) % n] - pts[(i + n - 1) % n]; v(d.y, -d.x).normalized() };
    let mut m = Mesh::default();
    for i in 0..n {
        let (q, o, x) = (pts[i], out(i), a(color(i), force));
        for (d, f) in [(-wide - 0.6, 0.0), (-wide, 1.0), (0.0, 1.0), (0.8, 0.38 * (glow / 14.0).min(1.0)), (glow * 0.35, 0.14), (glow, 0.0)] { m.colored_vertex(q + o * d, a(x, f)); }
    }
    for i in 0..n as u32 { let j = (i + 1) % n as u32; for s in 0..5 { let (x, y) = (i * 6 + s, j * 6 + s); m.add_triangle(x, y, x + 1); m.add_triangle(x + 1, y, y + 1); } }
    p.add(Shape::mesh(m));
}
pub fn halo(p: &Painter, c: P, s: Vec2, x: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(c, x);
    for ring in 1..=6 { let f = ring as f32 / 6.0; for i in 0..40 { let g = i as f32 / 40.0 * std::f32::consts::TAU; m.colored_vertex(c + v(g.cos() * s.x, g.sin() * s.y) * f, a(x, (1.0 - f) * (1.0 - f))); } }
    for i in 0..40u32 { m.add_triangle(0, 1 + i, 1 + (i + 1) % 40); for q in 0..5u32 { let (x, y) = (1 + q * 40 + i, 1 + q * 40 + (i + 1) % 40); m.add_triangle(x, y, x + 40); m.add_triangle(x + 40, y, y + 40); } }
    p.add(Shape::mesh(m));
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lay { Top, Bottom, Isle, None }
/// O que a miniatura mostra. `now`: a hora e o dia, ja escritos.
pub struct Scene<'a> { pub lay: Lay, pub widgets: bool, pub layer: bool, pub wall: bool, pub window: bool, pub now: (&'a str, &'a str), pub song: &'a str }
/// O papel de parede: faixas de luz nas cores do tema.
pub fn wall(p: &Painter, r: Rect, q: &Paint, t: f32, force: f32) {
    let (c, bg, light) = (q.style.colors, q.bg, bright(q.bg));
    // Um cartao pequeno nao precisa da malha inteira.
    let (w, h) = if r.width() > 320.0 { (72usize, 36usize) } else { (28, 18) };
    let mut m = Mesh::default();
    let base = if light { bg.map(|x| x as f32 * 0.93) } else { [bg[0] as f32 * 0.7, bg[1] as f32 * 0.7, bg[2] as f32 * 0.8] };
    for y in 0..=h { for x in 0..=w {
        let (u, z) = (x as f32 / w as f32, y as f32 / h as f32);
        let mut out = base;
        for (i, col) in c.iter().enumerate() {
            let f = i as f32;
            let mid = 0.26 + f * 0.17 + 0.13 * (u * (3.1 + f * 0.7) + f * 1.9 + t * 0.25).sin() + 0.05 * (u * 9.0 - f + t * 0.4).sin();
            let d = z - mid;
            let g = (-(d / if d < 0.0 { 0.20 } else { 0.075 }).powi(2)).exp() * (0.34 + 0.30 * (u * (4.0 + f) + f * 2.3 + t * 0.3).sin()).max(0.0) * force;
            for j in 0..3 { out[j] += (col[j] as f32 - if light { out[j] } else { base[j] * 0.4 }) * g * if light { 0.55 } else { 0.95 }; }
        }
        m.colored_vertex(pos2(r.left() + u * r.width(), r.top() + z * r.height()), Color32::from_rgb(out[0].clamp(0.0, 255.0) as u8, out[1].clamp(0.0, 255.0) as u8, out[2].clamp(0.0, 255.0) as u8));
    } }
    let n = w as u32 + 1;
    for y in 0..h as u32 { for x in 0..w as u32 { let i = y * n + x; m.add_triangle(i, i + 1, i + n); m.add_triangle(i + n, i + 1, i + n + 1); } }
    p.add(Shape::mesh(m));
}
pub fn bright(c: Rgb) -> bool { c[0] as u32 + c[1] as u32 + c[2] as u32 > 400 }
/// Cobre os cantos de um desenho com a cor em volta, e passa um fio de vidro.
pub fn corners(p: &Painter, r: Rect, round: f32, around: Color32) {
    for (c0, sx, sy) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.right_bottom(), -1.0, -1.0), (r.left_bottom(), 1.0, -1.0f32)] {
        let mut m = Mesh::default();
        m.colored_vertex(c0 - v(sx, sy), around);
        let o = c0 + v(sx, sy) * round;
        for i in 0..=14 { let g = i as f32 / 14.0 * std::f32::consts::FRAC_PI_2; m.colored_vertex(o - v(g.cos() * sx, g.sin() * sy) * round, around); }
        m.colored_vertex(pos2(c0.x - sx, o.y), around); m.colored_vertex(pos2(o.x, c0.y - sy), around);
        m.add_triangle(0, 16, 1); m.add_triangle(0, 15, 17);
        for i in 1..15 { m.add_triangle(0, i, i + 1); }
        p.add(Shape::mesh(m));
    }
    p.rect_stroke(r, round, Stroke::new(1.0_f32, Color32::from_white_alpha(28)), StrokeKind::Inside);
}
/// A area de trabalho em miniatura, com o tema da vez. `s`: a escala.
pub fn scene(ui: &Ui, r: Rect, q: &Paint, t: f32, s: f32, o: &Scene, round: f32, around: Color32) {
    let (c, bg, light) = (q.style.colors, q.bg, bright(q.bg));
    let p = ui.painter_at(r);
    wall(&p, r, q, t, if o.wall { 1.25 } else { 0.9 });
    let (fg, glass) = (k(q.fg), a(k(bg), (q.opacity + 0.12).min(0.92)));
    let dim = a(fg, 0.62);
    let pane = |r: Rect, round: f32| { p.rect_filled(r.translate(v(0.0, 3.0 * s)).expand(1.0), round + 1.0, Color32::from_black_alpha(50)); p.rect_filled(r, round, glass); p.rect_stroke(r, round, Stroke::new(1.0_f32, a(fg, 0.16)), StrokeKind::Inside); };
    let mid = if o.lay == Lay::Top { 0.57 } else { 0.44 };
    if o.window {
        let x = Rect::from_center_size(r.lerp_inside(v(if o.widgets { 0.335 } else { 0.5 }, mid)), v(290.0, 150.0) * s);
        pane(x, 11.0 * s);
        p.rect_filled(x.shrink(1.0), 10.0 * s, a(k(bg), 0.55));
        for (i, z) in [Color32::from_rgb(255, 105, 120), Color32::from_rgb(255, 196, 92), Color32::from_rgb(92, 220, 150)].into_iter().enumerate() { p.circle_filled(x.min + v(15.0 + i as f32 * 13.0, 14.0) * s, 4.0 * s, z); }
        let thumb = Rect::from_min_size(x.min + v(14.0, 32.0) * s, v(100.0, 102.0) * s);
        slab(&p, thumb, 8.0 * s, k(c[1]), k(c[3]));
        halo(&p.with_clip_rect(thumb.intersect(p.clip_rect())), thumb.lerp_inside(v(0.3, 0.2)), v(80.0, 60.0) * s, a(Color32::WHITE, 0.45));
        for (i, z) in [0.72, 0.95, 0.88, 0.5].into_iter().enumerate() { p.rect_filled(Rect::from_min_size(x.min + v(128.0, 38.0 + i as f32 * 18.0) * s, v(146.0 * z, if i == 0 { 9.0 } else { 6.0 }) * s), 3.0 * s, a(fg, if i == 0 { 0.8 } else { 0.28 })); }
        p.rect_filled(Rect::from_min_size(x.min + v(128.0, 114.0) * s, v(58.0, 19.0) * s), 9.0 * s, k(q.accent));
        if o.layer { alive(&p, x, 11.0 * s, &c, t, 1.8 * s.max(0.6), 16.0 * s, 1.0); }
    }
    if o.widgets {
        let at = r.lerp_inside(v(if o.window { 0.665 } else { 0.5 }, mid)) + if o.window { v(0.0, -75.0) * s } else { v(-102.0, -75.0) * s };
        let clock = Rect::from_min_size(at, v(98.0, 74.0) * s);
        pane(clock, 14.0 * s);
        p.text(clock.center() + v(0.0, -7.0) * s, Align2::CENTER_CENTER, o.now.0, bold(27.0 * s), fg);
        p.text(clock.center() + v(0.0, 18.0) * s, Align2::CENTER_CENTER, o.now.1, font(10.5 * s), dim);
        let sys = Rect::from_min_size(at + v(106.0, 0.0) * s, v(98.0, 74.0) * s);
        pane(sys, 14.0 * s);
        for (i, (z, n)) in [(0.34, "CPU"), (0.62, "RAM")].into_iter().enumerate() {
            let c0 = sys.min + v(28.0 + i as f32 * 43.0, 30.0) * s;
            p.circle_stroke(c0, 14.0 * s, Stroke::new(3.5 * s, a(fg, 0.14)));
            let arc: Vec<P> = (0..=24).map(|j| { let g = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * z * j as f32 / 24.0; c0 + v(g.cos(), g.sin()) * 14.0 * s }).collect();
            p.add(Shape::line(arc, Stroke::new(3.5 * s, k(c[i * 2]))));
            p.text(c0 + v(0.0, 28.0) * s, Align2::CENTER_CENTER, n, font(9.5 * s), dim);
        }
        let mus = Rect::from_min_size(at + v(0.0, 82.0) * s, v(204.0, 68.0) * s);
        pane(mus, 14.0 * s);
        let cover = Rect::from_min_size(mus.min + v(10.0, 10.0) * s, v(48.0, 48.0) * s);
        slab(&p, cover, 9.0 * s, k(c[2]), k(c[0]));
        p.circle_stroke(cover.center(), 11.0 * s, Stroke::new(3.0 * s, a(Color32::WHITE, 0.85)));
        p.text(mus.min + v(68.0, 20.0) * s, Align2::LEFT_CENTER, o.song, bold(12.0 * s), fg);
        for i in 0..22 { let z = (t * 3.0 + i as f32 * 1.7).sin() * 0.5 + 0.5; let hh = (3.0 + 13.0 * z * (0.5 + 0.5 * (i as f32 * 0.9).cos().abs())) * s; p.rect_filled(Rect::from_center_size(mus.min + v(70.0 + i as f32 * 5.6, 43.0) * s, v(2.8 * s, hh)), 1.4 * s, mix(k(c[0]), k(c[3]), i as f32 / 22.0)); }
    }
    if o.lay != Lay::None {
        let (bh, wide) = (34.0 * s, if o.lay == Lay::Isle { 300.0 * s } else { r.width() - 24.0 * s });
        let b = Rect::from_center_size(pos2(r.center().x, if o.lay == Lay::Top { r.top() + 12.0 * s + bh / 2.0 } else { r.bottom() - 12.0 * s - bh / 2.0 }), v(wide, bh));
        pane(b, 12.0 * s);
        let y = b.center().y;
        let start = pos2(b.left() + 19.0 * s, y);
        for (i, d) in [v(-4.0, -4.0), v(4.0, -4.0), v(-4.0, 4.0), v(4.0, 4.0)].into_iter().enumerate() { p.rect_filled(Rect::from_center_size(start + d * s, v(6.4, 6.4) * s), 1.8 * s, k(if light { q.accent } else { c[i] })); }
        let apps = [(0x4C9BFF, 0x2463E0), (0xFFB25C, 0xF2643A), (0x8E86FF, 0x5B46E0), (0x4FD98F, 0x169A62), (0xFF7FA8, 0xE03A72)];
        let n = if s < 0.4 { 4 } else { 5 };
        for i in 0..n { let r = Rect::from_center_size(pos2(b.center().x + (i as f32 - (n - 1) as f32 / 2.0) * 29.0 * s, y - 1.0 * s), v(21.0, 21.0) * s); slab(&p, r, 6.0 * s, k(crate::config::c(apps[i].0)), k(crate::config::c(apps[i].1))); if i < 3 && s > 0.4 { p.rect_filled(Rect::from_center_size(pos2(r.center().x, b.bottom() - 3.4 * s), v(if i == 1 { 11.0 } else { 4.0 }, 2.4) * s), 1.2 * s, if i == 1 { k(q.accent) } else { dim }); } }
        if o.lay != Lay::Isle && s > 0.4 && b.width() > 500.0 {
            for i in 0..9 { let z = (t * 3.4 + i as f32 * 1.3).sin() * 0.5 + 0.5; p.rect_filled(Rect::from_center_size(pos2(b.right() - (176.0 - i as f32 * 5.0) * s, y), v(2.6 * s, (4.0 + 11.0 * z) * s)), 1.3 * s, mix(k(c[0]), k(c[3]), i as f32 / 9.0)); }
            for (i, z) in [0.34, 0.62].into_iter().enumerate() { let c0 = pos2(b.right() - (110.0 - i as f32 * 24.0) * s, y); p.circle_stroke(c0, 7.0 * s, Stroke::new(2.2 * s, a(fg, 0.16))); p.add(Shape::line((0..=16).map(|j| { let g = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * z * j as f32 / 16.0; c0 + v(g.cos(), g.sin()) * 7.0 * s }).collect::<Vec<P>>(), Stroke::new(2.2 * s, k(c[i * 2])))); }
        }
        p.text(pos2(b.right() - 14.0 * s, y), Align2::RIGHT_CENTER, o.now.0, bold(12.0 * s), fg);
        if o.layer { alive(&p, b, 12.0 * s, &c, t, 1.8 * s.max(0.6), 18.0 * s, 1.0); }
    }
    if round > 0.0 { corners(ui.painter(), r, round, around); }
}

/// Os icones, desenhados aqui.
pub fn glyph(p: &Painter, g: &str, r: Rect, ink: Color32) {
    let s = r.width() / 16.0;
    let at = |x: f32, y: f32| r.min + v(x, y) * s;
    let bx = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), v(w, h) * s);
    let st = Stroke::new(1.5 * s, ink);
    let fill = |r: Rect, n: f32| { p.rect_filled(r, n * s, ink); };
    let line = |v: Vec<P>| { p.add(Shape::line(v, st)); };
    let ring = |r: Rect, n: f32| { p.rect_stroke(r, n * s, st, StrokeKind::Middle); };
    match g {
        "casa" => { line(vec![at(2.0, 8.0), at(8.0, 2.5), at(14.0, 8.0)]); line(vec![at(3.8, 7.5), at(3.8, 13.5), at(12.2, 13.5), at(12.2, 7.5)]); }
        "tema" => { for (x, y) in [(5.4, 6.0), (10.6, 6.0), (8.0, 10.3)] { p.circle_stroke(at(x, y), 3.7 * s, st); } }
        "barra" => { ring(bx(1.5, 3.0, 13.0, 10.0), 2.5); fill(bx(3.5, 9.0, 9.0, 2.2), 1.1); }
        "menu" => { for (x, y) in [(2.5, 2.5), (8.8, 2.5), (2.5, 8.8), (8.8, 8.8)] { fill(bx(x, y, 4.8, 4.8), 1.3); } }
        "central" => { ring(bx(2.0, 2.0, 12.0, 12.0), 3.0); fill(bx(4.6, 4.6, 3.0, 6.8), 1.0); fill(bx(8.8, 4.6, 2.8, 2.8), 1.0); fill(bx(8.8, 8.6, 2.8, 2.8), 1.0); }
        "widgets" => { p.circle_stroke(at(8.0, 8.0), 5.8 * s, st); line(vec![at(8.0, 4.6), at(8.0, 8.0), at(10.6, 9.4)]); }
        "fundo" => { ring(bx(1.8, 3.0, 12.4, 10.0), 2.5); line(vec![at(3.0, 11.6), at(6.2, 7.6), at(8.6, 10.2), at(10.4, 8.4), at(13.0, 11.4)]); p.circle_filled(at(10.8, 5.8), 1.2 * s, ink); }
        "troca" => { ring(bx(1.8, 5.2, 8.6, 7.6), 1.8); line(vec![at(5.2, 2.9), at(14.0, 2.9), at(14.0, 10.6)]); }
        "areas" => { ring(bx(2.0, 2.5, 12.0, 11.0), 2.2); line(vec![at(8.0, 2.5), at(8.0, 13.5)]); line(vec![at(8.0, 8.0), at(14.0, 8.0)]); }
        "borda" => { ring(bx(3.6, 3.6, 8.8, 8.8), 2.4); for (x, y, x2, y2) in [(8.0, 0.4, 8.0, 1.7), (8.0, 14.3, 8.0, 15.6), (0.4, 8.0, 1.7, 8.0), (14.3, 8.0, 15.6, 8.0)] { line(vec![at(x, y), at(x2, y2)]); } }
        "musica" => { line(vec![at(5.8, 11.6), at(5.8, 3.6), at(12.6, 2.4), at(12.6, 10.2)]); p.circle_filled(at(4.2, 11.8), 2.0 * s, ink); p.circle_filled(at(11.0, 10.6), 2.0 * s, ink); }
        "aviso" => { ring(bx(1.8, 3.4, 12.4, 8.2), 2.6); line(vec![at(4.4, 7.5), at(9.0, 7.5)]); p.circle_filled(at(9.8, 7.5), 1.7 * s, ink); }
        "captura" => { for (x, y, dx, dy) in [(2.4, 2.4, 1.0, 1.0), (13.6, 2.4, -1.0, 1.0), (13.6, 13.6, -1.0, -1.0), (2.4, 13.6, 1.0, -1.0)] { line(vec![at(x + 3.4 * dx, y), at(x, y), at(x, y + 3.4 * dy)]); } p.circle_filled(at(8.0, 8.0), 2.2 * s, ink); }
        "app" => { ring(bx(2.0, 2.0, 7.0, 7.0), 1.8); fill(bx(7.6, 7.6, 6.6, 6.6), 1.8); }
        "perfil" => { p.circle_filled(at(8.0, 5.4), 2.8 * s, ink); let v: Vec<P> = (0..=14).map(|i| { let g = std::f32::consts::PI * (1.0 + i as f32 / 14.0); at(8.0 + 5.0 * g.cos(), 13.8 + 4.4 * g.sin()) }).collect(); line(v); }
        "terminal" => { line(vec![at(3.0, 4.2), at(6.6, 7.8), at(3.0, 11.4)]); line(vec![at(8.2, 12.0), at(13.2, 12.0)]); }
        "som" => { for (i, h) in [4.0, 9.0, 12.0, 7.0, 3.6].into_iter().enumerate() { fill(bx(1.6 + i as f32 * 2.8, 8.0 - h / 2.0, 1.7, h), 0.8); } }
        "busca" => { p.circle_stroke(at(7.0, 7.0), 4.2 * s, st); line(vec![at(10.2, 10.2), at(13.6, 13.6)]); }
        "ajuste" => { for (y, x) in [(4.5, 10.0), (11.5, 6.0)] { line(vec![at(2.0, y), at(14.0, y)]); p.circle_filled(at(x, y), 2.3 * s, ink); } }
        "certo" => line(vec![at(3.4, 8.4), at(6.8, 11.6), at(12.8, 4.8)]),
        "mais" => { line(vec![at(8.0, 3.5), at(8.0, 12.5)]); line(vec![at(3.5, 8.0), at(12.5, 8.0)]); }
        "x" => { line(vec![at(4.5, 4.5), at(11.5, 11.5)]); line(vec![at(11.5, 4.5), at(4.5, 11.5)]); }
        "pega" => for x in [6.0, 10.0] { for y in [4.0, 8.0, 12.0] { p.circle_filled(at(x, y), 1.1 * s, ink); } },
        "ajuda" => { p.circle_stroke(at(8.0, 8.0), 6.0 * s, st); line(vec![at(6.2, 6.6), at(6.6, 5.3), at(8.0, 4.7), at(9.5, 5.4), at(9.6, 6.9), at(8.0, 8.2), at(8.0, 9.2)]); p.circle_filled(at(8.0, 11.2), 1.0 * s, ink); }
        "relogio" => { p.circle_stroke(at(8.0, 8.0), 5.8 * s, st); line(vec![at(8.0, 4.6), at(8.0, 8.0), at(10.6, 9.4)]); }
        "chip" => { ring(bx(4.0, 4.0, 8.0, 8.0), 1.6); for i in [6.0, 10.0] { for (x, y, x2, y2) in [(i, 1.6, i, 4.0), (i, 12.0, i, 14.4), (1.6, i, 4.0, i), (12.0, i, 14.4, i)] { line(vec![at(x, y), at(x2, y2)]); } } }
        "sol" => { p.circle_filled(at(8.0, 8.0), 2.8 * s, ink); for i in 0..8 { let g = i as f32 / 8.0 * std::f32::consts::TAU; line(vec![at(8.0 + 4.8 * g.cos(), 8.0 + 4.8 * g.sin()), at(8.0 + 6.4 * g.cos(), 8.0 + 6.4 * g.sin())]); } }
        "rede" => { for (i, h) in [3.0, 6.0, 9.0, 12.0].into_iter().enumerate() { fill(bx(2.0 + i as f32 * 3.2, 14.0 - h, 2.2, h), 0.7); } }
        "linha" => line(vec![at(8.0, 2.6), at(8.0, 13.4)]),
        "volume" => { fill(bx(2.0, 6.0, 3.4, 4.0), 0.6); p.add(Shape::convex_polygon(vec![at(4.6, 6.0), at(8.4, 3.0), at(8.4, 13.0), at(4.6, 10.0)], ink, Stroke::NONE)); line(vec![at(10.6, 5.8), at(11.7, 8.0), at(10.6, 10.2)]); line(vec![at(12.6, 4.2), at(14.2, 8.0), at(12.6, 11.8)]); }
        "globo" => { p.circle_stroke(at(8.0, 8.0), 6.0 * s, st); line(vec![at(2.0, 8.0), at(14.0, 8.0)]); for d in [-1.0, 1.0] { line((0..=12).map(|i| { let g = i as f32 / 12.0 * std::f32::consts::PI; at(8.0 + d * 2.8 * g.sin(), 8.0 - 6.0 * g.cos()) }).collect()); } }
        "seta" => line(vec![at(6.0, 3.8), at(10.4, 8.0), at(6.0, 12.2)]),
        _ => {}
    }
}
/// A plaquinha colorida de cada pagina.
pub fn tile(p: &Painter, g: &str, c: (u32, u32), r: Rect) {
    slab(p, r, r.width() * 0.3, k(crate::config::c(c.0)), k(crate::config::c(c.1)));
    p.rect_stroke(r, r.width() * 0.3, Stroke::new(1.0_f32, Color32::from_white_alpha(40)), StrokeKind::Inside);
    glyph(p, g, r.shrink(r.width() * 0.2), Color32::WHITE);
}
/// A chave de ligar. `f`: 0 desligada, 1 ligada, e o caminho entre as duas.
pub fn toggle(p: &Painter, c: P, size: Vec2, f: f32, hover: bool) {
    let r = Rect::from_center_size(c, size);
    let (round, off) = (size.y / 2.0, Color32::from_rgb(58, 54, 78));
    if f > 0.0 { p.rect_filled(r.expand(3.0), round + 3.0, a(OWN, 0.22 * f)); }
    slab(p, r, round, mix(off, VIVID, f), mix(off, DEEP, f));
    if hover { p.rect_stroke(r, round, Stroke::new(1.0_f32, Color32::from_white_alpha(60)), StrokeKind::Inside); }
    p.circle_filled(pos2(r.left() + round + (r.width() - 2.0 * round) * f, c.y), round - 3.0, mix(Color32::from_rgb(196, 192, 212), Color32::WHITE, f));
}
/// Uma chave que se clica.
pub fn switch(ui: &mut Ui, c: P, id: Id, on: &mut bool) -> Response {
    let size = v(40.0, 23.0);
    let mut resp = ui.interact(Rect::from_center_size(c, size + v(8.0, 8.0)), id, Sense::click());
    if resp.clicked() { *on = !*on; resp.mark_changed(); }
    let f = ui.ctx().animate_bool_with_time(id, *on, 0.16);
    let ring = resp.has_focus();
    toggle(ui.painter(), c, size, f, resp.hovered() || ring);
    let v = *on;
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, v, ""));
    resp
}
pub const VIVID: Color32 = Color32::from_rgb(134, 112, 255);
pub const DEEP: Color32 = Color32::from_rgb(96, 78, 236);
/// O botao principal (`main`) ou o comum, com tamanho certo.
pub fn button(ui: &mut Ui, r: Rect, t: &str, main: bool) -> Response {
    let resp = ui.interact(r, ui.id().with(("botao", t)), Sense::click());
    let (p, h) = (ui.painter(), resp.hovered() || resp.has_focus());
    if main {
        p.rect_filled(r.expand(3.0), 13.0, a(OWN, if h { 0.4 } else { 0.2 }));
        slab(p, r, 10.0, if h { mix(VIVID, Color32::WHITE, 0.12) } else { VIVID }, DEEP);
    } else {
        p.rect_filled(r, 10.0, if h { Color32::from_rgb(52, 48, 74) } else { Color32::from_rgb(38, 35, 54) });
        p.rect_stroke(r, 10.0, Stroke::new(1.0_f32, Color32::from_rgb(66, 61, 92)), StrokeKind::Inside);
    }
    p.text(r.center(), Align2::CENTER_CENTER, t, bold(14.0), INK);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, t));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
/// O fundo de um cartao, aceso ou apagado.
pub fn card(p: &Painter, r: Rect, f: f32, hover: bool) {
    p.rect_filled(r, 14.0, mix(mix(CARD, OWN, 0.16 * f), Color32::WHITE, if hover { 0.035 } else { 0.0 }));
    p.rect_stroke(r, 14.0, Stroke::new(1.0_f32, mix(LINE, OWN, 0.75 * f)), StrokeKind::Inside);
}
/// Um texto que nao passa de `wide`: o resto vira reticencias.
pub fn cut(p: &Painter, at: P, t: &str, f: FontId, c: Color32, wide: f32) {
    let mut j = text::LayoutJob::simple_singleline(t.into(), f, c);
    j.wrap = text::TextWrapping::truncate_at_width(wide.max(8.0));
    let g = p.layout_job(j);
    p.galley(at - v(0.0, g.size().y / 2.0), g, c);
}
pub fn logo(ui: &Ui, r: Rect) {
    let id = Id::new("logo");
    let t: TextureHandle = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| {
        let t = ui.ctx().load_texture("logo", ColorImage::from_rgba_unmultiplied([256, 256], &icone::draw(256)), TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR });
        ui.data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    ui.painter().image(t.id(), r, Rect::from_min_max(P::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
}
