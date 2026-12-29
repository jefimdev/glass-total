//! O brilho da tela: o do proprio monitor (DDC/CI) e o da tela do notebook. Conversar com o monitor demora, entao fica em uma linha so para isso.
use crate::dados::Info;
use std::{ffi::c_void, os::windows::io::AsRawHandle, sync::{mpsc::{channel, Sender}, Mutex, Weak}, time::Duration};
use windows::Win32::{Foundation::{BOOL, LPARAM, RECT}, Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask { Look, /** monitor (0: o principal) e valor */ Level(isize, f32), Step(isize, f32) }
/// O brilho de um monitor. `soft`: ele nao aceita o comando, e a imagem e escurecida por cima.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Light { pub mon: isize, pub value: f32, pub soft: bool }

// Em physicalmonitorenumerationapi.h a estrutura e compactada.
#[repr(C, packed(1))]
#[derive(Clone, Copy)]
struct Panel { handle: *mut c_void, name: [u16; 128] }
#[link(name = "dxva2")]
extern "system" {
    fn GetNumberOfPhysicalMonitorsFromHMONITOR(m: isize, n: *mut u32) -> i32;
    fn GetPhysicalMonitorsFromHMONITOR(m: isize, n: u32, out: *mut Panel) -> i32;
    fn DestroyPhysicalMonitors(n: u32, p: *mut Panel) -> i32;
    fn GetMonitorBrightness(h: *mut c_void, min: *mut u32, now: *mut u32, max: *mut u32) -> i32;
    fn SetMonitorBrightness(h: *mut c_void, v: u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" { fn DeviceIoControl(h: *mut c_void, code: u32, i: *const c_void, il: u32, o: *mut c_void, ol: u32, got: *mut u32, ov: *mut c_void) -> i32; }

/// Um monitor que aceita o comando, e a faixa dele.
struct Dial { panel: Panel, min: u32, max: u32, now: u32 }
impl Drop for Dial { fn drop(&mut self) { unsafe { DestroyPhysicalMonitors(1, &mut self.panel); } } }
/// Os monitores, o principal primeiro.
fn screens() -> Vec<isize> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<((bool, i32), isize)>)).push((((*r).left != 0 || (*r).top != 0, (*r).left), m.0 as isize)); true.into() }
    let mut all: Vec<((bool, i32), isize)> = Vec::new();
    unsafe { let _ = EnumDisplayMonitors(HDC::default(), None, Some(add), LPARAM(&mut all as *mut _ as isize)); }
    all.sort();
    all.into_iter().map(|m| m.1).collect()
}
fn dial(m: isize) -> Option<Dial> {
    unsafe {
        let mut n = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n) == 0 || n == 0 { return None; }
        let mut p = vec![Panel { handle: std::ptr::null_mut(), name: [0; 128] }; n as usize];
        if GetPhysicalMonitorsFromHMONITOR(m, n, p.as_mut_ptr()) == 0 { return None; }
        let mut all = p.into_iter().map(|panel| Dial { panel, min: 0, max: 0, now: 0 });
        all.find_map(|mut d| {
            let h = d.panel.handle;
            // O monitor as vezes nao responde de primeira.
            let ok = (0..3).any(|n| { if n > 0 { std::thread::sleep(Duration::from_millis(60)); } GetMonitorBrightness(h, &mut d.min, &mut d.now, &mut d.max) != 0 });
            (ok && d.max > d.min).then_some(d)
        })
    }
}
/// A tela do notebook: niveis aceitos e o atual.
struct Lid { dev: std::fs::File, levels: Vec<u8>, now: u8 }
impl Lid {
    fn open() -> Option<Lid> {
        let dev = std::fs::OpenOptions::new().read(true).write(true).open(r"\\.\LCD").ok()?;
        let ask = |code, out: &mut [u8]| unsafe { let mut n = 0; (DeviceIoControl(dev.as_raw_handle() as _, code, std::ptr::null(), 0, out.as_mut_ptr() as _, out.len() as u32, &mut n, std::ptr::null_mut()) != 0).then_some(n as usize) };
        let (mut levels, mut now) = (vec![0u8; 256], [0u8; 3]);
        let n = ask(0x230494, &mut levels)?;
        levels.truncate(n);
        ask(0x230498, &mut now)?;
        levels.sort();
        // politica (1 tomada, 2 bateria), nivel na tomada, nivel na bateria
        (levels.len() > 1).then_some(Lid { dev, levels, now: if now[0] == 2 { now[2] } else { now[1] } })
    }
    fn get(&self) -> f32 { near(&self.levels, self.now) as f32 / (self.levels.len() - 1) as f32 }
    fn set(&mut self, v: f32) {
        let l = self.levels[(v * (self.levels.len() - 1) as f32).round() as usize];
        let b = [3u8, l, l];
        let mut n = 0;
        if unsafe { DeviceIoControl(self.dev.as_raw_handle() as _, 0x23049C, b.as_ptr() as _, 3, std::ptr::null_mut(), 0, &mut n, std::ptr::null_mut()) } != 0 { self.now = l; }
    }
}
fn near(l: &[u8], v: u8) -> usize { (0..l.len()).min_by_key(|i| l[*i].abs_diff(v)).unwrap_or(0) }
fn raw(min: u32, max: u32, v: f32) -> u32 { min + ((max - min) as f32 * v.clamp(0.0, 1.0)).round() as u32 }

