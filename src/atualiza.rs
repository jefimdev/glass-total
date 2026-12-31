//! As versoes novas: procurar, baixar, conferir quem fez, trocar o programa e voltar atras se a nova nao funcionar.
//!
//! Quem faz a troca e uma copia da versao que ja funciona (`anterior.exe --trocar`), e nunca a nova. O combinado entre as duas,
//! que toda versao futura precisa manter:
//! - `--confere` termina com 0 e grava a propria versao em `confere.txt`;
//! - `--motor novo`, com a barra na tela por uns segundos, grava a propria versao em `funciona.txt`.
//!
//! Se o programa ou o repositorio mudar de nome, o GitHub encaminha o endereco antigo (desde que ninguem crie outro repositorio com ele), e a lista continua com as mesmas chaves em `files` (`glass-total-app.exe` e
//! `glass-total.exe`): e por elas que as versoes ja instaladas procuram.
use crate::{apply::{atomic_bytes, Paths, Res}, casa, config::Config, dados, idioma::{en, tr, with}, install, motor};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, process::{Child, Command}, time::{Duration, Instant}};
use windows::{core::w, Win32::{Foundation::*, System::{SystemInformation::GetTickCount, Threading::*}, UI::{Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}, Shell::*, WindowsAndMessaging::*}}};

/// O endereco da lista de versoes (`https://.../glass-total.json`, com a assinatura ao lado, em `.minisig`). Vazio: ainda nao ha de onde baixar.
const SOURCE: &str = match option_env!("GLASS_TOTAL_FONTE") { Some(s) => s, None => "https://github.com/jefimdev/glass-total/releases/latest/download/glass-total.json" };
/// A chave publica de quem publica (minisign). A particular nunca entra no repositorio. Precisa ser do formato classico (Ed25519): no rsign2, `rsign generate -E`. Vazia: nada e aceito.
const KEY: &str = match option_env!("GLASS_TOTAL_CHAVE") { Some(s) => s, None => "RWRBpflU9dVly4bK6vidl/Nj20vFhRixOG3jRTiiKzXyanS/kyLb0C4W" };
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const LIST_MAX: usize = 1 << 20;
const EXE_MAX: usize = 100 << 20;
const DAY: u64 = 24 * 3600;
/// Sem ninguem mexendo no PC por tanto tempo, a troca nao atrapalha.
const IDLE: u32 = 10 * 60 * 1000;

