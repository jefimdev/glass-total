//! O modo foco: um cronometro e a barra discreta enquanto ele corre.
use crate::config::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Do { Start(u32), Pause, More, Stop }
/// O que o desenho mostra.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shown { /** segundos que faltam */ pub left: u32, /** de 0 a 1, o quanto falta */ pub part: f32, pub paused: bool, pub done: bool }
impl Shown { pub fn clock(&self) -> String { if self.left >= 3600 { format!("{}:{:02}:{:02}", self.left / 3600, self.left / 60 % 60, self.left % 60) } else { format!("{:02}:{:02}", self.left / 60, self.left % 60) } } }

pub struct Clock { total: Duration, /** ja passou, sem contar o trecho em curso */ spent: Duration, since: Option<Instant>, pub done: bool }
impl Clock {
    pub fn new(minutes: u32, now: Instant) -> Clock { Clock { total: Duration::from_secs(minutes.clamp(1, 600) as u64 * 60), spent: Duration::ZERO, since: Some(now), done: false } }
    fn spent(&self, now: Instant) -> Duration { self.spent + self.since.map_or(Duration::ZERO, |s| now.saturating_duration_since(s)) }
    pub fn pause(&mut self, now: Instant) { match self.since { Some(_) => { self.spent = self.spent(now); self.since = None; } None => self.since = Some(now) } }
    pub fn more(&mut self) { self.total += Duration::from_secs(300); }
    /// Verdadeiro uma vez so: na hora em que o tempo acaba.
    pub fn tick(&mut self, now: Instant) -> bool { let end = !self.done && self.spent(now) >= self.total; self.done |= end; end }
    pub fn shown(&self, now: Instant) -> Shown {
        let left = self.total.saturating_sub(self.spent(now));
        Shown { left: left.as_secs_f32().ceil() as u32, part: left.as_secs_f32() / self.total.as_secs_f32(), paused: self.since.is_none(), done: self.done }
    }
}
/// A barra durante o foco: so o essencial, sem brilho nem movimento em volta.
pub fn quiet(d: &Desk) -> Desk {
    let mut d = d.clone();
    let stay = |m: &Module| matches!(m, Module::Inicio | Module::Apps | Module::Relogio | Module::Foco | Module::Central);
    for b in d.bars_mut() {
        for l in [&mut b.left, &mut b.center, &mut b.right] { l.retain(stay); }
        if ![&b.left, &b.center, &b.right].iter().any(|l| l.contains(&Module::Foco)) { b.right.insert(0, Module::Foco); }
        let s = &mut b.skin.style;
        (s.mode, s.glow, s.breathe, s.sparks, s.sheen, s.border_opacity) = (0, 0.0, 0.0, 0.0, 0.0, s.border_opacity * 0.35);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn o_tempo_para_na_pausa_e_acaba_uma_vez() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let mut c = Clock::new(1, t);
        assert_eq!((c.shown(s(0)).clock().as_str(), c.shown(s(15)).left), ("01:00", 45));
        c.pause(s(20));
        assert_eq!((c.shown(s(500)).left, c.shown(s(500)).paused, c.tick(s(500))), (40, true, false));
        c.pause(s(500));
        assert_eq!((c.tick(s(539)), c.tick(s(540)), c.tick(s(541)), c.shown(s(541)).left), (false, true, false, 0));
        let mut c = Clock::new(90, t);
        c.more();
        assert_eq!(c.shown(s(0)).clock(), "1:35:00");
    }
    #[test]
    fn a_barra_fica_so_com_o_essencial() {
        let d = quiet(&Desk::default());
        assert_eq!((&d.bar.left, &d.bar.center, &d.bar.right), (&vec![Module::Inicio], &vec![Module::Apps], &vec![Module::Foco, Module::Relogio]));
    }
}
