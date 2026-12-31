//! A capsula de vidro: com uma janela maximizada no monitor, a barra se recolhe em um risco fino na beirada.
//! Aqui ficam so as decisoes (quando abre, quando fecha, onde cada coisa esta no caminho); quem mexe nas janelas e a `mesa`.
use windows::Win32::Foundation::RECT;

/// O mouse precisa ficar este tempo na capsula para ela abrir: so passar por ali nao conta.
const DWELL: f32 = 0.25;
/// E este tempo fora da barra para ela fechar.
const LEAVE: f32 = 0.35;

/// O que se sabe em um quadro.
#[derive(Clone, Copy, Default)]
pub struct Seen { /** ha uma janela maximizada neste monitor */ pub on: bool, /** o mouse esta na beirada, perto da capsula */ pub zone: bool, /** o mouse esta no lugar da barra aberta */ pub over: bool, /** um menu ou cartao da barra esta aberto */ pub hold: bool, pub typed: bool, /** um botao do mouse esta apertado */ pub press: bool }

#[derive(Clone, Copy, Debug)]
pub struct Cap { open: bool, wait: f32, away: f32, /** digitou com o mouse ali: so abre de novo depois de ele sair */ mute: bool, /** 0 = capsula, 1 = barra */ pub p: f32, v: f32, /** acesa pelo mouse */ pub glow: f32 }
impl Default for Cap { fn default() -> Self { Cap { open: true, wait: 0.0, away: 0.0, mute: false, p: 1.0, v: 0.0, glow: 0.0 } } }

impl Cap {
    /// `calm`: as animacoes do Windows estao desligadas.
    pub fn step(&mut self, s: Seen, dt: f32, calm: bool) {
        if !s.zone && !s.over { self.mute = false; }
        if !s.on || s.hold { (self.open, self.wait, self.away) = (true, 0.0, 0.0); }
        else if s.typed && (self.open || s.zone) { (self.open, self.wait, self.mute) = (false, 0.0, s.zone || s.over); }
        else if self.open {
            self.away = if s.zone || s.over { 0.0 } else { self.away + dt };
            if self.away > LEAVE { (self.open, self.wait) = (false, 0.0); }
        } else {
            self.wait = if s.zone && !self.mute && !s.press { self.wait + dt } else { 0.0 };
            if self.wait >= DWELL { (self.open, self.away) = (true, 0.0); }
        }
        let to = if self.open { 1.0 } else { 0.0 };
        let lit = if !self.open && s.zone && !self.mute { 1.0 } else { 0.0 };
        if calm { (self.p, self.v, self.glow) = (to, 0.0, lit); return; }
        self.glow += (lit - self.glow) * (1.0 - (-14.0 * dt).exp());
        if (self.glow - lit).abs() < 0.01 { self.glow = lit; }
        // Uma mola sem balanco, em passos curtos: um quadro demorado nao a faz disparar.
        let (w, mut left) = (if self.open { 19.0 } else { 24.0 }, dt.min(0.1));
        while left > 0.0 {
            let h = left.min(0.004);
            self.v += (w * w * (to - self.p) - 2.0 * w * self.v) * h;
            self.p += self.v * h;
            left -= h;
        }
        self.p = self.p.clamp(0.0, 1.0);
        if (self.p - to).abs() < 0.004 { (self.p, self.v) = (to, 0.0); }
    }
    /// Um clique na capsula abre na hora.
    pub fn poke(&mut self) { (self.open, self.away, self.mute) = (true, 0.0, false); }
    /// A barra esta inteira na tela.
    pub fn whole(&self) -> bool { self.p >= 1.0 }
    /// So a capsula aparece.
    pub fn slim(&self) -> bool { self.p <= 0.0 }
}

pub fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
/// O lugar da capsula na tela: no meio da barra, junto da beirada do monitor.
pub fn seat(bar: RECT, mon: RECT, top: bool, glow: f32, k: f32) -> RECT {
    let (w, h) = ((mix(120.0, 150.0, glow) * k).min((bar.right - bar.left) as f32).round() as i32, (mix(5.0, 7.0, glow) * k).round().max(3.0) as i32);
    let (x, gap) = ((bar.left + bar.right - w) / 2, (6.0 * k).round() as i32);
    let y = if top { mon.top + gap } else { mon.bottom - gap - h };
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}
/// Onde o mouse chama a capsula: um pouco mais larga que ela, e ate a beirada.
pub fn zone(bar: RECT, mon: RECT, top: bool, k: f32) -> RECT {
    let (s, m) = (seat(bar, mon, top, 1.0, k), (40.0 * k) as i32);
    RECT { left: s.left - m, right: s.right + m, top: if top { mon.top } else { s.top }, bottom: if top { s.bottom } else { mon.bottom } }
}
/// O retangulo no meio do caminho.
pub fn between(a: RECT, b: RECT, t: f32) -> RECT {
    let m = |a: i32, b: i32| mix(a as f32, b as f32, t).round() as i32;
    RECT { left: m(a.left, b.left), top: m(a.top, b.top), right: m(a.right, b.right), bottom: m(a.bottom, b.bottom) }
}
fn both(a: RECT, b: RECT) -> RECT { RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) } }

