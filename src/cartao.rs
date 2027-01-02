//! O cartao do botao direito em um app da barra: o nome, as janelas abertas e o que da para fazer com ele.
use crate::{config::Skin, desenho::{area, App, Area, Hit, Hits, Pen, Side, Type, View}, idioma::{tr, with}, previa::Win};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Do { Open, /** fixa ou desafixa */ Pin, Left, Right, /** fecha todas as janelas */ Close }
#[derive(Clone, PartialEq, Debug, Hash)]
pub struct Card { pub app: App, /** o nome que a pessoa conhece */ pub name: String, pub wins: Vec<Win>, /** a janela em uso */ pub front: isize, /** o lugar entre os fixados, e quantos sao */ pub at: Option<(usize, usize)>, /** a primeira janela que aparece, com a lista rolada */ pub from: usize }

pub const WIDE: f32 = 290.0;
/// Com mais janelas do que isto, a lista rola.
pub const MOST: usize = 8;
const PAD: f32 = 8.0;
const HEAD: f32 = 52.0;
const ROW: f32 = 36.0;
const GAP: f32 = 13.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Line { Head, Window(usize), Rule, Act(Do), /** as duas setas */ Move }
impl Card {
    /// Linha por linha, e a altura total.
    fn lines(&self) -> (Vec<(Area, Line)>, f32) {
        let mut all = vec![Line::Head];
        all.extend((self.from..self.wins.len()).take(MOST).map(Line::Window));
        all.extend([Line::Rule, Line::Act(Do::Open), Line::Act(Do::Pin)]);
        // Com um fixado so, nao ha para onde mover.
        if self.at.is_some_and(|a| a.1 > 1) { all.push(Line::Move); }
        if !self.wins.is_empty() { all.extend([Line::Rule, Line::Act(Do::Close)]); }
        let mut y = PAD;
        let v = all.into_iter().map(|l| { let h = match l { Line::Head => HEAD, Line::Rule => GAP, _ => ROW }; y += h; (area(PAD, y - h, WIDE - 2.0 * PAD, h), l) }).collect();
        (v, y + PAD)
    }
    pub fn size(&self) -> (f32, f32) { (WIDE, self.lines().1) }
    pub fn scroll(&mut self, by: i32) { self.from = (self.from as i32 + by).clamp(0, self.wins.len().saturating_sub(MOST) as i32) as usize; }
}