/// De varios pedidos parados na fila, o que vale para o monitor `mon`: o ultimo nivel e a soma dos passos depois dele.
fn join(asks: &[Ask], mon: isize, first: bool, now: f32) -> Option<f32> {
    let mine = |m: isize| m == mon || m == 0 && first;
    asks.iter().fold(None, |v, a| match *a { Ask::Level(m, l) if mine(m) => Some(l.clamp(0.0, 1.0)), Ask::Step(m, s) if mine(m) => Some((v.unwrap_or(now) + s).clamp(0.0, 1.0)), _ => v })
}
struct Screen { mon: isize, dial: Option<Dial>, lid: Option<Lid>, soft: f32 }
impl Screen {
    fn get(&self) -> f32 { match (&self.dial, &self.lid) { (Some(d), _) => (d.now - d.min.min(d.now)) as f32 / (d.max - d.min) as f32, (_, Some(l)) => l.get(), _ => self.soft } }
    fn set(&mut self, v: f32) {
        match (&mut self.dial, &mut self.lid) {
            (Some(d), _) => { let r = raw(d.min, d.max, v); if r != d.now && unsafe { SetMonitorBrightness(d.panel.handle, r) } != 0 { d.now = r; } }
            (_, Some(l)) => l.set(v),
            _ => self.soft = v,
        }
    }
}
/// A linha termina sozinha quando a `Source` some.
pub fn start(info: Weak<Mutex<Info>>) -> Sender<Ask> {
    let (tx, rx) = channel();
    let _ = tx.send(Ask::Look);
    std::thread::spawn(move || {
        let mut all: Vec<Screen> = Vec::new();
        while let Ok(first) = rx.recv() {
            let mut asks = vec![first];
            asks.extend(rx.try_iter());
            // So ao abrir procura os monitores de novo: podem ter mudado, ou o brilho mexido nos botoes deles.
            if asks.contains(&Ask::Look) {
                let mut lid = Lid::open();
                all = screens().into_iter().map(|mon| {
                    let old = all.iter_mut().find(|s| s.mon == mon);
                    let soft = old.as_ref().map_or(1.0, |o| o.soft);
                    // Sem resposta agora: fica com o que ja conhecia dele.
                    let dial = dial(mon).or_else(|| old.and_then(|o| o.dial.take()));
                    let lid = if dial.is_none() { lid.take() } else { None };
                    Screen { mon, dial, lid, soft }
                }).collect();
            }
            for (n, s) in all.iter_mut().enumerate() { if let Some(v) = join(&asks, s.mon, n == 0, s.get()) { s.set(v); } }
            let now: Vec<Light> = all.iter().map(|s| Light { mon: s.mon, value: s.get(), soft: s.dial.is_none() && s.lid.is_none() }).collect();
            let Some(i) = info.upgrade() else { return };
            let mut g = i.lock().unwrap();
            if g.lights != now { g.lights = now; g.ver += 1; }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pedidos_e_faixas() {
        assert_eq!(join(&[Ask::Look], 7, true, 0.5), None, "so olhar nao muda nada");
        assert_eq!(join(&[Ask::Level(7, 0.2), Ask::Level(7, 0.8), Ask::Look], 7, false, 0.5), Some(0.8));
        assert_eq!(join(&[Ask::Level(7, 0.5), Ask::Step(7, 0.25), Ask::Step(7, 1.0)], 7, false, 0.0), Some(1.0));
        assert_eq!((join(&[Ask::Step(7, 0.25)], 8, true, 0.5), join(&[Ask::Step(0, 0.25)], 8, true, 0.5), join(&[Ask::Step(0, 0.25)], 8, false, 0.5)), (None, Some(0.75), None), "cada monitor o seu; 0 e o principal");
        assert_eq!((raw(0, 100, 0.12), raw(20, 80, 0.5), raw(20, 80, -1.0), raw(20, 80, 9.0)), (12, 50, 20, 80));
        assert_eq!((near(&[0, 10, 50, 100], 48), near(&[0, 10], 200)), (2, 1));
        assert_eq!(std::mem::size_of::<Panel>(), 256 + std::mem::size_of::<usize>());
    }
}
