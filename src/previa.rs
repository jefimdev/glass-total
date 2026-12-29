//! As previas das janelas ao passar o mouse em um app da barra: quando abrem, onde fica cada uma, e as miniaturas vivas do Windows.
use crate::{config::Peek, desenho::{area, Area}};
use std::{collections::HashMap, time::{Duration, Instant}};
use windows::Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, UI::WindowsAndMessaging::*};

/// O tempo para o mouse atravessar da barra ate a previa sem ela fechar.
const LEAVE: Duration = Duration::from_millis(300);
/// Com uma previa ja aberta, a do app vizinho vem logo.
const NEXT: Duration = Duration::from_millis(70);

/// O app sob o mouse: qual, em que monitor, e o meio dele na tela.
#[derive(Clone, PartialEq, Debug)]
pub struct Spot { pub key: String, pub mon: isize, pub x: i32 }
/// Uma janela na previa.
#[derive(Clone, PartialEq, Debug, Hash)]
pub struct Win { pub h: isize, pub title: String, pub min: bool }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Card { pub all: Area, pub pic: Area }

#[derive(Default)]
pub struct Hover { pub open: Option<Spot>, want: Option<(Spot, Instant)>, left: Option<Instant>, muted: Option<String> }
impl Hover {
    /// `over`: app com janelas sob o mouse; `keep`: o mouse esta na previa. Devolve se algo abriu, trocou ou fechou.
    pub fn step(&mut self, over: Option<Spot>, keep: bool, now: Instant, delay: Duration) -> bool {
        if self.muted.is_some() && self.muted != over.as_ref().map(|o| o.key.clone()) { self.muted = None; }
        let Some(o) = over.filter(|_| self.muted.is_none()) else {
            self.want = None;
            if self.open.is_none() || keep { self.left = None; return false; }
            if now - *self.left.get_or_insert(now) < LEAVE { return false; }
            return self.shut();
        };
        self.left = None;
        if self.open.as_ref().is_some_and(|p| p.key == o.key && p.mon == o.mon) { self.want = None; return false; }
        let since = match &self.want { Some((w, t)) if w.key == o.key && w.mon == o.mon => *t, _ => now };
        if now - since >= if self.open.is_some() { NEXT.min(delay) } else { delay } { (self.open, self.want) = (Some(o), None); return true; }
        self.want = Some((o, since));
        false
    }
    pub fn shut(&mut self) -> bool { (self.want, self.left) = (None, None); self.open.take().is_some() }
    /// Um clique no app fecha a previa, e ela so volta quando o mouse sair dele.
    pub fn mute(&mut self, key: &str) { self.shut(); self.muted = Some(key.into()); }
}

/// Onde fica cada janela, e o tamanho do todo. `aspects`: largura / altura. Encolhe e quebra em linhas ate caber.
pub fn cards(aspects: &[f32], p: &Peek, room: (f32, f32)) -> (Vec<Card>, (f32, f32)) {
    const PAD: f32 = 10.0;
    const IN: f32 = 8.0;
    let head = if p.title || p.close { (p.font_size * 2.0).max(24.0) } else { 0.0 };
    let mut out = Vec::new();
    let mut size = (0.0, 0.0);
    for f in [1.0f32, 0.85, 0.72, 0.6, 0.5, 0.4, 0.32] {
        let (big, tall) = (p.width * f, p.width * f * 0.6);
        let mut rows: Vec<(Vec<f32>, f32)> = Vec::new();
        for a in aspects {
            let w = (tall * a).clamp(110f32.min(big), big) + IN * 2.0;
            match rows.last_mut() { Some((r, sum)) if *sum + PAD + w <= room.0 - PAD * 2.0 => { r.push(w); *sum += PAD + w; } _ => rows.push((vec![w], w)) }
        }
        let high = head + tall + IN * 2.0 - if head > 0.0 { IN / 2.0 } else { 0.0 };
        size = (rows.iter().map(|r| r.1).fold(0.0, f32::max) + PAD * 2.0, rows.len() as f32 * (high + PAD) + PAD);
        out.clear();
        for (i, (r, sum)) in rows.iter().enumerate() {
            let mut x = (size.0 - sum) / 2.0;
            for w in r {
                let all = area(x, PAD + i as f32 * (high + PAD), *w, high);
                out.push(Card { all, pic: area(x + IN, all.y + high - IN - tall, w - IN * 2.0, tall) });
                x += w + PAD;
            }
        }
        if size.1 <= room.1 { break; }
    }
    // Janelas demais ate para o menor tamanho: ficam as que cabem.
    out.retain(|c| c.all.y + c.all.h <= room.1);
    if let Some(c) = out.last() { size.1 = size.1.min(c.all.y + c.all.h + PAD); }
    (out, size)
}

/// Largura / altura da janela; minimizada, a de quando voltar.
pub fn aspect(h: HWND) -> f32 {
    unsafe {
        let mut r = RECT::default();
        if IsIconic(h).as_bool() {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let _ = GetWindowPlacement(h, &mut p);
            r = p.rcNormalPosition;
            if p.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0 {
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() { r = i.rcWork; }
            }
        } else { let _ = GetWindowRect(h, &mut r); }
        ((r.right - r.left).max(1) as f32 / (r.bottom - r.top).max(1) as f32).clamp(0.2, 5.0)
    }
}