pub fn draw(p: &mut Pen, c: &Card, k: &Skin, v: &View) -> Hits {
    let (lines, tall) = c.lines();
    let over = |r: Area| v.cursor.is_some_and(|q| r.has(q));
    let ty = |size: f32, bold: bool, color, alpha: f32| Type { font: &k.font, size, bold, color, alpha };
    // Vermelho que se le no vidro claro e no escuro.
    let red = if k.fg.iter().map(|x| *x as u32).sum::<u32>() > 380 { [255, 143, 160] } else { [176, 24, 40] };
    p.glass_over(area(0.0, 0.0, WIDE, tall), k);
    let mut hits = Vec::new();
    for (r, l) in lines {
        match l {
            Line::Head => {
                p.app_icon(&c.app, area(r.x + 8.0, r.y + 7.0, 32.0, 32.0), k.accent);
                let text = area(r.x + 52.0, r.y + 4.0, r.w - 60.0, 20.0);
                p.text(&c.name, text, &ty(14.0, true, k.fg, 1.0), Side::Left);
                let say = match c.wins.len() { 0 => tr("Nenhuma janela aberta").into(), 1 => tr("1 janela aberta").into(), n => with("{} janelas abertas", &n.to_string()) };
                p.text(&say, area(text.x, r.y + 23.0, text.w, 18.0), &ty(12.0, false, k.fg, 0.65), Side::Left);
            }
            Line::Window(n) => {
                let w = &c.wins[n];
                if over(r) { p.fill(r, 10.0, k.fg, 0.14); }
                if w.h == c.front { p.fill(area(r.x + 3.0, r.y + 10.0, 3.0, r.h - 20.0), 1.5, k.accent, 1.0); }
                let x = area(r.x + r.w - 32.0, r.y + 5.0, 26.0, r.h - 10.0);
                if over(x) { p.fill(x, 7.0, [196, 43, 28], 1.0); }
                p.symbol("\u{E8BB}", x, 9.0, if over(x) { [255; 3] } else { k.fg }, if over(r) { 1.0 } else { 0.6 });
                let name = if w.title.trim().is_empty() { &c.name } else { &w.title };
                p.text(name, area(r.x + 12.0, r.y, x.x - r.x - 16.0, r.h), &ty(13.0, false, k.fg, if w.min { 0.65 } else { 1.0 }), Side::Left);
                // O X vem antes: ele fica por cima da linha.
                hits.extend([(x, Hit::Shut(w.h)), (r, Hit::Window(w.h))]);
            }
            Line::Rule => p.fill(area(r.x + 10.0, r.y + r.h / 2.0, r.w - 20.0, 1.0), 0.0, k.fg, 0.14),
            Line::Move => {
                p.symbol("\u{E8AB}", area(r.x + 8.0, r.y, 24.0, r.h), 14.0, k.fg, 0.9);
                p.text(tr("Mover"), area(r.x + 42.0, r.y, r.w - 130.0, r.h), &ty(13.0, false, k.fg, 1.0), Side::Left);
                let (at, all) = c.at.unwrap_or_default();
                for (i, (what, icon, ok)) in [(Do::Left, "\u{E76B}", at > 0), (Do::Right, "\u{E76C}", at + 1 < all)].into_iter().enumerate() {
                    let b = area(r.x + r.w - 82.0 + i as f32 * 40.0, r.y + 4.0, 34.0, r.h - 8.0);
                    p.fill(b, 8.0, k.fg, if !ok { 0.04 } else if over(b) { 0.24 } else { 0.1 });
                    p.symbol(icon, b, 11.0, k.fg, if ok { 1.0 } else { 0.3 });
                    if ok { hits.push((b, Hit::Card(what))); }
                }
            }
            Line::Act(what) => {
                let (icon, say, ink) = match what {
                    Do::Open => ("\u{E710}", if c.wins.is_empty() { tr("Abrir") } else { tr("Abrir nova janela") }, k.fg),
                    Do::Pin if c.app.pinned => ("\u{E77A}", tr("Desafixar"), k.fg),
                    Do::Pin => ("\u{E718}", tr("Fixar na barra"), k.fg),
                    _ => ("\u{E711}", if c.wins.len() > 1 { tr("Fechar todas") } else { tr("Fechar") }, red),
                };
                if over(r) { p.fill(r, 10.0, k.fg, 0.14); }
                p.symbol(icon, area(r.x + 8.0, r.y, 24.0, r.h), 14.0, ink, 0.9);
                p.text(say, area(r.x + 42.0, r.y, r.w - 50.0, r.h), &ty(13.0, false, ink, 1.0), Side::Left);
                hits.push((r, Hit::Card(what)));
            }
        }
    }
    hits
}

/// Um cartao de exemplo, com `n` janelas.
#[cfg(test)]
pub fn sample(app: App, n: usize) -> Card {
    let wins: Vec<Win> = (0..n).map(|i| Win { h: i as isize + 1, title: format!("Receitas de bolo de cenoura com cobertura {}", i + 1), min: i == 1 }).collect();
    let at = app.pinned.then_some((1, 4));
    Card { name: "Navegador".into(), app, wins, front: 1, at, from: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn acts(c: &Card) -> Vec<Line> { c.lines().0.into_iter().map(|l| l.1).filter(|l| !matches!(l, Line::Head | Line::Rule | Line::Window(_))).collect() }
    #[test]
    fn so_aparece_o_que_da_para_fazer() {
        let app = |pinned| App { pinned, ..Default::default() };
        assert_eq!(acts(&sample(app(false), 2)), [Line::Act(Do::Open), Line::Act(Do::Pin), Line::Act(Do::Close)], "sem fixar, nao ha ordem");
        assert_eq!(acts(&sample(app(true), 0)), [Line::Act(Do::Open), Line::Act(Do::Pin), Line::Move], "fechado, nao ha o que fechar");
        let one = Card { at: Some((0, 1)), ..sample(app(true), 0) };
        assert!(!acts(&one).contains(&Line::Move), "sozinho, nao ha para onde mover");
    }
    #[test]
    fn a_lista_longa_rola_ate_a_ultima() {
        let mut c = sample(App::default(), 11);
        let seen = |c: &Card| c.lines().0.iter().filter_map(|l| if let Line::Window(n) = l.1 { Some(n) } else { None }).collect::<Vec<_>>();
        let tall = c.size().1;
        assert_eq!(seen(&c), (0..MOST).collect::<Vec<_>>());
        c.scroll(99);
        assert_eq!((seen(&c), c.size().1), ((3..11).collect(), tall), "a altura nao muda ao rolar");
        c.wins.truncate(2);
        c.scroll(0);
        assert_eq!(seen(&c), [0, 1], "fechando janelas, a lista volta ao comeco");
    }
}
