//! Modo jogo e economia na bateria: com um jogo aberto, ou fora da tomada, o que se mexe fica parado. Nada e desligado nem gravado: quando acaba, tudo volta como estava.
use crate::{apply::Paths, motor};
use serde::{Deserialize, Serialize};
use windows::Win32::{Foundation::{CloseHandle, HANDLE, HWND}, System::{Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS}, Threading::CreateMutexW}, UI::{Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN}, WindowsAndMessaging::GetWindowTextW}};

/// Os dois modos, e o que eles param. Desligados ate a pessoa ligar.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Save { pub game: bool, /** so com o jogo na frente, e nao com ele aberto em outro monitor */ pub front: bool, pub battery: bool, /** comeca com a carga neste ponto, em %; 100: sempre fora da tomada */ pub below: u8, /** o fundo vivo fica parado */ pub wall: bool, /** os efeitos em volta ficam parados */ pub still: bool, /** nada escuta o som */ pub sound: bool, pub fps: u8, /** programas que contam como jogo */ pub games: Vec<String>, /** programas que nunca contam */ pub never: Vec<String> }
impl Default for Save { fn default() -> Self { Save { game: false, front: false, battery: false, below: 100, wall: true, still: true, sound: true, fps: 30, games: Vec::new(), never: Vec::new() } } }

/// Uma janela a vista.
pub struct Seen { pub hwnd: HWND, pub exe: String, pub path: String }
#[derive(Clone, PartialEq, Debug)]
pub enum Why { Game(String), Battery }

