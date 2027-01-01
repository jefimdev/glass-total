//! A rede em uso, e os radios de Wi-Fi e Bluetooth quando o PC tem.
use crate::{config::Skin, dados::Info, desenho::{area, Area, Hit, Hits, Pen, Side, Type, View}, idioma::tr};
use std::{sync::{mpsc::{channel, Receiver, RecvTimeoutError, Sender}, Mutex, Weak}, time::Duration};
use windows::{core::Result, Devices::{Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice}, Enumeration::DeviceInformation, Radios::*}, Networking::{Connectivity::*, HostNameType}, Win32::System::Com::{CoIncrementMTAUsage, CoInitializeEx, COINIT_MULTITHREADED}};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Net { pub name: String, pub wifi: bool, /** bits por segundo */ pub speed: u64, pub ip: String }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Links { /** vazio: sem rede */ pub net: Option<Net>, /** ligado ou nao; vazio: o PC nao tem */ pub wifi: Option<bool>, pub blue: Option<bool>, /** aparelhos Bluetooth conectados */ pub devices: Vec<String> }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask { Look, Wifi(bool), Blue(bool) }

fn radios(kind: RadioKind) -> Vec<Radio> {
    let go = || -> Result<Vec<Radio>> { Ok(Radio::GetRadiosAsync()?.get()?.into_iter().filter(|r| r.Kind().is_ok_and(|k| k == kind)).collect()) };
    go().unwrap_or_default()
}
fn on(v: &[Radio]) -> Option<bool> { (!v.is_empty()).then(|| v.iter().any(|r| r.State().is_ok_and(|s| s == RadioState::On))) }
fn set(kind: RadioKind, to: bool) -> Result<()> {
    Radio::RequestAccessAsync()?.get()?;
    for r in radios(kind) { r.SetStateAsync(if to { RadioState::On } else { RadioState::Off })?.get()?; }
    Ok(())
}
fn net() -> Result<Net> {
    let p = NetworkInformation::GetInternetConnectionProfile()?;
    let a = p.NetworkAdapter()?;
    let id = a.NetworkAdapterId()?;
    let ip = || -> Result<String> {
        for h in NetworkInformation::GetHostNames()? {
            if h.Type()? == HostNameType::Ipv4 && h.IPInformation().and_then(|i| i.NetworkAdapter()).and_then(|a| a.NetworkAdapterId()).is_ok_and(|x| x == id) { return Ok(h.CanonicalName()?.to_string()); }
        }
        Ok(String::new())
    };
    Ok(Net { name: p.ProfileName()?.to_string(), wifi: p.IsWlanConnectionProfile()?, speed: a.OutboundMaxBitsPerSecond()?, ip: ip().unwrap_or_default() })
}
fn devices() -> Vec<String> {
    let find = |q: Result<windows::core::HSTRING>| -> Result<Vec<String>> { Ok(DeviceInformation::FindAllAsyncAqsFilter(&q?)?.get()?.into_iter().filter_map(|d| d.Name().ok()).map(|n| n.to_string()).filter(|n| !n.is_empty()).collect()) };
    let c = BluetoothConnectionStatus::Connected;
    let mut v = find(BluetoothDevice::GetDeviceSelectorFromConnectionStatus(c)).unwrap_or_default();
    v.extend(find(BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(c)).unwrap_or_default());
    v.sort();
    v.dedup();
    v.truncate(5);
    v
}
/// Sem isto, quando a ultima linha que usa esses componentes termina, o Windows os descarrega com avisos deles ainda a caminho,
/// e o programa cai (0xC0000005). Carregados, ficam ate o programa fechar.
pub fn stay() { static ONE: std::sync::Once = std::sync::Once::new(); ONE.call_once(|| unsafe { let _ = CoIncrementMTAUsage(); }); }
pub fn read() -> Links {
    stay();
    let blue = on(&radios(RadioKind::Bluetooth));
    Links { net: net().ok(), wifi: on(&radios(RadioKind::WiFi)), blue, devices: if blue == Some(true) { devices() } else { Vec::new() } }
}
/// A linha termina sozinha quando a `Source` some.
pub fn start(info: Weak<Mutex<Info>>) -> Sender<Ask> {
    let (tx, rx) = channel();
    std::thread::spawn(move || work(info, rx));
    tx
}
fn work(info: Weak<Mutex<Info>>, rx: Receiver<Ask>) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    loop {
        let now = read();
        { let Some(i) = info.upgrade() else { return }; let mut g = i.lock().unwrap(); if g.links != now { g.links = now; g.ver += 1; } }
        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ask::Wifi(v)) => { let _ = set(RadioKind::WiFi, v); }
            Ok(Ask::Blue(v)) => { let _ = set(RadioKind::Bluetooth, v); }
            Ok(Ask::Look) | Err(RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
    }
}

