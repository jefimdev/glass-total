//! O motor: uma janela transparente, que nao recebe cliques, por cima de cada alvo (barra, janela ativa, terminal, apps).
use crate::{apply::{Paths, Res}, config::{Layer, Style}, gpu::{self, Gpu}, mesa::{self, Mesa}, poupar::{self, Seen}};
use std::{collections::HashMap, time::{Duration, Instant, SystemTime}};
use windows::{core::{w, Interface, HSTRING, PWSTR}, Win32::{Foundation::*, Graphics::{Direct3D11::ID3D11Texture2D, DirectComposition::*, Dwm::*,
    Dxgi::{Common::*, *}, Gdi::*}, System::{LibraryLoader::GetModuleHandleW, Threading::*}, UI::{HiDpi::*, WindowsAndMessaging::*}}};

const MAX: usize = 32;
fn e(x: windows::core::Error) -> String { x.to_string() }
pub fn name(p: &Paths, what: &str) -> HSTRING { HSTRING::from(format!("Local\\GlassTotal{}{what}{}", crate::casa::TAG, if p.sandbox { "Teste" } else { "" })) }

pub fn running(p: &Paths) -> bool { taken(p, "Motor") }
pub fn taken(p: &Paths, what: &str) -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name(p, what)).map(|h| { let _ = CloseHandle(h); }).is_ok() }
}
pub fn start(p: &Paths) -> Res<()> {
    if running(p) { return Ok(()); }
    crate::casa::blocked(p)?;
    std::process::Command::new(std::env::current_exe().map_err(|e| e.to_string())?).arg("--motor").spawn().map(|_| ()).map_err(|e| e.to_string())
}
pub fn start_at(exe: &std::path::Path) -> Res<()> { std::process::Command::new(exe).arg("--motor").spawn().map(|_| ()).map_err(|e| e.to_string()) }
/// Pede para o motor sair e espera, para que o exe possa ser trocado.
pub fn stop(p: &Paths) {
    unsafe { if let Ok(h) = OpenEventW(EVENT_MODIFY_STATE, false, &name(p, "Parar")) { let _ = SetEvent(h); let _ = CloseHandle(h); } }
    for _ in 0..60 { if !running(p) && !taken(p, "Fundo") { break; } std::thread::sleep(Duration::from_millis(50)); }
}

/// Uma janela que pode receber a camada.
#[derive(Clone)]
struct Win { hwnd: HWND, class: String, exe: String, /** o programa, com a pasta */ path: String, tool: bool, max: bool }

/// Que visual a janela recebe: app com regra, barra, terminal, ativa, outras.
fn pick<'a>(l: &'a Layer, class: &str, exe: &str, tool: bool, max: bool, active: bool) -> Option<&'a Style> {
    if class == "topbar" || class == "topbar_second" || crate::casa::SOLO && ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&class) { return l.bar.on.then_some(&l.bar.style); }
    if tool || (max && !l.maximized) { return None; }
    if let Some(r) = l.apps.iter().find(|r| same_exe(&r.exe, exe)) { return r.on.then_some(&r.style); }
    let s = if class == "CASCADIA_HOSTING_WINDOW_CLASS" && l.terminal.on { &l.terminal } else if active { &l.active } else { &l.others };
    s.on.then_some(&s.style)
}
pub fn same_exe(rule: &str, exe: &str) -> bool {
    let n = |s: &str| s.trim().to_lowercase().trim_end_matches(".exe").to_string();
    !n(rule).is_empty() && n(rule) == n(exe)
}

pub fn class_of(h: HWND) -> String { let mut b = [0u16; 128]; let n = unsafe { GetClassNameW(h, &mut b) }; String::from_utf16_lossy(&b[..n.max(0) as usize]) }
fn exe_of(path: &str) -> String { path.rsplit('\\').next().unwrap_or("").to_lowercase() }
fn path_of(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let (mut b, mut n) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if ok { String::from_utf16_lossy(&b[..n as usize]) } else { String::new() }
    }
}
pub fn frame_rect(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).ok()?; }
    (r.right - r.left >= 40 && r.bottom - r.top >= 16).then_some(r)
}
pub fn cloaked(h: HWND) -> bool {
    let mut c = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as _, 4).is_ok() && c != 0 }
}
pub fn topmost(h: HWND) -> bool { unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 } }
/// `top` esta acima de `h` na pilha de janelas.
pub fn over_it(h: HWND, top: HWND) -> bool {
    let mut w = h;
    for _ in 0..200 { match unsafe { GetWindow(w, GW_HWNDPREV) } { Ok(p) if p == top => return true, Ok(p) => w = p, Err(_) => return false } }
    false
}
fn shown(h: HWND) -> bool { (unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() }) && !cloaked(h) }

