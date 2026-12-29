//! O trocador de janelas do Alt + Tab: a lista por ordem de uso, onde fica cada miniatura e o desenho.
use crate::{config::{Peek, Skin, Swap}, desenho::{area, Area, Hit, Hits, Pen, Side, Type}, previa::{self, Card, Thumbs, Win}};
use std::time::Instant;
use windows::Win32::Foundation::POINT;

const PAD: f32 = 14.0;
const ROW: f32 = 44.0;
/// Uma janela da troca, com o programa dela, para o icone.
#[derive(Clone, PartialEq, Debug, Hash)]
pub struct One { pub win: Win, pub app: String, pub name: String }
/// A troca aberta.
pub struct Trade { pub all: Vec<One>, pub sel: usize, pub mon: isize, pub born: Instant, pub shown: bool, /** as janelas a vista, e o lugar de cada uma */ pub cards: Vec<(usize, Card)>, pub thumbs: Thumbs, /** onde o mouse estava ao abrir: parado, ele nao escolhe */ pub mouse: Option<POINT> }

/// As usadas por ultimo primeiro; as outras seguem na ordem da tela.
pub fn order(all: &mut [isize], recent: &[isize]) { all.sort_by_key(|h| recent.iter().position(|r| r == h).unwrap_or(usize::MAX)); }
/// A janela em uso vai para a frente da memoria.
pub fn seen(recent: &mut Vec<isize>, h: isize) { if recent.first() != Some(&h) { recent.retain(|r| *r != h); recent.insert(0, h); recent.truncate(200); } }
pub fn turn(sel: usize, by: i32, n: usize) -> usize { if n == 0 { 0 } else { (sel as i32 + by).rem_euclid(n as i32) as usize } }

fn page(n: usize, sel: usize, max: usize) -> std::ops::Range<usize> { let m = max.max(1); let from = sel / m * m; from..(from + m).min(n) }
/// Onde fica cada janela, e o tamanho do todo. O que nao couber vem em paginas.
pub fn layout(s: &Swap, aspects: &[f32], sel: usize, room: (f32, f32)) -> (Vec<(usize, Card)>, (f32, f32)) {
    let n = aspects.len();
    if n == 0 { return (Vec::new(), (0.0, 0.0)); }
    let k = Peek { width: s.width, font_size: s.font_size, title: true, close: true, ..Default::default() };
    match s.look {
        2 => {
            let (list, pic) = ((s.width * 1.3).max(260.0), (s.width * 1.9).min(room.0 * 0.45));
            let show = room.0 > list + pic + PAD * 3.0;
            let p = page(n, sel, ((room.1 - PAD * 2.0) / ROW) as usize);
            let h = (p.len() as f32 * ROW).max(if show { pic * 0.62 } else { 0.0 });
            let from = p.start;
            let cards = p.map(|i| {
                let all = area(PAD, PAD + (i - from) as f32 * ROW, list, ROW - 4.0);
                (i, Card { all, pic: if i == sel && show { area(PAD * 2.0 + list, PAD, pic, h) } else { Area::default() } })
            }).collect();
            (cards, (PAD * 2.0 + list + if show { PAD + pic } else { 0.0 }, h + PAD * 2.0))
        }
        1 => {
            // Uma linha so: encolhe ate caber, e no menor tamanho vira paginas.
            for f in [1.0f32, 0.85, 0.7, 0.58, 0.48] {
                let p = Peek { width: s.width * f, ..k.clone() };
                let (one, high) = previa::cards(aspects, &p, (1e6, 1e6));
                if high.0 <= room.0 { return (one.into_iter().enumerate().collect(), high); }
                if f == 0.48 {
                    let mut m = one.iter().take_while(|c| c.all.x + c.all.w - one[0].all.x <= room.0 - 2.0 * PAD).count().max(1);
                    loop {
                        let r = page(n, sel, m);
                        let (c, size) = previa::cards(&aspects[r.clone()], &p, (1e6, 1e6));
                        if size.0 <= room.0 || m == 1 { return (r.zip(c).collect(), size); }
                        m -= 1;
                    }
                }
            }
            unreachable!()
        }
        _ => {
            let (c, size) = previa::cards(aspects, &k, room);
            if c.len() == n {
                // Com as mesmas fileiras, a mais estreita: sem uma janela sozinha embaixo.
                let (mut best, mut w) = ((c, size), room.0);
                loop {
                    w *= 0.94;
                    let t = previa::cards(aspects, &k, (w, room.1));
                    if t.0.len() < n || t.1.1 > size.1 + 0.5 || w < 200.0 { break; }
                    best = t;
                }
                return (best.0.into_iter().enumerate().collect(), best.1);
            }
            let r = page(n, sel, c.len());
            let (c, size) = previa::cards(&aspects[r.clone()], &k, room);
            (r.zip(c).collect(), size)
        }
    }
}
/// A seta: na lista e na fila anda um; na grade, vai para a mais perto daquele lado.
pub fn step(cards: &[(usize, Card)], sel: usize, dx: i32, dy: i32, n: usize) -> usize {
    let Some(me) = cards.iter().find(|c| c.0 == sel).map(|c| c.1.all) else { return turn(sel, dx + dy, n) };
    if dx != 0 || cards.iter().all(|c| (c.1.all.y - me.y).abs() < 1.0) { return turn(sel, dx + dy, n); }
    let mid = |a: Area| a.x + a.w / 2.0;
    cards.iter().filter(|c| (c.1.all.y - me.y) * dy as f32 > 1.0).min_by(|a, b| { let d = |c: &Card| (c.all.y - me.y).abs() * 100.0 + (mid(c.all) - mid(me)).abs(); d(&a.1).total_cmp(&d(&b.1)) }).map_or(turn(sel, dy, n), |c| c.0)
}