pub fn icon(l: &Links) -> &'static str { match &l.net { Some(n) if n.wifi => "\u{E701}", Some(_) => "\u{E839}", None => "\u{F384}" } }
pub fn speed(b: u64) -> String { match b { 0 => String::new(), b if b >= 1_000_000_000 => format!("{} Gbps", ((b as f64 / 1e8).round() / 10.0).to_string().replace('.', if crate::idioma::en() { "." } else { "," })), b => format!("{} Mbps", b / 1_000_000) } }
/// O nome da rede e uma linha com o resto.
pub fn words(l: &Links) -> (String, String) {
    match &l.net {
        Some(n) => (n.name.clone(), [if n.wifi { "Wi-Fi" } else { tr("Cabo") }.to_string(), speed(n.speed)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")),
        None => (tr("Sem rede").into(), String::new()),
    }
}
/// Os radios que o PC tem: icone, nome, ligado, e o pedido que inverte.
fn switches(l: &Links) -> Vec<(&'static str, &'static str, bool, Ask)> {
    [l.wifi.map(|v| ("\u{E701}", "Wi-Fi", v, Ask::Wifi(!v))), l.blue.map(|v| ("\u{E702}", "Bluetooth", v, Ask::Blue(!v)))].into_iter().flatten().collect()
}
const ROW: f32 = 48.0;
pub fn size(l: &Links) -> (f32, f32) {
    let n = switches(l).len();
    (320.0, 122.0 + if n == 0 { 26.0 } else { n as f32 * ROW } + l.devices.len() as f32 * 22.0 + 52.0 + if l.blue.is_some() { 44.0 } else { 0.0 })
}
pub fn draw(p: &mut Pen, k: &Skin, v: &View) -> Hits {
    let l = &v.info.links;
    let (w, h) = size(l);
    let ty = |size: f32, bold: bool, alpha: f32| Type { font: &k.font, size, bold, color: k.fg, alpha };
    let over = |r: Area| v.cursor.is_some_and(|c| r.has(c));
    let mut hits = Hits::new();
    p.text(tr("Conexões"), area(22.0, 14.0, w - 44.0, 28.0), &ty(16.0, true, 1.0), Side::Left);
    let c = area(18.0, 54.0, 44.0, 44.0);
    p.fill(c, 22.0, if l.net.is_some() { k.accent } else { k.fg }, if l.net.is_some() { 0.9 } else { 0.12 });
    p.symbol(icon(l), c, 20.0, k.fg, 1.0);
    let (name, sub) = words(l);
    p.text(&name, area(74.0, 54.0, w - 92.0, 22.0), &ty(14.0, true, 1.0), Side::Left);
    let ip = l.net.as_ref().map_or("", |n| &n.ip);
    p.text(&[sub.as_str(), ip].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "), area(74.0, 76.0, w - 92.0, 20.0), &ty(12.0, false, 0.7), Side::Left);
    let mut y = 112.0;
    let all = switches(l);
    if all.is_empty() { p.text(tr("Este PC não tem Wi-Fi nem Bluetooth"), area(22.0, y, w - 44.0, 26.0), &ty(12.0, false, 0.6), Side::Left); y += 26.0; }
    for (icon, name, on, ask) in all {
        let r = area(14.0, y, w - 28.0, ROW - 4.0);
        if over(r) { p.fill(r, 12.0, k.fg, 0.1); }
        p.symbol(icon, area(r.x + 8.0, r.y, 34.0, r.h), 17.0, k.fg, if on { 1.0 } else { 0.5 });
        p.text(name, area(r.x + 50.0, r.y, 140.0, r.h), &ty(14.0, true, 1.0), Side::Left);
        let s = area(r.x + r.w - 54.0, r.y + (r.h - 24.0) / 2.0, 44.0, 24.0);
        p.fill(s, 12.0, if on { k.accent } else { k.fg }, if on { 1.0 } else { 0.2 });
        p.fill(area(if on { s.x + 23.0 } else { s.x + 3.0 }, s.y + 3.0, 18.0, 18.0), 9.0, k.fg, 1.0);
        hits.push((r, Hit::Link(ask)));
        y += ROW;
    }
    for d in &l.devices { p.text(&format!("•  {d}"), area(64.0, y - 4.0, w - 82.0, 22.0), &ty(12.0, false, 0.8), Side::Left); y += 22.0; }
    let mut button = |p: &Pen, y: f32, s: &str, to: &str| { let r = area(18.0, y, w - 36.0, 36.0); p.fill(r, 10.0, k.fg, if over(r) { 0.2 } else { 0.1 }); p.text(s, r, &ty(13.0, true, 0.95), Side::Center); hits.push((r, Hit::Run(to.into()))); };
    if l.blue.is_some() { button(p, h - 96.0, tr("Aparelhos Bluetooth"), "ms-settings:bluetooth"); }
    button(p, h - 52.0, tr("Configurações de rede"), if l.wifi.is_some() { "ms-settings:network-wifi" } else { "ms-settings:network" });
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn velocidade_e_nomes() {
        assert_eq!((speed(0).as_str(), speed(100_000_000).as_str(), speed(1_000_000_000).as_str()), ("", "100 Mbps", "1 Gbps"));
        assert!(["2,5 Gbps", "2.5 Gbps"].contains(&speed(2_500_000_000).as_str()));
        let l = Links { net: Some(Net { name: "Casa".into(), wifi: true, speed: 0, ip: String::new() }), blue: Some(true), ..Default::default() };
        assert_eq!(words(&l), ("Casa".into(), "Wi-Fi".into()));
        assert_eq!(switches(&l).iter().map(|s| s.3).collect::<Vec<_>>(), [Ask::Blue(false)], "so o que o PC tem, e o clique inverte");
    }
    /// Cada linha que termina era uma chance de o Windows descarregar os componentes em uso. Demora: so quando pedido.
    #[test]
    #[ignore]
    fn liga_e_desliga_muitas_vezes() {
        for _ in 0..40 { let (tx, rx) = channel(); drop(tx); let i = std::sync::Arc::new(Mutex::new(Info::default())); let w = std::sync::Arc::downgrade(&i); std::thread::spawn(move || work(w, rx)).join().unwrap(); }
    }
    /// O PC de verdade: so le.
    #[test]
    fn le_sem_erro() { let l = read(); if std::env::var_os("GLASS_TOTAL_TEXTOS").is_some() { println!("{l:?}"); } }
}
