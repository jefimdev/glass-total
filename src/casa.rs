//! Onde o programa mora. O mesmo codigo vira dois: o mod do WinRust e, com `--features solo`, o app do Windows comum.
//! Aqui fica o que so o app faz: esconder a barra do Windows, devolve-la aconteca o que acontecer, instalar e tirar.
use crate::{apply::{Paths, Res}, bandeja, idioma::{tr, with}, motor};
use std::{fs, path::{Path, PathBuf}};
use windows::{core::{w, HSTRING, Interface, PCWSTR}, Win32::{Foundation::*, System::{Com::*, Registry::*, Threading::*}, UI::{Shell::*, WindowsAndMessaging::*}}};

pub const SOLO: bool = cfg!(feature = "solo");
pub const EXE: &str = if SOLO { "glass-total-app.exe" } else { "glass-total.exe" };
/// Quem hospeda a barra original.
pub const HOST: &str = if SOLO { "explorer" } else { "topbar" };
/// No nome dos avisos entre os processos: o app e o mod nao se confundem.
pub const TAG: &str = if SOLO { "App" } else { "" };

/// Com o WinRust em uso, quem serve e o mod: os dois juntos brigariam pela barra e pela bandeja.
pub fn blocked(p: &Paths) -> Res<()> {
    if SOLO && !p.sandbox && unsafe { FindWindowW(w!("topbar"), None) }.is_ok_and(|h| !h.is_invalid()) { return Err(tr("O WinRust está em uso neste PC. Este app é para o Windows comum; com o WinRust, use o mod Glass Total.").into()); }
    Ok(())
}

