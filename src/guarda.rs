//! Deixa a barra nova no lugar da do WinRust. Recolhida, a dele volta quando o mouse encosta na beirada ou quando a tecla
//! Windows abre o menu dele: o mouse para antes da faixa da beirada que a chama, e a tecla sozinha abre o menu deste mod.
//! Nada do que se digita e guardado: da tecla so interessa se foi a Windows, sozinha.
use std::{cell::Cell, sync::{atomic::{AtomicBool, Ordering::Relaxed}, mpsc, Mutex}, thread::JoinHandle, time::{Duration, Instant}};
use windows::{core::{w, PCWSTR}, Win32::{Foundation::*, System::{LibraryLoader::GetModuleHandleW, Threading::*}, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edge { Top, Bottom, Left, Right }
impl Edge {
    /// O lado da barra do WinRust, como ele grava em side.txt.
    pub fn parse(s: &str) -> Edge { match s.trim() { "top" => Edge::Top, "left" => Edge::Left, "right" => Edge::Right, _ => Edge::Bottom } }
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Rules { /** monitores, a faixa da beirada que chama a barra do WinRust em cada um, e o lado */ pub walls: Option<(Vec<(RECT, i32)>, Edge)>, /** a tecla Windows abre o menu do mod */ pub win: bool, /** o Alt + Tab e deste mod */ pub swap: bool }

static RULES: Mutex<Rules> = Mutex::new(Rules { walls: None, win: false, swap: false });
/// O que foi pedido com o Alt apertado.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Turn { /** a janela seguinte, ou a de antes */ Step(i32), /** as setas */ Move(i32, i32), /** fecha a janela marcada */ Shut, Cancel, /** Enter, ou o Alt foi solto */ Done }
static TURNS: Mutex<Vec<Turn>> = Mutex::new(Vec::new());
pub fn turns() -> Vec<Turn> { std::mem::take(&mut *TURNS.lock().unwrap_or_else(|e| e.into_inner())) }
/// O Alt + Tab: o que fazer com uma tecla, e se ela para aqui. `open`: a troca esta aberta.
fn swap(open: &mut bool, vk: u16, down: bool, alt: bool, shift: bool, ctrl: bool) -> (Option<Turn>, bool) {
    let k = VIRTUAL_KEY(vk);
    if [VK_MENU, VK_LMENU, VK_RMENU].contains(&k) { return (if !down && std::mem::take(open) { Some(Turn::Done) } else { None }, false); }
    if !alt { *open = false; return (None, false); }
    if k == VK_TAB && (*open || !ctrl) { if down { *open = true; } return (down.then_some(Turn::Step(if shift { -1 } else { 1 })), *open); }
    if !*open { return (None, false); }
    let t = match k { VK_LEFT => Turn::Move(-1, 0), VK_RIGHT => Turn::Move(1, 0), VK_UP => Turn::Move(0, -1), VK_DOWN => Turn::Move(0, 1), VK_ESCAPE => Turn::Cancel, VK_RETURN | VK_SPACE => Turn::Done, VK_DELETE | VK_F4 => Turn::Shut, _ => return (None, false) };
    if down && matches!(t, Turn::Cancel | Turn::Done) { *open = false; }
    (down.then_some(t), true)
}
static PRESSED: AtomicBool = AtomicBool::new(false);
static TYPED: AtomicBool = AtomicBool::new(false);
/// Alguem digitou desde a ultima pergunta. So isso: qual tecla foi nao interessa, nem fica em lugar nenhum.
pub fn typed() -> bool { TYPED.swap(false, Relaxed) }
/// Teclas que escrevem ou apagam texto; as de atalho, sozinhas, e as de volume nao contam.
fn writes(vk: u16) -> bool { matches!(vk, 0x08 | 0x0D | 0x20 | 0x2E | 0x30..=0x5A | 0x60..=0x6F | 0xBA..=0xE2) }
/// Marca das teclas que este mod envia (e a dos testes, que valem como reais).
const MASK: usize = 0x4754_4D31;
pub const TEST: usize = 0x4754_5431;

/// As regras das teclas ficam a parte: a tecla nunca espera, nem passa batida, por um quadro que esta trocando as outras.
static WIN: AtomicBool = AtomicBool::new(false);
static SWAP: AtomicBool = AtomicBool::new(false);
pub fn set(r: Rules) { WIN.store(r.win, Relaxed); SWAP.store(r.swap, Relaxed); let mut now = RULES.lock().unwrap_or_else(|e| e.into_inner()); if *now != r { *now = r; } }
/// A tecla Windows foi apertada sozinha desde a ultima pergunta.
pub fn pressed() -> bool { PRESSED.swap(false, Relaxed) }

fn has(r: &RECT, p: POINT) -> bool { p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom }
/// O WinRust chama a barra dele nos ultimos pontos da tela, e nao so no ultimo: 4, mais com a escala do Windows.
pub fn strip(scale: f32) -> i32 { ((4.0 * scale).ceil() as i32).max(4) }
/// Para onde o mouse vai em vez da beirada; None = pode seguir. Uma beirada com outro monitor do lado continua aberta.
fn stay(p: POINT, mons: &[(RECT, i32)], e: Edge) -> Option<POINT> {
    let near = |r: &RECT| { let d = |v: i32, a: i32, b: i32| (a - v).max(v - (b - 1)).max(0) as i64; d(p.x, r.left, r.right) + d(p.y, r.top, r.bottom) };
    let (m, n) = mons.iter().min_by_key(|m| near(&m.0))?;
    let mut q = POINT { x: p.x.clamp(m.left, m.right - 1), y: p.y.clamp(m.top, m.bottom - 1) };
    let (on, out) = match e {
        Edge::Top => (q.y < m.top + n, POINT { y: m.top - 1, ..q }),
        Edge::Bottom => (q.y >= m.bottom - n, POINT { y: m.bottom, ..q }),
        Edge::Left => (q.x < m.left + n, POINT { x: m.left - 1, ..q }),
        Edge::Right => (q.x >= m.right - n, POINT { x: m.right, ..q }),
    };
    if !on || mons.iter().any(|m| has(&m.0, out)) { return None; }
    match e { Edge::Top => q.y = m.top + n, Edge::Bottom => q.y = m.bottom - n - 1, Edge::Left => q.x = m.left + n, Edge::Right => q.x = m.right - n - 1 }
    Some(q)
}

#[derive(Default, Clone, Copy)]
struct Lone { down: bool, alone: bool }
#[derive(PartialEq, Debug)]
enum Act { None, /** avisa o WinRust de que a tecla ja teve uso */ Mask, Open }
impl Lone {
    fn key(&mut self, vk: u16, down: bool, on: bool) -> Act {
        let win = vk == VK_LWIN.0 || vk == VK_RWIN.0;
        match (win, down) {
            (true, true) if !self.down => { *self = Lone { down: true, alone: on }; if on { Act::Mask } else { Act::None } }
            (true, false) => { let open = self.down && self.alone && on; *self = Lone::default(); if open { Act::Open } else { Act::None } }
            (false, true) => { self.alone = false; Act::None }
            _ => Act::None,
        }
    }
}
thread_local! { static OPEN: Cell<bool> = const { Cell::new(false) }; }
thread_local! { static LONE: Cell<Lone> = const { Cell::new(Lone { down: false, alone: false }) }; }

unsafe extern "system" fn mouse(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n >= 0 {
        if w.0 as u32 != WM_MOUSEMOVE { let mut s = LONE.get(); s.alone = false; LONE.set(s); } // Windows + clique ou roda
        else if let Ok(r) = RULES.try_lock() {
            let to = r.walls.as_ref().and_then(|(m, e)| stay((*(l.0 as *const MSLLHOOKSTRUCT)).pt, m, *e));
            drop(r);
            if let Some(q) = to { if SetCursorPos(q.x, q.y).is_ok() { return LRESULT(1); } }
        }
    }
    CallNextHookEx(None, n, w, l)
}
unsafe extern "system" fn keyboard(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n >= 0 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if [VK_LWIN.0, VK_RWIN.0].contains(&(k.vkCode as u16)) { HEARD.set(Some(Instant::now())); }
        // Teclas enviadas por programas ficam como estao.
        if k.flags.0 & LLKHF_INJECTED.0 == 0 || k.dwExtraInfo == TEST {
            let (on, tab) = (WIN.load(Relaxed), SWAP.load(Relaxed));
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if down && writes(k.vkCode as u16) { TYPED.store(true, Relaxed); }
            if tab || OPEN.get() {
                let vk = VIRTUAL_KEY(k.vkCode as u16);
                // Quem entrou depois engoliria o Tab: volta para a frente ja no Alt.
                if tab && down && vk == VK_LMENU && !ALT.replace(true) { let _ = PostThreadMessageW(GetCurrentThreadId(), WM_APP + 1, WPARAM(0), LPARAM(0)); }
                if !down && vk == VK_LMENU { ALT.set(false); }
                let mut open = OPEN.get();
                let was = open;
                let held = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
                let (turn, stop) = swap(&mut open, vk.0, down, k.flags.0 & LLKHF_ALTDOWN.0 != 0, held(VK_SHIFT), held(VK_CONTROL));
                OPEN.set(open);
                // Sem uma tecla no meio, soltar o Alt abriria o menu do programa em uso.
                if open && !was { tap(0xE8); }
                if let Some(t) = turn { TURNS.lock().unwrap_or_else(|e| e.into_inner()).push(t); }
                if stop { let mut s = LONE.get(); s.alone = false; LONE.set(s); return LRESULT(1); }
            }
            let mut s = LONE.get();
            let act = s.key(k.vkCode as u16, down, on);
            LONE.set(s);
            match act { Act::Mask => { let _ = PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0)); } Act::Open => PRESSED.store(true, Relaxed), Act::None => {} }
        }
    }
    CallNextHookEx(None, n, w, l)
}
thread_local! { /** a ultima vez que o gancho viu a tecla Windows */ static HEARD: Cell<Option<Instant>> = const { Cell::new(None) }; }
thread_local! { static ALT: Cell<bool> = const { Cell::new(false) }; }
/// Uma tecla sem funcao: o Windows e o WinRust passam a ver um atalho, e nao a tecla Windows sozinha. Os atalhos seguem iguais.
pub fn tap(vk: u16) {
    let k = |up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, dwExtraInfo: MASK, ..Default::default() } } };
    unsafe { SendInput(&[k(false), k(true)], size_of::<INPUT>() as i32); }
}

