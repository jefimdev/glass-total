//! Os icones da bandeja. Os programas mandam cada icone para a primeira janela "Shell_TrayWnd" que acham: esta fica na frente,
//! anota o icone e repassa a mensagem inteira a do WinRust, que segue completa e responde. Sem o WinRust, a janela nao existe.
//! O WinRust 0.9.0 toma qualquer outra janela dessas pela barra do Explorer: volta para a frente a cada segundo e deixa atalhos
//! (Win+Tab, PrintScreen) por conta de um Explorer que nao esta la. Com ele, a janela existe so por instantes, para coletar.
use crate::mesa::path_of;
use std::{cell::Cell, collections::{HashMap, HashSet}, mem::offset_of, sync::{atomic::{AtomicU64, Ordering::Relaxed}, mpsc, Arc, Mutex}, thread::JoinHandle, time::{Duration, Instant}};
use windows::{core::{w, HSTRING, PCWSTR, PWSTR}, Win32::{Foundation::*, Graphics::Gdi::*, System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{Controls::*, Input::KeyboardAndMouse::GetDoubleClickTime, WindowsAndMessaging::*}}};

const DATA: usize = 964;
const NOTIFY_STATE: u32 = 0x4EF;
/// A ultima resposta do WinRust a "posso notificar agora?"; 5: pode.
static STATE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(5);
unsafe extern "system" fn told(_: HWND, _: u32, _: usize, r: LRESULT) { if (1..=7).contains(&r.0) { STATE.store(r.0, Relaxed); } }

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Icon { pub id: u64, pub tip: String, /** o nome do programa */ pub key: String, /** largura, altura, BGRA */ pub img: Option<Arc<(u32, u32, Vec<u8>)>>, pub ver: u64,
    hwnd: isize, uid: u32, guid: [u8; 16], pid: u32, cb: u32, mode: u32, off: bool }

#[derive(Default)]
pub struct List { icons: Vec<Icon>, next: u64 }

static LIST: Mutex<List> = Mutex::new(List { icons: Vec::new(), next: 1 });
static CHANGES: AtomicU64 = AtomicU64::new(1);
/// Onde cada icone esta na tela, para o programa abrir o menu dele no lugar certo.
static PLACES: Mutex<Vec<(u64, RECT)>> = Mutex::new(Vec::new());

fn list() -> std::sync::MutexGuard<'static, List> { LIST.lock().unwrap_or_else(|e| e.into_inner()) }
pub fn version() -> u64 { CHANGES.load(Relaxed) }
pub fn icons() -> Vec<Icon> { list().icons.iter().filter(|i| !i.off && i.img.is_some()).cloned().collect() }
pub fn places(v: Vec<(u64, RECT)>) { *PLACES.lock().unwrap_or_else(|e| e.into_inner()) = v; }

fn word(d: &[u8], o: usize) -> u32 { u32::from_le_bytes(d[o..o + 4].try_into().unwrap()) }
fn guid(d: &[u8], o: usize) -> [u8; 16] { d[o..o + 16].try_into().unwrap() }
/// Volume, rede e energia do Explorer: a barra tem os proprios.
fn system(g: &[u8; 16]) -> bool { matches!(g[0], 0x73..=0x75) && g[1..] == [0xAE, 0x20, 0x78, 0xE3, 0x23, 0x29, 0x42, 0x82, 0xC1, 0xE4, 0x1C, 0xB6, 0x7D, 0x5B, 0x9C] }