/// As barras do Explorer, uma por monitor.
fn bars() -> Vec<HWND> {
    let mut v = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut h = HWND::default();
        for _ in 0..32 {
            h = match unsafe { FindWindowExW(None, h, class, None) } { Ok(n) if !n.is_invalid() => n, _ => break };
            if bandeja::owner(h.0 as isize).1 == HOST { v.push(h); }
        }
    }
    v
}
fn state(new: Option<u32>) -> u32 {
    // Sem dizer de quem e a janela: com a da barra do Explorer, a nossa bandeja tomaria o pedido por um recado dele e nao o passaria.
    let mut a = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
    unsafe { match new { Some(s) => { a.lParam = LPARAM(s as isize); SHAppBarMessage(ABM_SETSTATE, &mut a) as u32 } None => SHAppBarMessage(ABM_GETSTATE, &mut a) as u32 } }
}
fn note(p: &Paths) -> PathBuf { p.data.join("barra-original.json") }
/// Esconde a barra do Windows, ou devolve como estava. O arquivo diz que ela esta escondida, mesmo que este processo morra.
pub fn hide(p: &Paths, hide: bool) -> Res<()> {
    let f = note(p);
    if hide == f.is_file() { return Ok(()); }
    if hide {
        fs::create_dir_all(&p.data).map_err(|e| e.to_string())?;
        let was = if p.sandbox { 0 } else { state(None) };
        fs::write(&f, was.to_string()).map_err(|e| e.to_string())?;
        // Recolhida, ela solta a faixa da tela; escondida, nao volta com o mouse na beirada.
        if !p.sandbox { state(Some(was | ABS_AUTOHIDE)); keep(p); }
    } else {
        let was = fs::read_to_string(&f).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        if !p.sandbox { state(Some(was)); for h in bars() { unsafe { let _ = ShowWindowAsync(h, SW_SHOWNA); } } }
        fs::remove_file(&f).map_err(|e| e.to_string())?;
    }
    Ok(())
}
thread_local! { /** a barra conferida, quantas vezes seguidas estava recolhida, e quando */ static SURE: std::cell::Cell<(isize, u32, Option<std::time::Instant>)> = const { std::cell::Cell::new((0, 0, None)) }; }
/// O Explorer mostra a barra de novo quando reinicia ou quando um programa chama a atencao.
/// Reiniciado, ele tambem esquece que ela esta recolhida, e guardaria a faixa de uma barra que ninguem ve.
pub fn keep(p: &Paths) {
    if p.sandbox { return; }
    let all = bars();
    let mut back = false;
    for h in &all { unsafe { if IsWindowVisible(*h).as_bool() { back = true; let _ = ShowWindowAsync(*h, SW_HIDE); } } }
    let Some(first) = all.first().map(|h| h.0 as isize) else { return };
    let (h, mut sure, last) = SURE.get();
    if back || h != first { sure = 0; }
    if sure >= 3 || last.is_some_and(|t| t.elapsed().as_secs() < 3) { return SURE.set((first, sure, last)); }
    let s = state(None);
    if s & ABS_AUTOHIDE != 0 { sure += 1; } else { sure = 0; state(Some(s | ABS_AUTOHIDE)); }
    SURE.set((first, sure, Some(std::time::Instant::now())));
}
/// Um processo a parte, que so espera: se o motor sumir sem se despedir, a barra do Windows volta.
pub fn guard(p: &Paths) {
    if !SOLO || p.sandbox { return; }
    if let Ok(me) = std::env::current_exe() { let _ = std::process::Command::new(me).args(["--vigia", &std::process::id().to_string()]).spawn(); }
}
pub fn watch(p: &Paths, pid: &str) -> Res<()> {
    let pid = pid.trim().parse().map_err(|_| "--vigia: pid".to_string())?;
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) { WaitForSingleObject(h, INFINITE); let _ = CloseHandle(h); }
        // Uma atualizacao troca o motor por outro: da tempo de ele chegar.
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
    if motor::running(p) { return Ok(()); }
    hide(p, false)
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const GONE: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GlassTotal";
const NAME: &str = "Glass Total";
fn put(key: &str, name: &str, v: &str) -> Res<()> {
    let b: Vec<u16> = v.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(b.as_ptr() as _), (b.len() * 2) as u32) }.ok().map_err(|e| e.to_string())
}
fn var(n: &str) -> Res<PathBuf> { std::env::var_os(n).map(PathBuf::from).ok_or(with("variável {} ausente", n)) }
pub fn dir() -> Res<PathBuf> { Ok(var("LOCALAPPDATA")?.join(r"Programs\Glass Total")) }
fn link() -> Res<PathBuf> { Ok(var("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs\Glass Total.lnk")) }
/// O atalho do menu Iniciar.
fn shortcut(at: &Path, exe: &Path) -> Res<()> {
    let go = || -> windows::core::Result<()> { unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe))?;
        if let Some(d) = exe.parent() { l.SetWorkingDirectory(&HSTRING::from(d))?; }
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    } };
    go().map_err(|e| format!("{}: {e}", at.display()))
}
/// O que o Windows precisa saber: abrir com a sessao, o atalho e a lista de apps instalados.
pub fn register(exe: &Path) -> Res<()> {
    let q = format!("\"{}\"", exe.display());
    put(RUN, NAME, &format!("{q} --motor"))?;
    for (n, v) in [("DisplayName", NAME), ("DisplayVersion", env!("CARGO_PKG_VERSION")), ("Publisher", "jefimdev"), ("DisplayIcon", q.as_str()), ("UninstallString", &format!("{q} --desinstalar"))] { put(GONE, n, v)?; }
    shortcut(&link()?, exe)
}
pub fn unregister() -> Res<()> {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), &HSTRING::from(NAME));
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(GONE));
    }
    let _ = fs::remove_file(link()?);
    Ok(())
}
/// Fecha os paineis deste app que estiverem abertos: um exe em uso nao se apaga.
pub fn close() {
    let mine = || {
        let (mut v, mut h) = (Vec::new(), HWND::default());
        for _ in 0..32 {
            h = match unsafe { FindWindowExW(None, h, None, w!("Glass Total")) } { Ok(n) if !n.is_invalid() => n, _ => break };
            let (pid, exe) = bandeja::owner(h.0 as isize);
            if pid != std::process::id() && exe.starts_with("glass-total-app") { v.push(h); }
        }
        v
    };
    for h in mine() { unsafe { let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0)); } }
    let t = std::time::Instant::now();
    while t.elapsed().as_secs() < 3 && !mine().is_empty() { std::thread::sleep(std::time::Duration::from_millis(100)); }
    // A janela some um pouco antes de o processo sair.
    if t.elapsed().as_millis() >= 100 { std::thread::sleep(std::time::Duration::from_millis(500)); }
}
pub fn say(m: &str) { unsafe { MessageBoxW(None, &HSTRING::from(m), &HSTRING::from(NAME), MB_ICONINFORMATION); } }
/// Aberto de fora da pasta do app (de Downloads, por exemplo): oferece instalar. true = ja resolveu, nada a abrir.
pub fn first() -> Res<bool> {
    let p = Paths::find()?;
    let _ = p.load_config(); // o idioma
    let home = dir()?.join(EXE);
    if p.sandbox || std::env::current_exe().is_ok_and(|e| e == home) { return Ok(false); }
    blocked(&p)?;
    let ask = tr("Instalar o Glass Total? Ele abre junto com o Windows e entra no menu Iniciar. Nada muda na barra até você ligar a barra nova.");
    if unsafe { MessageBoxW(None, &HSTRING::from(ask), &HSTRING::from(NAME), MB_YESNO | MB_ICONQUESTION) } != IDYES { return Ok(true); }
    crate::install::install(&p)?;
    std::process::Command::new(&home).spawn().map_err(|e| format!("{}: {e}", home.display()))?;
    Ok(true)
}
/// Um exe aberto nao se apaga: outro processo espera este sair e tira so a pasta do app, se ela ficar vazia.
pub fn sweep(exe: &Path) {
    use std::os::windows::process::CommandExt;
    let Some(d) = exe.parent() else { return };
    let line = format!("/d /c ping -n 6 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"", exe.display(), d.display());
    let _ = std::process::Command::new("cmd.exe").raw_arg(line).current_dir(std::env::temp_dir()).creation_flags(0x0800_0000).spawn();
}
/// Quem ja usou o mod nao comeca do zero. Nada do que e do app e trocado.
pub fn bring(from: &Path, to: &Path) -> Res<bool> {
    if to.join("config.json").exists() || !from.join("config.json").is_file() { return Ok(false); }
    let e = |e: std::io::Error| e.to_string();
    fs::create_dir_all(to.join("perfis")).map_err(e)?;
    for f in ["config.json", "estado.json"] { if from.join(f).is_file() { fs::copy(from.join(f), to.join(f)).map_err(e)?; } }
    for f in fs::read_dir(from.join("perfis")).into_iter().flatten().flatten() { fs::copy(f.path(), to.join("perfis").join(f.file_name())).map_err(e)?; }
    Ok(true)
}

thread_local! { static ASKED: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) }; }
/// A area de trabalho do Windows comum: onde o fundo entra, e a janela que tem de ficar por cima dele (os icones).
pub fn desktop() -> Option<(HWND, Option<HWND>)> {
    unsafe {
        let ok = |h: windows::core::Result<HWND>| h.ok().filter(|h| !h.is_invalid());
        let find = |up: HWND, after: HWND, class: PCWSTR| ok(FindWindowExW(up, after, class, None));
        let no = HWND::default();
        let prog = ok(FindWindowW(w!("Progman"), None))?;
        let look = || {
            let icons = find(prog, no, w!("SHELLDLL_DefView"));
            // Windows 11 24H2 em diante: tudo mora no Progman, e o fundo entra logo abaixo dos icones.
            if GetWindowLongW(prog, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0 { return icons.map(|i| (prog, Some(i))); }
            // Antes: os icones passam para um WorkerW, e o seguinte, vazio, fica por baixo.
            let mut h = no;
            for _ in 0..64 {
                h = find(no, h, w!("WorkerW"))?;
                if find(h, no, w!("SHELLDLL_DefView")).is_some() { return find(no, h, w!("WorkerW")).map(|b| (b, None)); }
            }
            None
        };
        // O Explorer so separa o papel de parede dos icones quando pedem; antes disso, eles tapam o que estiver embaixo.
        let split = || SendMessageTimeoutW(prog, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_ABORTIFHUNG, 1000, None);
        let got = look().or_else(|| { split(); look() });
        if got.is_some_and(|g| g.1.is_some()) && find(prog, no, w!("WorkerW")).is_none() && ASKED.get().is_none_or(|t| t.elapsed().as_secs() >= 5) { ASKED.set(Some(std::time::Instant::now())); split(); }
        got
    }
}

/// O painel desenha com OpenGL 2 ou mais novo. Sem o driver da placa, o Windows so tem o 1.1: ai vai pelo DirectX, que sempre existe.
#[cfg(feature = "solo")]
pub fn window(mut o: eframe::NativeOptions) -> eframe::NativeOptions {
    use eframe::egui_wgpu::WgpuSetup;
    // Para testar como em um PC sem driver de video.
    let bare = std::env::var_os("GLASS_TOTAL_SEM_PLACA").is_some();
    if !bare && opengl().is_some_and(|v| v >= 2) { o.renderer = eframe::Renderer::Glow; return o; }
    o.renderer = eframe::Renderer::Wgpu;
    if let WgpuSetup::CreateNew(n) = &mut o.wgpu_options.wgpu_setup {
        // O padrao reserva blocos enormes, pensados para jogos.
        let was = n.device_descriptor.clone();
        n.device_descriptor = std::sync::Arc::new(move |a| wgpu::DeviceDescriptor { memory_hints: wgpu::MemoryHints::MemoryUsage, ..was(a) });
        if bare { n.native_adapter_selector = Some(std::sync::Arc::new(|v, _| v.iter().find(|a| a.get_info().device_type == wgpu::DeviceType::Cpu).cloned().ok_or("sem WARP".into()))); }
    }
    o
}
#[cfg(not(feature = "solo"))]
pub fn window(o: eframe::NativeOptions) -> eframe::NativeOptions { o }
#[cfg(feature = "solo")]
fn opengl() -> Option<u32> {
    use windows::Win32::Graphics::{Gdi::*, OpenGL::*};
    unsafe {
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 8, 8, None, None, None, None).ok()?;
        let dc = GetDC(h);
        let f = PIXELFORMATDESCRIPTOR { nSize: size_of::<PIXELFORMATDESCRIPTOR>() as u16, nVersion: 1, dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER, iPixelType: PFD_TYPE_RGBA, cColorBits: 32, ..Default::default() };
        let n = ChoosePixelFormat(dc, &f);
        let mut v = None;
        if n != 0 && SetPixelFormat(dc, n, &f).is_ok() { if let Ok(c) = wglCreateContext(dc) {
            if wglMakeCurrent(dc, c).is_ok() { let s = glGetString(GL_VERSION); if !s.is_null() { v = std::ffi::CStr::from_ptr(s as _).to_str().ok().and_then(major); } let _ = wglMakeCurrent(None, None); }
            let _ = wglDeleteContext(c);
        } }
        ReleaseDC(h, dc); let _ = DestroyWindow(h);
        v
    }
}
#[cfg(feature = "solo")]
fn major(v: &str) -> Option<u32> { v.trim().split('.').next()?.parse().ok() }