/// Onde um clique vale para a barra: ela e a folga ate a beirada da tela, para onde a mao joga o mouse. Uma barra de ponta a ponta leva junto os cantos.
pub fn reach(bar: RECT, strip: RECT, top: bool) -> RECT {
    let gap = if top { bar.top - strip.top } else { strip.bottom - bar.bottom }.max(0);
    RECT { left: if bar.left - strip.left <= gap + 2 { bar.left.min(strip.left) } else { bar.left }, right: if strip.right - bar.right <= gap + 2 { bar.right.max(strip.right) } else { bar.right },
        top: if top { bar.top - gap } else { bar.top }, bottom: if top { bar.bottom } else { bar.bottom + gap } }
}
/// A janela, e o pedaco dela que responde ao mouse (contado a partir dela; nada = toda). So a capsula parada precisa do recorte.
pub fn frame(bar: RECT, strip: RECT, mon: RECT, top: bool, k: f32, p: f32) -> (RECT, Option<RECT>) {
    let big = seat(bar, mon, top, 1.0, k);
    let all = both(big, reach(bar, strip, top));
    (all, (p <= 0.0).then(|| RECT { left: big.left - all.left, top: big.top - all.top, right: big.right - all.left, bottom: big.bottom - all.top }))
}

/// Uma janela solta que entrou embaixo da barra: quanto ela anda, e quanto perde de altura quando nao cabe. A que passa da tela foi posta ali de proposito.
pub fn lift(win: RECT, bar: RECT, strip: RECT, mon: RECT, top: bool) -> Option<(i32, i32)> {
    if win.right <= bar.left || win.left >= bar.right { return None; }
    if top {
        let cut = strip.bottom - win.top;
        if cut <= 0 || win.top < mon.top { return None; }
        let go = cut.min((mon.bottom - win.bottom).max(0));
        Some((cut, cut - go))
    } else {
        let cut = win.bottom - strip.top;
        if cut <= 0 || win.bottom > mon.bottom { return None; }
        let go = cut.min((win.top - mon.top).max(0));
        Some((-go, cut - go))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HZ: f32 = 1.0 / 60.0;
    fn run(c: &mut Cap, s: Seen, secs: f32) { for _ in 0..(secs / HZ).round() as i32 { c.step(s, HZ, false); } }
    fn folded() -> Cap { let mut c = Cap::default(); run(&mut c, Seen { on: true, ..Default::default() }, 1.5); assert!(c.slim()); c }
    #[test]
    fn sem_janela_maximizada_a_barra_fica() {
        let mut c = Cap::default();
        run(&mut c, Seen::default(), 5.0);
        assert!(c.whole());
        let mut c = folded();
        run(&mut c, Seen::default(), 1.0);
        assert!(c.whole(), "a janela saiu: a barra volta");
    }
    #[test]
    fn so_abre_com_o_mouse_parado_ali() {
        let (away, near) = (Seen { on: true, ..Default::default() }, Seen { on: true, zone: true, ..Default::default() });
        let mut c = folded();
        run(&mut c, near, 0.15);
        assert!(c.slim() && c.glow > 0.5, "acende, sem abrir");
        run(&mut c, away, 0.5);
        run(&mut c, near, 0.15);
        assert!(c.slim(), "duas passadas nao somam");
        run(&mut c, away, 0.5);
        run(&mut c, Seen { press: true, ..near }, 1.0);
        assert!(c.slim(), "arrastando algo, nao abre");
        run(&mut c, near, 1.0);
        assert!(c.whole());
        run(&mut c, Seen { over: true, ..away }, 3.0);
        assert!(c.whole(), "com o mouse na barra, fica");
        run(&mut c, away, 0.2);
        assert!(c.whole(), "um escorregao nao fecha");
        run(&mut c, away, 1.0);
        assert!(c.slim());
    }
    #[test]
    fn digitar_recolhe() {
        let over = Seen { on: true, zone: true, over: true, ..Default::default() };
        let mut c = folded();
        run(&mut c, over, 1.0);
        assert!(c.whole());
        c.step(Seen { typed: true, ..over }, HZ, false);
        run(&mut c, over, 2.0);
        assert!(c.slim(), "o mouse continua ali, e ela espera ele sair");
        run(&mut c, Seen { on: true, ..Default::default() }, 0.1);
        run(&mut c, over, 1.0);
        assert!(c.whole());
        run(&mut c, Seen { hold: true, typed: true, on: true, ..Default::default() }, 1.0);
        assert!(c.whole(), "na busca do menu, digitar nao fecha");
    }
    #[test]
    fn sem_animacao_vai_direto() {
        let mut c = folded();
        c.poke();
        c.step(Seen { on: true, over: true, ..Default::default() }, HZ, true);
        assert!(c.whole());
        let mut c = folded();
        c.poke();
        c.step(Seen { on: true, over: true, ..Default::default() }, 3.0, false);
        assert!((0.0..=1.0).contains(&c.p), "um quadro demorado nao estoura");
    }
    const MON: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
    const BAR: RECT = RECT { left: 460, top: 1031, right: 1460, bottom: 1071 };
    #[test]
    fn a_capsula_fica_na_beirada() {
        let s = seat(BAR, MON, false, 0.0, 1.0);
        assert_eq!((s.left, s.right, s.top, s.bottom), (900, 1020, 1069, 1074));
        let z = zone(BAR, MON, false, 1.0);
        assert!(z.bottom == 1080 && z.top >= 1060 && z.left > 800 && z.right < 1120, "fora da caixa de texto do app");
        assert_eq!((between(s, BAR, 0.0), between(s, BAR, 1.0)), (s, BAR));
        let up = seat(RECT { top: 8, bottom: 48, ..BAR }, MON, true, 0.0, 1.0);
        assert_eq!((up.top, up.bottom), (6, 11));
    }
    #[test]
    fn a_janela_nao_anda_com_a_capsula() {
        let strip = RECT { top: 1031, ..MON };
        let (rest, cut) = frame(BAR, strip, MON, false, 1.0, 0.0);
        let cut = cut.expect("recolhida, so a capsula responde");
        assert_eq!((rest.left, rest.top, rest.right, rest.bottom), (460, 1031, 1460, 1080));
        assert_eq!((rest.left + cut.left, rest.top + cut.top, rest.left + cut.right, rest.top + cut.bottom), (885, 1067, 1035, 1074));
        assert_eq!(frame(BAR, strip, MON, false, 1.0, 0.5), (rest, None), "no caminho, a janela e a mesma");
        assert_eq!(frame(BAR, strip, MON, false, 1.0, 1.0), (rest, None), "aberta tambem: a folga embaixo dela e dela");
    }
    #[test]
    fn a_folga_ate_a_beirada_e_da_barra() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        assert_eq!(reach(r(683, 1031, 1237, 1071), r(0, 1031, 1920, 1080), false), r(683, 1031, 1237, 1080), "curta: so para baixo");
        assert_eq!(reach(r(9, 1031, 1911, 1071), r(0, 1031, 1920, 1080), false), r(0, 1031, 1920, 1080), "de ponta a ponta: os cantos tambem");
        assert_eq!(reach(r(9, 9, 1911, 49), r(0, 0, 1920, 49), true), r(0, 0, 1920, 49));
        assert_eq!(reach(r(0, 1040, 1920, 1080), r(0, 1040, 1920, 1080), false), r(0, 1040, 1920, 1080), "encostada, nada muda");
    }
    #[test]
    fn janela_solta_sai_de_baixo_da_barra() {
        let strip = RECT { top: 1031, ..MON };
        let w = |left, top, right, bottom| RECT { left, top, right, bottom };
        assert_eq!(lift(w(500, 300, 900, 1061), BAR, strip, MON, false), Some((-30, 0)), "sobe");
        assert_eq!(lift(w(500, 10, 900, 1080), BAR, strip, MON, false), Some((-10, 39)), "sobe o que da e encolhe o resto");
        assert_eq!(lift(w(500, 300, 900, 1031), BAR, strip, MON, false), None, "ja esta acima");
        assert_eq!(lift(w(0, 300, 400, 1061), BAR, strip, MON, false), None, "ao lado de uma barra curta");
        assert_eq!(lift(w(500, 300, 900, 1300), BAR, strip, MON, false), None, "passada da tela de proposito");
        let (bar, strip) = (w(460, 9, 1460, 49), w(0, 0, 1920, 49));
        assert_eq!(lift(w(500, 20, 900, 400), bar, strip, MON, true), Some((29, 0)));
        assert_eq!(lift(w(500, 20, 900, 1080), bar, strip, MON, true), Some((29, 29)));
    }
}