impl List {
    fn at(&self, h: isize, uid: u32, g: &[u8; 16]) -> Option<usize> { self.icons.iter().position(|x| if *g != [0; 16] { x.guid == *g } else { x.guid == [0; 16] && x.hwnd == h && x.uid == uid }) }
    /// Uma mensagem do Shell_NotifyIcon: acao @4, janela @12, id @16, campos @20, aviso @24, icone @28, texto @32, estado @288, mascara @292, versao @808, guid @944.
    /// Devolve se algo que aparece mudou.
    fn take(&mut self, d: &[u8], owner: impl Fn(isize) -> (u32, String), image: impl Fn(isize) -> Option<(u32, u32, Vec<u8>)>, alive: impl Fn(isize) -> bool) -> bool {
        if d.len() < DATA { return false; }
        let (op, h, uid, flags) = (word(d, 4), word(d, 12) as i32 as isize, word(d, 16), word(d, 20));
        let g = if flags & 0x20 != 0 { guid(d, 944) } else { [0; 16] };
        let at = self.at(h, uid, &g);
        match (op, at) {
            (2, Some(i)) => { self.icons.remove(i); return true; }
            (4, Some(i)) => { self.icons[i].mode = word(d, 808); return false; }
            (0 | 1, _) => {}
            _ => return false,
        }
        let i = match at {
            Some(i) => i,
            None => {
                if h == 0 { return false; }
                let (pid, key) = owner(h);
                if pid == 0 || key == "topbar" || (key == "explorer" && system(&g)) { return false; }
                // O programa refez a janela dele: o icone antigo dela sai.
                self.icons.retain(|x| alive(x.hwnd));
                self.next += 1;
                self.icons.push(Icon { id: self.next, hwnd: h, uid, guid: g, pid, key, ..Default::default() });
                self.icons.len() - 1
            }
        };
        let x = &mut self.icons[i];
        let old = (x.tip.clone(), x.img.clone(), x.off);
        if h != 0 { (x.hwnd, x.uid) = (h, uid); }
        if flags & 1 != 0 { x.cb = word(d, 24); }
        if flags & 2 != 0 {
            let raw = word(d, 28) as i32 as isize;
            let new = if raw == 0 { None } else { image(raw).map(Arc::new) };
            // Um icone que nao deu para ler deixa o anterior; zero e o programa apagando o dele.
            if (raw == 0 || new.is_some()) && new != x.img { x.img = new; x.ver += 1; }
        }
        if flags & 4 != 0 { x.tip = String::from_utf16_lossy(&d[32..288].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>()); }
        if flags & 8 != 0 && word(d, 292) & 1 != 0 { x.off = word(d, 288) & 1 != 0; }
        at.is_none() || old != (x.tip.clone(), x.img.clone(), x.off)
    }
}

fn pid_of(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut p)); } p }
pub fn owner(h: isize) -> (u32, String) {
    let pid = pid_of(HWND(h as _));
    let p = path_of(pid).to_lowercase();
    (pid, p.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe").into())
}
fn alive(h: isize) -> bool { unsafe { IsWindow(HWND(h as _)).as_bool() } }

/// Os pixels de um icone, com a transparencia ja multiplicada.
fn pixels(h: isize) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let copy = CopyIcon(HICON(h as _)).ok()?;
        let mut i = ICONINFO::default();
        let ok = GetIconInfo(copy, &mut i).is_ok();
        let _ = DestroyIcon(copy);
        if !ok { return None; }
        let read = |b: HBITMAP| -> Option<(i32, i32, Vec<u8>)> {
            let mut m = BITMAP::default();
            if b.is_invalid() || GetObjectW(b, size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _)) == 0 || !(1..=512).contains(&m.bmWidth) || !(1..=1024).contains(&m.bmHeight) { return None; }
            let mut v = vec![0u8; (m.bmWidth * m.bmHeight * 4) as usize];
            let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: m.bmWidth, biHeight: -m.bmHeight, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let dc = GetDC(None);
            let n = GetDIBits(dc, b, 0, m.bmHeight as u32, Some(v.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            (n != 0).then_some((m.bmWidth, m.bmHeight, v))
        };
        let (color, mask) = (read(i.hbmColor), read(i.hbmMask));
        let _ = DeleteObject(i.hbmColor);
        let _ = DeleteObject(i.hbmMask);
        let (w, h, v) = match (color, mask) {
            (Some((w, h, mut v)), m) => {
                if v.chunks(4).all(|p| p[3] == 0) { let m = m.filter(|m| m.2.len() == v.len()); for (n, p) in v.chunks_mut(4).enumerate() { p[3] = if m.as_ref().is_some_and(|m| m.2[n * 4] != 0) { 0 } else { 255 }; } }
                (w, h, v)
            }
            // Preto e branco: a mascara e o desenho vem um embaixo do outro.
            (None, Some((w, h2, m))) => {
                let half = (w * (h2 / 2) * 4) as usize;
                let v = (0..half / 4).flat_map(|n| { let (a, c) = (m[n * 4] == 0, m[half + n * 4]); [c, c, c, if a { 255 } else { 0 }] }).collect();
                (w, h2 / 2, v)
            }
            _ => return None,
        };
        let v = v.chunks_exact(4).flat_map(|p| { let m = |c: u8| (c as u32 * p[3] as u32 / 255) as u8; [m(p[0]), m(p[1]), m(p[2]), p[3]] }).collect();
        Some((w as u32, h as u32, v))
    }
}