/// A area das janelas esta fora da faixa da barra?
pub fn outside(work: &RECT, strip: &RECT) -> bool { work.bottom <= strip.top || work.top >= strip.bottom }
/// Quem insiste demais so faz a tela piscar: espera cada vez mais.
pub fn pause(tries: u32) -> std::time::Duration { std::time::Duration::from_secs(if tries < 6 { 6 } else { 60 }) }
/// Os textos que falam do WinRust, ditos para o Windows comum: chave, portugues, ingles.
pub const WORDS: &[(&str, &str, &str)] = &[
    ("Barra do WinRust", "Barra do Windows", "Windows taskbar"),
    ("Recolher a barra do WinRust", "Esconder a barra do Windows", "Hide the Windows taskbar"),
    ("Fica no lugar da barra do WinRust, que volta quando você desligar esta.", "Fica no lugar da barra do Windows, que volta quando você desligar esta.", "Takes the place of the Windows taskbar, which comes back when you turn this one off."),
    ("Atalhos como Windows + E continuam iguais. Em tela cheia, a tecla continua com o WinRust", "Atalhos como Windows + E continuam iguais. Em tela cheia, a tecla continua com o Windows", "Shortcuts like Windows + E stay the same. In full screen, the key stays with Windows"),
    ("Configurações do WinRust", "Configurações do Windows", "Windows settings"),
    ("Mostrar na barra do WinRust", "Mostrar na barra do Windows", "Show on the Windows taskbar"),
    ("Desliga a camada, a barra nova e os widgets e volta o terminal e o WinRust ao que eram", "Desliga a camada, a barra nova e os widgets e volta o terminal e a barra do Windows ao que eram", "Turns off the layer, the new bar and the widgets, and puts the terminal and the Windows taskbar back as they were"),
    ("Mod removido", "Glass Total removido", "Glass Total removed"),
    ("Mod removido. Falta apagar {}", "Glass Total removido. Falta apagar {}", "Glass Total removed. Still to delete: {}"),
    ("Abra a busca (Alt+Espaço) e digite: Glass Total", "Abra pelo menu Iniciar: Glass Total", "Open it from the Start menu: Glass Total"),
];
pub fn word(s: &str, en: bool) -> Option<&'static str> { if !SOLO { return None; } WORDS.iter().find(|w| w.0 == s).map(|w| if en { w.2 } else { w.1 }) }