/// As janelas a vista, da frente para o fundo.
pub fn frames() -> Vec<RECT> { windows_now(&mut HashMap::new()).into_iter().filter(|w| !w.tool).filter_map(|w| frame_rect(w.hwnd)).collect() }
/// Os apps abertos agora, para o painel oferecer.
pub fn open_apps() -> Vec<String> {
    let mut v: Vec<String> = windows_now(&mut HashMap::new()).into_iter().filter(|w| !w.tool).map(|w| w.exe).filter(|e| !e.is_empty() && e != crate::casa::EXE).collect();
    v.sort();
    v.dedup();
    v
}
/// As janelas a vista, para saber se ha um jogo entre elas.
pub fn seen() -> Vec<Seen> { windows_now(&mut HashMap::new()).iter().filter_map(seen_as).collect() }
fn seen_as(w: &Win) -> Option<Seen> { (!w.tool && w.exe != crate::casa::EXE).then(|| Seen { hwnd: w.hwnd, exe: w.exe.clone(), path: w.path.clone() }) }

fn windows_now(exes: &mut HashMap<u32, String>) -> Vec<Win> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<HWND>)).push(h); true.into() }
    let mut all: Vec<HWND> = Vec::new();
    unsafe { let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize)); }
    let mut seen = Vec::new();
    let out = all.into_iter().filter(|h| shown(*h) && frame_rect(*h).is_some()).filter_map(|hwnd| {
        let class = class_of(hwnd);
        if ["GlassTotalCamada", "GlassTotalFundo", "Progman", "WorkerW"].contains(&class.as_str()) || class == "Shell_TrayWnd" && !crate::casa::SOLO { return None; }
        let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        let tool = ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) != 0;
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)); }
        seen.push(pid);
        let path = exes.entry(pid).or_insert_with(|| path_of(pid)).clone();
        Some(Win { hwnd, class, exe: exe_of(&path), path, tool, max: unsafe { IsZoomed(hwnd).as_bool() } })
    }).collect();
    exes.retain(|p, _| seen.contains(p)); // um pid pode voltar com outro programa
    out
}

/// Maximizada de verdade. Apps que desenham a propria moldura (Discord, por exemplo) podem nao ter a do Windows, mas aceitam mudar de tamanho; a tela cheia tira as duas.
pub fn maxed(h: HWND) -> bool { unsafe { IsZoomed(h).as_bool() && !IsIconic(h).as_bool() && has_frame(GetWindowLongW(h, GWL_STYLE) as u32) } }
pub fn has_frame(style: u32) -> bool { style & WS_CAPTION.0 == WS_CAPTION.0 || style & WS_THICKFRAME.0 != 0 }
/// Todos os monitores com um app em tela cheia a vista, mesmo que a pessoa esteja usando outra janela. Uma janela comum na frente dele o cobre.
pub fn fulls(front: HWND) -> Vec<isize> {
    let mut seen: Vec<(isize, bool)> = Vec::new();
    for h in std::iter::once(front).filter(|h| fullscreen(*h).is_some()).chain(mesa::task_windows()) {
        if !shown(h) || unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 } & WS_EX_TRANSPARENT.0 != 0 { continue; }
        let full = fullscreen(h).is_some();
        // Uma janela pequena sempre no topo nao tira o video da tela cheia.
        if !full && topmost(h) { continue; }
        let m = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }.0 as isize;
        if !seen.iter().any(|s| s.0 == m) { seen.push((m, full)); }
    }
    seen.into_iter().filter(|s| s.1).map(|s| s.0).collect()
}

/// Os monitores tomados por um app em tela cheia.
pub fn fullscreen(front: HWND) -> Option<HMONITOR> {
    let r = frame_rect(front)?;
    if ["Progman", "WorkerW"].contains(&class_of(front).as_str()) { return None; }
    unsafe {
        // Com a barra recolhida, uma janela maximizada comum tambem cobre o monitor inteiro.
        if maxed(front) { return None; }
        let m = MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(m, &mut i).as_bool() { return None; }
        let b = i.rcMonitor;
        (r.left <= b.left && r.top <= b.top && r.right >= b.right && r.bottom >= b.bottom).then_some(m)
    }
}