/// Avisa o programa do clique, com as mensagens que o Explorer manda.
#[derive(Clone, Copy, PartialEq)]
pub enum Press { Left, Right, Middle }
pub fn press(id: u64, b: Press) {
    let Some(i) = list().icons.iter().find(|i| i.id == id).cloned() else { return };
    if i.cb == 0 { return; }
    thread_local! { static LAST: Cell<(u64, u64)> = const { Cell::new((0, 0)) }; }
    unsafe {
        let _ = AllowSetForegroundWindow(i.pid); // para o menu dele vir para a frente
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let now = windows::Win32::System::SystemInformation::GetTickCount64();
        let double = b == Press::Left && LAST.get().0 == id && now - LAST.get().1 <= GetDoubleClickTime() as u64;
        LAST.set(if b == Press::Left && !double { (id, now) } else { (0, 0) });
        for m in sequence(b, i.mode, double) { let (w, l) = pack(&i, m, c); let _ = PostMessageW(HWND(i.hwnd as _), i.cb, WPARAM(w), LPARAM(l)); }
    }
}
fn sequence(b: Press, mode: u32, double: bool) -> Vec<u32> {
    let mut v = match b { Press::Left => vec![WM_LBUTTONDOWN, WM_LBUTTONUP], Press::Right => vec![WM_RBUTTONDOWN, WM_RBUTTONUP], Press::Middle => vec![WM_MBUTTONDOWN, WM_MBUTTONUP] };
    if mode >= 3 { match b { Press::Left => v.push(0x400), Press::Right => v.push(WM_CONTEXTMENU), _ => {} } }
    if double { v.push(WM_LBUTTONDBLCLK); }
    v
}
fn pack(i: &Icon, m: u32, c: POINT) -> (usize, isize) {
    if i.mode >= 4 { ((c.x as u16 as usize) | (c.y as u16 as usize) << 16, (m | (i.uid & 0xffff) << 16) as i32 as isize) } else { (i.uid as usize, m as isize) }
}

/// Onde o icone esta, na forma que o Shell_NotifyIconGetRect espera: acao @4, janela @16, id @20, guid @24.
fn where_is(d: &[u8]) -> Option<isize> {
    if d.len() < 40 { return None; }
    let id = { let l = list(); l.icons[l.at(word(d, 16) as i32 as isize, word(d, 20), &guid(d, 24))?].id };
    let r = PLACES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|p| p.0 == id)?.1;
    let (a, b) = match word(d, 4) { 1 => (r.left, r.top), 2 => (r.right - r.left, r.bottom - r.top), _ => return None };
    Some((a as u32 & 0xffff | (b as u32) << 16) as i32 as isize)
}

thread_local! { static HOST: Cell<isize> = const { Cell::new(0) }; static ASKING: Cell<bool> = const { Cell::new(false) }; static SLOW: Cell<Option<Instant>> = const { Cell::new(None) }; }
/// Quanto um programa espera pelo WinRust, e por quanto tempo ele fica de fora depois de nao responder.
const PATIENCE: u32 = 250;
const REST: Duration = Duration::from_secs(5);

