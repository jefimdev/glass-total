//! As notificacoes que os programas mandam ao Windows, em um cartao. Desligado de fabrica; tudo fica so na memoria deste PC.
use crate::{config::Skin, dados::Info, desenho::{area, Area, Hit, Hits, Pen, Side, Type, View}, idioma::{tr, with}};
use std::{sync::{atomic::{AtomicBool, Ordering::Relaxed}, mpsc::{channel, Sender}, Arc, Mutex, Weak}, time::Duration};
use windows::{core::Result, Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED}, UI::Notifications::{KnownNotificationBindings, Management::*, NotificationKinds}};

#[derive(Clone, PartialEq, Debug)]
pub struct Notice { pub id: u32, pub app: String, /** para abrir o programa */ pub aumid: String, pub title: String, pub body: String, /** hora e minuto, ou o dia */ pub when: String }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Do { Drop(u32), Clear }

fn read(l: &UserNotificationListener) -> Result<Vec<Notice>> {
    let mut out = Vec::new();
    for n in l.GetNotificationsAsync(NotificationKinds::Toast)?.get()? {
        let one = || -> Result<Notice> {
            let info = n.AppInfo()?;
            let mut t = Vec::new();
            for e in n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?.GetTextElements()? { t.push(e.Text()?.to_string().trim().chars().take(300).collect::<String>()); }
            let at = n.CreationTime()?.UniversalTime;
            Ok(Notice { id: n.Id()?, app: info.DisplayInfo()?.DisplayName()?.to_string(), aumid: info.AppUserModelId().map(|s| s.to_string()).unwrap_or_default(), title: t.first().cloned().unwrap_or_default(), body: t.get(1..).map(|v| v.join(" ")).unwrap_or_default(), when: when(at) })
        };
        // Uma notificacao sem texto ou de um programa ja removido nao esconde as outras.
        if let Ok(x) = one() { if !(x.title.is_empty() && x.body.is_empty()) { out.push((n.CreationTime().map(|t| t.UniversalTime).unwrap_or(0), x)); } }
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.0));
    Ok(out.into_iter().map(|x| x.1).take(100).collect())
}
fn when(utc: i64) -> String {
    use windows::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    let f = FILETIME { dwLowDateTime: utc as u32, dwHighDateTime: (utc >> 32) as u32 };
    let (mut s, mut t) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe { if FileTimeToSystemTime(&f, &mut s).is_err() || SystemTimeToTzSpecificLocalTime(None, &s, &mut t).is_err() { return String::new(); } }
    let n = crate::dados::now();
    if (n.day, n.month) == (t.wDay as u32, t.wMonth as u32) { format!("{:02}:{:02}", t.wHour, t.wMinute) } else { format!("{:02}/{:02}", t.wDay, t.wMonth) }
}
pub fn start(info: Weak<Mutex<Info>>, on: Arc<AtomicBool>) -> Sender<Do> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let mut ear: Option<UserNotificationListener> = None;
        loop {
            let ask = match rx.recv_timeout(Duration::from_millis(1500)) { Ok(a) => Some(a), Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None, Err(_) => return };
            let Some(i) = info.upgrade() else { return };
            if !on.load(Relaxed) { ear = None; let mut g = i.lock().unwrap(); if g.notices.is_some() { g.notices = None; g.ver += 1; } continue; }
            if ear.is_none() { ear = UserNotificationListener::Current().ok().filter(|l| l.RequestAccessAsync().and_then(|a| a.get()).is_ok_and(|a| a == UserNotificationListenerAccessStatus::Allowed)); }
            let Some(l) = &ear else { let mut g = i.lock().unwrap(); if g.notices_note.is_empty() { (g.notices, g.notices_note) = (Some(Default::default()), "O Windows não deixou ler as notificações"); g.ver += 1; } continue };
            match ask { Some(Do::Drop(id)) => { let _ = l.RemoveNotification(id); } Some(Do::Clear) => { let _ = l.ClearNotifications(); } None => {} }
            match read(l) {
                Ok(v) => { let mut g = i.lock().unwrap(); if g.notices.as_deref() != Some(&v) { g.notices = Some(Arc::new(v)); g.ver += 1; } g.notices_note = ""; }
                Err(_) => ear = None, // o servico reiniciou
            }
        }
    });
    tx
}
pub fn count(n: usize) -> String { match n { 0 => tr("Nada novo").into(), 1 => tr("1 notificação").into(), n => with("{} notificações", &n.to_string()) } }
const W: f32 = 380.0;
const ROW: f32 = 78.0;
const TALL: f32 = 6.0 * ROW;
fn tall(n: usize) -> f32 { (n as f32 * ROW).clamp(ROW, TALL) }
pub fn size(i: &Info) -> (f32, f32) { match &i.notices { None => (W, 200.0), Some(v) => (W, 52.0 + tall(v.len()) + if v.is_empty() { 6.0 } else { 52.0 }) } }
pub fn most(n: usize) -> f32 { (n as f32 * ROW - tall(n)).max(0.0) }
pub fn draw(p: &mut Pen, k: &Skin, v: &View, scroll: f32) -> Hits {
    let ty = |size: f32, bold: bool, alpha: f32| Type { font: &k.font, size, bold, color: k.fg, alpha };
    let over = |r: Area| v.cursor.is_some_and(|c| r.has(c));
    let mut hits = Hits::new();
    p.text(tr("Notificações"), area(22.0, 14.0, W - 44.0, 28.0), &ty(16.0, true, 1.0), Side::Left);
    let Some(all) = &v.info.notices else {
        p.write(tr("Reúne aqui os avisos dos programas. O texto deles fica só na memória deste PC."), area(22.0, 48.0, W - 44.0, 70.0), &ty(13.0, false, 0.8), Side::Left, true);
        let r = area(18.0, 140.0, W - 36.0, 42.0);
        p.fill(r, 12.0, k.accent, if over(r) { 1.0 } else { 0.85 });
        p.text(tr("Ligar as notificações"), r, &ty(14.0, true, 1.0), Side::Center);
        return vec![(r, Hit::NoticesOn)];
    };
    let a = area(12.0, 50.0, W - 24.0, tall(all.len()));
    if all.is_empty() { p.write(if v.info.notices_note.is_empty() { tr("Nada novo") } else { tr(v.info.notices_note) }, a, &ty(13.0, false, 0.7), Side::Center, true); return hits; }
    let scroll = scroll.clamp(0.0, most(all.len()));
    p.clip(a, true);
    for (n, x) in all.iter().enumerate() {
        let r = area(a.x, a.y + n as f32 * ROW - scroll, a.w, ROW - 6.0);
        if r.y + r.h <= a.y || r.y >= a.y + a.h { continue; }
        let seen = |r: Area| { let y = r.y.max(a.y); area(r.x, y, r.w, ((r.y + r.h).min(a.y + a.h) - y).max(0.0)) };
        let here = over(seen(r));
        p.fill(r, 11.0, k.fg, if here { 0.16 } else { 0.08 });
        p.text(&x.app, area(r.x + 12.0, r.y + 5.0, r.w - 100.0, 18.0), &ty(11.0, true, 0.6), Side::Left);
        p.text(&x.when, area(r.x + r.w - 92.0, r.y + 5.0, 56.0, 18.0), &ty(11.0, false, 0.6), Side::Right);
        p.text(&x.title, area(r.x + 12.0, r.y + 23.0, r.w - 24.0, 20.0), &ty(13.5, true, 1.0), Side::Left);
        p.text(&x.body, area(r.x + 12.0, r.y + 44.0, r.w - 24.0, 20.0), &ty(12.5, false, 0.8), Side::Left);
        let gone = area(r.x + r.w - 32.0, r.y + 2.0, 28.0, 24.0);
        if over(seen(gone)) { p.fill(gone, 8.0, k.fg, 0.18); }
        p.symbol("\u{E8BB}", gone, 9.0, k.fg, if here { 0.9 } else { 0.5 });
        for (r, h) in [(gone, Hit::Notice(Do::Drop(x.id))), (r, Hit::Run(if x.aumid.is_empty() { String::new() } else { format!("shell:AppsFolder\\{}", x.aumid) }))] { let s = seen(r); if s.h > 0.0 { hits.push((s, h)); } }
    }
    p.clip(a, false);
    let r = area(18.0, a.y + a.h + 6.0, W - 36.0, 34.0);
    p.fill(r, 10.0, k.fg, if over(r) { 0.2 } else { 0.1 });
    p.text(tr("Limpar tudo"), r, &ty(13.0, true, 0.95), Side::Center);
    hits.push((r, Hit::Notice(Do::Clear)));
    hits
}
pub fn sample() -> Vec<Notice> { (0..3).map(|n| Notice { id: n, app: tr("Bloco de Notas").into(), aumid: String::new(), title: format!("{} {}", tr("Notificações"), n + 1), body: "Glass Total".into(), when: "10:0".to_string() + &n.to_string() }).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    /// So olha a notificacao que o proprio teste mandou: cargo test no_windows -- --ignored --nocapture
    #[test]
    #[ignore]
    fn no_windows() {
        let info = Arc::new(Mutex::new(Info::default()));
        let tx = start(Arc::downgrade(&info), Arc::new(AtomicBool::new(true)));
        let mine = || info.lock().unwrap().notices.as_ref().and_then(|v| v.iter().find(|n| n.title == "Glass Total teste").cloned());
        for _ in 0..40 { if mine().is_some() { break; } std::thread::sleep(Duration::from_millis(250)); }
        let n = mine().expect("a notificacao do teste");
        println!("chegou: {} | {} | {} | abre {}", n.app, n.body, n.when, n.aumid);
        let all = info.lock().unwrap().notices.as_ref().unwrap().len();
        tx.send(Do::Drop(n.id)).unwrap();
        for _ in 0..20 { if mine().is_none() { break; } std::thread::sleep(Duration::from_millis(250)); }
        println!("removida: {}, as outras ficaram: {}", mine().is_none(), info.lock().unwrap().notices.as_ref().unwrap().len() + 1 == all);
    }
}
