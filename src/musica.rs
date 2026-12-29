//! A musica: o modulo da barra e o cartao com a capa, o andamento, os botoes e o volume do tocador.
use crate::{config::{Bar, Rgb, Skin}, dados::{Info, Music, Order}, desenho::{area, rail, Area, Hit, Hits, Knob, Pen, Side, Tab, Type, View}, idioma::tr};
use std::time::Duration;

pub fn clock(s: f32) -> String { let s = s.max(0.0) as u32; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
/// O vidro com o destaque da capa, se a pessoa quiser.
pub fn tinted(k: &Skin, i: &Info) -> Skin { let c = i.music.as_ref().and_then(|m| m.colors).filter(|_| i.play.color); Skin { accent: c.map_or(k.accent, |c| c.1), ..k.clone() } }
/// Em pausa ha mais tempo do que a pessoa quer ver.
fn gone(m: &Music, hide: u32) -> bool { hide > 0 && m.still.is_some_and(|t| t.elapsed() > Duration::from_secs(hide as u64)) }
/// Quanto da musica ja passou, de 0 a 1.
pub fn part(m: &Music) -> f32 { if m.len > 0.0 { (m.now() / m.len).clamp(0.0, 1.0) } else { m.progress.clamp(0.0, 1.0) } }

/// O modulo da barra, em `x`; devolve a largura.
pub fn module(p: &mut Pen, x: f32, b: &Bar, v: &View, hits: &mut Hits) -> f32 {
    let Some(m) = v.info.music.as_ref().filter(|m| !gone(m, v.info.play.hide)) else { return 0.0 };
    let (o, h, k) = (&v.info.play, b.height, tinted(&b.skin, v.info));
    let over = |r: Area| v.cursor.is_some_and(|c| r.has(c));
    let (s, bw) = (h * 0.62, b.font_size * 1.7);
    p.art(m, area(x, (h - s) / 2.0, s, s), 6.0, &k);
    let line = |p: &Pen, x: f32, w: f32, y: f32| { p.fill(area(x, y, w, 2.5), 1.25, k.fg, 0.2); p.fill(area(x, y, w * part(m), 2.5), 1.25, k.accent, 1.0); };
    if o.look == 2 {
        if o.line && m.len > 0.0 { line(p, x, s, h - (h - s) / 4.0 - 1.25); }
        hits.push((area(x, 0.0, s, h), Hit::Detail(Tab::Music)));
        return s;
    }
    let mut at = x + s + 6.0;
    if o.look == 0 {
        let name = if m.artist.is_empty() { m.title.clone() } else { format!("{} · {}", m.title, m.artist) };
        let w = p.width(&name, &k.font, b.font_size, b.bold).min(o.wide.clamp(60.0, 500.0)) + 1.0;
        let on = o.line && m.len > 0.0;
        p.text(&name, area(x + s + 8.0, if on { -3.0 } else { 0.0 }, w, h), &Type { font: &k.font, size: b.font_size, bold: b.bold, color: k.fg, alpha: 0.95 }, Side::Left);
        if on { line(p, x + s + 8.0, w, h / 2.0 + b.font_size * 0.72); }
        at += w + 8.0;
    } else if o.line && m.len > 0.0 { line(p, x, s, h - (h - s) / 4.0 - 1.25); }
    hits.push((area(x, 0.0, at - 6.0 - x, h), Hit::Detail(Tab::Music)));
    let play = (if m.playing { "\u{E769}" } else { "\u{E768}" }, Order::Play);
    for (g, o) in if o.look == 0 { vec![("\u{E892}", Order::Prev), play, ("\u{E893}", Order::Next)] } else { vec![play] } {
        let r = area(at, 0.0, bw, h);
        p.symbol(g, r, b.font_size * 1.05, k.fg, if over(r) { 1.0 } else { 0.7 });
        hits.push((r, Hit::Order(o)));
        at += bw;
    }
    at - x
}

/// O tamanho do cartao: sem o volume do tocador, ou sem musica, ele e mais baixo.
pub fn size(i: &Info) -> (f32, f32) { (350.0, match &i.music { None => 110.0, Some(m) if m.voice.is_some() => 262.0, _ => 218.0 }) }
/// `level`: a regua que o mouse esta segurando, e onde.
pub fn card(p: &mut Pen, k: &Skin, v: &View, level: Option<(Knob, f32)>) -> Hits {
    let (w, _) = size(v.info);
    let k = &tinted(k, v.info);
    let ty = |size: f32, bold: bool, alpha: f32| Type { font: &k.font, size, bold, color: k.fg, alpha };
    let over = |r: Area| v.cursor.is_some_and(|c| r.has(c));
    let art = area(18.0, 18.0, 88.0, 88.0);
    let mut hits = Vec::new();
    let Some(m) = &v.info.music else {
        p.art(&Music::default(), art.cut(8.0), 14.0, k);
        p.text(tr("Nada tocando"), area(122.0, 18.0, w - 140.0, 88.0), &ty(16.0, true, 0.9), Side::Left);
        return hits;
    };
    p.art(m, art, 14.0, k);
    if over(art) { p.fill(art, 14.0, [0; 3], 0.45); p.symbol("\u{E8A7}", art, 24.0, [255; 3], 1.0); }
    hits.push((art, Hit::Raise));
    let t = area(122.0, 24.0, w - 140.0, 26.0);
    p.text(&m.title, t, &ty(17.0, true, 1.0), Side::Left);
    p.text(&m.artist, area(t.x, 50.0, t.w, 22.0), &ty(13.5, false, 0.8), Side::Left);
    if let Some(a) = m.voice.as_ref().map(|a| &a.name) { p.text(a, area(t.x, 74.0, t.w, 20.0), &ty(11.5, true, 0.6), Side::Left); }
    hits.push((area(t.x, t.y, t.w, 70.0), Hit::Raise));
    let held = |k: Knob| level.filter(|l| l.0 == k).map(|l| l.1);
    // O andamento: so da para arrastar se o tocador deixa.
    let (now, r) = (held(Knob::Seek).unwrap_or(part(m)), area(24.0, 116.0, w - 48.0, 22.0));
    if m.seek && m.len > 0.0 { hits.push(rail(p, r, Knob::Seek, now, false, held(Knob::Seek).is_some(), k, v)); } else { p.fill(area(r.x, r.y + 8.0, r.w, 6.0), 3.0, k.fg, 0.2); p.fill(area(r.x, r.y + 8.0, r.w * now, 6.0), 3.0, k.accent, 1.0); }
    if m.len > 0.0 {
        p.text(&clock(now * m.len), area(24.0, 137.0, 80.0, 18.0), &ty(11.5, false, 0.7), Side::Left);
        p.text(&clock(m.len), area(w - 104.0, 137.0, 80.0, 18.0), &ty(11.5, false, 0.7), Side::Right);
    }
    let mid = w / 2.0;
    let mut button = |p: &Pen, x: f32, g: &str, size: f32, c: Rgb, a: f32, o: Order| { let r = area(x - 21.0, 158.0, 42.0, 42.0); if over(r) { p.fill(r, 21.0, k.fg, 0.14); } p.symbol(g, r, size, c, a); hits.push((r, Hit::Order(o))); };
    if let Some(on) = m.shuffle { button(p, mid - 124.0, "\u{E8B1}", 16.0, if on { k.accent_ink() } else { k.fg }, if on { 1.0 } else { 0.55 }, Order::Shuffle); }
    button(p, mid - 62.0, "\u{E892}", 18.0, k.fg, 0.95, Order::Prev);
    p.fill(area(mid - 23.0, 156.0, 46.0, 46.0), 23.0, k.accent, 0.95);
    button(p, mid, if m.playing { "\u{E769}" } else { "\u{E768}" }, 20.0, if light(k.accent) { [18, 16, 26] } else { [255; 3] }, 1.0, Order::Play);
    button(p, mid + 62.0, "\u{E893}", 18.0, k.fg, 0.95, Order::Next);
    if let Some(n) = m.repeat { button(p, mid + 124.0, if n == 2 { "\u{E8ED}" } else { "\u{E8EE}" }, 16.0, if n > 0 { k.accent_ink() } else { k.fg }, if n > 0 { 1.0 } else { 0.55 }, Order::Repeat); }
    if let Some(a) = &m.voice {
        let now = held(Knob::Player);
        let (mute, n) = (a.mute && now.is_none(), now.unwrap_or(a.volume));
        let i = area(18.0, 212.0, 34.0, 34.0);
        if over(i) { p.fill(i, 9.0, k.fg, 0.14); }
        p.symbol(if mute || n <= 0.0 { "\u{E74F}" } else { "\u{E767}" }, i, 16.0, k.fg, 0.9);
        hits.push((i, Hit::Order(Order::PlayerMute)));
        hits.push(rail(p, area(62.0, 217.0, w - 134.0, 24.0), Knob::Player, n, mute, now.is_some(), k, v));
        p.text(&format!("{:.0}%", n * 100.0), area(w - 66.0, 212.0, 46.0, 34.0), &ty(12.5, false, 0.85), Side::Right);
    }
    hits
}
fn light(c: Rgb) -> bool { c[0] as f32 * 0.3 + c[1] as f32 * 0.59 + c[2] as f32 * 0.11 > 150.0 }

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    #[test]
    fn tempo_e_pausa() {
        assert_eq!((clock(0.0).as_str(), clock(187.4).as_str(), clock(3725.0).as_str(), clock(-3.0).as_str()), ("0:00", "3:07", "1:02:05", "0:00"));
        let m = Music { len: 200.0, pos: 50.0, still: Some(Instant::now() - Duration::from_secs(40)), ..Default::default() };
        assert_eq!(part(&m), 0.25);
        assert!(gone(&m, 30) && !gone(&m, 60) && !gone(&m, 0));
    }
}
