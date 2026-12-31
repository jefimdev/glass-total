//! A primeira abertura: idioma, tema, barra e extras, com a previa mudando na hora. Nada e gravado nem ligado antes do fim.
use super::*;
use crate::pincel as px;
use eframe::egui::{CursorIcon, Id, Mesh, Response, Shape};

pub struct Tour {
    /** a instalacao e nova; senao, a pessoa pediu para ver de novo */ first: bool,
    pub step: usize, pub lang: Lang, /** o idioma de antes, para quem fecha sem mudar */ was: Lang,
    /** vazio: fica o visual que ja esta em uso */ pub theme: Option<&'static str>,
    /** posicao em BARS, e a de antes */ pub bar: usize, bar_was: usize,
    /** widgets, bordas e fundo vivo */ pub extra: [bool; 3],
}
const BARS: [(&str, &str, px::Lay); 4] = [("Embaixo, inteira", "De ponta a ponta", px::Lay::Bottom), ("Embaixo, ilha", "Só do tamanho dos ícones", px::Lay::Isle), ("Em cima", "Encostada no alto da tela", px::Lay::Top), ("Manter a do WinRust", "Use só o resto do app", px::Lay::None)];
impl Tour {
    pub fn new(c: &Config, first: bool) -> Tour {
        let bar = if first { 0 } else { BARS.iter().position(|b| b.2 == painel::lay(&c.desk.bar)).unwrap_or(3) };
        Tour { first, step: 0, lang: c.lang, was: c.lang, theme: first.then_some("Boreal"), bar, bar_was: bar, extra: if first { [true, true, false] } else { [c.desk.pieces_on, c.layer.on, c.desk.wall.on] } }
    }
    /// Os ajustes com o que foi escolhido aqui. O que a pessoa nao mudou continua como estava.
    pub fn done(&self, p: &Paths, c: &Config) -> Res<Config> {
        let mut c = Config { lang: self.lang, ..c.clone() };
        if let Some(n) = self.theme { let t = c.terminal.clone(); tema::wear(p, n, &mut c)?; c.terminal = t; }
        if self.first || self.bar != self.bar_was {
            let b = &mut c.desk.bar;
            b.on = self.bar < 3;
            match self.bar { 0 => (b.top, b.width) = (false, 100), 1 => (b.top, b.width) = (false, 0), 2 => (b.top, b.width) = (true, 100), _ => {} }
        }
        [c.desk.pieces_on, c.layer.on, c.desk.wall.on] = self.extra;
        Ok(c)
    }
}
/// Um cartao de escolher um entre varios.
fn choice(ui: &Ui, r: Rect, id: Id, on: bool, tick: egui::Pos2) -> Response {
    let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    px::card(ui.painter(), r, if on { 1.0 } else { 0.0 }, resp.hovered() || resp.has_focus());
    if on { ui.painter().rect_stroke(r, 14.0, Stroke::new(2.0_f32, px::OWN), egui::StrokeKind::Inside); check(ui, tick); }
    resp
}
fn check(ui: &Ui, c: egui::Pos2) { ui.painter().circle_filled(c, 10.0, px::OWN); px::glyph(ui.painter(), "certo", Rect::from_center_size(c, egui::vec2(12.0, 12.0)), Color32::WHITE); }