/// O raio que a janela ja tem, a 100%.
fn window_radius(w: &Win, height: i32, scale: f32) -> f32 { radius_on(w, height, scale, crate::casa::ten()) }
fn radius_on(w: &Win, height: i32, scale: f32, ten: bool) -> f32 {
    if w.class.starts_with("topbar") { return (height as f32 / scale * 0.3).min(14.0); }
    // No Windows 10 as janelas tem cantos retos.
    if w.max || ten { return 0.0; }
    let mut p = 0i32;
    unsafe { let _ = DwmGetWindowAttribute(w.hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &mut p as *mut _ as _, 4); }
    match DWM_WINDOW_CORNER_PREFERENCE(p) { DWMWCP_DONOTROUND => 0.0, DWMWCP_ROUNDSMALL => 4.0, _ => 8.0 }
}

struct Over { hwnd: HWND, of: Win, style: Style, swap: IDXGISwapChain1, _t: IDCompositionTarget, _v: IDCompositionVisual,
    size: (i32, i32), rect: RECT, radius: f32, scale: f32, born: Instant, visible: bool, loose: bool, /** quando insistiu para passar na frente do alvo */ pushed: Option<Instant>, /** a batida e o tempo do ultimo quadro */ beat: f32, time: f32, last: Option<(RECT, Option<(i32, i32)>, bool)>, /** o miolo vazio do ultimo quadro */ hole: Option<[i32; 4]> }
impl Drop for Over { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.hwnd); } } }

struct Stage { gpu: Gpu, factory: IDXGIFactory2, comp: IDCompositionDevice }