fn pass(m: u32, w: WPARAM, l: LPARAM) -> Option<isize> { pass_in(m, w, l, PATIENCE, false) }
/// `must`: tenta mesmo com o WinRust de fora (o lugar de uma barra na tela e pedido uma vez so).
fn pass_in(m: u32, w: WPARAM, l: LPARAM, wait: u32, must: bool) -> Option<isize> {
    let h = HOST.get();
    if h == 0 { return None; }
    // Quem chama fica parado ate a resposta: com a barra do WinRust travada, todo programa que abre uma janela travaria junto.
    if !must && SLOW.get().is_some_and(|t| t.elapsed() < REST) {
        if m >= 0x400 { unsafe { let _ = SendNotifyMessageW(HWND(h as _), m, w, l); } } // o WinRust recebe quando voltar
        return None;
    }
    let mut out = 0usize;
    let was = ASKING.replace(true);
    let ok = unsafe { SendMessageTimeoutW(HWND(h as _), m, w, l, SMTO_ABORTIFHUNG, wait, Some(&mut out)).0 != 0 };
    ASKING.set(was);
    SLOW.set((!ok).then(Instant::now));
    ok.then_some(out as isize)
}
/// O recado veio do WinRust? Vale quem mandou e, no pedido de icone, o dono do icone.
fn from_host(w: WPARAM, what: usize, d: &[u8]) -> bool {
    let host = pid_of(HWND(HOST.get() as _));
    let same = |h: isize| h != 0 && pid_of(HWND(h as _)) == host;
    host != 0 && (same(w.0 as isize) || what == 1 && d.len() >= DATA && same(word(d, 12) as i32 as isize))
}
/// Pedimos os icones de novo e o Explorer ja os tem: ele recusa o repetido (o WinRust aceita). Para nos, e o icone chegando.
fn repeated(said: Option<isize>, what: usize, d: &[u8]) -> bool { crate::casa::SOLO && said == Some(0) && what == 1 && d.len() >= DATA && word(d, 4) == 0 }
unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_COPYDATA if l.0 != 0 => {
            let c = &*(l.0 as *const COPYDATASTRUCT);
            let d: &[u8] = if c.lpData.is_null() { &[] } else { std::slice::from_raw_parts(c.lpData as _, c.cbData as usize) };
            // Sem Explorer, o WinRust devolve a pergunta para ca: responder aqui evita um vai e vem sem fim.
            if c.dwData != 1 && ASKING.get() { return LRESULT(0); }
            if c.dwData == 3 { if let Some(r) = where_is(d) { return LRESULT(r); } }
            // Quem decide a resposta e o WinRust; se ele nao respondeu, vale o que foi anotado aqui.
            // Recado do proprio WinRust: ele esta parado esperando esta resposta, e devolver a pergunta travaria os dois.
            let said = if from_host(w, c.dwData, d) { None } else if c.dwData == 0 { pass_in(m, w, l, 800, true) } else { pass(m, w, l) };
            let said = if repeated(said, c.dwData, d) { Some(1) } else { said };
            if c.dwData == 1 && said != Some(0) && list().take(d, owner, pixels, alive) { CHANGES.fetch_add(1, Relaxed); }
            LRESULT(said.unwrap_or((c.dwData == 1 && d.len() >= DATA) as isize))
        }
        // O que os programas pedem direto a barra (progresso, nao perturbe...).
        // O proprio WinRust (0.9.1) faz esta pergunta parado a espera: devolver a ele travava os dois por 7 segundos, sem parar.
        NOTIFY_STATE => LRESULT(STATE.load(Relaxed)),
        0x400..=0xBFFF if ASKING.get() => LRESULT(0),
        0x400..=0xBFFF => LRESULT(pass(m, w, l).unwrap_or(0)),
        _ => DefWindowProcW(h, m, w, l),
    }
}

/// A janela do WinRust que recebe os icones.
fn winrust() -> Option<HWND> {
    let mut h = HWND::default();
    for _ in 0..16 {
        h = unsafe { FindWindowExW(None, h, w!("Shell_TrayWnd"), None).ok().filter(|h| !h.is_invalid())? };
        if owner(h.0 as isize).1 == crate::casa::HOST { return Some(h); }
    }
    None
}
unsafe fn windows() -> Vec<(HWND, u32)> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<(HWND, u32)>)).push((h, pid_of(h))); true.into() }
    let mut all = Vec::new();
    let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
    all
}
/// Pede aos programas que mandem os icones de novo (`only`: so a estes). O WinRust nao recebe o pedido: para ele nada mudou.
unsafe fn ask(own: HWND, host: HWND, only: Option<&[u32]>) {
    let (m, skip) = (RegisterWindowMessageW(w!("TaskbarCreated")), [pid_of(own), pid_of(host)]);
    for (h, p) in windows() { if !skip.contains(&p) && only.is_none_or(|o| o.contains(&p)) { let _ = PostMessageW(h, m, WPARAM(0), LPARAM(0)); } }
}

