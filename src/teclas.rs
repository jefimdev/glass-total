//! Os atalhos que valem em qualquer programa, sempre com Windows + Alt. A escuta so existe enquanto algum estiver ligado.
use std::sync::Mutex;
use windows::Win32::{System::Threading::GetCurrentThreadId, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key { /** S: capturar a tela */ Shot, /** N: as notificacoes */ Notices, /** O: copiar texto da tela */ Text, /** F: gravar, ou parar */ Rec, /** P: tocar e pausar */ Play, /** Page Up e Page Down: o volume do tocador */ Louder, Softer, /** 1 a 9: a janela em uso vai para a area */ Zone(u8) }
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Want { pub shot: bool, pub notices: bool, pub zones: bool, pub text: bool, pub rec: bool, pub play: bool }
struct Ear { want: Want, asked: Vec<Key>, thread: u32 }
static EAR: Mutex<Ear> = Mutex::new(Ear { want: Want { shot: false, notices: false, zones: false, text: false, rec: false, play: false }, asked: Vec::new(), thread: 0 });

pub fn set(want: Want) {
    let mut e = EAR.lock().unwrap();
    if e.want == want { return; }
    e.want = want;
    if e.thread == 0 && want != Want::default() { e.thread = 1; std::thread::spawn(|| unsafe { listen() }); }
}
pub fn asked() -> Vec<Key> { std::mem::take(&mut EAR.lock().unwrap().asked) }
fn of(id: usize) -> Option<Key> { match id { 1 => Some(Key::Shot), 2 => Some(Key::Notices), 3 => Some(Key::Text), 4 => Some(Key::Rec), 5 => Some(Key::Play), 6 => Some(Key::Louder), 7 => Some(Key::Softer), 11..=19 => Some(Key::Zone(id as u8 - 11)), _ => None } }
unsafe fn listen() {
    EAR.lock().unwrap().thread = GetCurrentThreadId();
    let timer = SetTimer(None, 0, 200, None);
    let mut on = Want::default();
    let turn = |id: i32, vk: u32, now: bool| { if now { let _ = RegisterHotKey(None, id, MOD_WIN | MOD_ALT | if id == 6 || id == 7 { HOT_KEY_MODIFIERS(0) } else { MOD_NOREPEAT }, vk); } else { let _ = UnregisterHotKey(None, id); } };
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
        let mut e = EAR.lock().unwrap();
        let w = e.want;
        if w.shot != on.shot { turn(1, 'S' as u32, w.shot); }
        if w.notices != on.notices { turn(2, 'N' as u32, w.notices); }
        if w.text != on.text { turn(3, 'O' as u32, w.text); }
        if w.rec != on.rec { turn(4, 'F' as u32, w.rec); }
        if w.play != on.play { turn(5, 'P' as u32, w.play); turn(6, VK_PRIOR.0 as u32, w.play); turn(7, VK_NEXT.0 as u32, w.play); }
        if w.zones != on.zones { for n in 0..9 { turn(11 + n, '1' as u32 + n as u32, w.zones); } }
        on = w;
        if m.message == WM_HOTKEY { e.asked.extend(of(m.wParam.0)); }
        // Ninguem mais quer atalhos: a linha termina com a trava na mao, para a proxima comecar limpa.
        if w == Want::default() { e.thread = 0; break; }
    }
    let _ = KillTimer(None, timer);
}