impl Stage {
    fn new() -> windows::core::Result<Stage> {
        let gpu = Gpu::new()?;
        let dxgi: IDXGIDevice = gpu.device.cast()?;
        unsafe { Ok(Stage { factory: CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?, comp: DCompositionCreateDevice(&dxgi)?, gpu }) }
    }
    fn over(&self, of: Win, style: Style) -> windows::core::Result<Over> {
        unsafe {
            let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("GlassTotalCamada"), w!(""),
                WS_POPUP, 0, 0, 64, 64, None, None, GetModuleHandleW(None)?, None)?;
            let make = || -> windows::core::Result<_> {
                let d = DXGI_SWAP_CHAIN_DESC1 { Width: 64, Height: 64, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default() };
                let swap = self.factory.CreateSwapChainForComposition(&self.gpu.device, &d, None)?;
                let (t, v) = (self.comp.CreateTargetForHwnd(hwnd, true)?, self.comp.CreateVisual()?);
                v.SetContent(&swap)?;
                t.SetRoot(&v)?;
                self.comp.Commit()?;
                Ok((swap, t, v))
            };
            match make() {
                Ok((swap, t, v)) => Ok(Over { hwnd, of, style, swap, _t: t, _v: v, size: (64, 64), rect: RECT::default(), radius: 8.0, scale: 1.0, born: Instant::now(), visible: false, loose: false, pushed: None, beat: 0.0, time: -1.0, last: None, hole: None }),
                Err(x) => { let _ = DestroyWindow(hwnd); Err(x) }
            }
        }
    }

    fn frame(&self, o: &mut Over, real: Option<RECT>, time: f32, cursor: POINT, hide: bool, beat: f32) -> windows::core::Result<()> {
        let r = if hide || !shown(o.of.hwnd) { None } else { real.or_else(|| frame_rect(o.of.hwnd)) };
        let Some(r) = r else {
            if o.visible { unsafe { let _ = ShowWindow(o.hwnd, SW_HIDE); } o.visible = false; o.last = None; }
            return Ok(());
        };
        // Voltou a aparecer (a barra que abriu, por exemplo): acende aos poucos, em vez de surgir pronta.
        if !o.visible { o.born = Instant::now(); }
        let m = (o.style.margin() * o.scale).ceil() as i32;
        let (x, y, wd, ht) = (r.left - m, r.top - m, r.right - r.left + 2 * m, r.bottom - r.top + 2 * m);
        // So acompanha o cursor quando ele esta perto: longe, nada muda e nada e redesenhado.
        let near = (o.style.mouse_radius * o.scale * 1.8) as i32;
        let cur = (o.style.mouse > 0.0 && cursor.x > r.left - near && cursor.x < r.right + near && cursor.y > r.top - near && cursor.y < r.bottom + near)
            .then_some((cursor.x - x, cursor.y - y));
        let fade = (o.born.elapsed().as_secs_f32() / 0.2).min(1.0);
        let key = (r, cur, fade >= 1.0);
        // Com o tempo parado, no modo jogo e na bateria, o desenho fica como esta.
        let draw = o.style.animated() && time != o.time || fade < 1.0 || o.last != Some(key) || beat != o.beat;
        (o.beat, o.time) = (beat, time);
        unsafe {
            // Em blocos de 64: redimensionar a janela nao recria os buffers a cada pixel.
            let need = ((wd + 63) / 64 * 64, (ht + 63) / 64 * 64);
            if need != o.size {
                self.gpu.ctx.OMSetRenderTargets(None, None);
                self.gpu.ctx.Flush();
                o.swap.ResizeBuffers(0, need.0 as u32, need.1 as u32, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                (o.size, o.hole) = (need, None);
            }
            if draw {
                let tex: ID3D11Texture2D = o.swap.GetBuffer(0)?;
                let st = if beat > 0.0 { std::borrow::Cow::Owned(o.style.beat(beat)) } else { std::borrow::Cow::Borrowed(&o.style) };
                let p = gpu::params_in(&st, o.style.margin(), [m as f32, m as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32], o.radius, o.scale, time,
                    cur.map(|c| (c.0 as f32, c.1 as f32)), fade);
                let (wide, tall) = (need.0 as u32, need.1 as u32);
                let hole = self.gpu.draw(&self.gpu.target(&tex)?, wide, tall, &p);
                // Com o mesmo miolo vazio de antes, o Windows so precisa juntar a moldura de novo.
                let mut dirty: Vec<RECT> = if hole.is_some() && hole == o.hole { gpu::strips(wide, tall, hole).into_iter().map(|[left, top, right, bottom]| RECT { left, top, right, bottom }).collect() } else { Vec::new() };
                o.swap.Present1(0, DXGI_PRESENT(0), &DXGI_PRESENT_PARAMETERS { DirtyRectsCount: dirty.len() as u32, pDirtyRects: dirty.as_mut_ptr(), ..Default::default() }).ok()?;
                o.hole = hole;
                o.last = Some(key);
            }
            // Logo acima do alvo: janelas na frente dele continuam cobrindo a camada.
            let above = GetWindow(o.of.hwnd, GW_HWNDPREV).unwrap_or_default();
            let level = topmost(o.of.hwnd);
            if topmost(o.hwnd) != level {
                let _ = SetWindowPos(o.hwnd, if level { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            // `loose`: a vizinha de cima nao deixou (janela com mais privilegio); basta estar em algum lugar acima do alvo.
            let placed = above == o.hwnd || (o.loose && over_it(o.of.hwnd, o.hwnd));
            if !placed || o.rect != r || !o.visible {
                let after = if above.is_invalid() || (!level && topmost(above)) { HWND_TOP } else { above };
                let place = |after, z| SetWindowPos(o.hwnd, after, x, y, need.0, need.1, SWP_NOACTIVATE | SWP_SHOWWINDOW | z);
                if placed { let _ = place(HWND_TOP, SWP_NOZORDER); } else {
                    o.loose = place(after, SET_WINDOW_POS_FLAGS(0)).is_err();
                    if o.loose { let _ = place(if level { HWND_TOPMOST } else { HWND_TOP }, SET_WINDOW_POS_FLAGS(0)); }
                    // Na frente de uma janela de administrador, o Windows aceita o pedido e nao faz nada: a camada ficaria atras dela.
                    // Passar por "sempre no topo" e voltar a deixa na frente das comuns.
                    if !level && !over_it(o.of.hwnd, o.hwnd) && o.pushed.is_none_or(|t| t.elapsed().as_secs() >= 1) {
                        o.pushed = Some(Instant::now());
                        for z in [HWND_TOPMOST, HWND_NOTOPMOST] { let _ = place(z, SET_WINDOW_POS_FLAGS(0)); }
                        o.loose = true;
                    }
                }
                (o.rect, o.visible) = (r, true);
            }
        }
        Ok(())
    }
}

impl Over {
    fn update(&mut self, w: Win, st: &Style) {
        let scale = unsafe { GetDpiForWindow(w.hwnd) }.max(96) as f32 / 96.0;
        if let Some(r) = frame_rect(w.hwnd) { self.radius = window_radius(&w, r.bottom - r.top, scale); }
        if self.style != *st || self.scale != scale { (self.last, self.rect) = (None, RECT::default()); self.style = st.clone(); } // a margem muda com o estilo: posiciona de novo
        (self.scale, self.of) = (scale, w);
    }
}

/// Roda ate alguem desligar a camada ou pedir para parar.
pub fn run(p: &Paths) -> Res<()> {
    crate::casa::blocked(p)?;
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _one = CreateMutexW(None, false, &name(p, "Motor")).map_err(e)?;
        if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        // Em "Automatico", o idioma do Windows pode ter mudado.
        if p.load_config().is_ok() { let _ = crate::install::sync(p); }
        crate::casa::guard(p);
        crate::atualiza::watch(p);
        crate::ui::novidades::watch(p);
        let quit = CreateEventW(None, true, false, &name(p, "Parar")).map_err(e)?;
        // O pedido era para o motor anterior: se outro processo ainda segura o aviso, este sairia na hora, sem erro.
        let _ = ResetEvent(quit);
        unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_NCHITTEST { return LRESULT(HTTRANSPARENT as isize); }
            DefWindowProcW(h, m, w, l)
        }
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: GetModuleHandleW(None).map_err(e)?.into(), lpszClassName: w!("GlassTotalCamada"), ..Default::default() });
        mesa::register().map_err(e)?;
        log_panics(p);
        // Um driver que reinicia ou se atualiza derruba a GPU por um tempo: com a barra original de volta, continua tentando.
        // Um erro do proprio programa nao melhora sozinho: desiste antes.
        let (mut fails, mut bugs) = (Vec::<Instant>::new(), 0);
        loop {
            let why = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| show(p, quit))) {
                Ok(Ok(())) => { let _ = p.hide_original(false); return Ok(()); }
                Ok(Err(x)) => crate::idioma::with("placa de vídeo: {}", &x.to_string()),
                Err(_) => { bugs += 1; format!("{}: erros.txt", p.data.display()) }
            };
            crate::pulso::want(false);
            crate::teclas::set(Default::default());
            fails.retain(|t| t.elapsed() < Duration::from_secs(600));
            fails.push(Instant::now());
            if fails.len() >= 3 { let _ = p.hide_original(false); }
            if fails.len() > 20 || bugs > 3 { return Err(why); }
            if WaitForSingleObject(quit, if fails.len() < 3 { 1000 } else { 15_000 }) == WAIT_OBJECT_0 { let _ = p.hide_original(false); return Ok(()); }
        }
    }
}
/// Onde o programa quebrou, para dar para corrigir. So o lugar no codigo: a mensagem poderia trazer um texto da pessoa.
pub fn log_panics(p: &Paths) {
    let p = p.clone();
    std::panic::set_hook(Box::new(move |i| {
        log(&p, &i.location().map_or("?".into(), |l| format!("{}:{}", l.file(), l.line())));
    }));
}
/// Uma linha em erros.txt, com a versao e a hora.
fn log(p: &Paths, what: &str) {
    use std::io::Write;
    let f = p.data.join("erros.txt");
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > 32 << 10) { let _ = std::fs::remove_file(&f); }
    let n = crate::dados::now();
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) { let _ = writeln!(o, "{} {:02}/{:02} {:02}:{:02} {what}", env!("CARGO_PKG_VERSION"), n.day, n.month, n.h, n.m); }
}
/// O fundo caiu de um jeito que ele mesmo nao pode contar (o driver da placa, por exemplo). Os erros comuns (1) e os do programa (101) ele ja anotou.
fn crashed(code: i32) -> Option<String> { (![0, 1, 101].contains(&code)).then(|| format!("fundo vivo: caiu, codigo 0x{:08X}", code as u32)) }