/// Quando coletar de novo por causa de um programa aberto depois: espera ele se ajeitar, e nao coleta a toda hora.
struct Fresh { known: HashSet<u32>, new: HashMap<u32, Instant>, last: Instant }
impl Fresh {
    fn due(&mut self, pids: &HashSet<u32>, now: Instant) -> Option<Vec<u32>> {
        self.known.retain(|p| pids.contains(p));
        self.new.retain(|p, _| pids.contains(p));
        for p in pids { if !self.known.contains(p) { self.new.entry(*p).or_insert(now); } }
        let ready = |t: &Instant| now - *t >= Duration::from_secs(3);
        if now - self.last < Duration::from_secs(15) || !self.new.values().any(ready) { return None; }
        let v: Vec<u32> = self.new.iter().filter(|x| ready(x.1)).map(|x| *x.0).collect();
        for p in &v { self.new.remove(p); self.known.insert(*p); }
        self.last = now;
        Some(v)
    }
}

/// Enquanto existir, os icones chegam aqui.
pub struct Tray { thread: u32, join: Option<JoinHandle<()>> }
impl Tray {
    pub fn new() -> Option<Tray> {
        let (tx, rx) = mpsc::channel();
        // Um fio so para isto: um quadro demorado na barra nao pode segurar os outros programas.
        let join = std::thread::Builder::new().name("bandeja".into()).spawn(move || unsafe { let mut m = MSG::default(); let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE); let _ = tx.send(GetCurrentThreadId()); serve(); }).ok()?;
        Some(Tray { thread: rx.recv_timeout(Duration::from_secs(5)).ok()?, join: Some(join) })
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe { let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)); }
        if let Some(j) = self.join.take() { let _ = j.join(); }
        list().icons.clear();
        places(Vec::new());
        CHANGES.fetch_add(1, Relaxed);
    }
}

/// A nossa janela da bandeja, para os outros fios.
static FRONT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Faz um pedido direto ao Explorer, com a nossa janela fora da frente so durante ele. O pedido de faixa leva um endereco que
/// so serve ao dono da janela achada: vindo deste mesmo programa e passando por ela, o Explorer nao o consegue ler.
pub fn aside<T>(f: impl FnOnce() -> T) -> T {
    let h = if crate::casa::SOLO { FRONT.load(Relaxed) } else { 0 };
    let put = |after| if h != 0 { unsafe { let _ = SetWindowPos(HWND(h as _), after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } };
    put(HWND_BOTTOM);
    let r = f();
    put(HWND_TOPMOST);
    r
}
/// O WinRust que passa na frente uma vez vai passar sempre. O Explorer so se poe na frente quando a barra dele muda: vira briga se insistir.
fn fight(passed: &mut Vec<Instant>, now: Instant) -> bool {
    passed.retain(|t| now - *t < Duration::from_secs(10));
    passed.push(now);
    passed.len() >= if crate::casa::SOLO { 6 } else { 1 }
}

unsafe fn serve() {
    let Ok(i) = GetModuleHandleW(None) else { return };
    let (class, prop) = (w!("Shell_TrayWnd"), w!("TaskbandHWND"));
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: i.into(), lpszClassName: class, ..Default::default() });
    let drop_own = |own: &mut HWND| if !own.is_invalid() { let _ = RemovePropW(*own, prop); FRONT.store(0, Relaxed); let _ = DestroyWindow(*own); *own = HWND::default(); };
    let mut own = HWND::default();
    let (mut born, mut tick) = (Instant::now(), 0u32);
    // `shy`: este WinRust briga pelo lugar, entao a janela so existe enquanto coleta. `want`: ha o que coletar (None = todos).
    let (mut shy, mut want, mut life) = (false, Some(None::<Vec<u32>>), Duration::from_millis(700));
    // Quando este WinRust foi achado: o Explorer passa os primeiros segundos arrumando a propria barra, e isso nao conta como briga.
    let (mut passed, mut met) = (Vec::<Instant>::new(), Instant::now());
    let mut fresh = Fresh { known: windows().iter().map(|w| w.1).collect(), new: HashMap::new(), last: Instant::now() };
    SetTimer(None, 0, 100, None);
    let mut msg = MSG::default();
    loop {
        if tick % 10 == 0 {
            let mut l = list();
            let n = l.icons.len();
            l.icons.retain(|x| alive(x.hwnd));
            if l.icons.len() != n { CHANGES.fetch_add(1, Relaxed); }
        }
        // O WinRust tira a janela dele quando o Explorer reinicia: esta sai junto, ou o Explorer novo nao assumiria a area de trabalho.
        if HOST.get() != 0 && !alive(HOST.get()) { drop_own(&mut own); HOST.set(0); }
        if HOST.get() == 0 && tick % 5 == 0 { if let Some(h) = winrust() { HOST.set(h.0 as isize); want = Some(None); met = Instant::now(); if crate::casa::SOLO { shy = false; passed.clear(); } } }
        if want.is_none() && tick % 10 == 5 {
            if let Some(v) = fresh.due(&windows().iter().map(|w| w.1).collect(), Instant::now()) { if shy { (want, life) = (Some(Some(v)), Duration::from_millis(400)); } }
        }
        if HOST.get() != 0 {
            let host = HWND(HOST.get() as _);
            // Sem esperar: a resposta chega sozinha em `told`.
            if tick % 50 == 0 { let _ = SendMessageCallbackW(host, NOTIFY_STATE, WPARAM(0), LPARAM(0), Some(told), 0); }
            if own.is_invalid() && want.is_some() {
                if let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, class, None, WS_POPUP, 0, 0, 0, 0, None, None, i, None) {
                    (own, born) = (h, Instant::now());
                    FRONT.store(h.0 as isize, Relaxed);
                    for m in [WM_COPYDATA, NOTIFY_STATE] { let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None); }
                    // Botoes e progresso da barra de tarefas tambem passam por aqui: direto ao WinRust, quem manda espera sem limite.
                    let _ = SetPropW(h, prop, HANDLE(h.0));
                }
            }
            if !own.is_invalid() {
                // Mesmo lugar da janela do WinRust: ha programas que abrem o menu por ela.
                let (mut r, mut o) = (RECT::default(), RECT::default());
                let _ = GetWindowRect(host, &mut r);
                let _ = GetWindowRect(own, &mut o);
                let first = FindWindowW(class, None).ok() == Some(own);
                // Na primeira volta ela ainda nao foi posta na frente; depois disso, foi o WinRust que passou.
                if !first && want.is_none() && !(crate::casa::SOLO && met.elapsed() < Duration::from_secs(15)) && fight(&mut passed, Instant::now()) { shy = true; }
                if r != o || !first { let _ = SetWindowPos(own, HWND_TOPMOST, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE); }
                if let Some(who) = want.take() { ask(own, host, who.as_deref()); }
                if shy && born.elapsed() >= life { drop_own(&mut own); }
            }
        }
        // Espera a proxima volta; as mensagens dos programas sao atendidas aqui dentro.
        loop {
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() { return drop_own(&mut own); }
            if msg.message == WM_TIMER && msg.hwnd.is_invalid() { break; }
            DispatchMessageW(&msg);
        }
        tick = tick.wrapping_add(1);
    }
}