pub fn draw(p: &mut Pen, s: &Swap, k: &Skin, size: (f32, f32), t: &Trade, cursor: Option<(f32, f32)>) -> Hits {
    let mut hits = Vec::new();
    p.glass(area(0.0, 0.0, size.0, size.1), &Skin { bg_opacity: k.bg_opacity.max(if s.same { 0.8 } else { 0.0 }), ..k.clone() });
    for (i, c) in &t.cards {
        let Some(o) = t.all.get(*i) else { continue };
        let (a, on) = (c.all, *i == t.sel);
        let over = cursor.is_some_and(|q| a.has(q));
        let round = (k.radius * 0.6).clamp(4.0, 14.0);
        // A marcada tem um contorno na cor de destaque.
        if on { p.fill(area(a.x - 3.0, a.y - 3.0, a.w + 6.0, a.h + 6.0), round + 3.0, k.accent, 0.95); p.fill(a, round, k.bg, 0.82); }
        p.fill(a, round, k.fg, if on { 0.16 } else if over { 0.12 } else { 0.06 });
        let list = s.look == 2;
        let head = if list { a.h } else { c.pic.y - a.y };
        let icon = if list { 24.0 } else { 18.0 };
        if c.pic.w > 0.0 {
            p.fill(c.pic, 6.0, k.bg, 0.35);
            let z = (c.pic.h * 0.35).min(72.0);
            p.icon(&o.app, &o.name, area(c.pic.x + (c.pic.w - z) / 2.0, c.pic.y + (c.pic.h - z) / 2.0, z, z), k.accent);
        }
        let mut right = a.x + a.w - 10.0;
        if over || on {
            let x = area(a.x + a.w - 32.0, a.y + (head - 24.0) / 2.0, 26.0, 24.0);
            let hot = cursor.is_some_and(|q| x.has(q));
            if hot { p.fill(x, 6.0, [196, 43, 28], 1.0); }
            p.symbol("\u{E8BB}", x, 9.0, if hot { [255; 3] } else { k.fg }, 0.85);
            hits.push((x, Hit::Shut(o.win.h)));
            right = x.x - 4.0;
        }
        p.icon(&o.app, &o.name, area(a.x + 10.0, a.y + (head - icon) / 2.0, icon, icon), k.accent);
        let x = a.x + 18.0 + icon;
        p.text(&o.win.title, area(x, a.y, right - x, head), &Type { font: &k.font, size: s.font_size, bold: on, color: k.fg, alpha: if o.win.min && !on { 0.65 } else { 1.0 } }, Side::Left);
        hits.push((a, Hit::Window(o.win.h)));
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_ordem_e_a_de_uso() {
        let mut r = Vec::new();
        for h in [1, 2, 3, 2, 2] { seen(&mut r, h); }
        assert_eq!(r, [2, 3, 1]);
        let mut v = [9, 1, 8, 2, 3];
        order(&mut v, &r);
        assert_eq!(v, [2, 3, 1, 9, 8], "as que nunca tiveram a vez ficam no fim, na ordem da tela");
        assert_eq!((turn(0, -1, 3), turn(2, 1, 3), turn(0, 5, 0)), (2, 0, 0));
    }
    #[test]
    fn cabe_nos_tres_jeitos() {
        for look in 0..3 { for n in [1usize, 5, 14, 70] { for room in [(1800.0, 900.0), (1000.0, 1700.0), (700.0, 420.0)] {
            let s = Swap { look, ..Default::default() };
            let a: Vec<f32> = (0..n).map(|i| [1.78, 0.56, 1.0, 2.4][i % 4]).collect();
            for sel in [0, n / 2, n - 1] {
                let (c, size) = layout(&s, &a, sel, room);
                assert!(c.iter().any(|c| c.0 == sel), "a marcada sempre aparece: {look} {n} {sel}");
                assert!(size.0 <= room.0 + 1.0 && size.1 <= room.1 + 11.0, "{look} {n} {room:?}: {size:?}");
                for (i, x) in c.iter().enumerate() { for y in &c[i + 1..] { let (x, y) = (x.1.all, y.1.all); assert!(x.x + x.w <= y.x || x.y + x.h <= y.y); } }
                for (dx, dy) in [(1, 0), (0, 1), (0, -1), (-1, 0)] { assert!(step(&c, sel, dx, dy, n) < n); }
            }
        } } }
    }
}
