//! O modo jogo e a economia na bateria, no fim do Inicio.
use super::*;
use crate::poupar::{self, Why};

/// O que esta acontecendo agora, olhado uma vez por segundo.
#[derive(Default)]
pub struct Saving { seen: Option<Instant>, why: Option<Why>, on: bool, name: [String; 2] }

impl App {
    pub(super) fn saving(&mut self, ui: &mut Ui) {
        let (s, v) = (&mut self.cfg.save, &mut self.fresh.saving);
        if !cfg!(test) && v.seen.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) { (v.seen, v.why, v.on) = (Some(Instant::now()), poupar::now(s, &motor::seen(), unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }), poupar::on(&self.paths)); }
        ui.weak(tr("O que se mexe fica parado, do jeito que estiver na tela, e volta sozinho depois. Nenhum ajuste seu muda."));
        tick(ui, &mut s.game, RichText::new(tr("Modo jogo: poupar com um jogo aberto")).strong());
        ui.add_enabled_ui(s.game, |ui| {
            tick(ui, &mut s.front, tr("Só enquanto o jogo estiver em uso")).on_hover_text(tr("Desligado, vale também com o jogo aberto em um monitor e você usando o outro. Com o jogo minimizado, nada é poupado."));
            let mut ask = false;
            for (i, (list, t)) in [(&mut s.games, tr("Contar também como jogo")), (&mut s.never, tr("Nunca contar como jogo"))].into_iter().enumerate() {
                ui.label(t);
                let mut add = None;
                ui.horizontal(|ui| {
                    ui.add(line(&mut v.name[i]).hint_text(tr("nome.exe")).desired_width(160.0));
                    if ui.button(tr("Adicionar")).clicked() { add = Some(std::mem::take(&mut v.name[i])); }
                    let list = egui::ComboBox::from_id_salt(("jogos", i)).width(190.0).selected_text(tr("Escolher entre os abertos")).show_ui(ui, |ui| for a in &self.apps { if ui.selectable_label(false, a).clicked() { add = Some(a.clone()); } });
                    ask |= list.response.clicked();
                });
                if let Some(a) = add.map(|a| a.trim().to_string()).filter(|a| !a.is_empty() && !list.iter().any(|x| motor::same_exe(x, a))) { list.push(a); }
                let mut gone = None;
                ui.horizontal_wrapped(|ui| for (n, a) in list.iter().enumerate() { if ui.button(format!("{a}  ×")).on_hover_text(tr("Tirar da lista")).clicked() { gone = Some(n); } });
                if let Some(n) = gone { list.remove(n); }
            }
            if ask { self.apps = motor::open_apps(); }
            ui.weak(tr("Os jogos da Steam, Epic, Xbox, Riot, GOG, Ubisoft, EA e Rockstar são reconhecidos sozinhos."));
        });
        ui.add_space(6.0);
        tick(ui, &mut s.battery, RichText::new(tr("Poupar na bateria")).strong());
        ui.add_enabled_ui(s.battery, |ui| { ui.add(Slider::new(&mut s.below, 10..=100).suffix("%").text(tr("Começar com a carga em"))); });
        ui.weak(tr("Em 100%, vale sempre que o PC estiver fora da tomada."));
        ui.add_space(6.0);
        ui.add_enabled_ui(s.game || s.battery, |ui| {
            ui.label(tr("O que poupar"));
            tick(ui, &mut s.wall, tr("Parar o fundo vivo"));
            tick(ui, &mut s.still, tr("Parar o movimento das bordas e dos brilhos"));
            tick(ui, &mut s.sound, tr("Parar de reagir ao som"));
            ui.add(Slider::new(&mut s.fps, 10..=60).suffix(tr(" qps")).text(tr("No máximo, quadros por segundo")));
        });
        match &v.why {
            Some(w) if v.on => { ui.label(match w { Why::Game(n) => with("Poupando agora: {} está aberto.", n), Why::Battery => tr("Poupando agora: o PC está na bateria.").into() }); }
            _ => {}
        }
    }
}