/// O texto do icone sob o mouse.
pub struct Tip { hwnd: HWND, now: Option<(u64, String)> }
impl Tip {
    pub fn new() -> Option<Tip> {
        unsafe {
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_BAR_CLASSES });
            let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("tooltips_class32"), None, WS_POPUP | WINDOW_STYLE(TTS_NOPREFIX | TTS_ALWAYSTIP), 0, 0, 0, 0, None, None, GetModuleHandleW(None).ok()?, None).ok()?;
            let t = Tip { hwnd, now: None };
            t.send(TTM_ADDTOOLW, 0, "");
            SendMessageW(hwnd, TTM_SETMAXTIPWIDTH, WPARAM(0), LPARAM(400));
            Some(t)
        }
    }
    fn send(&self, m: u32, w: usize, s: &str) {
        let s = HSTRING::from(s);
        let i = TTTOOLINFOW { cbSize: offset_of!(TTTOOLINFOW, lpReserved) as u32, uFlags: TTF_TRACK | TTF_ABSOLUTE, uId: 1, lpszText: PWSTR(PCWSTR(s.as_ptr()).0 as _), ..Default::default() };
        unsafe { SendMessageW(self.hwnd, m, WPARAM(w), LPARAM(&i as *const _ as isize)); }
    }
    /// `at`: o icone na tela; `below`: o texto sai para baixo ou para cima.
    pub fn show(&mut self, what: Option<(u64, &str, RECT, bool)>) {
        let new = what.filter(|t| !t.1.trim().is_empty()).map(|t| (t.0, t.1.to_string()));
        if new == self.now { return; }
        if let (Some((_, s)), Some((_, _, r, below))) = (&new, what) {
            self.send(TTM_UPDATETIPTEXTW, 0, s);
            unsafe {
                self.send(TTM_TRACKACTIVATE, 1, "");
                let mut b = RECT::default();
                let _ = GetWindowRect(self.hwnd, &mut b);
                let (x, y) = ((r.left + r.right - (b.right - b.left)) / 2, if below { r.bottom + 6 } else { r.top - 6 - (b.bottom - b.top) });
                SendMessageW(self.hwnd, TTM_TRACKPOSITION, WPARAM(0), LPARAM((x as u16 as u32 | (y as u16 as u32) << 16) as i32 as isize));
            }
        } else { self.send(TTM_TRACKACTIVATE, 0, ""); }
        self.now = new;
    }
}
impl Drop for Tip { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.hwnd); } } }

