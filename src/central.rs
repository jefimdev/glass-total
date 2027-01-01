//! A central de widgets: um icone na barra abre todos juntos, em blocos de vidro. A pessoa escolhe quais, a ordem e o tamanho.
use crate::{config::*, dados::{self, Info, Order}, desenho::{area, Area, Hit, Hits, Knob, Pen, Side, Tab, Type, View}, idioma::{en, tr}};

/// Colunas e linhas que um bloco ocupa.
pub fn span(size: u8) -> (usize, usize) { match size { 1 => (2, 1), 2 => (2, 2), 3 => (1, 2), _ => (1, 1) } }

/// O lugar de cada bloco (pela ordem em `h.tiles`) e o tamanho da central. Cada um vai para o primeiro vao em que cabe.
pub fn places(h: &Hub, i: &Info) -> (Vec<(usize, Area)>, (f32, f32)) {
    let (cols, cell, gap) = (h.cols.clamp(3, 6) as usize, h.cell.clamp(56.0, 140.0), h.gap.clamp(0.0, 30.0));
    let edge = gap.max(8.0) + 4.0;
    let (mut used, mut out): (Vec<Vec<bool>>, Vec<(usize, Area)>) = (Vec::new(), Vec::new());
    for (n, t) in h.tiles.iter().enumerate() {
        // Sem bateria, ou sem monitor que aceite mudar o brilho: sem bloco.
        if t.what == Block::Bateria && i.battery.is_none() || t.what == Block::Brilho && i.lights.is_empty() { continue; }
        let (w, tall) = span(t.size);
        let (mut y, mut x) = (0, 0);
        loop {
            while used.len() < y + tall { used.push(vec![false; cols]); }
            if x + w <= cols && (y..y + tall).all(|r| used[r][x..x + w].iter().all(|u| !u)) { break; }
            x += 1;
            if x >= cols { (x, y) = (0, y + 1); }
        }
        for r in &mut used[y..y + tall] { r[x..x + w].fill(true); }
        let step = cell + gap;
        out.push((n, area(edge + x as f32 * step, edge + y as f32 * step, w as f32 * step - gap, tall as f32 * step - gap)));
    }
    let rows = used.iter().rposition(|r| r.contains(&true)).map_or(1, |r| r + 1);
    let side = |n: usize| n as f32 * (cell + gap) - gap + edge * 2.0;
    (out, (side(cols), side(rows) + TOOL))
}
/// A faixa de baixo, com o botao pequeno de reorganizar.
const TOOL: f32 = 28.0;
/// A regua do bloco de volume, e se ela e em pe. O pequeno nao tem regua.
fn knob(r: Area, size: u8) -> Option<(Area, bool)> {
    match size {
        0 => None,
        1 => { let i = r.h.min(48.0); Some((area(r.x + i, r.y, r.w - i, r.h), false)) }
        _ => { let i = r.w.min(48.0); Some((area(r.x, r.y, r.w, r.h - i), true)) }
    }
}
/// O bloco `n` passa para o lugar do `to`; os outros se ajeitam.
pub fn shift(tiles: &mut Vec<Tile>, n: usize, to: usize) { if n < tiles.len() && to < tiles.len() { let t = tiles.remove(n); tiles.insert(to, t); } }
/// Para onde vai o bloco `n`, que esta na mao: dos lugares em que ele pode cair, o mais perto do meio dele.
/// `mid`: o meio do bloco na mao, em uma central dessa altura (com a barra embaixo, ela cresce para cima). `now`: o lugar de agora.
/// Conta sempre da ordem de quando ele foi pego: os outros, ao se ajeitar, nao mudam a resposta, e a central nao fica trocando sozinha.
pub fn aim(h: &Hub, n: usize, now: usize, i: &Info, mid: impl Fn(f32) -> (f32, f32)) -> usize {
    let far: Vec<(usize, f32)> = (0..h.tiles.len()).filter_map(|to| {
        let mut t = h.clone();
        shift(&mut t.tiles, n, to);
        let (p, (_, tall)) = places(&t, i);
        let (r, c) = (p.into_iter().find(|p| p.0 == to)?.1, mid(tall));
        Some((to, (r.x + r.w / 2.0 - c.0).hypot(r.y + r.h / 2.0 - c.1)))
    }).collect();
    let Some(least) = far.iter().map(|f| f.1).min_by(f32::total_cmp) else { return now };
    // Na divisa entre dois lugares, fica onde esta.
    if far.iter().any(|f| f.0 == now && f.1 <= least + h.cell * 0.15) { return now; }
    far.iter().filter(|f| f.1 <= least + 0.5).min_by_key(|f| f.0.abs_diff(n)).map_or(now, |f| f.0)
}
/// Leva cada bloco um pouco mais perto do lugar dele; `k` de 0 a 1. Os que acabaram de entrar ja nascem no lugar.
pub fn glide(now: &mut Vec<(Block, Area)>, h: &Hub, goal: &[(usize, Area)], k: f32) {
    let step = |a: f32, b: f32| if (a - b).abs() < 0.3 { b } else { a + (b - a) * k };
    *now = goal.iter().map(|(n, g)| {
        let what = h.tiles[*n].what;
        let a = now.iter().find(|x| x.0 == what).map_or(*g, |x| x.1);
        (what, area(step(a.x, g.x), step(a.y, g.y), step(a.w, g.w), step(a.h, g.h)))
    }).collect();
}