/// As miniaturas que o Windows desenha dentro da nossa janela: `id` e o lugar pedido.
#[derive(Default)]
pub struct Thumbs { on: isize, all: HashMap<isize, (isize, RECT)> }
impl Drop for Thumbs { fn drop(&mut self) { self.clear(); } }
impl Thumbs {
    pub fn clear(&mut self) { for (_, t) in self.all.drain() { unsafe { let _ = DwmUnregisterThumbnail(t.0); } } }
    pub fn place(&mut self, on: HWND, scale: f32, want: &[(isize, Area)]) {
        if self.on != on.0 as isize { self.clear(); self.on = on.0 as isize; }
        self.all.retain(|h, t| { let ok = want.iter().any(|w| w.0 == *h); if !ok { unsafe { let _ = DwmUnregisterThumbnail(t.0); } } ok });
        for (h, a) in want {
            unsafe {
                if !self.all.contains_key(h) { let Ok(id) = DwmRegisterThumbnail(on, HWND(*h as _)) else { continue }; self.all.insert(*h, (id, RECT::default())); }
                let t = self.all.get_mut(h).unwrap();
                let s = DwmQueryThumbnailSourceSize(t.0).unwrap_or_default();
                // Minimizada sem imagem guardada: so sobra o titulo; fica o icone.
                let ok = s.cx > 0 && s.cy > 0 && !(IsIconic(HWND(*h as _)).as_bool() && s.cy < 60);
                let r = if ok { inside(*a, s.cx as f32 / s.cy as f32, scale) } else { RECT { right: 1, bottom: 1, ..Default::default() } };
                if t.1 == r { continue; }
                t.1 = r;
                let _ = DwmUpdateThumbnailProperties(t.0, &DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY, rcDestination: r, opacity: 255, fVisible: ok.into(), ..Default::default() });
            }
        }
    }
}
/// A imagem inteira no meio da area, em pixels da tela.
fn inside(a: Area, aspect: f32, k: f32) -> RECT {
    let (w, h) = if a.w / a.h > aspect { (a.h * aspect, a.h) } else { (a.w, a.w / aspect) };
    let (x, y) = (a.x + (a.w - w) / 2.0, a.y + (a.h - h) / 2.0);
    let p = |v: f32| (v * k).round() as i32;
    RECT { left: p(x), top: p(y), right: p(x + w), bottom: p(y + h) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn abre_troca_e_fecha_no_tempo_certo() {
        let (mut h, t0, d) = (Hover::default(), Instant::now(), Duration::from_millis(400));
        let at = |ms| t0 + Duration::from_millis(ms);
        let s = |k: &str| Some(Spot { key: k.into(), mon: 1, x: 5 });
        assert!(!h.step(s("a"), false, at(0), d) && !h.step(s("a"), false, at(390), d) && h.open.is_none(), "passar rapido nao abre");
        assert!(h.step(s("a"), false, at(400), d) && h.open == s("a"));
        assert!(!h.step(s("b"), false, at(410), d) && h.step(s("b"), false, at(480), d) && h.open == s("b"), "o vizinho vem logo");
        assert!(!h.step(None, false, at(500), d) && !h.step(None, true, at(700), d) && !h.step(None, true, at(5000), d), "na previa, fica");
        assert!(!h.step(None, false, at(5010), d) && !h.step(None, false, at(5300), d) && h.step(None, false, at(5311), d) && h.open.is_none());
        h.mute("a");
        assert!(!h.step(s("a"), false, at(6000), d) && !h.step(s("a"), false, at(9000), d), "depois do clique, so volta se o mouse sair");
        h.step(None, false, at(9100), d);
        h.step(s("a"), false, at(9200), d);
        assert!(h.step(s("a"), false, at(9600), d));
    }
    #[test]
    fn as_previas_cabem_sem_se_cruzar() {
        let p = Peek::default();
        for (n, room) in [(1, (1900.0, 900.0)), (4, (1900.0, 900.0)), (9, (1060.0, 700.0)), (60, (1060.0, 700.0)), (200, (600.0, 400.0))] {
            let a: Vec<f32> = (0..n).map(|i| [1.78, 0.56, 1.0, 3.0][i % 4]).collect();
            let (c, s) = cards(&a, &p, room);
            assert!(!c.is_empty() && s.0 <= room.0 && s.1 <= room.1 + 10.0, "{n}: {s:?}");
            if n < 60 { assert_eq!(c.len(), n); }
            for (i, x) in c.iter().enumerate() {
                assert!(x.all.x >= 0.0 && x.all.x + x.all.w <= s.0 && x.pic.y >= x.all.y && x.pic.y + x.pic.h <= x.all.y + x.all.h);
                for y in &c[i + 1..] { assert!(x.all.x + x.all.w <= y.all.x || x.all.y + x.all.h <= y.all.y, "{x:?} {y:?}"); }
            }
        }
        assert_eq!(inside(area(10.0, 10.0, 200.0, 100.0), 1.0, 2.0), RECT { left: 120, top: 20, right: 320, bottom: 220 });
    }
}