const FOLDERS: [&str; 10] = [r"\steamapps\common\", r"\epic games\", r"\riot games\", r"\xboxgames\", r"\gog galaxy\games\", r"\gog games\", r"\ubisoft game launcher\games\", r"\ea games\", r"\rockstar games\", r"\hoyoplay\games\"];
/// Nas mesmas pastas, mas nao sao jogos: as proprias lojas e os programas que elas vendem.
const TOOLS: [&str; 22] = [r"\epic games\launcher\", r"\epic games\ue_", r"\riot games\riot client\", r"\rockstar games\launcher\", r"\rockstar games\social club\", r"\common\wallpaper_engine\", r"\common\steamvr\", r"\common\soundpad\", r"\common\obs studio\", r"\common\blender\", r"\common\aseprite\", r"\common\krita\", r"\common\godot engine\", r"\common\rpg maker", r"\common\vtube studio\", r"\common\voicemod", r"\common\displayfusion\", r"\common\borderless gaming\", r"\common\lossless scaling\", r"\common\steamworks shared\", r"\common\crosshair x\", r"\common\mydockfinder\"];
const HELPERS: [&str; 7] = ["launcher", "crash", "anticheat", "updater", "installer", "redist", "overlay"];
/// Os que se instalam em qualquer pasta, pelo nome do programa.
const NAMES: [&str; 27] = ["cs2", "valorant-win64-shipping", "fortniteclient-win64-shipping", "league of legends", "robloxplayerbeta", "minecraft.windows", "genshinimpact", "starrail", "zenlesszonezero", "gta5", "gta5_enhanced", "rdr2", "wow", "wowclassic", "overwatch", "diablo iv", "hearthstone", "sc2_x64", "cod", "osu!", "retroarch", "dolphin", "rpcs3", "ryujinx", "cemu", "pcsx2-qt", "ppssppwindows64"];

/// Um jogo conhecido. `title`: so o Minecraft precisa dele, porque abre pelo Java, como tantos outros programas.
fn is_game(path: &str, title: &str) -> bool {
    let p = path.to_lowercase();
    let name = p.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe");
    if name.is_empty() || HELPERS.iter().any(|h| name.contains(h)) || TOOLS.iter().any(|t| p.contains(t)) { return false; }
    FOLDERS.iter().any(|f| p.contains(f)) || NAMES.contains(&name) || ["javaw", "java"].contains(&name) && title.starts_with("Minecraft") && !title.to_lowercase().contains("launcher")
}
fn title(h: HWND) -> String { let mut b = [0u16; 64]; let n = unsafe { GetWindowTextW(h, &mut b) }; String::from_utf16_lossy(&b[..n.max(0) as usize]) }

/// Os jogos entre as janelas a vista, sem repetir. Um jogo minimizado nao esta entre elas.
pub fn games(s: &Save, all: &[Seen], front: HWND) -> Vec<String> {
    let has = |l: &[String], exe: &str| l.iter().any(|x| motor::same_exe(x, exe));
    // O Windows avisa quando um programa toma a placa de video so para ele: vale para jogos que ninguem conhece.
    let owns = || unsafe { SHQueryUserNotificationState() }.is_ok_and(|q| q == QUNS_RUNNING_D3D_FULL_SCREEN);
    let mut v: Vec<String> = all.iter().filter(|w| !has(&s.never, &w.exe) && (!s.front || w.hwnd == front))
        .filter(|w| has(&s.games, &w.exe) || is_game(&w.path, &if w.exe.starts_with("java") { title(w.hwnd) } else { String::new() }) || w.hwnd == front && owns()).map(|w| w.exe.clone()).collect();
    v.sort();
    v.dedup();
    v
}
/// Fora da tomada, e a carga em %, quando o Windows sabe.
fn power() -> Option<(bool, u8)> { let mut s = SYSTEM_POWER_STATUS::default(); unsafe { GetSystemPowerStatus(&mut s).is_ok() }.then_some((s.ACLineStatus == 0, s.BatteryLifePercent)) }
pub fn unplugged() -> bool { power().is_some_and(|p| p.0) }
/// O motivo para poupar agora. O jogo vem antes.
fn why(s: &Save, game: Option<String>, power: Option<(bool, u8)>) -> Option<Why> {
    // Acima de 100 a carga e desconhecida.
    let low = |n: u8| s.below >= 100 || n > 100 || n <= s.below;
    game.filter(|_| s.game).map(Why::Game).or_else(|| (s.battery && power.is_some_and(|p| p.0 && low(p.1))).then_some(Why::Battery))
}
pub fn now(s: &Save, all: &[Seen], front: HWND) -> Option<Why> { why(s, if s.game { games(s, all, front).into_iter().next() } else { None }, if s.battery { power() } else { None }) }

/// O aviso para o fundo vivo, que e outro processo. Se o motor cair, o Windows o apaga sozinho.
#[derive(Default)]
pub struct Flag(Option<HANDLE>);
const FLAG: &str = "Poupando";
impl Flag {
    pub fn set(&mut self, p: &Paths, on: bool) {
        if on && self.0.is_none() { self.0 = unsafe { CreateMutexW(None, false, &motor::name(p, FLAG)) }.ok(); }
        if !on { if let Some(h) = self.0.take() { unsafe { let _ = CloseHandle(h); } } }
    }
}
impl Drop for Flag { fn drop(&mut self) { if let Some(h) = self.0.take() { unsafe { let _ = CloseHandle(h); } } } }
pub fn on(p: &Paths) -> bool { motor::taken(p, FLAG) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conhece_os_jogos_e_nao_as_lojas() {
        for p in [r"D:\SteamLibrary\steamapps\common\Hades II\Ship\Hades2.exe", r"C:\Program Files\Epic Games\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe", r"C:\XboxGames\Forza\Content\forza.exe", r"E:\jogos\cs2.exe"] { assert!(is_game(p, ""), "{p}"); }
        for p in ["", r"C:\Program Files (x86)\Steam\steam.exe", r"C:\Program Files (x86)\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe", r"C:\Riot Games\Riot Client\RiotClientServices.exe", r"D:\steamapps\common\wallpaper_engine\wallpaper64.exe", r"D:\steamapps\common\Jogo\CrashReporter.exe", r"C:\Windows\explorer.exe"] { assert!(!is_game(p, ""), "{p}"); }
        let java = r"C:\jdk\bin\javaw.exe";
        assert_eq!((is_game(java, "Minecraft 1.21.4"), is_game(java, "Minecraft Launcher"), is_game(java, "Planilha")), (true, false, false));
    }
    #[test]
    fn a_lista_da_pessoa_vale_mais() {
        let w = |n: isize, exe: &str, path: &str| Seen { hwnd: HWND(n as _), exe: exe.into(), path: path.into() };
        let all = [w(1, "meu.exe", r"C:\x\meu.exe"), w(2, "hades2.exe", r"D:\steamapps\common\h\hades2.exe")];
        let mut s = Save { games: vec!["Meu".into()], ..Default::default() };
        assert_eq!(games(&s, &all, HWND::default()), ["hades2.exe", "meu.exe"]);
        s.never = vec!["hades2.exe".into()];
        assert_eq!(games(&s, &all, HWND::default()), ["meu.exe"]);
        s.front = true;
        assert!(games(&s, &all, HWND::default()).is_empty() && games(&s, &all, HWND(1 as _)) == ["meu.exe"]);
    }
    #[test]
    fn so_poupa_quando_a_pessoa_pediu() {
        let (g, off) = (|| Some("a.exe".to_string()), Some((true, 40)));
        assert_eq!(why(&Save::default(), g(), off), None);
        let s = Save { game: true, battery: true, below: 50, ..Default::default() };
        assert_eq!(why(&s, g(), off), Some(Why::Game("a.exe".into())));
        assert_eq!([Some((true, 40)), Some((true, 51)), Some((false, 40)), Some((true, 255)), None].map(|p| why(&s, None, p).is_some()), [true, false, false, true, false]);
        assert!(why(&Save { below: 100, ..s }, None, Some((true, 99))).is_some());
    }
    #[test]
    fn o_aviso_acende_e_apaga() {
        let p = Paths { winrust: Default::default(), data: std::env::temp_dir(), terminals: Vec::new(), sandbox: true };
        let mut f = Flag::default();
        f.set(&p, true);
        assert!(on(&p));
        f.set(&p, false);
        assert!(!on(&p));
    }
}