/// Uma versao publicada, ja conferida.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Found { pub version: String, /** o que mudou, por idioma */ pub notes: BTreeMap<String, String>, pub url: String, pub size: usize, /** a assinatura do programa */ pub sig: String }
impl Found { pub fn text(&self) -> &str { self.notes.get(if en() { "en" } else { "pt" }).or(self.notes.get("pt")).map_or("", |s| s) } }
#[derive(Deserialize)]
struct List { version: String, #[serde(default)] notes: BTreeMap<String, String>, files: BTreeMap<String, File> }
#[derive(Deserialize)]
struct File { url: String, size: usize, sig: String }
/// Como terminou a ultima troca. `why` vazio: deu certo.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Last { pub version: String, pub from: String, pub why: String, pub notes: BTreeMap<String, String> }
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Status { /** segundos desde 1970 */ pub checked: u64, pub found: Option<Found>, /** ja baixada e conferida */ pub ready: bool, /** nao funcionaram aqui: so a pessoa pode tentar de novo */ pub bad: Vec<String>, /** quantas vezes a troca comecou sem terminar */ pub tries: u32, /** a versao de que a pessoa ja foi avisada */ pub told: String, pub last: Option<Last> }

pub fn folder(p: &Paths) -> PathBuf { p.data.join("atualizacao") }
fn status_file(p: &Paths) -> PathBuf { folder(p).join("estado.json") }
fn fresh_exe(p: &Paths) -> PathBuf { folder(p).join("nova.exe") }
fn old_exe(p: &Paths) -> PathBuf { folder(p).join("anterior.exe") }
fn alive_file(p: &Paths) -> PathBuf { folder(p).join("funciona.txt") }
fn proof_file(p: &Paths) -> PathBuf { folder(p).join("confere.txt") }
pub fn status(p: &Paths) -> Status { fs::read(status_file(p)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
fn save(p: &Paths, s: &Status) -> Res<()> { atomic_bytes(&status_file(p), &serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?) }
fn unix() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// Este programa foi feito com um endereco e uma chave.
pub fn able() -> bool { !SOURCE.is_empty() && !KEY.is_empty() }
/// So o programa instalado se atualiza: uma copia aberta de outra pasta fica como esta.
pub fn installed(p: &Paths) -> bool { install::home(p).is_ok_and(|h| std::env::current_exe().is_ok_and(|e| e == h)) }

fn number(v: &str) -> Option<[u32; 3]> {
    let mut n = v.trim().split('.').map(|x| x.parse().ok());
    let out = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(out)
}
/// `a` vem depois de `b`. Uma versao que nao se entende nunca e mais nova.
pub fn newer(a: &str, b: &str) -> bool { number(a).zip(number(b)).is_some_and(|(a, b)| a > b) }

/// Os bytes foram assinados por quem publica o programa?
fn signed(data: &[u8], sig: &str, key: &str) -> Res<()> {
    let bad = |_| tr("O arquivo não foi feito por quem publica o Glass Total. Nada foi instalado.").to_string();
    let k = minisign_verify::PublicKey::from_base64(key).map_err(bad)?;
    k.verify(data, &minisign_verify::Signature::decode(sig).map_err(bad)?, false).map_err(bad)
}
/// Le a lista de versoes; `None`: a deste PC ja e a mais nova.
fn read(list: &[u8], sig: &str, key: &str, now: &str) -> Res<Option<Found>> {
    signed(list, sig, key)?;
    let odd = || tr("A lista de versões veio em um formato inesperado").to_string();
    let l: List = serde_json::from_slice(list).map_err(|_| odd())?;
    if number(&l.version).is_none() { return Err(odd()); }
    if !newer(&l.version, now) { return Ok(None); }
    let f = l.files.get(casa::EXE).ok_or_else(odd)?;
    if f.size == 0 || f.size > EXE_MAX || split(&f.url).is_none() { return Err(odd()); }
    Ok(Some(Found { version: l.version, notes: l.notes, url: f.url.clone(), size: f.size, sig: f.sig.clone() }))
}
fn split(url: &str) -> Option<(&str, &str)> { let r = url.strip_prefix("https://")?; let i = r.find('/')?; (i > 0).then(|| r.split_at(i)) }
fn fetch(url: &str, max: usize) -> Res<Vec<u8>> {
    let (host, path) = split(url).ok_or("https://?")?;
    match dados::http(host, path, None, max)? { (200, v) => Ok(v), (code, _) => Err(with("O serviço respondeu {}", &code.to_string())) }
}

/// Uma operacao por vez, entre todos os processos. Vale enquanto existir.
struct Turn(HANDLE);
impl Drop for Turn { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }
fn turn(p: &Paths) -> Res<Turn> {
    unsafe {
        let h = CreateMutexW(None, false, &motor::name(p, "Atualizar")).map_err(|e| e.to_string())?;
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        let t = Turn(h);
        if taken { Err(tr("Uma atualização já está em andamento").into()) } else { Ok(t) }
    }
}

/// Pergunta se ha versao nova. So o endereco da lista e pedido: nada sobre o PC ou a pessoa vai junto.
pub fn check(p: &Paths) -> Res<Status> {
    let _t = turn(p)?;
    let list = fetch(SOURCE, LIST_MAX)?;
    let sig = fetch(&format!("{SOURCE}.minisig"), LIST_MAX)?;
    let found = read(&list, &String::from_utf8_lossy(&sig), KEY, VERSION)?;
    let mut s = status(p);
    if found != s.found { (s.ready, s.tries) = (false, 0); }
    (s.found, s.checked) = (found, unix());
    save(p, &s)?;
    Ok(s)
}
/// Baixa a versao achada. So fica no disco depois de conferida.
pub fn download(p: &Paths) -> Res<()> {
    let _t = turn(p)?;
    let mut s = status(p);
    let Some(f) = s.found.clone() else { return Err(tr("Nenhuma versão nova para baixar").into()) };
    if s.ready && trusted(p, &f, KEY).is_ok() { return Ok(()); }
    let b = fetch(&f.url, f.size)?;
    signed(&b, &f.sig, KEY)?;
    atomic_bytes(&fresh_exe(p), &b)?;
    s.ready = true;
    save(p, &s)
}
fn trusted(p: &Paths, f: &Found, key: &str) -> Res<Vec<u8>> {
    let b = fs::read(fresh_exe(p)).map_err(|e| e.to_string())?;
    signed(&b, &f.sig, key)?;
    Ok(b)
}
/// Comeca a troca, em outro processo. Quem chamou deve fechar logo: o painel volta sozinho se `panel`.
pub fn go(p: &Paths, panel: bool) -> Res<()> {
    if !installed(p) { return Err(tr("Esta cópia não está instalada. Instale o Glass Total para receber as atualizações.").into()); }
    let mut s = status(p);
    let f = s.found.clone().filter(|_| s.ready).ok_or_else(|| tr("Nenhuma versão nova para instalar").to_string())?;
    trusted(p, &f, KEY)?;
    {
        let _t = turn(p)?;
        fs::copy(std::env::current_exe().map_err(|e| e.to_string())?, old_exe(p)).map_err(|e| e.to_string())?;
        if panel { s.bad.retain(|v| *v != f.version); s.tries = 0; }
        s.tries += 1;
        save(p, &s)?;
    }
    Command::new(old_exe(p)).args(["--trocar", if panel { "painel" } else { "motor" }]).current_dir(folder(p)).spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// Ha uma versao pronta que pode entrar sem perguntar?
fn pending(s: &Status) -> bool { s.ready && s.tries < 2 && s.found.as_ref().is_some_and(|f| newer(&f.version, VERSION) && !s.bad.contains(&f.version)) }
/// Antes de a barra aparecer e a melhor hora: ninguem ve a troca. true = a troca comecou, e este motor deve sair.
pub fn at_start(p: &Paths, how: &str) -> bool {
    if how == "novo" || !able() || !installed(p) || motor::running(p) || motor::taken(p, "Painel") { return false; }
    p.load_config().is_ok_and(|c| c.update.mode == 0) && pending(&status(p)) && go(p, false).is_ok()
}

/// Os ajustes, como estavam antes da troca. A anotacao da barra original fica de fora: ela diz o que esta acontecendo agora.
fn settings(from: &Path, to: &Path) -> Res<()> {
    let e = |e: std::io::Error| e.to_string();
    let keep = |f: &Path| f.is_file() && f.extension().is_some_and(|x| ["json", "bin"].iter().any(|k| x.eq_ignore_ascii_case(k)) || x.eq_ignore_ascii_case(crate::tema::EXT)) && f.file_name().is_some_and(|n| n != "barra-original.json");
    for sub in ["", "perfis", "temas"] {
        let (a, b) = (from.join(sub), to.join(sub));
        for f in fs::read_dir(&a).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| keep(f)) {
            fs::create_dir_all(&b).map_err(e)?;
            let (data, dest) = (fs::read(&f).map_err(e)?, b.join(f.file_name().unwrap_or_default()));
            if fs::read(&dest).ok().as_ref() != Some(&data) { atomic_bytes(&dest, &data)?; }
        }
    }
    Ok(())
}
fn wait(c: &mut Child, secs: u64) -> Option<i32> {
    let t = Instant::now();
    while t.elapsed().as_secs() < secs { if let Ok(Some(s)) = c.try_wait() { return Some(s.code().unwrap_or(-1)); } std::thread::sleep(Duration::from_millis(50)); }
    None
}
/// A versao nova abre, le os ajustes e segura a barra na tela? `again`: a barra estava ligada.
fn prove(p: &Paths, exe: &Path, version: &str, again: bool, search: bool) -> Res<()> {
    let said = |f: PathBuf| fs::read_to_string(f).is_ok_and(|t| t.trim() == version);
    let no = || tr("A versão nova não abriu direito").to_string();
    for f in [proof_file(p), alive_file(p)] { let _ = fs::remove_file(f); }
    let mut c = Command::new(exe).args(["--confere", if search { "busca" } else { "" }]).spawn().map_err(|_| no())?;
    let code = wait(&mut c, 20);
    if code.is_none() { let _ = c.kill(); let _ = c.wait(); }
    if code != Some(0) || !said(proof_file(p)) { return Err(no()); }
    if !again { return Ok(()); }
    let mut c = Command::new(exe).args(["--motor", "novo"]).spawn().map_err(|_| no())?;
    let t = Instant::now();
    while t.elapsed().as_secs() < 60 {
        if said(alive_file(p)) { return Ok(()); }
        if let Ok(Some(_)) = c.try_wait() { break; }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Pede para sair; presa, e fechada a forca.
    motor::stop(p);
    if wait(&mut c, 3).is_none() { let _ = c.kill(); let _ = c.wait(); }
    Err(tr("A barra não apareceu com a versão nova").into())
}
/// O trabalho da copia da versao antiga: troca, confere e, se nao der certo, devolve tudo.
pub fn swap(p: &Paths, how: &str) -> Res<()> { swap_with(p, how == "painel", KEY) }
fn swap_with(p: &Paths, panel: bool, key: &str) -> Res<()> {
    // Quem chamou ainda pode estar saindo.
    let t = Instant::now();
    let _t = loop { match turn(p) { Ok(t) => break t, Err(e) if t.elapsed().as_secs() >= 10 => return Err(e), Err(_) => std::thread::sleep(Duration::from_millis(100)) } };
    let mut s = status(p);
    let f = s.found.clone().ok_or_else(|| tr("Nenhuma versão nova para instalar").to_string())?;
    let cfg = p.load_config().unwrap_or_default();
    let (home, me) = (install::home(p)?, std::env::current_exe().map_err(|e| e.to_string())?);
    let kept = folder(p).join("ajustes");
    let _ = fs::remove_dir_all(&kept);
    // Aberto pelo proprio motor, na hora de ligar, ele ja saiu: a barra volta do mesmo jeito.
    let again = cfg.alive();
    let search = install::untouched(p);
    motor::stop(p);
    let mut broken = false;
    let r = (|| {
        if motor::running(p) { return Err(tr("O Glass Total não fechou a tempo").to_string()); }
        // Estragada no disco depois de baixada: baixa de novo, sem culpar a versao.
        let new = trusted(p, &f, key).inspect_err(|_| s.ready = false)?;
        settings(&p.data, &kept)?;
        install::replace(&new, &home)?;
        prove(p, &home, &f.version, again, search).inspect_err(|_| {
            broken = true;
            // Se nem a volta der certo, o motivo original ainda e o que interessa.
            if let Ok(old) = fs::read(&me) { let _ = install::replace(&old, &home); }
            let _ = settings(&kept, &p.data);
            install::finish(p, search);
        })
    })();
    s.last = Some(Last { version: f.version.clone(), from: VERSION.into(), why: r.as_ref().err().cloned().unwrap_or_default(), notes: f.notes.clone() });
    if broken && !s.bad.contains(&f.version) { s.bad.push(f.version.clone()); }
    if r.is_ok() || broken { s.tries = 0; }
    if r.is_ok() { (s.found, s.ready) = (None, false); let _ = fs::remove_file(fresh_exe(p)); }
    save(p, &s)?;
    drop(_t);
    if r.is_err() && again { let _ = motor::start_at(&home); }
    if panel { let _ = Command::new(&home).args(["--painel", "ajuda"]).spawn(); }
    r
}
/// A versao nova diz que abre e que le os ajustes, e acerta o que o Windows (ou a busca do WinRust) sabe dela.
pub fn confirm(p: &Paths, how: &str) -> Res<()> {
    p.load_config()?;
    install::finish(p, how == "busca");
    atomic_bytes(&proof_file(p), VERSION.as_bytes())
}
/// O motor chama depois de uns segundos desenhando sem erro.
pub fn alive(p: &Paths) { if folder(p).is_dir() { let _ = atomic_bytes(&alive_file(p), VERSION.as_bytes()); } }

/// Ha quantos milissegundos ninguem mexe no mouse nem no teclado.
pub fn idle() -> u32 { let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 }; unsafe { if GetLastInputInfo(&mut i).as_bool() { GetTickCount().wrapping_sub(i.dwTime) } else { 0 } } }
/// Ninguem esta usando o PC, nem vendo um video, nem gravando. O historico de copias se perderia: com ele ligado, a troca espera o proximo login.
fn quiet(p: &Paths, c: &Config) -> bool {
    idle() >= IDLE && !c.desk.clips.on && !motor::taken(p, "Gravar") && !motor::taken(p, "Painel") && motor::fulls(unsafe { GetForegroundWindow() }).is_empty()
}
/// Passou um dia, ou o relogio do PC voltou no tempo.
fn due(s: &Status, now: u64) -> bool { now < s.checked || now - s.checked >= DAY }
/// Procura uma versao nova uma vez por dia, em segundo plano. Uma falha de rede fica para dali a uma hora.
pub fn watch(p: &Paths) {
    if !able() || p.sandbox || !installed(p) { return; }
    let p = p.clone();
    let _ = std::thread::Builder::new().name("atualiza".into()).spawn(move || {
        let mut failed: Option<Instant> = None;
        // Logo depois do login, a internet e o disco ja estao ocupados.
        std::thread::sleep(Duration::from_secs(120));
        loop {
            let c = p.load_config().unwrap_or_default();
            if c.update.mode < 2 {
                let mut s = status(&p);
                if due(&s, unix()) && failed.is_none_or(|t| t.elapsed().as_secs() > 3600) {
                    match check(&p) { Ok(n) => (s, failed) = (n, None), Err(_) => failed = Some(Instant::now()) }
                }
                let fine = s.found.as_ref().filter(|f| newer(&f.version, VERSION) && !s.bad.contains(&f.version)).cloned();
                if let Some(f) = fine {
                    if c.update.mode == 0 {
                        if !s.ready && failed.is_none_or(|t| t.elapsed().as_secs() > 3600) { if download(&p).is_err() { failed = Some(Instant::now()); } s = status(&p); }
                        if pending(&s) && quiet(&p, &c) { let _ = go(&p, false); }
                    } else if s.told != f.version && motor::fulls(unsafe { GetForegroundWindow() }).is_empty() {
                        s.told = f.version.clone();
                        if save(&p, &s).is_ok() { tell(&with("A versão {} está pronta", &f.version), tr("Para instalar, abra o painel do Glass Total, em Ajuda e atualizações.")); }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}
/// Um aviso comum do Windows.
fn tell(title: &str, text: &str) {
    fn put<const N: usize>(to: &mut [u16; N], s: &str) { for (a, b) in to.iter_mut().zip(s.encode_utf16().take(N - 1)) { *a = b; } }
    unsafe {
        let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 1, 1, None, None, None, None) else { return };
        let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, uFlags: NIF_ICON | NIF_INFO | NIF_TIP, dwInfoFlags: NIIF_INFO, ..Default::default() };
        n.hIcon = LoadIconW(None, IDI_INFORMATION).unwrap_or_default();
        put(&mut n.szTip, "Glass Total"); put(&mut n.szInfoTitle, title); put(&mut n.szInfo, text);
        let _ = Shell_NotifyIconW(NIM_ADD, &n);
        std::thread::sleep(Duration::from_secs(12));
        let _ = Shell_NotifyIconW(NIM_DELETE, &n);
        let _ = DestroyWindow(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Um par feito so para os testes; a chave particular foi jogada fora.
    const TEST_KEY: &str = include_str!("../testes/chave-de-teste.pub");
    const LIST: &[u8] = include_bytes!("../testes/lista.json");
    const SIG: &str = include_str!("../testes/lista.json.minisig");
    fn key() -> &'static str { TEST_KEY.lines().nth(1).unwrap().trim() }
    fn sand(n: &str) -> Paths {
        let d = std::env::temp_dir().join(format!("glass-total-atualiza-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data")).unwrap();
        Paths { winrust: d.join("w"), data: d.join("data"), terminals: vec![], sandbox: true }
    }
    #[test]
    fn so_o_numero_maior_e_novo() {
        assert!(newer("0.19.0", "0.18.3") && newer("0.18.10", "0.18.9") && newer("1.0.0", "0.99.99"));
        for (a, b) in [("0.18.3", "0.18.3"), ("0.18.2", "0.18.3"), ("0.19", "0.18.3"), ("0.19.0.1", "0.18.3"), ("v9.0.0", "0.18.3"), ("", "")] { assert!(!newer(a, b), "{a} {b}"); }
        assert!(number(VERSION).is_some());
    }
    #[test]
    fn a_chave_e_o_endereco_servem() {
        assert!(able() && SOURCE.starts_with("https://"));
        assert!(minisign_verify::PublicKey::from_base64(KEY).is_ok());
        assert!(read(LIST, SIG, KEY, "0.18.3").is_err(), "a lista de teste nao vale com a chave de verdade");
    }
    #[test]
    fn so_aceita_o_que_foi_assinado() {
        let f = read(LIST, SIG, key(), "0.18.3").unwrap().unwrap();
        assert_eq!((f.version.as_str(), f.text(), f.size), ("0.99.0", "Teste", 4));
        assert!(read(LIST, SIG, key(), "0.99.0").unwrap().is_none(), "a mesma versao nao e nova");
        assert!(read(LIST, SIG, key(), "1.0.0").unwrap().is_none(), "nunca volta para uma antiga");
        let mut other = LIST.to_vec();
        *other.iter_mut().find(|b| **b == b'9').unwrap() = b'8';
        assert!(read(&other, SIG, key(), "0.18.3").is_err(), "um byte trocado");
        assert!(read(LIST, SIG, "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3", "0.18.3").is_err(), "outra chave");
        assert!(read(LIST, "", key(), "0.18.3").is_err() && read(LIST, SIG, "", "0.18.3").is_err());
        assert!(signed(b"novo", &f.sig, key()).is_ok() && signed(b"nove", &f.sig, key()).is_err());
        assert!(signed(LIST, &f.sig, key()).is_err(), "a assinatura de um arquivo nao serve para outro");
    }
    #[test]
    fn so_endereco_seguro() {
        assert_eq!(split("https://a.b/c/d.json"), Some(("a.b", "/c/d.json")));
        for u in ["http://a.b/c", "https://a.b", "https:///c", "file:///c", ""] { assert!(split(u).is_none(), "{u}"); }
    }
    #[test]
    fn nao_insiste_em_versao_que_falhou() {
        let mut s = Status { ready: true, found: Some(Found { version: "99.0.0".into(), ..Default::default() }), ..Default::default() };
        assert!(pending(&s));
        s.tries = 2; assert!(!pending(&s), "a troca nao comeca: o motor abre normal");
        s.tries = 0; s.bad.push("99.0.0".into()); assert!(!pending(&s));
        s.bad.clear(); s.ready = false; assert!(!pending(&s));
        s = Status { ready: true, found: Some(Found { version: VERSION.into(), ..Default::default() }), ..Default::default() }; assert!(!pending(&s));
        s.checked = 1000; assert!(!due(&s, 1000 + DAY - 1) && due(&s, 1000 + DAY) && due(&s, 5));
    }
    #[test]
    fn guarda_e_devolve_os_ajustes() {
        let p = sand("ajustes");
        let (d, k) = (p.data.clone(), folder(&p).join("ajustes"));
        fs::create_dir_all(d.join("perfis")).unwrap();
        for (f, t) in [("config.json", "meu"), ("copias.bin", "x"), ("perfis/a.json", "p"), ("erros.txt", "e"), ("barra-original.json", "2")] { fs::write(d.join(f), t).unwrap(); }
        settings(&d, &k).unwrap();
        assert!(!k.join("erros.txt").exists() && !k.join("barra-original.json").exists());
        for f in ["config.json", "copias.bin", "perfis/a.json"] { fs::write(d.join(f), "estragado").unwrap(); }
        settings(&k, &d).unwrap();
        assert_eq!([d.join("config.json"), d.join("copias.bin"), d.join("perfis/a.json")].map(|f| fs::read_to_string(f).unwrap()), ["meu", "x", "p"]);
        fs::remove_dir_all(d.parent().unwrap()).unwrap();
    }
    /// A troca inteira, em uma pasta de teste: a "versao nova" e um arquivo assinado que nem e um programa.
    #[test]
    fn versao_que_nao_abre_e_desfeita() {
        let p = sand("volta");
        let home = install::home(&p).unwrap();
        fs::create_dir_all(home.parent().unwrap()).unwrap();
        fs::write(&home, "velho").unwrap();
        p.save_config(&Config::default()).unwrap();
        let cfg = fs::read(p.config_file()).unwrap();
        let f = read(LIST, SIG, key(), VERSION).unwrap().unwrap();
        // Baixado errado: nada e tocado.
        save(&p, &Status { found: Some(f.clone()), ready: true, ..Default::default() }).unwrap();
        fs::write(fresh_exe(&p), "nove").unwrap();
        assert!(swap_with(&p, false, key()).is_err());
        assert_eq!(fs::read(&home).unwrap(), b"velho");
        let s = status(&p);
        assert!(s.bad.is_empty() && !s.ready && !s.last.unwrap().why.is_empty(), "baixa de novo depois");
        // Assinado, mas nao abre: a versao de quem fez a troca volta para o lugar.
        save(&p, &Status { found: Some(f), ready: true, ..Default::default() }).unwrap();
        fs::write(fresh_exe(&p), "novo").unwrap();
        let why = swap_with(&p, false, key()).unwrap_err();
        assert!(fs::read(&home).unwrap() == fs::read(std::env::current_exe().unwrap()).unwrap());
        let s = status(&p);
        assert_eq!((s.bad.as_slice(), s.tries), (["0.99.0".to_string()].as_slice(), 0));
        assert_eq!(s.last.unwrap().why, why);
        assert_eq!(fs::read(p.config_file()).unwrap(), cfg);
        fs::remove_dir_all(p.data.parent().unwrap()).unwrap();
    }
}