/// Com um programa de administrador na frente, o Windows nao entrega as teclas ao gancho: so o WinRust as ve, e o menu e a barra dele aparecem.
/// O aviso de atalho chega mesmo assim. Uma janela minimizada, feita na hora, pode tomar a frente do menu dele, que entao fecha com a barra.
struct Deaf { h: HWND, /** de quando conta o prazo de agora */ since: Instant, tries: u8, /** voltas seguidas com outro cartao dele na frente */ other: u8, step: Step }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step { /** o menu dele ainda nao chegou a frente */ Wait, /** ele esta la: a vez de tomar o lugar */ Take, /** a janela de apoio esta na frente, ha tantas voltas */ Hold(u8), /** ficou: o menu novo foi pedido */ Done }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Front { Own, Theirs, Other }
/// Cada volta do relogio. Tomar a frente cedo demais nao adianta: o menu dele a toma de volta uns 20 ms depois.
fn turn(s: Step, f: Front) -> Step {
    match (s, f) {
        (Step::Done, _) => Step::Done,
        (Step::Hold(n), Front::Own) => if n >= 4 { Step::Done } else { Step::Hold(n + 1) },
        (_, Front::Own) => Step::Hold(1),
        (_, Front::Theirs) => Step::Take,
        (Step::Wait, Front::Other) => Step::Wait,
        (_, Front::Other) => Step::Take,
    }
}
impl Deaf {
    unsafe fn new() -> Option<Deaf> {
        let i = GetModuleHandleW(None).ok()?;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TOPMOST, w!("Static"), w!(""), WS_POPUP | WS_MINIMIZE, 0, 0, 1, 1, None, None, i, None).ok()?;
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        let _ = ShowWindow(h, SW_SHOWMINNOACTIVE);
        Some(Deaf { h, since: Instant::now(), tries: 0, other: 0, step: Step::Wait })
    }
    /// true: acabou.
    unsafe fn tick(&mut self) -> bool {
        let f = GetForegroundWindow();
        let fly = f != self.h && is(f, w!("topbar_fly"));
        // So o menu Iniciar dele aceita arquivos arrastados. Outro cartao foi aberto por um atalho (Windows + A, por exemplo), e fica.
        if fly && self.step != Step::Done && GetWindowLongPtrW(f, GWL_EXSTYLE) as u32 & WS_EX_ACCEPTFILES.0 == 0 { self.other += 1; return self.other >= 4; } // o estilo pode chegar um instante depois do cartao
        self.other = 0;
        let now = turn(self.step, if f == self.h { Front::Own } else if fly { Front::Theirs } else { Front::Other });
        if now != self.step && (self.step == Step::Wait || now == Step::Done) { self.since = Instant::now(); }
        if now == Step::Done && self.step != Step::Done { PRESSED.store(true, Relaxed); }
        self.step = now;
        // So uma janela minimizada passa a frente: a que perdeu o lugar volta a ficar assim, e tenta na volta seguinte.
        if now == Step::Take && self.tries < 8 {
            if IsIconic(self.h).as_bool() { self.tries += 1; SwitchToThisWindow(self.h, true); } else { let _ = ShowWindow(self.h, SW_SHOWMINNOACTIVE); }
        }
        // Quem segura a tecla demora a ver o menu dele. Depois de pronto, a janela de apoio espera o menu novo tomar o lugar dela.
        self.since.elapsed() > Duration::from_millis(if now == Step::Wait { 3000 } else { 900 })
    }
}
unsafe fn is(h: HWND, class: PCWSTR) -> bool { let mut b = [0u16; 32]; let n = GetClassNameW(h, &mut b) as usize; n > 0 && b[..n] == *class.as_wide() }
impl Drop for Deaf { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.h); } } }
unsafe fn shown(class: PCWSTR) -> bool {
    let mut h = HWND::default();
    for _ in 0..32 { h = match FindWindowExW(None, h, class, None) { Ok(n) if !n.is_invalid() => n, _ => return false }; if IsWindowVisible(h).as_bool() { return true; } }
    false
}
type Hook = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;
/// Poe o gancho de novo, na frente dos outros, e so entao tira o antigo.
unsafe fn renew(at: &mut windows::core::Result<HHOOK>, id: WINDOWS_HOOK_ID, f: Hook, i: HINSTANCE) {
    if let Ok(h) = SetWindowsHookExW(id, Some(f), i, 0) { if let Ok(old) = std::mem::replace(at, Ok(h)) { let _ = UnhookWindowsHookEx(old); } }
}
/// Enquanto existir, a guarda vale. Tem um fio proprio: um quadro demorado nao pode segurar o mouse.
pub struct Guard { thread: u32, join: Option<JoinHandle<()>> }
impl Guard {
    pub fn new() -> Option<Guard> {
        let (tx, rx) = mpsc::channel();
        let join = std::thread::Builder::new().name("guarda".into()).spawn(move || unsafe {
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let i = GetModuleHandleW(None).map(HINSTANCE::from).unwrap_or_default();
            let mut hooks = [SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), i, 0), SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), i, 0)];
            // Um gancho que demora a responder e tirado pelo Windows sem aviso: a tecla Windows voltaria a ser so do WinRust.
            let again = SetTimer(None, 0, 20_000, None);
            if !crate::casa::SOLO { for (n, k) in [(1, VK_LWIN), (2, VK_RWIN)] { let _ = RegisterHotKey(None, n, MOD_WIN | MOD_NOREPEAT, k.0 as u32); } }
            let (mut deaf, mut tick): (Option<Deaf>, usize) = (None, 0);
            let _ = tx.send(GetCurrentThreadId());
            // De dentro do gancho, a tecla enviada chegaria antes da tecla Windows, e nao depois.
            while GetMessageW(&mut m, None, 0, 0).0 > 0 { if m.message == WM_TIMER && m.hwnd.is_invalid() {
                if m.wParam.0 == again { renew(&mut hooks[0], WH_MOUSE_LL, mouse, i); renew(&mut hooks[1], WH_KEYBOARD_LL, keyboard, i); }
                else if m.wParam.0 == tick && deaf.as_mut().is_none_or(|d| d.tick()) { deaf = None; let _ = KillTimer(None, tick); tick = 0; }
            } else if m.message == WM_HOTKEY && m.hwnd.is_invalid() {
                // Se o gancho viu a tecla, ela ja foi tratada.
                // Com um cartao do WinRust ja a mostra, a tecla e para fecha-lo.
                // Ainda a espera por causa de um atalho de antes (Windows + E): o prazo recomeca com esta tecla.
                if let Some(d) = deaf.as_mut().filter(|d| d.step == Step::Wait) { d.since = Instant::now(); }
                if WIN.load(Relaxed) && !shown(w!("topbar_fly")) && deaf.is_none() && HEARD.get().is_none_or(|t| t.elapsed() > Duration::from_secs(2)) { deaf = Deaf::new(); if deaf.is_some() { tick = SetTimer(None, 0, 10, None); } }
            } else if (m.message == WM_APP || m.message == WM_APP + 1) && m.hwnd.is_invalid() {
                // O ultimo gancho a entrar ouve primeiro. Quem entrou depois pode engolir a segunda tecla do atalho
                // (o buscador do WinRust faz isso com Windows + ponto), e a tecla Windows pareceria sozinha: volta para a frente.
                renew(&mut hooks[1], WH_KEYBOARD_LL, keyboard, i);
                if m.message == WM_APP { tap(0xE8); }
            } else { DispatchMessageW(&m); } }
            if !crate::casa::SOLO { for n in [1, 2] { let _ = UnregisterHotKey(None, n); } }
            for h in hooks.into_iter().flatten() { let _ = UnhookWindowsHookEx(h); }
        }).ok()?;
        Some(Guard { thread: rx.recv_timeout(Duration::from_secs(5)).ok()?, join: Some(join) })
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe { let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)); }
        if let Some(j) = self.join.take() { let _ = j.join(); }
        set(Rules::default());
        pressed();
        typed();
        turns();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
    const B: RECT = RECT { left: -1080, top: 0, right: 0, bottom: 1920 };
    fn go(x: i32, y: i32, e: Edge) -> Option<(i32, i32)> { stay(POINT { x, y }, &[(A, 4), (B, 4)], e).map(|p| (p.x, p.y)) }
    #[test]
    fn o_mouse_para_antes_da_beirada() {
        assert_eq!(go(500, 1079, Edge::Bottom), Some((500, 1075)));
        assert_eq!(go(500, 1076, Edge::Bottom), Some((500, 1075)), "o WinRust 0.9.1 ja chama a barra aqui");
        assert_eq!(go(500, 1140, Edge::Bottom), Some((500, 1075)), "movimento rapido passa da tela");
        assert_eq!(go(500, 1075, Edge::Bottom), None);
        assert_eq!(go(-500, 1919, Edge::Bottom), Some((-500, 1915)));
        assert_eq!(go(-500, 1079, Edge::Bottom), None, "meio do outro monitor");
        assert_eq!(go(500, -3, Edge::Top), Some((500, 4)));
        assert_eq!(go(1930, 40, Edge::Right), Some((1915, 40)));
        assert_eq!(go(0, 40, Edge::Left), None, "ha um monitor do lado");
        assert_eq!(go(-1080, 40, Edge::Left), Some((-1076, 40)));
        let below = RECT { left: 0, top: 1080, right: 1920, bottom: 2160 };
        assert_eq!(stay(POINT { x: 5, y: 1079 }, &[(A, 4), (below, 4)], Edge::Bottom), None, "da para descer ao monitor de baixo");
        assert_eq!((strip(1.0), strip(1.25), strip(1.5)), (4, 5, 6));
    }
    #[test]
    fn a_frente_so_vale_quando_fica() {
        let go = |v: &[Front]| v.iter().fold(Step::Wait, |s, f| turn(s, *f));
        use Front::*;
        assert_eq!((go(&[Other, Other]), go(&[Other, Theirs])), (Step::Wait, Step::Take));
        assert_eq!(go(&[Theirs, Own, Own, Theirs]), Step::Take, "perdeu o lugar: de novo");
        assert_eq!((go(&[Theirs, Own, Own, Own, Own]), go(&[Theirs, Own, Own, Own, Own, Own])), (Step::Hold(4), Step::Done));
        assert_eq!(go(&[Theirs, Own, Own, Own, Own, Own, Other]), Step::Done);
    }
    #[test]
    fn so_escrever_conta_como_digitar() {
        assert!([b'A' as u16, b'0' as u16, VK_SPACE.0, VK_BACK.0, VK_RETURN.0, VK_OEM_COMMA.0].into_iter().all(writes));
        assert!(![VK_LWIN.0, VK_LSHIFT.0, VK_LCONTROL.0, VK_LMENU.0, VK_TAB.0, VK_LEFT.0, VK_VOLUME_UP.0, VK_F5.0, VK_SNAPSHOT.0].into_iter().any(writes));
    }
    #[test]
    fn so_a_tecla_windows_sozinha_abre() {
        let (w, e) = (VK_LWIN.0, b'E' as u16);
        let mut s = Lone::default();
        assert_eq!((s.key(w, true, true), s.key(w, true, true), s.key(w, false, true)), (Act::Mask, Act::None, Act::Open), "segurar repete a tecla");
        assert_eq!((s.key(w, true, true), s.key(e, true, true), s.key(e, false, true), s.key(w, false, true)), (Act::Mask, Act::None, Act::None, Act::None), "atalho");
        assert_eq!((s.key(w, true, false), s.key(w, false, false)), (Act::None, Act::None), "desligada, nao muda nada");
        assert_eq!(s.key(w, false, true), Act::None, "solta sem ter sido apertada");
    }
    #[test]
    fn o_alt_tab_so_segura_o_que_e_dele() {
        let mut o = false;
        let (alt, tab) = (VK_LMENU.0, VK_TAB.0);
        assert_eq!(swap(&mut o, tab, true, false, false, false), (None, false), "Tab sozinho segue");
        assert_eq!(swap(&mut o, tab, true, true, false, true), (None, false), "Ctrl + Alt + Tab segue");
        assert_eq!(swap(&mut o, b'F' as u16, true, true, false, false), (None, false), "Alt + letra segue");
        assert_eq!(swap(&mut o, tab, true, true, false, false), (Some(Turn::Step(1)), true));
        assert_eq!(swap(&mut o, tab, false, true, false, false), (None, true));
        assert_eq!(swap(&mut o, tab, true, true, true, false), (Some(Turn::Step(-1)), true));
        assert_eq!(swap(&mut o, VK_DOWN.0, true, true, false, false), (Some(Turn::Move(0, 1)), true));
        assert_eq!(swap(&mut o, VK_F4.0, true, true, false, false), (Some(Turn::Shut), true), "fecha a marcada, e nao a janela em uso");
        assert_eq!((swap(&mut o, alt, false, true, false, false), o), ((Some(Turn::Done), false), false), "o programa tem de ver o Alt solto");
        assert_eq!(swap(&mut o, alt, false, true, false, false), (None, false));
        assert_eq!(swap(&mut o, VK_F4.0, true, true, false, false), (None, false), "Alt + F4 segue");
        swap(&mut o, tab, true, true, false, false);
        assert_eq!((swap(&mut o, VK_ESCAPE.0, true, true, false, false), swap(&mut o, alt, false, true, false, false)), ((Some(Turn::Cancel), true), (None, false)));
        swap(&mut o, tab, true, true, false, false);
        assert_eq!((swap(&mut o, b'A' as u16, true, false, false, false), o), ((None, false), false), "o Alt solto sem aviso");
    }
}
