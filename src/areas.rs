//! Organizar janelas: areas que a pessoa desenha, para encaixar ao arrastar ou pelo teclado, e arranjos que voltam com um clique.
use crate::{config::Rgb, mesa, motor};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use windows::{core::{w, Result, HSTRING}, Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

pub const HOLD: [&str; 3] = ["Segurando Shift", "Segurando Ctrl", "Sempre"];
/// Em partes da area livre do monitor: esquerda, alto, largura, altura.
pub type Part = [f32; 4];
pub const READY: [(&str, &[Part]); 5] = [
    ("Metades", &[[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 0.5, 1.0]]),
    ("Três colunas", &[[0.0, 0.0, 1.0 / 3.0, 1.0], [1.0 / 3.0, 0.0, 1.0 / 3.0, 1.0], [2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0]]),
    ("Principal e duas", &[[0.0, 0.0, 0.62, 1.0], [0.62, 0.0, 0.38, 0.5], [0.62, 0.5, 0.38, 0.5]]),
    ("Quatro cantos", &[[0.0, 0.0, 0.5, 0.5], [0.5, 0.0, 0.5, 0.5], [0.0, 0.5, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]]),
    ("Centro largo", &[[0.0, 0.0, 0.25, 1.0], [0.25, 0.0, 0.5, 1.0], [0.75, 0.0, 0.25, 1.0]]),
];
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Map { /** o monitor; vazio: todos os que nao tem um so deles */ pub mon: String, pub parts: Vec<Part> }
/// Uma janela em um arranjo.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Seat { pub path: String, pub mon: String, pub part: Part, pub max: bool }
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Set { pub name: String, pub seats: Vec<Seat> }
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Zones { pub on: bool, /** posicao em HOLD */ pub hold: u8, pub keys: bool, pub gap: f32, pub maps: Vec<Map>, pub sets: Vec<Set>, /** abre os programas do arranjo que estiverem fechados */ pub open: bool }
impl Default for Zones { fn default() -> Self { Zones { on: false, hold: 0, keys: true, gap: 8.0, maps: vec![Map { mon: String::new(), parts: READY[0].1.to_vec() }], sets: Vec::new(), open: false } } }
impl Zones {
    pub fn parts(&self, mon: &str) -> &[Part] { self.maps.iter().find(|m| m.mon == mon).or_else(|| self.maps.iter().find(|m| m.mon.is_empty())).map_or(&[], |m| &m.parts) }
    pub fn sane(&mut self) {
        self.gap = if self.gap.is_finite() { self.gap.clamp(0.0, 60.0) } else { 8.0 };
        for m in &mut self.maps { m.parts.retain_mut(|p| p.iter().all(|v| v.is_finite()) && { p[0] = p[0].clamp(0.0, 0.95); p[1] = p[1].clamp(0.0, 0.95); p[2] = p[2].clamp(0.03, 1.0 - p[0]); p[3] = p[3].clamp(0.03, 1.0 - p[1]); true }); m.parts.truncate(24); }
    }
}
/// A parte em pixels. O espaco entre duas areas e o mesmo da beirada.
pub fn rect(work: RECT, p: Part, gap: i32) -> RECT {
    let (w, h) = ((work.right - work.left - gap) as f32, (work.bottom - work.top - gap) as f32);
    let x = |v: f32| work.left + (v * w).round() as i32;
    let y = |v: f32| work.top + (v * h).round() as i32;
    RECT { left: x(p[0]) + gap, top: y(p[1]) + gap, right: x(p[0] + p[2]), bottom: y(p[1] + p[3]) }
}
fn part_of(work: RECT, r: RECT) -> Part {
    let (w, h) = ((work.right - work.left).max(1) as f32, (work.bottom - work.top).max(1) as f32);
    [(r.left - work.left) as f32 / w, (r.top - work.top) as f32 / h, (r.right - r.left) as f32 / w, (r.bottom - r.top) as f32 / h]
}
/// Leva a janela ao lugar, contando a moldura invisivel. Confere depois: ao trocar de monitor, a escala muda o tamanho.
pub fn place(h: isize, r: RECT, max: bool) {
    std::thread::spawn(move || unsafe {
        let h = HWND(h as _);
        if IsZoomed(h).as_bool() || IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); std::thread::sleep(Duration::from_millis(120)); }
        for _ in 0..3 {
            let mut o = RECT::default();
            if GetWindowRect(h, &mut o).is_err() { return; }
            let f = motor::frame_rect(h).unwrap_or(o);
            if (f.left - r.left).abs() < 2 && (f.top - r.top).abs() < 2 && (f.right - r.right).abs() < 2 && (f.bottom - r.bottom).abs() < 2 { break; }
            let (x, y) = (r.left - (f.left - o.left), r.top - (f.top - o.top));
            let _ = SetWindowPos(h, None, x, y, r.right - r.left + (f.left - o.left) + (o.right - f.right), r.bottom - r.top + (f.top - o.top) + (o.bottom - f.bottom), SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            std::thread::sleep(Duration::from_millis(140));
        }
        if max { let _ = ShowWindowAsync(h, SW_MAXIMIZE); }
    });
}
fn screen(m: HMONITOR) -> Option<(String, RECT, f32)> {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(m, &mut i as *mut _ as _).as_bool().then(|| (String::from_utf16_lossy(&i.szDevice).trim_end_matches('\0').to_string(), i.monitorInfo.rcWork, mesa::dpi(m))) }
}
/// A janela em uso vai para a area `n` do monitor dela.
pub fn send(h: HWND, n: usize, z: &Zones) {
    let class = motor::class_of(h);
    if h.is_invalid() || class.starts_with("GlassTotal") || !mesa::framed(h) { return; }
    let Some((name, work, k)) = screen(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }) else { return };
    if let Some(p) = z.parts(&name).get(n) { place(h.0 as isize, rect(work, *p, (z.gap * k) as i32), false); }
}

