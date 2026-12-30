//! A aba Galeria da pagina de temas: os temas de outras pessoas que vieram no app, e o envio do seu.
use super::*;
use crate::{galeria::{self, Item}, tema::Theme};

type Answer = Arc<Mutex<Option<Res<()>>>>;
pub struct Shelf { /** 0: prontos, 1: meus, 2: galeria */ pub tab: u8, pub items: &'static [Item], find: String, /** 0: todos, 1: claros, 2: escuros */ tone: u8, /** quais ja estao em "Meus temas", e com que nome; vazio: olhar de novo */ pub have: Option<Vec<Option<String>>>,
    /** a janela de enviar */ open: bool, title: String, nick: String, wait: Option<Answer>, why: String }
impl Shelf { pub fn new() -> Shelf { Shelf { tab: 0, items: galeria::list(), find: String::new(), tone: 0, have: None, open: false, title: String::new(), nick: String::new(), wait: None, why: String::new() } }
    #[cfg(test)]
    pub fn fill(&mut self, title: &str, nick: &str) { (self.title, self.nick) = (title.into(), nick.into()); }
    /// Cada aba, e por fim a janela de enviar.
    #[cfg(test)]
    pub fn show(&mut self, n: u8) { (self.tab, self.open) = (n.min(2), n == 3); }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb { std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t.clamp(0.0, 1.0)) as u8) }
/// Um retangulo de cantos redondos com as cores que `f` der; `x` e `y` vao de 0 a 1.
fn blend(p: &egui::Painter, r: Rect, round: f32, f: impl Fn(f32, f32) -> Color32) {
    let round = round.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut xs: Vec<f32> = (0..=8).map(|i| round * (1.0 - (i as f32 / 8.0 * std::f32::consts::FRAC_PI_2).cos())).collect();
    xs.extend((1..24).map(|i| round + (r.width() - 2.0 * round) * i as f32 / 24.0));
    xs.extend((0..=8).rev().map(|i| r.width() - round * (1.0 - (i as f32 / 8.0 * std::f32::consts::FRAC_PI_2).cos())));
    let mut m = egui::Mesh::default();
    for (i, x) in xs.iter().enumerate() {
        let d = (round - x.min(r.width() - x)).max(0.0);
        let cut = round - (round * round - d * d).max(0.0).sqrt();
        for y in [cut, r.height() - cut] { m.colored_vertex(r.min + egui::vec2(*x, y), f(x / r.width(), y / r.height())); }
        if i > 0 { let n = i as u32 * 2; m.add_triangle(n - 2, n - 1, n); m.add_triangle(n - 1, n, n + 1); }
    }
    p.add(m);
}
/// Uma area de trabalho pequena vestida com o tema: a barra e um widget.
fn scene(p: &egui::Painter, r: Rect, t: &Theme) {
    let k = &t.bar;
    let c = k.style.colors;
    blend(p, r, 10.0, |x, y| col(mix(mix(mix(k.bg, c[1], 0.35), mix(k.bg, c[0], 0.75), x), mix(k.bg, c[2], 0.85), (x + y) / 2.0)));
    let glass = |r: Rect, k: &Skin, round: f32| {
        let c = k.style.colors;
        blend(p, r.expand(1.5), round + 1.5, |x, _| { let x = x * 3.0; let i = (x as usize).min(2); col(mix(c[i], c[i + 1], x - i as f32)) });
        p.rect_filled(r, round, col(k.bg));
    };
    let bar = Rect::from_min_size(r.min + egui::vec2(9.0, 9.0), egui::vec2(r.width() - 18.0, 22.0));
    glass(bar, k, k.radius.min(8.0));
    let dot = |x: f32, c: Color32| { p.rect_filled(Rect::from_center_size(egui::pos2(x, bar.center().y), egui::vec2(10.0, 10.0)), 3.0, c); };
    dot(bar.left() + 13.0, col(k.accent));
    for (i, x) in [-15.0, 0.0, 15.0].into_iter().enumerate() { dot(bar.center().x + x, if i == 0 { col(k.accent) } else { fade(k.fg, 35) }); }
    p.text(bar.right_center() - egui::vec2(9.0, 0.0), Align2::RIGHT_CENTER, "14:32", FontId::proportional(10.0), col(k.fg));
    let k = t.pieces.first().map_or(&t.piece, |x| &x.1);
    let w = Rect::from_min_max(egui::pos2(bar.left(), bar.bottom() + 9.0), egui::pos2(bar.left() + 90.0, r.bottom() - 9.0));
    glass(w, k, k.radius.min(10.0));
    p.text(w.left_center() + egui::vec2(10.0, -7.0), Align2::LEFT_CENTER, "14:32", FontId::proportional(17.0), col(k.fg));
    p.rect_filled(Rect::from_min_size(w.left_center() + egui::vec2(10.0, 7.0), egui::vec2(52.0, 4.0)), 2.0, col(k.accent));
}
/// A dica de um campo vazio, mais apagada que um texto digitado.
pub fn hint(t: &str) -> RichText { RichText::new(t).color(Color32::from_rgb(150, 145, 170)) }
fn main_button(t: &str) -> egui::Button<'_> { egui::Button::new(RichText::new(t).color(Color32::WHITE)).fill(col(OWN)) }