/// `spots`: onde desenhar cada bloco; `lift`: o que esta na mao, por cima dos outros.
#[allow(clippy::too_many_arguments)]
pub fn draw(p: &mut Pen, h: &Hub, k: &Skin, v: &View, h12: bool, level: Option<(Knob, f32)>, spots: &[(usize, Area)], lift: Option<usize>, edit: bool) -> Hits {
    let (w, tall) = places(h, v.info).1;
    let mut hits: Hits = Vec::new();
    p.glass_over(area(0.0, 0.0, w, tall), k);
    if spots.is_empty() { p.write(tr("Escolha os blocos da central no painel"), area(16.0, 0.0, w - 32.0, tall), &Type { font: &k.font, size: 14.0, bold: false, color: k.fg, alpha: 0.8 }, Side::Center, true); }
    for (n, r) in spots.iter().filter(|s| Some(s.0) != lift).chain(spots.iter().filter(|s| Some(s.0) == lift)).copied() {
        let t = &h.tiles[n];
        let up = Some(n) == lift;
        let round = h.round.min(r.w.min(r.h) / 2.0);
        let over = lift.is_none() && v.cursor.is_some_and(|c| r.has(c));
        // Na mao, o bloco fica opaco: os de baixo nao se misturam com ele.
        if up { p.fill(area(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0), round + 3.0, k.accent, 0.55); p.fill(r, round, k.bg, 0.94); }
        p.fill(r, round, k.fg, h.tint * if over || up { 1.7 } else { 1.0 });
        tile(p, t, r, h, k, v, h12, level, &mut hits);
        // Reorganizando, o bloco inteiro e so para pegar.
        if edit && !up { p.symbol("\u{E7C2}", area(r.x + r.w - 21.0, r.y + 5.0, 16.0, 16.0), 11.0, k.accent, 1.0); }
    }
    if edit { hits.clear(); }
    let ty = Type { font: &k.font, size: 11.5, bold: true, color: k.fg, alpha: 0.95 };
    let bw = if edit { 78.0 } else { 40.0 };
    let b = area(w - bw - 14.0, tall - TOOL - 6.0, bw, 24.0);
    let over = v.cursor.is_some_and(|c| b.has(c));
    p.fill(b, 12.0, if edit { k.accent } else { k.fg }, if edit { 0.9 } else if over { 0.22 } else { 0.1 });
    if edit { p.text(tr("Pronto"), b, &ty, Side::Center); p.text(tr("Arraste para mudar de lugar"), area(16.0, b.y, w - bw - 38.0, b.h), &Type { bold: false, alpha: 0.7, ..ty }, Side::Left); } else {
        p.symbol("\u{E7C2}", b, 12.0, k.fg, if over { 1.0 } else { 0.7 });
        if over { p.text(tr("Reorganizar"), area(16.0, b.y, w - bw - 38.0, b.h), &Type { bold: false, alpha: 0.7, ..ty }, Side::Right); }
    }
    hits.push((b, Hit::Arrange));
    hits
}