fn own(path: &str) -> bool { path.rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case("glass-total.exe")) }
fn path_of(h: HWND) -> String { let mut pid = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut pid)); } mesa::path_of(pid) }
/// Onde cada janela esta agora. Os caminhos dos programas ficam so na configuracao deste PC.
pub fn take() -> Vec<Seat> {
    mesa::task_windows().into_iter().filter(|h| unsafe { !IsIconic(*h).as_bool() }).filter_map(|h| {
        let path = path_of(h);
        if path.is_empty() || own(&path) { return None; }
        let (mon, work, _) = screen(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) })?;
        Some(Seat { path, mon, part: part_of(work, motor::frame_rect(h)?), max: unsafe { IsZoomed(h).as_bool() } })
    }).collect()
}
/// Qual janela fica com cada lugar: a mesma ordem da frente para o fundo, sem repetir.
fn seat(seats: &[Seat], open: &[String], used: &mut Vec<usize>) -> Vec<Option<usize>> {
    seats.iter().map(|s| { let i = (0..open.len()).find(|i| !used.contains(i) && open[*i].eq_ignore_ascii_case(&s.path)); used.extend(i); i }).collect()
}
/// Volta o arranjo. Com `open`, abre o que falta e espera cada janela aparecer.
pub fn restore(set: &Set, open: bool) {
    let mut left = set.seats.clone();
    std::thread::spawn(move || {
        unsafe { let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
        let (start, mut done, mut asked) = (Instant::now(), Vec::<isize>::new(), false);
        while !left.is_empty() && start.elapsed() < Duration::from_secs(20) {
            let wins: Vec<HWND> = mesa::task_windows().into_iter().filter(|h| !done.contains(&(h.0 as isize))).collect();
            let got = seat(&left, &wins.iter().map(|h| path_of(*h)).collect::<Vec<_>>(), &mut Vec::new());
            let mons = mesa::handles();
            let mut rest = Vec::new();
            for (s, g) in left.into_iter().zip(got) {
                let Some(i) = g else { rest.push(s); continue };
                done.push(wins[i].0 as isize);
                // O monitor pode ter sido desligado: vai para o principal.
                let all: Vec<_> = mons.iter().filter_map(|m| screen(*m)).collect();
                if let Some((_, work, _)) = all.iter().find(|m| m.0 == s.mon).or(all.first()) { place(wins[i].0 as isize, rect(*work, s.part, 0), s.max); }
            }
            left = rest;
            if !open { break; }
            // Os da loja nao abrem pelo caminho do programa.
            if !std::mem::replace(&mut asked, true) { let mut seen = Vec::new(); for s in &left { if !s.path.contains("\\WindowsApps\\") && std::path::Path::new(&s.path).is_file() && !seen.contains(&&s.path) { mesa::open(&s.path); seen.push(&s.path); } } }
            std::thread::sleep(Duration::from_millis(400));
        }
    });
}

thread_local! { static INK: std::cell::Cell<Rgb> = const { std::cell::Cell::new([120, 90, 250]) }; }
unsafe extern "system" fn paint(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            let c = INK.get();
            let b = CreateSolidBrush(COLORREF(c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16));
            FillRect(dc, &r, b);
            let _ = DeleteObject(b);
            let size = ((r.bottom - r.top).min(r.right - r.left) / 4).clamp(18, 90);
            let f = CreateFontW(-size, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI"));
            let old = SelectObject(dc, f);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xffffff));
            let mut t: Vec<u16> = mesa::title_of(h).encode_utf16().collect();
            DrawTextW(dc, &mut t, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, old);
            let _ = DeleteObject(f);
            let _ = EndPaint(h, &p);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
struct Pane { hwnd: HWND, rect: RECT, over: Option<bool> }
impl Drop for Pane { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.hwnd); } } }
impl Pane {
    fn new(r: RECT, n: usize) -> Result<Pane> {
        unsafe {
            let i = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(paint), hInstance: i.into(), lpszClassName: w!("GlassTotalArea"), ..Default::default() });
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("GlassTotalArea"), &HSTRING::from((n + 1).to_string()), WS_POPUP, r.left, r.top, w, h, None, None, i, None)?;
            let round = CreateRoundRectRgn(0, 0, w + 1, h + 1, 28, 28);
            SetWindowRgn(hwnd, round, false);
            Ok(Pane { hwnd, rect: r, over: None })
        }
    }
    fn look(&mut self, over: bool) {
        if self.over == Some(over) { return; }
        unsafe { let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), if over { 190 } else { 80 }, LWA_ALPHA); if self.over.is_none() { let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); } }
        self.over = Some(over);
    }
}
/// Enquanto uma janela e arrastada, mostra as areas do monitor do mouse; ao soltar em cima de uma, encaixa.
#[derive(Default)]
pub struct Drag { win: Option<(isize, (i32, i32))>, mon: isize, panes: Vec<Pane> }
impl Drag {
    pub fn step(&mut self, z: &Zones, ink: Rgb, c: POINT) {
        let down = mesa::held();
        if !z.on || !down {
            let over = self.panes.iter().find(|p| p.over == Some(true)).map(|p| p.rect);
            self.panes.clear();
            if let (Some((h, _)), Some(r), true) = (self.win.take(), over, z.on) { place(h, r, false); }
            return;
        }
        unsafe {
            let front = GetForegroundWindow();
            let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            let moving = GetGUIThreadInfo(GetWindowThreadProcessId(front, None), &mut g).is_ok() && g.flags.0 & GUI_INMOVESIZE.0 != 0;
            let mut r = RECT::default();
            if !moving || GetWindowRect(front, &mut r).is_err() { self.panes.clear(); self.win = None; return; }
            let size = (r.right - r.left, r.bottom - r.top);
            let was = *self.win.get_or_insert((front.0 as isize, size));
            // Mudou de tamanho no mesmo monitor: a pessoa puxa a borda, nao a janela.
            let resizing = was.1 != size && self.panes.is_empty() && !IsZoomed(front).as_bool() && (was.1.0 == size.0 || was.1.1 == size.1);
            let key = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
            let held = match z.hold { 0 => key(VK_SHIFT), 1 => key(VK_CONTROL), _ => true };
            if resizing || !held { self.panes.clear(); return; }
            let m = MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST);
            if self.panes.is_empty() || self.mon != m.0 as isize {
                self.panes.clear();
                self.mon = m.0 as isize;
                INK.set(ink);
                if let Some((name, work, k)) = screen(m) { for (n, p) in z.parts(&name).iter().enumerate() { if let Ok(p) = Pane::new(rect(work, *p, (z.gap * k) as i32), n) { self.panes.push(p); } } }
            }
            // Areas podem se cobrir: vale a menor sob o mouse.
            let best = self.panes.iter().enumerate().filter(|p| PtInRect(&p.1.rect, c).as_bool()).min_by_key(|p| (p.1.rect.right - p.1.rect.left) as i64 * (p.1.rect.bottom - p.1.rect.top) as i64).map(|p| p.0);
            for (n, p) in self.panes.iter_mut().enumerate() { p.look(Some(n) == best); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Com uma janela de teste "Alvo Glass" aberta: cargo test volta_ao_lugar -- --ignored --nocapture
    #[test]
    #[ignore]
    fn volta_ao_lugar() {
        unsafe { let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
        let h = mesa::task_windows().into_iter().find(|h| mesa::title_of(*h) == "Alvo Glass").expect("a janela de teste");
        let seats: Vec<Seat> = take().into_iter().filter(|s| s.path == path_of(h)).collect();
        assert_eq!(seats.len(), 1, "ha outra janela do mesmo programa");
        let at = |h| { let mut r = RECT::default(); unsafe { let _ = GetWindowRect(h, &mut r); } r };
        let was = at(h);
        unsafe { let _ = SetWindowPos(h, HWND_TOP, was.left + 200, was.top + 150, 600, 400, SWP_NOACTIVATE | SWP_NOZORDER); }
        std::thread::sleep(Duration::from_millis(300));
        let moved = at(h);
        restore(&Set { name: "t".into(), seats }, false);
        std::thread::sleep(Duration::from_millis(1500));
        println!("antes {was:?}\nmexida {moved:?}\nvoltou {:?}", at(h));
    }
    #[test]
    fn as_areas_tem_o_mesmo_espaco() {
        let w = RECT { left: 100, top: 0, right: 1108, bottom: 808 };
        let (a, b) = (rect(w, READY[0].1[0], 8), rect(w, READY[0].1[1], 8));
        assert_eq!((a, b), (RECT { left: 108, top: 8, right: 600, bottom: 800 }, RECT { left: 608, top: 8, right: 1100, bottom: 800 }));
        for (n, parts) in READY { let all: f32 = parts.iter().map(|p| p[2] * p[3]).sum(); assert!((all - 1.0).abs() < 0.001, "{n} cobre a tela"); }
        let r = RECT { left: 300, top: 100, right: 700, bottom: 500 };
        let p = part_of(w, r);
        assert_eq!(rect(w, p, 0), r, "guardar e voltar da no mesmo lugar");
    }
    #[test]
    fn cada_janela_em_um_lugar() {
        let s = |p: &str| Seat { path: p.into(), ..Default::default() };
        let open = ["C:\\A.exe", "C:\\b.exe", "c:\\a.exe"].map(String::from);
        assert_eq!(seat(&[s("c:\\a.exe"), s("C:\\a.exe"), s("c:\\a.exe"), s("c:\\b.exe")], &open, &mut vec![]), [Some(0), Some(2), None, Some(1)]);
        let mut z = Zones { gap: f32::NAN, maps: vec![Map { mon: "x".into(), parts: vec![[0.9, 0.0, 0.5, 2.0], [f32::NAN; 4]] }], ..Default::default() };
        z.sane();
        assert_eq!((z.gap, z.maps[0].parts.len(), z.parts("outro").len()), (8.0, 1, 0));
        assert!(z.maps[0].parts[0][0] + z.maps[0].parts[0][2] <= 1.0001);
    }
}