#[cfg(test)]
mod tests {
    use super::*;
    fn sand(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("glass-total-casa-{n}-{}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); d }
    #[test]
    fn a_barra_volta_como_estava() {
        let d = sand("barra");
        let p = Paths { winrust: d.join("w"), data: d.join("d"), terminals: vec![], sandbox: true };
        hide(&p, false).unwrap(); assert!(!note(&p).exists());
        hide(&p, true).unwrap(); hide(&p, true).unwrap(); assert!(note(&p).is_file());
        // O motor morreu: o vigia acha o arquivo e desfaz.
        watch(&p, "4294967294").unwrap(); assert!(!note(&p).exists());
        assert!(watch(&p, "x").is_err());
        fs::remove_dir_all(&d).unwrap();
    }
    #[cfg(feature = "solo")]
    #[test]
    fn le_a_versao_do_opengl() { assert_eq!((major("4.6.0 NVIDIA 580.1"), major("1.1.0"), major("")), (Some(4), Some(1), None)); }
    #[test]
    fn percebe_quando_a_faixa_foi_esquecida() {
        let r = |top, bottom| RECT { left: 0, top, right: 1024, bottom };
        assert!(outside(&r(54, 768), &r(0, 54)) && outside(&r(0, 714), &r(714, 768)));
        assert!(!outside(&r(0, 768), &r(0, 54)) && !outside(&r(0, 720), &r(714, 768)));
        assert!(pause(0) < crate::casa::pause(6));
    }
    #[test]
    fn traz_a_configuracao_do_mod_uma_vez() {
        let d = sand("traz"); let (a, b) = (d.join("a"), d.join("b"));
        assert!(!bring(&a, &b).unwrap());
        fs::create_dir_all(a.join("perfis")).unwrap();
        fs::write(a.join("config.json"), "1").unwrap(); fs::write(a.join("perfis/x.json"), "2").unwrap();
        assert!(bring(&a, &b).unwrap());
        assert_eq!((fs::read_to_string(b.join("config.json")).unwrap().as_str(), fs::read_to_string(b.join("perfis/x.json")).unwrap().as_str()), ("1", "2"));
        fs::write(b.join("config.json"), "meu").unwrap();
        assert!(!bring(&a, &b).unwrap()); assert_eq!(fs::read_to_string(b.join("config.json")).unwrap(), "meu");
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn o_atalho_aponta_para_o_app() {
        let d = sand("atalho"); let exe = d.join(EXE); fs::write(&exe, "x").unwrap();
        shortcut(&d.join("a.lnk"), &exe).unwrap();
        let raw = fs::read(d.join("a.lnk")).unwrap();
        let want: Vec<u8> = EXE.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        assert!(raw.windows(want.len()).any(|w| w == want) || raw.windows(EXE.len()).any(|w| w == EXE.as_bytes()));
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn nenhum_texto_do_app_fala_do_winrust() {
        for (k, pt, us) in WORDS { assert!(!pt.contains("WinRust") && !us.contains("WinRust")); assert!(crate::idioma::TABLE.iter().any(|t| t.0 == *k), "chave que nao existe: {k}"); }
        for (k, _) in crate::idioma::TABLE.iter().filter(|t| t.0.contains("WinRust") && !t.0.contains("Este app é para")) { assert!(WORDS.iter().any(|w| w.0 == *k), "falta: {k}"); }
    }
}