#[allow(clippy::too_many_arguments)]
fn tile(p: &mut Pen, t: &Tile, r: Area, h: &Hub, k: &Skin, v: &View, h12: bool, level: Option<(Knob, f32)>, hits: &mut Hits) {
    let i = v.info;
    // Tudo cresce junto com o lado do bloco.
    let u = h.cell.clamp(56.0, 140.0) / 78.0;
    let ty = |size: f32, bold: bool, alpha: f32| Type { font: &k.font, size: size * u, bold, color: k.fg, alpha };
    let face = |size: f32| Type { font: "Segoe UI Emoji", size: size * u, bold: false, color: k.fg, alpha: 1.0 };
    let q = r.cut(10.0 * u);
    // Uma faixa do bloco, de `a` a `b` da altura.
    let row = |a: f32, b: f32| area(q.x, q.y + q.h * a, q.w, q.h * (b - a));
    let n = v.now;
    let (week, month) = (tr(dados::WEEK[n.week as usize % 7]), tr(dados::MONTHS[(n.month as usize + 11) % 12]));
    let short = |s: &str| s.chars().take(3).collect::<String>();
    let ring = |p: &Pen, name: &str, now: f32, value: &str, sub: &str| {
        let round = |p: &Pen, c: (f32, f32), rad: f32, size: f32| { p.ring(c, rad, 5.0 * u, now, k); p.text(value, area(c.0 - rad, c.1 - rad, rad * 2.0, rad * 2.0), &ty(size, true, 1.0), Side::Center); };
        match t.size {
            0 => { round(p, (r.x + r.w / 2.0, r.y + r.h * 0.42), r.h * 0.29, 13.0); p.text(name, area(r.x, r.y + r.h * 0.76, r.w, r.h * 0.18), &ty(10.5, true, 0.7), Side::Center); }
            1 => {
                round(p, (r.x + r.h / 2.0, r.y + r.h / 2.0), r.h * 0.34, 14.0);
                let x = r.x + r.h;
                p.text(name, area(x, r.y + r.h * if sub.is_empty() { 0.3 } else { 0.18 }, r.w - r.h - 8.0, r.h * 0.4), &ty(15.0, true, 1.0), Side::Left);
                p.text(sub, area(x, r.y + r.h * 0.52, r.w - r.h - 8.0, r.h * 0.3), &ty(11.0, false, 0.7), Side::Left);
            }
            _ => { round(p, (r.x + r.w / 2.0, r.y + r.h * 0.42), (r.w * 0.38).min(r.h * 0.29), if t.size == 2 { 26.0 } else { 14.0 }); p.text(name, row(0.78, 0.92), &ty(13.0, true, 0.9), Side::Center); if t.size == 2 { p.text(sub, row(0.9, 1.02), &ty(10.5, false, 0.7), Side::Center); } }
        }
    };
    let pct = |f: f32| format!("{:.0}%", f * 100.0);
    match t.what {
        Block::Relogio => {
            let s = n.clock(false, h12);
            let date = if en() { format!("{}, {} {}", short(week), short(month), n.day) } else { format!("{}, {} {}", short(week), n.day, short(month)) };
            let fit = |max: f32| max.min(q.w / u / s.len() as f32 * 1.7);
            if t.size == 0 { p.text(&s, r, &ty(fit(22.0), true, 1.0), Side::Center); } else {
                p.text(&s, row(0.0, 0.68), &ty(fit(if t.size == 1 { 34.0 } else { 52.0 }), true, 1.0), Side::Center);
                p.text(&date, row(0.68, 1.0), &ty(if t.size == 3 { 10.5 } else { 12.5 }, false, 0.75), Side::Center);
            }
            hits.push((r, Hit::Detail(Tab::Calendar)));
        }
        Block::Calendario => {
            let red = |size: f32| Type { color: k.accent, ..ty(size, true, 1.0) };
            match t.size {
                0 | 3 => { p.text(&short(week).to_uppercase(), row(0.0, 0.3), &red(11.5), Side::Center); p.text(&n.day.to_string(), row(0.3, 0.95), &ty(32.0, true, 1.0), Side::Center); }
                1 => {
                    p.text(&n.day.to_string(), area(r.x, r.y, r.h, r.h), &ty(38.0, true, 1.0), Side::Center);
                    p.text(week, area(r.x + r.h, r.y + r.h * 0.2, r.w - r.h - 6.0, r.h * 0.32), &red(14.0), Side::Left);
                    p.text(month, area(r.x + r.h, r.y + r.h * 0.5, r.w - r.h - 6.0, r.h * 0.3), &ty(12.5, false, 0.8), Side::Left);
                }
                _ => {
                    p.text(month, area(q.x + 3.0, q.y - 2.0, q.w, q.h * 0.15), &red(13.0), Side::Left);
                    let (first, days) = n.grid();
                    let rows = (first + days).div_ceil(7) + 1;
                    let (cw, ch, top) = (q.w / 7.0, q.h * 0.84 / rows as f32, q.y + q.h * 0.17);
                    for (x, l) in dados::WEEK.iter().enumerate() { p.text(&tr(l).chars().take(1).collect::<String>().to_uppercase(), area(q.x + x as f32 * cw, top, cw, ch), &ty(9.5, true, 0.5), Side::Center); }
                    for d in 1..=days {
                        let at = first + d - 1;
                        let c = area(q.x + (at % 7) as f32 * cw, top + (at / 7 + 1) as f32 * ch, cw, ch);
                        if d == n.day { let s = cw.min(ch); p.fill(area(c.x + (cw - s) / 2.0, c.y + (ch - s) / 2.0, s, s), s / 2.0, k.accent, 0.95); }
                        p.text(&d.to_string(), c, &ty(10.5, d == n.day, if d == n.day { 1.0 } else { 0.85 }), Side::Center);
                    }
                }
            }
            hits.push((r, Hit::Detail(Tab::Calendar)));
        }
        Block::Musica => {
            let none = dados::Music { title: tr("Nada tocando").into(), ..Default::default() };
            let m = i.music.as_ref().unwrap_or(&none);
            let k = &crate::musica::tinted(k, i);
            let rad = (h.round * 0.6).min(14.0 * u);
            match t.size {
                0 => { p.art(m, q, rad, k); hits.push((r, Hit::Detail(Tab::Music))); }
                1 => {
                    p.art(m, area(q.x, q.y, q.h, q.h), rad, k);
                    let (x, w) = (q.x + q.h + 9.0 * u, q.w - q.h - 9.0 * u);
                    p.text(&m.title, area(x, q.y + q.h * 0.12, w, q.h * 0.4), &ty(13.0, true, 1.0), Side::Left);
                    p.text(&m.artist, area(x, q.y + q.h * 0.5, w, q.h * 0.36), &ty(11.0, false, 0.7), Side::Left);
                    hits.push((r, Hit::Detail(Tab::Music)));
                }
                _ => {
                    let s = (q.h * 0.42).min(q.w);
                    p.art(m, area(q.x, q.y, s, s), rad, k);
                    p.text(&m.title, row(0.46, 0.59), &ty(13.0, true, 1.0), Side::Left);
                    p.text(&m.artist, row(0.58, 0.69), &ty(11.0, false, 0.7), Side::Left);
                    let line = if i.music.is_some() { row(0.7, 1.05) } else { row(1.0, 1.0) };
                    hits.push((area(r.x, r.y, r.w, line.y - 6.0 - r.y), Hit::Detail(Tab::Music)));
                    if i.music.is_some() {
                        p.fill(area(line.x, line.y + 1.0, line.w, 3.0), 1.5, k.fg, 0.2);
                        p.fill(area(line.x, line.y + 1.0, line.w * level.filter(|l| l.0 == Knob::Seek).map_or(crate::musica::part(m), |l| l.1), 3.0), 1.5, k.accent, 1.0);
                        if m.seek && m.len > 0.0 { hits.push((area(line.x, line.y - 6.0, line.w, 12.0), Hit::Slide(Knob::Seek, area(line.x, line.y, line.w, 3.0), false))); }
                        let play = ("\u{E769}", "\u{E768}");
                        let all = [("\u{E892}", Order::Prev), (if m.playing { play.0 } else { play.1 }, Order::Play), ("\u{E893}", Order::Next)];
                        // No bloco alto so cabe o tocar e pausar.
                        let slim = t.size == 3;
                        let bw = if slim { line.w } else { line.w / 3.0 };
                        for (n, (g, o)) in all.into_iter().enumerate().filter(|x| !slim || x.0 == 1) {
                            let b = area(line.x + if slim { 0.0 } else { n as f32 * bw }, line.y + 6.0, bw, line.h - 6.0);
                            p.symbol(g, b, if n == 1 { 20.0 } else { 15.0 } * u, k.fg, if v.cursor.is_some_and(|c| b.has(c)) { 1.0 } else { 0.8 });
                            hits.push((b, Hit::Order(o)));
                        }
                    }
                }
            }
        }
        Block::Volume | Block::Brilho => {
            let light = t.what == Block::Brilho;
            let (which, tab) = if light { (Knob::Light(i.light(v.mon).map_or(0, |l| l.mon)), Tab::Light) } else { (Knob::Volume, Tab::Volume) };
            let level = level.filter(|l| l.0 == which).map(|l| l.1);
            let mute = !light && i.mute && level.is_none();
            let now = level.unwrap_or(if light { i.light(v.mon).map_or(0.0, |l| l.value) } else { i.volume }).clamp(0.0, 1.0);
            let icon = if light { "\u{E706}" } else if mute || now <= 0.0 { "\u{E74F}" } else { "\u{E767}" };
            let Some((s, up)) = knob(r, t.size) else {
                p.symbol(icon, area(r.x, r.y + r.h * 0.1, r.w, r.h * 0.5), 24.0 * u, k.fg, 0.95);
                p.text(&pct(now), area(r.x, r.y + r.h * 0.62, r.w, r.h * 0.24), &ty(12.0, true, 0.85), Side::Center);
                hits.push((r, Hit::Twice(tab)));
                return;
            };
            // O bloco inteiro e a regua: enche a partir do icone.
            let full = if up { let l = r.h - s.h + s.h * now; area(r.x, r.y + r.h - l, r.w, l) } else { area(r.x, r.y, r.w - s.w + s.w * now, r.h) };
            p.fill(full, h.round.min(full.w.min(full.h) / 2.0).min(r.w.min(r.h) / 2.0), k.accent, if mute { 0.3 } else { 0.9 });
            let i = if up { area(r.x, s.y + s.h, r.w, r.h - s.h) } else { area(r.x, r.y, r.w - s.w, r.h) };
            p.symbol(icon, i, 20.0 * u, k.fg, 0.95);
            p.text(&if mute { tr("Sem som").into() } else { pct(now) }, if up { area(r.x, r.y + 8.0 * u, r.w, 22.0 * u) } else { area(s.x, s.y, s.w - 14.0 * u, s.h) }, &ty(if mute && up { 11.0 } else { 14.0 }, true, 1.0), if up { Side::Center } else { Side::Right });
            hits.push((i, Hit::Twice(tab)));
            hits.push((s, Hit::Slide(which, s, up)));
        }
        Block::Cpu => { ring(p, "CPU", i.cpu, &pct(i.cpu), ""); hits.push((r, Hit::Detail(Tab::System))); }
        Block::Gpu => { ring(p, "GPU", i.gpu, &pct(i.gpu), ""); hits.push((r, Hit::Detail(Tab::System))); }
        Block::Ram => { ring(p, "RAM", i.ram, &pct(i.ram), &format!("{:.1} / {:.0} GB", i.ram_gb.0, i.ram_gb.1)); hits.push((r, Hit::Detail(Tab::System))); }
        Block::Bateria => if let Some((b, plug)) = i.battery { ring(p, tr("Bateria"), b as f32 / 100.0, &format!("{b}%"), if plug { tr("Carregando") } else { "" }); },
        Block::Rede => {
            let one = |b: f64| if b >= 1e6 { format!("{:.1} MB", b / 1e6) } else { format!("{:.0} KB", b / 1e3) };
            let (d, up) = if matches!(t.size, 0 | 3) { (one(i.down), one(i.up)) } else { (dados::speed(i.down), dados::speed(i.up)) };
            let size = match t.size { 0 | 3 => 11.5, 1 => 13.0, _ => 17.0 };
            p.text(tr("Rede"), row(0.0, 0.32), &ty(if t.size == 0 { 10.5 } else { 13.0 }, true, 0.7), if t.size == 0 { Side::Center } else { Side::Left });
            for (n, s) in [format!("↓ {d}"), format!("↑ {up}")].iter().enumerate() { p.text(s, row(0.36 + n as f32 * 0.32, 0.68 + n as f32 * 0.32), &ty(size, true, 1.0), if t.size == 0 { Side::Center } else { Side::Left }); }
            hits.push((r, Hit::Detail(Tab::System)));
        }
        Block::Clima => {
            let (icon, temp, sky, place, range) = match &i.weather {
                Some(t) => { let (f, s) = dados::sky(t.code); (f, format!("{:.0}°", t.temp), tr(s), t.place.as_str(), t.days.first().map_or(String::new(), |d| format!("{:.0}° / {:.0}°", d.1, d.2))) }
                None => ("⛅", "--°".into(), if i.weather_note.is_empty() { tr("Buscando o clima") } else { tr(&i.weather_note) }, "", String::new()),
            };
            match t.size {
                0 => { p.text(icon, row(0.0, 0.58), &face(26.0), Side::Center); p.text(&temp, row(0.62, 1.0), &ty(16.0, true, 1.0), Side::Center); }
                1 => {
                    p.text(icon, area(r.x, r.y, r.h, r.h), &face(34.0), Side::Center);
                    let (x, w) = (r.x + r.h, r.w - r.h - 8.0);
                    p.text(&temp, area(x, r.y + r.h * 0.12, w, r.h * 0.42), &ty(24.0, true, 1.0), Side::Left);
                    p.text(if place.is_empty() { sky } else { place }, area(x, r.y + r.h * 0.54, w, r.h * 0.3), &ty(11.0, false, 0.75), Side::Left);
                }
                _ => {
                    p.text(icon, row(0.0, 0.36), &face(if t.size == 2 { 44.0 } else { 34.0 }), Side::Center);
                    p.text(&temp, row(0.36, 0.64), &ty(if t.size == 2 { 34.0 } else { 24.0 }, true, 1.0), Side::Center);
                    for (n, s) in [place, sky, &range].into_iter().enumerate() { p.text(s, row(0.64 + n as f32 * 0.13, 0.77 + n as f32 * 0.13), &ty(11.0, n == 0, 0.8), Side::Center); }
                }
            }
            hits.push((r, Hit::Detail(Tab::Weather)));
        }
        Block::Foco => {
            let small = matches!(t.size, 0 | 3);
            match v.focus.filter(|f| !f.done) {
                Some(f) => { let left = if f.paused { tr("Pausado") } else { tr("Foco") }; ring(p, left, f.part, &if small && f.left >= 3600 { format!("{}m", f.left / 60) } else { f.clock() }, ""); }
                None => match t.size {
                    0 => { p.symbol("\u{E916}", area(r.x, r.y + r.h * 0.1, r.w, r.h * 0.5), 24.0 * u, k.fg, 0.95); p.text(tr("Foco"), area(r.x, r.y + r.h * 0.62, r.w, r.h * 0.24), &ty(12.0, true, 0.85), Side::Center); }
                    1 => { p.symbol("\u{E916}", area(r.x, r.y, r.h, r.h), 26.0 * u, k.fg, 0.95); p.text(tr("Foco"), area(r.x + r.h - 8.0 * u, r.y, r.w - r.h, r.h), &ty(13.0, true, 0.95), Side::Left); }
                    _ => { p.symbol("\u{E916}", row(0.1, 0.65), 40.0 * u, k.fg, 0.95); p.text(tr("Foco"), row(0.68, 0.86), &ty(13.0, true, 0.9), Side::Center); }
                },
            }
            hits.push((r, Hit::Detail(Tab::Focus)));
        }
        Block::Conexoes | Block::Copias | Block::Avisos => {
            let clips = t.what == Block::Copias;
            let (icon, name, sub, tab) = if clips { ("\u{E77F}", tr("Cópias").to_string(), i.clips.as_ref().map_or(tr("Desligada").into(), |c| crate::copias::count(c.len())), Tab::Clips) }
                else if t.what == Block::Avisos { ("\u{E7E7}", tr("Avisos").to_string(), i.notices.as_ref().map_or(tr("Desligada").into(), |n| crate::avisos::count(n.len())), Tab::Notices) }
                else { let w = crate::conexoes::words(&i.links); (crate::conexoes::icon(&i.links), w.0, w.1, Tab::Links) };
            match t.size {
                0 => { p.symbol(icon, area(r.x, r.y + r.h * 0.1, r.w, r.h * 0.5), 24.0 * u, k.fg, 0.95); p.text(if t.what != Block::Conexoes { &name } else { tr("Rede") }, area(r.x + 4.0, r.y + r.h * 0.62, r.w - 8.0, r.h * 0.24), &ty(12.0, true, 0.85), Side::Center); }
                1 => {
                    p.symbol(icon, area(r.x, r.y, r.h, r.h), 26.0 * u, k.fg, 0.95);
                    let (x, w) = (r.x + r.h - 6.0 * u, r.w - r.h - 2.0 * u);
                    p.text(&name, area(x, r.y + r.h * 0.2, w, r.h * 0.32), &ty(13.0, true, 1.0), Side::Left);
                    p.text(&sub, area(x, r.y + r.h * 0.5, w, r.h * 0.28), &ty(11.0, false, 0.7), Side::Left);
                }
                _ => {
                    p.symbol(icon, row(0.08, 0.56), 40.0 * u, k.fg, 0.95);
                    let side = if p.width(&name, &k.font, 13.0 * u, true) > q.w { Side::Left } else { Side::Center };
                    p.text(&name, row(0.62, 0.78), &ty(13.0, true, 1.0), side);
                    let side = if p.width(&sub, &k.font, 11.0 * u, false) > q.w { Side::Left } else { Side::Center };
                    p.text(&sub, row(0.78, 0.92), &ty(11.0, false, 0.7), side);
                }
            }
            hits.push((r, Hit::Detail(tab)));
        }
        Block::Tarefas | Block::Desktop | Block::Painel | Block::Ajustes | Block::Captura => {
            let (icon, name, hit) = match t.what {
                Block::Tarefas => ("\u{E9D9}", tr("Tarefas"), Hit::Run("taskmgr.exe".into())),
                Block::Desktop => ("\u{E7F4}", tr("Área de trabalho"), Hit::Desktop),
                Block::Captura => ("\u{E7A8}", tr("Capturar"), Hit::Shot),
                Block::Painel => ("\u{E790}", tr("Painel"), Hit::Panel),
                _ => ("\u{E713}", tr("Ajustes"), Hit::Run(crate::menu::settings())),
            };
            match t.size {
                0 => p.symbol(icon, r, 26.0 * u, k.fg, 0.95),
                1 => { p.symbol(icon, area(r.x, r.y, r.h, r.h), 26.0 * u, k.fg, 0.95); let b = area(r.x + r.h - 8.0 * u, r.y, r.w - r.h, r.h); let two = p.width(name, &k.font, 13.0 * u, true) > b.w; let tall = 18.0 * u * if two { 2.0 } else { 1.0 }; p.write(name, area(b.x, b.y + (b.h - tall) / 2.0, b.w, tall + 4.0), &ty(13.0, true, 0.95), Side::Left, two); }
                _ => { p.symbol(icon, row(0.1, 0.65), 40.0 * u, k.fg, 0.95); p.write(name, row(0.68, 1.0), &ty(if t.size == 2 { 14.0 } else { 11.0 }, true, 0.9), Side::Center, true); }
            }
            hits.push((r, hit));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocos_cabem_sem_cruzar() {
        let i = Info { lights: vec![crate::brilho::Light { mon: 1, value: 0.5, soft: false }], ..Default::default() };
        let check = |h: &Hub, i: &Info| {
            let (p, (w, t)) = places(h, i);
            for (n, a) in p.iter().enumerate() {
                assert!(a.1.x >= 0.0 && a.1.x + a.1.w <= w && a.1.y + a.1.h <= t, "{a:?} {w} {t}");
                for (_, b) in &p[n + 1..] { assert!(a.1.x + a.1.w <= b.x || b.x + b.w <= a.1.x || a.1.y + a.1.h <= b.y || b.y + b.h <= a.1.y, "{a:?} {b:?}"); }
            }
            p.len()
        };
        let h = Hub::default();
        assert_eq!(check(&h, &i), h.tiles.len() - 1, "sem bateria");
        // De fabrica nao sobra buraco.
        let (p, (w, t)) = places(&h, &i);
        let (step, edge) = (h.cell + h.gap, h.gap.max(8.0) + 4.0);
        let cells: usize = p.iter().map(|x| { let s = span(h.tiles[x.0].size); s.0 * s.1 }).sum();
        assert_eq!(cells, (((w - 2.0 * edge + h.gap) / step).round() * ((t - 2.0 * edge + h.gap) / step).round()) as usize);
        for cols in 3..=6 { for size in 0..4 { check(&Hub { cols, tiles: BLOCKS.iter().enumerate().map(|(n, b)| Tile { what: b.0, size: (n as u8 + size) % 4 }).collect(), ..Default::default() }, &Info { battery: Some((50, true)), ..Default::default() }); } }
        assert_eq!(check(&Hub { tiles: vec![], ..Default::default() }, &i), 0);
    }
    #[test]
    fn a_regua_vai_de_ponta_a_ponta() {
        for (size, a, b) in [(3u8, (20.0, 9999.0), (20.0, -9.0)), (1, (-9.0, 20.0), (9999.0, 20.0))] {
            let (s, up) = knob(area(10.0, 10.0, 78.0, 78.0), size).unwrap();
            assert_eq!((crate::desenho::slide_value(s, up, a), crate::desenho::slide_value(s, up, b)), (0.0, 1.0));
        }
        assert!(knob(area(0.0, 0.0, 78.0, 78.0), 0).is_none());
        assert!(places(&Hub { tiles: vec![Tile { what: Block::Brilho, size: 3 }], ..Default::default() }, &Info::default()).0.is_empty(), "nenhum monitor lido");
    }
    /// Blocos de tamanhos misturados: com o mouse parado em qualquer ponto, o bloco na mao escolhe um lugar e fica nele.
    #[test]
    fn parado_em_cima_de_outros_nao_fica_trocando() {
        let i = Info { battery: Some((50, true)), lights: vec![crate::brilho::Light { mon: 1, value: 0.5, soft: false }], ..Default::default() };
        let mixed = Hub { cols: 5, cell: 56.0, gap: 5.5, tiles: BLOCKS.iter().enumerate().map(|(n, b)| Tile { what: b.0, size: [2, 2, 0, 0, 3, 3, 1][n % 7] }).collect(), ..Default::default() };
        for h in [Hub::default(), mixed] {
            let (spots, (w, tall)) = places(&h, &i);
            for below in [false, true] {
                for (n, r) in &spots {
                    // Sem sair do lugar, nada muda.
                    let home = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                    assert_eq!(aim(&h, *n, *n, &i, |t| (home.0, if below { t - (tall - home.1) } else { home.1 })), *n);
                    for x in (0..w as i32).step_by(23) { for y in (0..tall as i32).step_by(23) {
                        let mid = |t: f32| (x as f32, if below { t - (tall - y as f32) } else { y as f32 });
                        let a = aim(&h, *n, *n, &i, mid);
                        assert!(a < h.tiles.len());
                        assert_eq!(aim(&h, *n, a, &i, mid), a, "{n} em {x},{y}");
                    } }
                }
            }
        }
        // Blocos iguais: cada um chega ao lugar exato de qualquer outro.
        let even = Hub { tiles: BLOCKS[..11].iter().map(|b| Tile { what: b.0, size: 0 }).collect(), ..Default::default() };
        let spots = places(&even, &i).0;
        for n in 0..11 { for (to, r) in &spots { assert_eq!(aim(&even, n, n, &i, |_| (r.x + r.w / 2.0, r.y + r.h / 2.0)), *to); } }
    }
    #[test]
    fn arrastar_troca_a_ordem_e_desliza() {
        let i = Info::default();
        let mut h = Hub { tiles: [Block::Cpu, Block::Gpu, Block::Ram].map(|what| Tile { what, size: 0 }).to_vec(), ..Default::default() };
        let old = places(&h, &i).0;
        let mut now = Vec::new();
        glide(&mut now, &h, &old, 0.2);
        assert_eq!(now.iter().map(|x| x.1).collect::<Vec<_>>(), old.iter().map(|x| x.1).collect::<Vec<_>>(), "nasce no lugar");
        shift(&mut h.tiles, 0, 2);
        assert_eq!(h.tiles.iter().map(|t| t.what).collect::<Vec<_>>(), [Block::Gpu, Block::Ram, Block::Cpu]);
        let goal = places(&h, &i).0;
        glide(&mut now, &h, &goal, 0.2);
        assert!(now[2].1.x > old[0].1.x && now[2].1.x < goal[2].1.x, "no caminho");
        for _ in 0..60 { glide(&mut now, &h, &goal, 0.2); }
        assert_eq!(now.iter().map(|x| x.1).collect::<Vec<_>>(), goal.iter().map(|x| x.1).collect::<Vec<_>>());
        shift(&mut h.tiles, 1, 9);
        assert_eq!(h.tiles.len(), 3, "fora da lista nao muda nada");
    }
}