impl App {
    pub fn guide(&mut self, ctx: &egui::Context) {
        let Some(mut g) = self.fresh.tour.take() else { return };
        // 1: usar o que foi escolhido; 2: sair sem escolher.
        let mut end = 0;
        egui::CentralPanel::default().frame(Frame::new().fill(px::BG)).show(ctx, |ui| end = self.guide_ui(ui, &mut g));
        match end {
            1 => {
                let r = g.done(&self.paths, &self.cfg).and_then(|c| { if !g.first { tema::keep(&self.paths, &self.cfg)?; } Ok(c) });
                match r { Ok(c) => { self.cfg = c; self.save_layer(); self.page = Page::Home; if self.note.0 { self.note = (true, tr("Pronto. Mude o que quiser quando quiser.").into()); } } Err(e) => { self.note = (false, e); self.fresh.tour = Some(g); } }
            }
            2 => { if g.first { self.cfg.lang = g.lang; } else { self.cfg.lang = g.was; idioma::set(g.was); } self.save_layer(); }
            _ => self.fresh.tour = Some(g),
        }
        if end > 0 { self.spoke_samples(); }
    }
    fn spoke_samples(&mut self) { let n = std::mem::take(&mut self.note); self.spoke(); self.note = n; }
    fn guide_ui(&mut self, ui: &mut Ui, g: &mut Tour) -> u8 {
        let full = ui.max_rect();
        let (w, cx, t) = (full.width(), full.center().x, self.t0.elapsed().as_secs_f32());
        let edge = (w * 0.041).max(24.0);
        // O desenho ocupa o que sobra dos cartoes.
        let hero = Rect::from_min_size(full.min, egui::vec2(w, if g.step == 0 { full.height() - 340.0 } else { full.height() - 410.0 }));
        let q = g.theme.and_then(tema::ready).unwrap_or_else(|| painel::paint(&self.cfg));
        let now = painel::today();
        let s = (hero.height() / 254.0).min(w / 754.0);
        let lay = BARS[g.bar].2;
        let o = if g.step == 0 { px::Scene { lay: px::Lay::None, widgets: false, layer: false, wall: true, window: false, now: ("", ""), song: "" } } else { px::Scene { lay, widgets: g.extra[0], layer: g.extra[1], wall: g.extra[2], window: true, now: (&now.0, &now.1), song: tr("Luz da manhã") } };
        px::scene(ui, hero, &q, t + 3.0, s, &o, 0.0, px::BG);
        if g.step > 0 && lay == px::Lay::None { painel::plain_bar(ui.painter(), hero, s, 0); }
        // O desenho some aos poucos no painel.
        let up = if g.step == 0 { 150.0 } else { 26.0 };
        let mut m = Mesh::default();
        for (y, c) in [(hero.bottom() - up, px::a(px::BG, 0.0)), (hero.bottom() + 1.0, px::BG)] { m.colored_vertex(egui::pos2(full.left(), y), c); m.colored_vertex(egui::pos2(full.right(), y), c); }
        m.add_triangle(0, 1, 2); m.add_triangle(2, 1, 3);
        if g.step == 0 || lay == px::Lay::Top || lay == px::Lay::None { ui.painter().add(Shape::mesh(m)); }

        let top = hero.bottom();
        let title = |ui: &Ui, a: &str, b: &str| { ui.painter().text(egui::pos2(cx, top + 32.0), Align2::CENTER_CENTER, a, px::bold(26.0), px::INK); ui.painter().text(egui::pos2(cx, top + 61.0), Align2::CENTER_CENTER, b, px::font(14.0), px::SOFT); };
        match g.step {
            0 => {
                let c = egui::pos2(cx, hero.top() + hero.height() * 0.52);
                px::halo(&ui.painter_at(hero), c, egui::vec2(260.0, 200.0), px::a(Color32::from_rgb(190, 110, 255), 0.45));
                px::logo(ui, Rect::from_center_size(c, egui::vec2(144.0, 144.0)));
                title(ui, tr("Boas-vindas ao Glass Total"), tr("Vamos deixar a tela com a sua cara. Leva um minuto, e nada muda até você terminar."));
                ui.painter().text(egui::pos2(cx, top + 108.0), Align2::CENTER_CENTER, tr("Em que idioma?"), px::bold(14.5), px::INK);
                for (i, (l, a, b)) in [(Lang::Auto, tr("Igual ao Windows"), tr("Segue o idioma do PC")), (Lang::Pt, "Português", "Brasil"), (Lang::En, "English", "United States")].into_iter().enumerate() {
                    let r = Rect::from_min_size(egui::pos2(cx - 339.0 + i as f32 * 230.0, top + 130.0), egui::vec2(218.0, 78.0));
                    let resp = choice(ui, r, Id::new(("idioma", i)), g.lang == l, r.right_top() + egui::vec2(-16.0, 16.0));
                    ui.painter().text(r.min + egui::vec2(18.0, 30.0), Align2::LEFT_CENTER, a, px::bold(15.0), px::INK);
                    ui.painter().text(r.min + egui::vec2(18.0, 53.0), Align2::LEFT_CENTER, b, px::font(12.5), px::SOFT);
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, g.lang == l, a));
                    if resp.clicked() { g.lang = l; idioma::set(l); }
                }
            }
            1 => {
                title(ui, tr("Escolha um tema"), tr("Clique e veja na hora ali em cima. Depois você muda cada cor, se quiser."));
                let cw = (w - 2.0 * edge - 48.0) / 5.0;
                for (i, (n, _)) in tema::READY.into_iter().enumerate() {
                    let r = Rect::from_min_size(egui::pos2(full.left() + edge + (i % 5) as f32 * (cw + 12.0), top + 90.0 + (i / 5) as f32 * 122.0), egui::vec2(cw, 92.0));
                    let resp = ui.interact(r.with_max_y(r.bottom() + 24.0), Id::new(("tema", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    let on = g.theme == Some(n);
                    painel::mini(ui, r, tr(n), &tema::ready(n).unwrap(), on, resp.hovered() || resp.has_focus());
                    if on { check(ui, r.right_top() + egui::vec2(-14.0, 14.0)); }
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, tr(n)));
                    if resp.clicked() { g.theme = Some(n); }
                }
            }
            2 => {
                title(ui, tr("Onde fica a sua barra?"), tr("A do WinRust volta quando você quiser."));
                let cw = (w - 2.0 * edge - 36.0) / 4.0;
                for (i, (n, d, lay)) in BARS.into_iter().enumerate() {
                    let r = Rect::from_min_size(egui::pos2(full.left() + edge + i as f32 * (cw + 12.0), top + 98.0), egui::vec2(cw, 190.0));
                    let on = g.bar == i;
                    let resp = choice(ui, r, Id::new(("barra", i)), on, r.right_bottom() + egui::vec2(-20.0, -46.0));
                    let b = Rect::from_min_size(r.min + egui::vec2(12.0, 12.0), egui::vec2(cw - 24.0, 112.0));
                    let s = b.width() / 354.0;
                    px::scene(ui, b, &q, t, s, &px::Scene { lay, widgets: false, layer: g.extra[1], wall: true, window: false, now: (&now.0, &now.1), song: "" }, 10.0, if on { px::mix(px::CARD, px::OWN, 0.16) } else { px::CARD });
                    if lay == px::Lay::None { painel::plain_bar(ui.painter(), b, s, 9); }
                    px::cut(ui.painter(), r.min + egui::vec2(14.0, 144.0), tr(n), px::bold(14.0), px::INK, cw - 48.0);
                    px::cut(ui.painter(), r.min + egui::vec2(14.0, 166.0), tr(d), px::font(12.0), px::SOFT, cw - 24.0);
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, tr(n)));
                    if resp.clicked() { g.bar = i; }
                }
            }
            _ => {
                title(ui, tr("Quase pronto"), tr("Ligue agora o que quiser. Tudo isso fica na tela Início."));
                for (i, (icon, n, d, c)) in [("widgets", "Widgets", "Relógio, música e uso do PC na área de trabalho", (0xFFBE62, 0xF07E2A)), ("borda", "Bordas vivas", "Um fio de luz em volta da janela em uso", (0xFF86D2, 0xB046E6)), ("fundo", "Fundo vivo", "O papel de parede se mexe nas cores do tema", (0x55DFA4, 0x169C6E))].into_iter().enumerate() {
                    let r = Rect::from_min_size(egui::pos2(cx - 290.0, top + 94.0 + i as f32 * 74.0), egui::vec2(580.0, 64.0));
                    // Aqui o cartao inteiro liga e desliga.
                    if painel::chip(ui, r, Some((icon, c)), tr(n), tr(d), &mut g.extra[i]).clicked() { g.extra[i] = !g.extra[i]; }
                }
            }
        }

        let foot = full.bottom() - 40.0;
        let mut x = cx - 33.0;
        for i in 0..4 { let l = if i == g.step { 22.0 } else { 7.0 }; ui.painter().rect_filled(Rect::from_min_size(egui::pos2(x, foot - 3.5), egui::vec2(l, 7.0)), 3.5, if i == g.step { px::OWN } else { Color32::from_rgb(70, 65, 95) }); x += l + 8.0; }
        let mut end = 0;
        if g.step > 0 { if px::button(ui, Rect::from_min_size(egui::pos2(full.left() + edge, foot - 20.0), egui::vec2(110.0, 40.0)), tr("Voltar"), false).clicked() { g.step -= 1; } }
        else {
            let t = if g.first { tr("Pular e usar o padrão") } else { tr("Fechar sem mudar nada") };
            let k = ui.painter().layout_no_wrap(t.into(), px::font(13.0), Color32::PLACEHOLDER);
            let b = Rect::from_min_size(egui::pos2(full.left() + edge, foot - k.size().y / 2.0), k.size());
            let resp = ui.interact(b.expand(8.0), Id::new("pular"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().galley(b.min, k, if resp.hovered() || resp.has_focus() { px::INK } else { px::SOFT });
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t));
            if resp.clicked() { end = 2; }
        }
        let next = Rect::from_min_size(egui::pos2(full.right() - edge - 170.0, foot - 20.0), egui::vec2(170.0, 40.0));
        if px::button(ui, next, tr(["Começar", "Continuar", "Continuar", "Usar assim"][g.step]), true).clicked() { if g.step == 3 { end = 1; } else { g.step += 1; } }
        end
    }
}