/// Icones de mentira para a previa.
pub fn sample() -> Vec<Icon> {
    [[90u8, 200, 120], [240, 150, 80], [120, 110, 245], [70, 190, 240]].iter().enumerate().map(|(n, c)| {
        let v = (0..32 * 32).flat_map(|i| { let (x, y) = ((i % 32) as f32 - 15.5, (i / 32) as f32 - 15.5); let r = (x * x + y * y).sqrt(); if r < 14.0 && !(n % 2 == 1 && r < 6.0) { [c[0], c[1], c[2], 255] } else { [0; 4] } }).collect();
        Icon { id: n as u64 + 1, tip: "Programa".into(), key: format!("p{n}"), img: Some(Arc::new((32, 32, v))), ..Default::default() }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn so_desiste_do_lugar_quando_vira_briga() {
        let (mut v, t) = (Vec::new(), Instant::now());
        let s = Duration::from_secs;
        assert_eq!(fight(&mut v, t), !crate::casa::SOLO);
        if crate::casa::SOLO {
            for i in 1..9 { assert!(!fight(&mut v, t + s(i * 5))); }
            assert!((0..6).any(|_| fight(&mut v, t + s(60))));
        }
    }
    #[test]
    fn o_icone_que_o_explorer_ja_tem_conta() {
        let mut d = vec![0u8; DATA];
        assert_eq!(repeated(Some(0), 1, &d), crate::casa::SOLO);
        for (said, what) in [(Some(1), 1), (None, 1), (Some(0), 0), (Some(0), 3)] { assert!(!repeated(said, what, &d)); }
        d[4] = 1; assert!(!repeated(Some(0), 1, &d)); // so quando o programa esta acrescentando
        assert!(!repeated(Some(0), 1, &[0; 8]));
    }
    fn msg(op: u32, h: u32, uid: u32, flags: u32) -> Vec<u8> {
        let mut d = vec![0u8; DATA];
        for (o, v) in [(4, op), (12, h), (16, uid), (20, flags), (24, 0x500), (28, 7), (808, 4)] { d[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
        for (i, c) in "Olá".encode_utf16().enumerate() { d[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes()); }
        d
    }
    #[test]
    fn a_pergunta_sobre_avisos_nunca_vai_ao_winrust() {
        HOST.set(1); // nenhuma janela: se fosse repassada, a resposta seria 0
        assert_eq!(unsafe { wndproc(HWND::default(), NOTIFY_STATE, WPARAM(0), LPARAM(0)) }.0, 5);
        HOST.set(0);
        unsafe { told(HWND::default(), 0, 0, LRESULT(6)); }
        assert_eq!(STATE.load(Relaxed), 6);
        unsafe { told(HWND::default(), 0, 0, LRESULT(0)); }
        assert_eq!(STATE.swap(5, Relaxed), 6);
    }
    #[test]
    fn winrust_parado_nao_segura_ninguem() {
        let (tx, rx) = mpsc::channel();
        let (go, stop) = mpsc::channel::<()>();
        // Uma janela que nunca atende: como a barra do WinRust quando trava.
        let t = std::thread::spawn(move || unsafe {
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            tx.send(h.0 as isize).unwrap();
            let _ = stop.recv();
            let _ = DestroyWindow(h);
        });
        HOST.set(rx.recv().unwrap());
        let a = Instant::now();
        assert_eq!(pass(0x43C, WPARAM(0), LPARAM(0)), None);
        assert!(a.elapsed() < Duration::from_millis(1000), "esperou {:?}", a.elapsed());
        let a = Instant::now();
        for _ in 0..50 { assert_eq!(pass(0x43C, WPARAM(0), LPARAM(0)), None); }
        assert!(a.elapsed() < Duration::from_millis(100), "voltou a esperar: {:?}", a.elapsed());
        HOST.set(0);
        SLOW.set(None);
        go.send(()).unwrap();
        t.join().unwrap();
    }
    #[test]
    fn bandeja_segue_os_programas() {
        let mut l = List::default();
        let own = |h: isize| (if h == 9 { 0 } else { 42 }, if h == 5 { "topbar" } else { "app" }.to_string());
        let img = |h: isize| (h == 7).then(|| (1, 1, vec![1, 2, 3, 255]));
        let mut go = |d: &[u8]| { let c = l.take(d, own, img, |h| h != 99); (c, l.icons.clone()) };
        assert!(!go(&[0; 100]).0, "mensagem curta");
        assert!(!go(&msg(0, 9, 1, 7)).0, "janela que ja morreu");
        assert!(!go(&msg(0, 5, 1, 7)).0, "os do WinRust ficam de fora");
        let (c, v) = go(&msg(0, 3, 1, 7));
        assert!(c && v.len() == 1 && v[0].tip == "Olá" && v[0].cb == 0x500 && v[0].img.is_some());
        assert!(!go(&msg(1, 3, 1, 7)).0, "igual ao de antes: nada a redesenhar");
        assert_eq!(go(&msg(4, 3, 1, 0)).1[0].mode, 4);
        let mut off = msg(1, 3, 1, 2);
        off[28] = 0;
        let (c, v) = go(&off);
        assert!(c && v[0].img.is_none() && v[0].ver == 2, "o programa apagou o icone");
        let mut hide = msg(1, 3, 1, 8);
        (hide[288], hide[292]) = (1, 1);
        assert!(go(&hide).1[0].off);
        // Com guid, a janela pode vir zerada.
        let mut g = msg(0, 4, 0, 0x27);
        g[944] = 9;
        assert_eq!(go(&g).1.len(), 2);
        let mut del = msg(2, 0, 0, 0x20);
        del[944] = 9;
        assert_eq!(go(&del).1.len(), 1);
        assert_eq!(go(&msg(2, 3, 1, 0)).1.len(), 0);
        assert!(!go(&msg(2, 3, 1, 0)).0, "apagar duas vezes nao faz nada");
    }
    #[test]
    fn programa_novo_pede_coleta() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let set = |v: &[u32]| v.iter().copied().collect::<HashSet<_>>();
        let mut f = Fresh { known: set(&[1, 2]), new: HashMap::new(), last: t };
        assert_eq!(f.due(&set(&[1, 2]), s(20)), None);
        assert_eq!(f.due(&set(&[1, 2, 3]), s(21)), None, "acabou de abrir");
        assert_eq!(f.due(&set(&[1, 2, 3]), s(24)), Some(vec![3]));
        assert_eq!(f.due(&set(&[1, 2, 3, 4]), s(25)), None);
        assert_eq!(f.due(&set(&[1, 2, 3, 4]), s(30)), None, "espera entre coletas");
        assert_eq!(f.due(&set(&[1, 2, 3]), s(45)), None, "fechou antes");
    }
    #[test]
    fn dica_aparece_e_some() {
        let mut t = Tip::new().unwrap();
        let look = |t: &Tip| unsafe { let mut r = RECT::default(); let _ = GetWindowRect(t.hwnd, &mut r); (IsWindowVisible(t.hwnd).as_bool(), r) };
        let at = RECT { left: 600, top: 8, right: 627, bottom: 54 };
        t.show(Some((1, "Texto da dica", at, true)));
        let (on, r) = look(&t);
        assert!(on && r.right - r.left > 40 && r.top >= 54 && r.top < 80 && (r.left + r.right - 1227).abs() < 6, "{on} {r:?}");
        t.show(None);
        assert!(!look(&t).0);
    }
    #[test]
    fn cliques_no_formato_de_cada_programa() {
        let i = Icon { uid: 0x10002, mode: 4, ..Default::default() };
        let c = POINT { x: -5, y: 20 };
        assert_eq!(pack(&i, 0x7B, c), (0x0014_FFFB, 0x0002_007B));
        assert_eq!(pack(&Icon { mode: 0, ..i }, 0x202, c), (0x10002, 0x202));
        assert_eq!(sequence(Press::Right, 3, false).last(), Some(&WM_CONTEXTMENU));
        assert_eq!(sequence(Press::Left, 0, true), [WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDBLCLK]);
    }
}