unsafe fn show(p: &Paths, quit: HANDLE) -> windows::core::Result<()> {
    let stage = Stage::new()?;
    let file = p.config_file();
    let stamp = || -> Option<SystemTime> { std::fs::metadata(&file).ok()?.modified().ok() };
    let (mut read, mut all) = (stamp(), p.load_config().unwrap_or_default());
    // `now_on`: a configuracao com o perfil do app em uso por cima e a barra de cada monitor.
    let (mut now_on, mut rule, mut mons) = (all.clone(), None::<usize>, Vec::new());
    let mut desk: Option<Mesa> = None;
    let mut drag = crate::areas::Drag::default();
    let mut cover = None;
    // O fundo vivo e outro processo: se ele travar, a area de trabalho e o motor seguem.
    let mut wall: Option<(std::process::Child, Instant)> = None;
    let mut fell: Option<i32> = None;
    let (mut fresh, mut told, mut well) = (true, false, false);
    let mut spectrum = false;
    // Com um jogo aberto, ou na bateria: o aviso para o fundo, e o tempo em que os efeitos pararam.
    let (mut saving, mut flag, mut held) = (false, poupar::Flag::default(), 0.0f32);
    let (mut overs, mut exes): (Vec<Over>, _) = (Vec::new(), HashMap::new());
    let (t0, mut looked, mut front, mut full, mut taken) = (Instant::now(), None::<Instant>, HWND::default(), None, Vec::new());
    while all.alive() && WaitForSingleObject(quit, 0) != WAIT_OBJECT_0 {
        let began = Instant::now();
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&msg); DispatchMessageW(&msg); }
        let now = GetForegroundWindow();
        if now != front || looked.is_none_or(|t| t.elapsed() > Duration::from_millis(200)) || desk.as_ref().is_some_and(Mesa::hurry) {
            let s = stamp();
            if s != read { if let Ok(c) = p.load_config() { all = c; read = s; fresh = true; } }
            // Le de novo antes de gravar: o painel pode ter acabado de mudar algo.
            if all.auto.due(crate::dados::now()).is_some() { let mut turned = false; if let Ok(c) = p.edit(|c| { turned = crate::tema::turn(p, c, crate::dados::now()); turned }) { if turned { all = c; read = stamp(); fresh = true; } } }
            if fresh { crate::semana::want(p, &all.week); }
            (front, looked) = (now, Some(began));
            let list = windows_now(&mut exes);
            let exe = list.iter().find(|w| w.hwnd == front).map(|w| w.exe.clone()).unwrap_or_else(|| { let mut pid = 0; GetWindowThreadProcessId(front, Some(&mut pid)); if pid == 0 { String::new() } else { exe_of(&path_of(pid)) } });
            // Abrir o menu, um cartao ou o painel nao desfaz o perfil do app em que a pessoa esta.
            let next = if (exe == crate::casa::EXE || front.is_invalid()) && !fresh { rule } else { crate::regras::pick(&all.rules, &exe, &list.iter().filter(|w| !w.tool).map(|w| w.exe.as_str()).collect::<Vec<_>>()) };
            let seen = mesa::screens();
            let skin = desk.as_ref().filter(|_| all.desk.play.all).and_then(|d| d.cover());
            if skin != cover { (cover, fresh) = (skin, true); }
            if fresh || next != rule || seen != mons {
                (rule, mons, fresh) = (next, seen, true);
                now_on = match rule.and_then(|r| all.rules.get(r)) { Some(r) => crate::regras::wear(p, &all, r), None => all.clone() };
                if let Some((colors, accent)) = cover {
                    let d = &mut now_on.desk;
                    for k in d.bars_mut().map(|b| &mut b.skin) { k.accent = accent; k.style.colors = colors; }
                    for k in [&mut d.menu.skin, &mut d.peek.skin, &mut d.hub.skin, &mut d.swap.skin, &mut d.osd.skin].into_iter().chain(d.pieces.iter_mut().map(|p| &mut p.skin)) { k.accent = accent; k.style.colors = colors; }
                }
                now_on.desk.settle(&mons);
                let d = &now_on.desk;
                crate::teclas::set(crate::teclas::Want { shot: d.shots.key, zones: d.zones.on && d.zones.keys, notices: d.bar.on && d.notices.on && d.notices.key, text: d.shots.text, rec: d.rec.key, play: d.bar.on && d.play.keys });
                spectrum = (all.layer.pulse.on && all.alive()) || now_on.desk.bar.on && now_on.desk.at.iter().filter_map(|a| a.1.as_ref()).any(|b| [&b.left, &b.center, &b.right].iter().any(|l| l.contains(&crate::config::Module::Espectro)));
            }
            let all = &now_on;
            saving = (all.save.game || all.save.battery) && poupar::now(&all.save, &list.iter().filter_map(seen_as).collect::<Vec<_>>(), front).is_some();
            flag.set(p, saving);
            // Ele tenta de novo a cada 8 s: o mesmo codigo entra uma vez so.
            if let Some(c) = wall.as_mut().and_then(|w| w.0.try_wait().ok().flatten()).and_then(|s| s.code()).filter(|c| fell != Some(*c)) { if let Some(t) = crashed(c) { fell = Some(c); log(p, &t); } }
            if all.desk.wall.on && wall.as_mut().is_none_or(|w| w.1.elapsed() > Duration::from_secs(8) && !matches!(w.0.try_wait(), Ok(None))) {
                wall = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg("--fundo").spawn()).ok().map(|c| (c, Instant::now()));
            } else if !all.desk.wall.on && wall.as_mut().is_some_and(|w| !matches!(w.0.try_wait(), Ok(None))) { wall = None; }
            crate::pulso::want(!(saving && all.save.sound) && (spectrum || desk.as_ref().is_some_and(|d| d.listens(&all.desk))));
            full = if all.layer.pause_fullscreen { fullscreen(front) } else { None };
            taken = fulls(front);
            if all.desk.bar.on || all.desk.pieces_on {
                if desk.is_none() { desk = Some(Mesa::new(&stage.gpu, p)?); }
                desk.as_mut().unwrap().sync(&stage.gpu, &stage.factory, &all.desk, p, front, fresh)?;
            } else if desk.take().is_some() { let _ = p.hide_original(false); }
            fresh = false;
            let mut keep: Vec<Over> = Vec::new();
            for w in list {
                if keep.len() >= MAX { break; }
                // O painel tambem fica sem efeitos, para o tema nao atrapalhar a leitura.
                let panel = w.exe == crate::casa::EXE && !w.class.starts_with("GlassTotal");
                let own = [mesa::BAR, mesa::PIECE, mesa::MENU, mesa::PEEK, mesa::FLY, mesa::SWAP, mesa::TOAST, mesa::SHADE, mesa::HAND, mesa::WAVE].contains(&w.class.as_str());
                let st = if own { desk.as_ref().and_then(|d| d.style_of(w.hwnd, &all.desk)) }
                    else if all.layer.on && !panel { pick(&all.layer, &w.class, &w.exe, w.tool, w.max, w.hwnd == front).cloned() } else { None };
                let Some(st) = st else { continue };
                keep.push(match overs.iter().position(|o| o.of.hwnd == w.hwnd) {
                    Some(i) => { let mut o = overs.swap_remove(i); o.update(w, &st); o }
                    None => { let mut o = stage.over(w.clone(), st.clone())?; o.update(w, &st); o }
                });
            }
            overs = keep;
        }
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let all = &now_on;
        let beat = if all.layer.pulse.on { crate::pulso::beat() * all.layer.pulse.strength } else { 0.0 };
        for k in crate::teclas::asked() {
            use crate::teclas::Key;
            match k {
                Key::Shot => mesa::shoot(),
                Key::Text => mesa::spawn(&["--recortar", "texto"]),
                Key::Rec => mesa::spawn(&["--recortar", "gravar"]),
                Key::Play | Key::Louder | Key::Softer => if let Some(d) = &desk { d.order(match k { Key::Play => crate::dados::Order::Play, Key::Louder => crate::dados::Order::Player(0.05), _ => crate::dados::Order::Player(-0.05) }); },
                Key::Zone(n) => crate::areas::send(GetForegroundWindow(), n as usize, &all.desk.zones),
                Key::Notices => if let Some(d) = desk.as_mut().filter(|_| full.is_none()) { d.call_notices(&all.desk); },
            }
        }
        drag.step(&all.desk.zones, all.desk.bar.skin.accent, cursor);
        if let Some(d) = &mut desk { d.frame(&all.desk, p, cursor, full, &taken)?; if !told { told = true; crate::casa::mark(p, "barra na tela"); } }
        let still = saving && all.save.still;
        if !still { held = t0.elapsed().as_secs_f32(); }
        // A luz do mouse tambem para: para os efeitos, ele esta longe.
        let light = if still { POINT { x: i32::MIN / 2, y: i32::MIN / 2 } } else { cursor };
        for o in &mut overs {
            let hide = ![mesa::PIECE, mesa::SWAP, mesa::TOAST].contains(&o.of.class.as_str()) && all.layer.pause_fullscreen && taken.contains(&(MonitorFromWindow(o.of.hwnd, MONITOR_DEFAULTTONEAREST).0 as isize))
                || desk.as_ref().is_some_and(|d| d.folded(o.of.hwnd));
            stage.frame(o, desk.as_ref().and_then(|d| d.drawn(o.of.hwnd)), held, light, hide, if if o.of.exe == crate::casa::EXE { all.layer.pulse.own } else { all.layer.pulse.windows } { beat } else { 0.0 })?;
        }
        if !well && t0.elapsed() > Duration::from_secs(5) { well = true; crate::atualiza::alive(p); }
        // No ambiente de teste, anota os quadros lentos.
        if p.sandbox && began.elapsed().as_millis() >= 10 {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p.data.join("quadros.txt")) { let _ = writeln!(f, "{:.1} {:.1}", t0.elapsed().as_secs_f32() * 1000.0, began.elapsed().as_secs_f32() * 1000.0); }
        }
        // Com som pulsando, alguem pode estar olhando: os quadros continuam todos.
        // So contando a semana: nada a desenhar.
        let fps = if !all.shows() { 10 } else if all.layer.rest && beat == 0.0 && !desk.as_ref().is_some_and(Mesa::loud) && crate::atualiza::idle() > 60_000 { all.layer.fps.min(15) } else { all.layer.fps };
        let fps = if saving { fps.min(all.save.fps as u32) } else { fps };
        std::thread::sleep(Duration::from_secs_f32(1.0 / fps.clamp(10, 240) as f32).saturating_sub(began.elapsed()).max(Duration::from_millis(1)));
    }
    crate::pulso::want(false);
    crate::semana::want(p, &Default::default());
    crate::teclas::set(Default::default());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppRule, Slot};
    #[test]
    fn a_queda_do_fundo_e_contada() {
        assert_eq!(crashed(0xC0000005u32 as i32).unwrap(), "fundo vivo: caiu, codigo 0xC0000005");
        assert!([0, 1, 101].into_iter().all(|c| crashed(c).is_none()));
    }
    #[test]
    fn moldura_propria_nao_e_tela_cheia() {
        assert!(has_frame(WS_OVERLAPPEDWINDOW.0) && has_frame((WS_POPUP | WS_THICKFRAME).0));
        assert!(!has_frame(WS_POPUP.0) && !has_frame((WS_POPUP | WS_BORDER).0));
    }
    #[test]
    fn os_cantos_seguem_os_do_windows() {
        let w = |class: &str, max| Win { hwnd: HWND::default(), class: class.into(), exe: String::new(), path: String::new(), tool: false, max };
        assert_eq!((radius_on(&w("Notepad", false), 600, 1.0, false), radius_on(&w("Notepad", true), 600, 1.0, false)), (8.0, 0.0));
        assert_eq!(radius_on(&w("Notepad", false), 600, 1.0, true), 0.0, "no Windows 10 as janelas tem cantos retos");
        assert_eq!(radius_on(&w("topbar", false), 40, 1.0, true), 12.0, "a barra do WinRust se desenha redonda nos dois");
    }
    #[test]
    fn escolhe_o_visual_certo() {
        let mut l = Layer { others: Slot { on: false, ..Default::default() }, ..Default::default() };
        l.active.style.border = 5.0;
        l.terminal.style.border = 6.0;
        l.apps = vec![AppRule { exe: "Code".into(), on: true, style: Style { border: 7.0, ..Default::default() } }, AppRule { exe: "jogo.exe".into(), on: false, ..Default::default() }];
        let b = |l: &Layer, class: &str, exe: &str, tool, max, act| pick(l, class, exe, tool, max, act).map(|s| s.border);
        assert_eq!(b(&l, "topbar_second", "topbar.exe", true, false, false), Some(l.bar.style.border));
        assert_eq!(b(&l, "X", "code.exe", false, false, false), Some(7.0), "regra vale sem foco");
        assert_eq!(b(&l, "X", "jogo.exe", false, false, true), None, "regra desligada exclui o app");
        assert_eq!(b(&l, "CASCADIA_HOSTING_WINDOW_CLASS", "windowsterminal.exe", false, false, false), Some(6.0));
        assert_eq!(b(&l, "X", "a.exe", false, false, true), Some(5.0));
        assert_eq!(b(&l, "X", "a.exe", false, false, false), None);
        assert_eq!(b(&l, "X", "a.exe", false, true, true), None, "maximizada fica sem borda");
        assert_eq!(b(&l, "X", "a.exe", true, false, true), None);
        l.bar.on = false;
        assert_eq!(b(&l, "topbar", "topbar.exe", true, false, false), None);
    }
}