impl App {
    /// As abas da pagina de temas, e o botao de enviar.
    pub fn theme_tabs(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (i, n) in [tr("Prontos"), tr("Meus temas"), tr("Galeria")].into_iter().enumerate() {
                let on = self.shelf.tab == i as u8;
                if ui.add(egui::Button::new(n).fill(if on { fade(OWN, 45) } else { Color32::from_white_alpha(14) }).stroke(if on { Stroke::new(1.0_f32, col(OWN)) } else { Stroke::NONE })).clicked() { self.shelf.tab = i as u8; self.shelf.have = None; }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.add(main_button(tr("Enviar o meu tema…"))).clicked() {
                (self.shelf.open, self.shelf.title, self.shelf.why) = (true, self.name.trim().to_string(), String::new());
            });
        });
        self.send_window(ui.ctx());
    }
    pub fn gallery(&mut self, ui: &mut Ui) {
        let items = self.shelf.items;
        if items.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(tr("A galeria vai começar com os temas de quem usa o app")).size(18.0).strong());
                ui.label(tr("Envie o seu: se for aceito, ele chega para todos em uma próxima atualização."));
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.shelf.find).hint_text(hint(tr("Buscar tema ou autor"))).margin(Margin::symmetric(10, 6)).desired_width(210.0));
            for (i, n) in [tr("Todos"), tr("Claros"), tr("Escuros")].into_iter().enumerate() { ui.selectable_value(&mut self.shelf.tone, i as u8, n); }
        });
        ui.add_space(4.0);
        // Ler os temas do disco so quando algo mudou.
        if self.shelf.have.is_none() {
            let mine: Vec<(String, Theme)> = tema::list(&self.paths).into_iter().filter_map(|n| { let t = tema::load(&self.paths, &n).ok()?; Some((n, t)) }).collect();
            self.shelf.have = Some(items.iter().map(|i| mine.iter().find(|m| m.1 == i.theme).map(|m| m.0.clone())).collect());
        }
        let have = self.shelf.have.clone().unwrap_or_default();
        let find = crate::menu::plain(&self.shelf.find);
        let light = |c: Rgb| c[0] as u32 * 3 + c[1] as u32 * 6 + c[2] as u32 > 1275;
        let show: Vec<usize> = (0..items.len()).filter(|i| { let t = &items[*i]; (find.is_empty() || crate::menu::plain(&format!("{} {}", t.name, t.author)).contains(&find)) && match self.shelf.tone { 1 => light(t.theme.bar.bg), 2 => !light(t.theme.bar.bg), _ => true } }).collect();
        if show.is_empty() { ui.weak(tr("Nenhum tema com essa busca.")); }
        let mut act = None;
        let cols = ((ui.available_width() + 12.0) / 232.0).floor().clamp(1.0, 6.0) as usize;
        let w = ((ui.available_width() - 12.0 * (cols - 1) as f32) / cols as f32).floor();
        for row in show.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for i in row {
                    let (t, mine) = (&items[*i], have.get(*i).is_some_and(Option::is_some));
                    ui.allocate_ui_with_layout(egui::vec2(w, 200.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        Frame::new().fill(Color32::from_white_alpha(9)).stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(30))).corner_radius(13.0).inner_margin(Margin::same(6)).show(ui, |ui| {
                            ui.set_width(w - 14.0);
                            ui.spacing_mut().item_spacing.y = 3.0;
                            let (r, _) = ui.allocate_exact_size(egui::vec2(w - 14.0, 98.0), Sense::hover());
                            scene(ui.painter(), r, &t.theme);
                            Frame::new().inner_margin(Margin::symmetric(6, 5)).show(ui, |ui| {
                                ui.add(egui::Label::new(RichText::new(&t.name).size(15.0).strong()).truncate());
                                ui.add(egui::Label::new(RichText::new(with("por {}", &t.author)).color(Color32::from_rgb(179, 174, 198))).truncate());
                                ui.add_space(3.0);
                                let b = if mine { egui::Button::new(tr("✔ Instalado")).fill(Color32::from_rgb(23, 61, 44)) } else { egui::Button::new(tr("Instalar e usar")) };
                                if ui.push_id(*i, |ui| ui.add(b)).inner.on_hover_text(if mine { tr("Clique para usar de novo") } else { tr("Guarda em Meus temas e já veste. Dá para voltar ao visual anterior") }).clicked() { act = Some(*i); }
                            });
                        });
                    });
                }
            });
            ui.add_space(4.0);
        }
        ui.weak(tr("Feitos por quem usa o app e testados antes de entrar. Novos temas chegam junto com as atualizações."));
        if let Some(i) = act {
            let name = match have.get(i).cloned().flatten() { Some(n) => Ok(n), None => galeria::install(&self.paths, &items[i]) };
            match name { Ok(n) => self.wear(|p, c| tema::wear(p, &n, c), &with("Tema {} em uso", &n)), Err(e) => self.note = (false, e) }
            self.shelf.have = None;
        }
    }
    fn send_window(&mut self, ctx: &egui::Context) {
        if let Some(r) = self.shelf.wait.as_ref().and_then(|w| w.lock().unwrap().take()) {
            self.shelf.wait = None;
            match r { Ok(()) => { self.shelf.open = false; self.note = (true, tr("Tema enviado. Obrigado!").into()); } Err(e) => self.shelf.why = tr(&e).into() }
        }
        if !self.shelf.open { return; }
        let theme = tema::Theme::of(&self.cfg);
        let mut act = None;
        let busy = self.shelf.wait.is_some();
        let out = egui::Modal::new(egui::Id::new("enviar tema")).frame(Frame::new().fill(Color32::from_rgb(30, 27, 42)).stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(44))).corner_radius(16.0).inner_margin(Margin::same(20))).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.label(RichText::new(tr("Enviar o meu tema")).size(18.0).strong());
            let (r, _) = ui.allocate_exact_size(egui::vec2(430.0, 130.0), Sense::hover());
            scene(ui.painter(), r, &theme);
            ui.add_enabled_ui(!busy, |ui| for (t, v, max) in [(tr("Nome do tema"), &mut self.shelf.title, 34), (tr("Seu apelido"), &mut self.shelf.nick, 24)] {
                ui.horizontal(|ui| { ui.add_sized([110.0, 28.0], egui::Label::new(t)); ui.add(egui::TextEdit::singleline(v).char_limit(max).margin(Margin::symmetric(10, 6)).desired_width(286.0)); });
            });
            Frame::new().fill(Color32::from_white_alpha(12)).corner_radius(10.0).inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
                ui.set_width(406.0);
                ui.label(tr("Vai junto: cores, efeitos, nome da fonte, nome do tema e apelido."));
                ui.label(tr("Não vai: sua cidade, notas, apps, fotos ou perfis."));
            });
            ui.weak(tr("Se for aceito, o tema entra na galeria em uma próxima atualização."));
            if !self.shelf.why.is_empty() { ui.colored_label(Color32::from_rgb(255, 143, 160), &self.shelf.why); }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!busy, main_button(if busy { tr("Enviando…") } else { tr("Enviar") })).clicked() { act = Some(true); }
                if ui.button(tr("Cancelar")).clicked() { act = Some(false); }
            });
        });
        match act {
            Some(true) => {
                let (w, name, nick, ctx) = (Answer::default(), self.shelf.title.clone(), self.shelf.nick.clone(), ctx.clone());
                (self.shelf.wait, self.shelf.why) = (Some(w.clone()), String::new());
                std::thread::spawn(move || { let r = galeria::send(&name, &nick, &theme); *w.lock().unwrap() = Some(r); ctx.request_repaint(); });
            }
            // Fechar no meio do envio: o tema pode chegar, mas a janela nao espera.
            Some(false) => (self.shelf.open, self.shelf.wait) = (false, None),
            None => if out.should_close() { (self.shelf.open, self.shelf.wait) = (false, None); },
        }
    }
}
