//! O visual do Windows Terminal, com backup, e a volta ao original (inclusive do que a versao 0.1 mudou no WinRust).
use crate::idioma::{tr, with};
use crate::config::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{collections::BTreeMap, fs, io::Write, path::{Path, PathBuf}};

pub type Res<T> = Result<T, String>;
use crate::casa::{NAME, PAST};
const DEFAULT_KEYS: [&str; 18] = ["colorScheme", "opacity", "useAcrylic", "padding", "font", "cursorShape", "scrollbarState",
    "experimental.retroTerminalEffect", "backgroundImage", "backgroundImageOpacity", "backgroundImageStretchMode",
    // desde a versao 0.2
    "backgroundImageAlignment", "antialiasingMode", "intenseTextStyle", "adjustIndistinguishableColors", "bellStyle", "unfocusedAppearance", "selectionBackground"];
const ROOT_KEYS: [&str; 7] = ["theme", "useAcrylicInTabRow", "tabWidthMode", "alwaysShowTabs", "launchMode", "initialCols", "initialRows"];
/// Quantas das chaves acima a versao 0.1 ja trocava.
const V1_KEYS: (usize, usize) = (2, 11);
const PROFILE_KEYS: [&str; 10] = ["colorScheme", "opacity", "useAcrylic", "tabColor", "font", "cursorShape", "experimental.retroTerminalEffect",
    "backgroundImage", "backgroundImageOpacity", "backgroundImageStretchMode"];

#[derive(Clone)]
pub struct Paths { pub winrust: PathBuf, pub data: PathBuf, pub terminals: Vec<PathBuf>, pub sandbox: bool }

impl Paths {
    pub fn find() -> Res<Paths> {
        // Pasta de teste: nada fora dela e tocado.
        if let Some(r) = std::env::var_os("GLASS_TOTAL_ROOT").map(PathBuf::from) {
            return Ok(Paths { winrust: r.join("winrust"), data: r.join("data"), terminals: vec![r.join("settings.json")], sandbox: true });
        }
        let var = |n: &str| std::env::var_os(n).map(PathBuf::from).ok_or(with("variável {} ausente", n));
        let local = var("LOCALAPPDATA")?;
        let terminals = [r"Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json",
            r"Packages\Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe\LocalState\settings.json",
            r"Microsoft\Windows Terminal\settings.json"].iter().map(|p| local.join(p)).filter(|p| p.is_file()).collect();
        // O app nao tem WinRust: a pasta dele nao existe, e nada la e lido ou gravado.
        if crate::casa::SOLO { let data = var("APPDATA")?.join("Glass Total"); return Ok(Paths { winrust: data.join("sem-winrust"), data, terminals, sandbox: false }); }
        Ok(Paths { winrust: var("ProgramData")?.join("WinRust"), data: var("APPDATA")?.join(r"WinRust\glass-total"), terminals, sandbox: false })
    }
    fn backup(&self) -> PathBuf { self.data.join("backup.json") }
    pub fn has_backup(&self) -> bool { self.backup().is_file() }
    pub fn profiles(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(self.data.join("perfis")).into_iter().flatten().flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned())).collect();
        v.sort();
        v
    }
    fn profile(&self, name: &str) -> Res<PathBuf> {
        let n = name.trim();
        if n.is_empty() || n.len() > 60 || !n.chars().all(|c| c.is_alphanumeric() || " -_".contains(c)) {
            return Err(tr("use só letras, números, espaço, - e _ no nome do perfil").into());
        }
        Ok(self.data.join("perfis").join(format!("{n}.json")))
    }
    pub fn save_profile(&self, name: &str, c: &Config) -> Res<()> { save_json(&self.profile(name)?, c) }
    pub fn load_profile(&self, name: &str) -> Res<Config> { load_json(&self.profile(name)?) }
    pub fn delete_profile(&self, name: &str) -> Res<()> { let p = self.profile(name)?; fs::remove_file(&p).map_err(|e| err(&p, e)) }
    /// Os perfis do Windows Terminal que da para personalizar: (guid, nome).
    pub fn term_profiles(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for t in &self.terminals {
            let Ok(v) = load_json::<Value>(t) else { continue };
            for p in v["profiles"]["list"].as_array().into_iter().flatten().filter(|p| p["hidden"] != true) {
                if let (Some(g), Some(n)) = (p["guid"].as_str(), p["name"].as_str()) {
                    if !out.iter().any(|o| o.0 == g) { out.push((g.into(), n.into())); }
                }
            }
        }
        out
    }
    pub fn save_config(&self, c: &Config) -> Res<()> {
        save_json(&self.config_file(), c)?;
        // Uma segunda copia, gravada depois: se uma se estragar, a outra ja estava inteira. Existe desde a instalacao.
        let _ = save_json(&self.last_config(), c);
        Ok(())
    }
    /// Le, muda e grava de uma vez: o motor e o painel nao gravam por cima um do outro. `f` diz se e para gravar.
    pub fn edit(&self, f: impl FnOnce(&mut Config) -> bool) -> Res<Config> {
        let _turn = self.turn();
        let mut c = self.load_config()?;
        if f(&mut c) { self.save_config(&c)?; }
        Ok(c)
    }
    /// A vez de mudar os ajustes, entre todos os processos. O arquivo some sozinho, tambem se o programa cair; sem conseguir em 1 s, segue sem ela.
    pub fn turn(&self) -> Option<fs::File> {
        use std::os::windows::fs::OpenOptionsExt;
        fs::create_dir_all(&self.data).ok()?;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(1);
        loop {
            // GENERIC_WRITE e DELETE; ninguem mais abre; FILE_FLAG_DELETE_ON_CLOSE.
            match fs::OpenOptions::new().write(true).create(true).access_mode(0x4001_0000).share_mode(0).custom_flags(0x0400_0000).open(self.data.join("config.vez")) {
                Ok(f) => return Some(f),
                Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) && std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(5)),
                Err(_) => return None,
            }
        }
    }
    fn last_config(&self) -> PathBuf { self.data.join("config.anterior.json") }
    pub fn load_state(&self) -> State { let f = self.state_file(); if f.is_file() { self.mend(&f, None).unwrap_or_default() } else { State::default() } }
    /// Le um arquivo do mod. Estragado, guarda uma copia dele ao lado, aproveita o que der e segue: uma linha ruim nao pode
    /// impedir o painel de abrir, a barra de aparecer ou o programa de ser instalado.
    fn mend<T: Serialize + serde::de::DeserializeOwned + Default>(&self, f: &Path, last: Option<&Path>) -> Res<T> {
        let text = read_calm(f)?;
        let text = text.trim_start_matches('\u{FEFF}');
        if let Ok(v) = serde_json::from_str(text) { return Ok(v); }
        let v: T = match serde_json::from_str::<Value>(text) {
            Ok(v) => salvage(&v),
            Err(_) => last.and_then(|l| load_json::<Value>(l).ok()).map(|v| salvage(&v)).unwrap_or_default(),
        };
        atomic(&f.with_extension("com-erro.json"), text)?;
        save_json(f, &v)?;
        Ok(v)
    }
    pub fn save_state(&self, s: &State) -> Res<()> { save_json(&self.state_file(), s) }
    /// Le, muda e grava o estado de uma vez. O motor percebe a data nova do arquivo.
    pub fn edit_state(&self, f: impl FnOnce(&mut State)) -> Res<State> {
        let _turn = self.turn();
        let mut s = self.load_state();
        let old = s.clone();
        f(&mut s);
        if s != old { self.save_state(&s)?; }
        Ok(s)
    }
    pub fn state_file(&self) -> PathBuf { self.data.join("estado.json") }
    /// Recolhe a barra do WinRust e a miniatura que ela deixa na beirada (ela volta ao encostar o mouse) ou devolve o que estava antes.
    pub fn hide_original(&self, hide: bool) -> Res<()> {
        if crate::casa::SOLO { return crate::casa::hide(self, hide); }
        let (file, glass, note) = (self.winrust.join("autohide.txt"), self.winrust.join("glass.txt"), self.data.join("barra-original.json"));
        if !self.winrust.is_dir() { return Ok(()); }
        self.quiet_original(hide)?;
        if hide == note.is_file() { return Ok(()); }
        let text = read_opt(&glass)?;
        if hide {
            // Guarda antes de trocar.
            save_json(&note, &(read_opt(&file)?, text.as_deref().and_then(|t| line_of(t, "shelf"))))?;
            in_place(&file, "1")?;
            in_place(&glass, &with_line(text.as_deref().unwrap_or(""), "shelf", Some("0")))?;
        } else {
            // Anotacao estragada: a barra dele volta do jeito comum, em vez de nunca mais voltar.
            let (old, shelf): (Option<String>, Option<String>) = load_json(&note).unwrap_or_default();
            // Se o usuario mudou nesse meio tempo, vale a escolha dele.
            if read_opt(&file)?.is_some_and(|t| t.trim() == "1") { in_place(&file, old.as_deref().unwrap_or("0"))?; }
            if let Some(t) = text.filter(|t| line_of(t, "shelf").as_deref() == Some("0")) { in_place(&glass, &with_line(&t, "shelf", shelf.as_deref()))?; }
            fs::remove_file(&note).map_err(|e| err(&note, e))?;
        }
        #[cfg(not(test))]
        unsafe {
            use windows::{core::w, Win32::{Foundation::{LPARAM, WPARAM}, UI::WindowsAndMessaging::{PostMessageW, RegisterWindowMessageW, HWND_BROADCAST}}};
            let _ = PostMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("WinRustStyleChanged")), WPARAM(0), LPARAM(0));
        }
        Ok(())
    }
    /// Mesmo recolhida, a barra do WinRust volta quando um programa pisca, e fica mais 2 segundos. Com a nova no lugar,
    /// ela nao liga para isso. Anotado a parte: quem ja tinha a barra recolhida tambem recebe.
    fn quiet_original(&self, hide: bool) -> Res<()> {
        let note = self.data.join("barra-opcoes.json");
        if hide == note.is_file() { return Ok(()); }
        // As opcoes ficam soltas em %APPDATA%, ao lado da pasta WinRust.
        let dir = if self.sandbox { self.winrust.clone() } else { match self.data.ancestors().nth(2) { Some(d) => d.to_path_buf(), None => return Ok(()) } };
        let files = QUIET.map(|(n, _)| dir.join(n));
        if hide {
            let old = files.iter().map(|f| read_opt(f)).collect::<Res<Vec<_>>>()?;
            save_json(&note, &old)?;
            for (f, (_, v)) in files.iter().zip(QUIET) { in_place(f, v)?; }
        } else {
            let old: Vec<Option<String>> = load_json(&note).unwrap_or_default();
            for (n, (f, (_, v))) in files.iter().zip(QUIET).enumerate() {
                // Se o usuario mudou nesse meio tempo, vale a escolha dele.
                if read_opt(f)?.is_none_or(|t| t.trim() != v) { continue; }
                match old.get(n).cloned().flatten() { Some(t) => in_place(f, &t)?, None => fs::remove_file(f).map_err(|e| err(f, e))? }
            }
            fs::remove_file(&note).map_err(|e| err(&note, e))?;
        }
        #[cfg(not(test))]
        if !self.sandbox { unsafe {
            use windows::{core::w, Win32::{Foundation::{LPARAM, WPARAM}, UI::WindowsAndMessaging::{PostMessageW, RegisterWindowMessageW, HWND_BROADCAST}}};
            let _ = PostMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("WinRustReloadBarOpts")), WPARAM(0), LPARAM(0));
        } }
        Ok(())
    }
    /// O lado em que esta a barra do WinRust.
    pub fn old_side(&self) -> crate::guarda::Edge { crate::guarda::Edge::parse(&fs::read_to_string(self.winrust.join("side.txt")).unwrap_or_default()) }
    pub fn config_file(&self) -> PathBuf { self.data.join("config.json") }
    pub fn load_config(&self) -> Res<Config> {
        let p = self.config_file();
        let mut c: Config = if p.is_file() { self.mend(&p, Some(&self.last_config()))? } else { Config::default() };
        c.desk.zones.sane();
        crate::idioma::set(c.lang);
        Ok(c)
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Backup {
    /// Arquivos do WinRust que a versao 0.1 trocou.
    files: BTreeMap<String, Option<String>>,
    terminals: BTreeMap<String, TermBackup>,
    /// 0 = feito pela versao 0.1, sem as chaves novas.
    version: u32,
}
/// So as chaves que o mod troca: o que o usuario mudar depois no Terminal continua la ao restaurar.
#[derive(Serialize, Deserialize, Default)]
struct TermBackup { root: Map<String, Value>, defaults: Map<String, Value>, #[serde(default)] profiles: BTreeMap<String, Map<String, Value>> }

fn err(p: &Path, e: impl std::fmt::Display) -> String { format!("{}: {e}", p.display()) }
fn save_json(p: &Path, v: &impl Serialize) -> Res<()> { atomic(p, &serde_json::to_string_pretty(v).map_err(|e| err(p, e))?) }
fn load_json<T: serde::de::DeserializeOwned>(p: &Path) -> Res<T> {
    serde_json::from_str(&fs::read_to_string(p).map_err(|e| err(p, e))?).map_err(|e| err(p, e))
}
fn atomic(p: &Path, text: &str) -> Res<()> { atomic_bytes(p, text.as_bytes()) }
/// Troca o arquivo inteiro de uma vez. O conteudo vai mesmo para o disco antes da troca: sem isso, uma queda de luz deixa o arquivo vazio.
pub fn atomic_bytes(p: &Path, data: &[u8]) -> Res<()> {
    static TURN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if let Some(d) = p.parent() { fs::create_dir_all(d).map_err(|e| err(d, e))?; }
    // O motor e o painel gravam os mesmos arquivos: cada gravacao tem o proprio rascunho.
    let tmp = p.with_extension(format!("glass-tmp{}-{}", std::process::id(), TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let done = fs::File::create(&tmp).and_then(|mut f| { f.write_all(data)?; f.sync_all() }).and_then(|_| calm(|| fs::rename(&tmp, p)));
    done.map_err(|e| { let _ = fs::remove_file(&tmp); err(p, e) })
}
/// Um antivirus ou outro programa pode segurar o arquivo por um instante: insiste um pouco.
fn calm<T>(f: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    for _ in 0..10 {
        match f() { Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => std::thread::sleep(std::time::Duration::from_millis(30)), r => return r }
    }
    f()
}
fn read_calm(p: &Path) -> Res<String> { calm(|| fs::read(p)).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| err(p, e)) }
/// Tudo o que ainda serve de um arquivo: o que nao se entende fica como de fabrica.
fn salvage<T: Serialize + serde::de::DeserializeOwned + Default>(old: &Value) -> T {
    fn graft<T: serde::de::DeserializeOwned>(all: &mut Value, at: &str, v: &Value) {
        let Some(spot) = all.pointer_mut(at) else { return };
        let was = std::mem::replace(spot, v.clone());
        if T::deserialize(&*all).is_ok() { return; }
        let inner = was.is_object();
        if let Some(s) = all.pointer_mut(at) { *s = was; }
        if let (true, Some(m)) = (inner, v.as_object()) {
            for (k, x) in m {
                let Some(Value::Object(o)) = all.pointer_mut(at) else { return };
                // Em uma lista por nome (posicoes, perfis), a chave ainda nao existe no de fabrica.
                if !o.contains_key(k) {
                    o.insert(k.clone(), x.clone());
                    if T::deserialize(&*all).is_err() { if let Some(Value::Object(o)) = all.pointer_mut(at) { o.shift_remove(k); } }
                    continue;
                }
                graft::<T>(all, &format!("{at}/{}", k.replace('~', "~0").replace('/', "~1")), x);
            }
        }
    }
    let Ok(mut all) = serde_json::to_value(T::default()) else { return T::default() };
    graft::<T>(&mut all, "", old);
    T::deserialize(&all).unwrap_or_default()
}
/// Grava no proprio arquivo (sem troca-lo), para manter as permissoes de ProgramData.
/// Opcoes do WinRust: 2 = nao chamar a atencao na barra; 1 = recolher na hora (em milesimos).
const QUIET: [(&str, &str); 2] = [("topbar-attention.txt", "2"), ("topbar-hide-delay.txt", "1")];
fn in_place(p: &Path, text: &str) -> Res<()> {
    if fs::read_to_string(p).is_ok_and(|t| t == text) { return Ok(()); }
    fs::OpenOptions::new().write(true).create(true).truncate(true).open(p)
        .and_then(|mut f| f.write_all(text.as_bytes())).map_err(|e| err(p, e))
}
/// O valor de uma linha `chave=valor`.
fn line_of(t: &str, key: &str) -> Option<String> { t.lines().find_map(|l| l.split_once('=').filter(|x| x.0.trim() == key).map(|x| x.1.trim().to_string())) }
/// Troca so essa linha; None a tira.
fn with_line(t: &str, key: &str, v: Option<&str>) -> String {
    let is = |l: &str| l.split_once('=').is_some_and(|x| x.0.trim() == key);
    let mut out = String::new();
    let mut done = false;
    for l in t.split_inclusive('\n') {
        if !is(l) { out += l; continue; }
        if let (Some(v), false) = (v, done) { out += &format!("{key}={v}{}", &l[l.trim_end_matches(['\r', '\n']).len()..]); }
        done = true;
    }
    if let (Some(v), false) = (v, done) { if !out.is_empty() && !out.ends_with('\n') { out.push('\n'); } out += &format!("{key}={v}\n"); }
    out
}
fn read_opt(p: &Path) -> Res<Option<String>> {
    match fs::read_to_string(p) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(err(p, e)),
    }
}

fn parse_term(p: &Path, text: &str) -> Res<Value> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{FEFF}'))
        .map_err(|e| format!("{} ({e})", with("{}: não alterei porque o arquivo tem comentários ou erro de JSON", &p.display().to_string())))?;
    let ok = v.is_object() && v.get("profiles").is_none_or(|p| p.is_object() && p.get("defaults").is_none_or(Value::is_object) && p.get("list").is_none_or(Value::is_array))
        && ["schemes", "themes"].iter().all(|k| v.get(*k).is_none_or(Value::is_array));
    if ok { Ok(v) } else { Err(with("{}: formato inesperado, não alterei", &p.display().to_string())) }
}

fn put(root: &mut Value, list: &str, item: Option<Value>) {
    let Some(a) = root.as_object_mut().unwrap().entry(list).or_insert_with(|| json!([])).as_array_mut() else { return };
    a.retain(|v| !v["name"].as_str().is_some_and(|n| n.starts_with(NAME) || PAST.iter().any(|o| n.starts_with(o))));
    a.extend(item);
}

fn defaults(root: &mut Value) -> &mut Map<String, Value> {
    let p = root.as_object_mut().unwrap().entry("profiles").or_insert_with(|| json!({}));
    p.as_object_mut().unwrap().entry("defaults").or_insert_with(|| json!({})).as_object_mut().unwrap()
}

fn profile_mut<'a>(root: &'a mut Value, guid: &str) -> Option<&'a mut Map<String, Value>> {
    root.get_mut("profiles")?.get_mut("list")?.as_array_mut()?.iter_mut().find(|p| p["guid"] == guid)?.as_object_mut()
}
fn image(d: &mut Map<String, Value>, path: &str, opacity: u8, fit: &str) {
    if path.trim().is_empty() {
        for k in ["backgroundImage", "backgroundImageOpacity", "backgroundImageStretchMode"] { d.shift_remove(k); }
        return;
    }
    d.insert("backgroundImage".into(), json!(path.trim()));
    d.insert("backgroundImageOpacity".into(), json!(opacity.min(100) as f64 / 100.0));
    d.insert("backgroundImageStretchMode".into(), json!(fit));
}

fn terminal_json(v: &mut Value, t: &Terminal, old: &TermBackup) {
    let h = |c: Rgb| format!("#{}", hex(c));
    let alpha = |pct: u8| format!("{:02X}", pct.min(100) as u32 * 255 / 100);
    let scheme = |name: &str, bg: Rgb, fg: Rgb, cursor: Rgb, sel: Rgb| {
        let mut s = Map::new();
        s.insert("name".into(), json!(name));
        for (k, c) in [("background", bg), ("foreground", fg), ("cursorColor", cursor), ("selectionBackground", sel)] { s.insert(k.into(), json!(h(c))); }
        for (k, c) in ANSI_KEYS.iter().zip(t.ansi) { s.insert((*k).into(), json!(h(c))); }
        Value::Object(s)
    };
    put(v, "schemes", Some(scheme(NAME, t.bg, t.fg, t.cursor, t.selection.unwrap_or(t.cursor))));
    let lum = t.bg[0] as u32 * 299 + t.bg[1] as u32 * 587 + t.bg[2] as u32 * 114;
    let row = format!("{}{}", h(t.bg), alpha(t.tab_opacity));
    let tab = format!("{}{}", h(t.bg), alpha(t.tab_opacity.saturating_add(30)));
    let mut theme = json!({ "name": NAME,
        "tab": { "background": tab, "unfocusedBackground": "#00000000", "showCloseButton": "hover" },
        "tabRow": { "background": row, "unfocusedBackground": row },
        "window": { "applicationTheme": if lum > 128_000 { "light" } else { "dark" }, "useMica": t.mica } });
    if let Some(c) = t.frame { theme["window"]["frame"] = json!(h(c)); }
    put(v, "themes", Some(theme));
    v["theme"] = json!(NAME);
    v["useAcrylicInTabRow"] = json!(!t.mica);
    v["tabWidthMode"] = json!(t.tab_width);
    v["alwaysShowTabs"] = json!(t.always_tabs);
    v["launchMode"] = json!(t.launch);
    v["initialCols"] = json!(t.cols.clamp(20, 999));
    v["initialRows"] = json!(t.rows.clamp(5, 999));
    let d = defaults(v);
    let mut font = d.get("font").and_then(Value::as_object).cloned().unwrap_or_default();
    font.insert("face".into(), json!(t.font.trim()));
    font.insert("size".into(), json!(t.font_size.clamp(6, 48)));
    font.insert("weight".into(), json!(t.weight));
    font.insert("cellHeight".into(), json!(format!("{:.2}", t.line_height.clamp(0.8, 2.5))));
    for (k, x) in [("colorScheme", json!(NAME)), ("opacity", json!(t.opacity.min(100))), ("useAcrylic", json!(t.blur)), ("padding", json!(t.padding.to_string())),
        ("font", Value::Object(font)), ("cursorShape", json!(t.cursor_shape)), ("scrollbarState", json!(if t.scrollbar { "visible" } else { "hidden" })),
        ("experimental.retroTerminalEffect", json!(t.retro)),
        ("backgroundImageAlignment", json!(t.image_align)), ("antialiasingMode", json!(t.antialias)), ("intenseTextStyle", json!(t.intense)),
        ("adjustIndistinguishableColors", json!(if t.contrast { "indexed" } else { "never" })), ("bellStyle", json!(t.bell))] { d.insert(k.into(), x); }
    image(d, &t.image, t.image_opacity, &t.image_fit);
    if t.unfocused { d.insert("unfocusedAppearance".into(), json!({ "opacity": t.unfocused_opacity.min(100), "useAcrylic": t.blur })); } else { d.shift_remove("unfocusedAppearance"); }
    // Cada perfil parte do original, para que desligar o visual proprio nao deixe restos.
    for (g, o) in &old.profiles { if let Some(p) = profile_mut(v, g) { put_back(p, &PROFILE_KEYS, o); } }
    for (g, c) in t.profiles.iter().filter(|p| p.1.on) {
        let Some(p) = profile_mut(v, g) else { continue };
        let name = format!("{NAME} - {}", p.get("name").and_then(Value::as_str).unwrap_or(g));
        let mut font = p.get("font").and_then(Value::as_object).cloned().unwrap_or_default();
        font.insert("size".into(), json!(c.font_size.clamp(6, 48)));
        for (k, x) in [("colorScheme", json!(name)), ("opacity", json!(c.opacity.min(100))), ("useAcrylic", json!(c.blur)), ("font", Value::Object(font)),
            ("cursorShape", json!(c.cursor_shape)), ("experimental.retroTerminalEffect", json!(c.retro))] { p.insert(k.into(), x); }
        if let Some(c) = c.tab { p.insert("tabColor".into(), json!(h(c))); }
        image(p, &c.image, c.image_opacity, &t.image_fit);
        let s = scheme(&name, c.bg, c.fg, c.cursor, c.cursor);
        if let Some(a) = v["schemes"].as_array_mut() { a.retain(|x| x["name"] != name.as_str()); a.push(s); }
    }
}

fn pick(m: Option<&Map<String, Value>>, keys: &[&str]) -> Map<String, Value> {
    keys.iter().filter_map(|k| m?.get(*k).map(|v| (k.to_string(), v.clone()))).collect()
}

/// Grava o visual do Windows Terminal. A camada viva nao passa por aqui: o motor le a configuracao sozinho.
pub fn apply(p: &Paths, cfg: &Config) -> Res<()> {
    p.save_config(cfg)?;
    if !cfg.terminal.enabled { return Ok(()); }
    // Tudo e lido e conferido antes da primeira gravacao.
    let terms: Vec<(&PathBuf, Value)> = p.terminals.iter().map(|t| Ok((t, parse_term(t, &fs::read_to_string(t).map_err(|e| err(t, e))?)?))).collect::<Res<_>>()?;
    let mut bk: Backup = if p.has_backup() { load_json(&p.backup())? } else { Backup { version: 2, ..Default::default() } };
    for (t, v) in &terms {
        bk.terminals.entry(t.to_string_lossy().into_owned()).or_insert_with(|| TermBackup {
            root: pick(v.as_object(), &ROOT_KEYS), defaults: pick(v["profiles"]["defaults"].as_object(), &DEFAULT_KEYS), profiles: BTreeMap::new() });
    }
    if bk.version < 2 {
        // A 0.1 nunca mexeu nas chaves novas: o valor de agora ainda e o original.
        for (t, v) in &terms {
            let Some(b) = bk.terminals.get_mut(&*t.to_string_lossy()) else { continue };
            b.root.extend(pick(v.as_object(), &ROOT_KEYS[V1_KEYS.0..]));
            b.defaults.extend(pick(v["profiles"]["defaults"].as_object(), &DEFAULT_KEYS[V1_KEYS.1..]));
        }
        bk.version = 2;
    }
    for (t, v) in &terms {
        let b = bk.terminals.get_mut(&*t.to_string_lossy()).unwrap();
        for x in v["profiles"]["list"].as_array().into_iter().flatten() {
            let Some(g) = x["guid"].as_str() else { continue };
            if cfg.terminal.profiles.get(g).is_some_and(|c| c.on) { b.profiles.entry(g.into()).or_insert_with(|| pick(x.as_object(), &PROFILE_KEYS)); }
        }
    }
    save_json(&p.backup(), &bk)?;
    for (t, mut v) in terms {
        let before = v.clone();
        terminal_json(&mut v, &cfg.terminal, &bk.terminals[&*t.to_string_lossy()]);
        if v != before { save_json(t, &v)?; }
    }
    Ok(())
}

/// Devolve o terminal, e o que a 0.1 mudou no WinRust, ao estado de antes do primeiro "Aplicar".
pub fn restore(p: &Paths) -> Res<()> {
    if !p.has_backup() { return Err(tr("ainda não há nada para restaurar").into()); }
    let bk: Backup = load_json(&p.backup())?;
    for (f, text) in &bk.files {
        let path = p.winrust.join(f);
        match text {
            Some(t) => in_place(&path, t)?,
            None if path.exists() => if fs::remove_file(&path).is_err() { in_place(&path, "")? },
            None => {}
        }
    }
    for (t, b) in &bk.terminals {
        let path = PathBuf::from(t);
        let Some(text) = read_opt(&path)? else { continue };
        let mut v = parse_term(&path, &text)?;
        put(&mut v, "schemes", None);
        put(&mut v, "themes", None);
        // Um backup da 0.1 so conhece as chaves da 0.1.
        let (r, d) = if bk.version < 2 { V1_KEYS } else { (ROOT_KEYS.len(), DEFAULT_KEYS.len()) };
        put_back(v.as_object_mut().unwrap(), &ROOT_KEYS[..r], &b.root);
        put_back(defaults(&mut v), &DEFAULT_KEYS[..d], &b.defaults);
        for (g, o) in &b.profiles { if let Some(m) = profile_mut(&mut v, g) { put_back(m, &PROFILE_KEYS, o); } }
        save_json(&path, &v)?;
    }
    broadcast(p);
    fs::remove_file(p.backup()).map_err(|e| err(&p.backup(), e))
}
fn put_back(m: &mut Map<String, Value>, keys: &[&str], old: &Map<String, Value>) {
    for k in keys {
        match old.get(*k) { Some(v) => { m.insert(k.to_string(), v.clone()); } None => { m.shift_remove(*k); } }
    }
}

/// Avisa o WinRust para reler o visual restaurado.
fn broadcast(p: &Paths) {
    if p.sandbox { return; }
    use windows::{core::w, Win32::{Foundation::{LPARAM, WPARAM}, UI::WindowsAndMessaging::{PostMessageW, RegisterWindowMessageW, HWND_BROADCAST}}};
    unsafe { let _ = PostMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("WinRustStyleChanged")), WPARAM(0), LPARAM(0)); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(not(feature = "solo"))] // o app tem o proprio, em casa.rs
    fn barra_original_volta() {
        let r = std::env::temp_dir().join(format!("glass-total-bar-{}", std::process::id()));
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(r.join("w")).unwrap();
        let p = Paths { winrust: r.join("w"), data: r.join("d"), terminals: vec![], sandbox: true };
        let f = r.join("w/autohide.txt");
        let now = || fs::read_to_string(&f).unwrap();
        fs::write(&f, "2").unwrap();
        let g = r.join("w/glass.txt");
        const G: &str = "liquid=1\r\nshelf=1\r\nicon=0";
        fs::write(&g, G).unwrap();
        p.hide_original(true).unwrap();
        assert_eq!(fs::read_to_string(&g).unwrap(), G.replace("shelf=1", "shelf=0"));
        p.hide_original(true).unwrap();
        assert_eq!(now(), "1");
        p.hide_original(false).unwrap();
        p.hide_original(false).unwrap();
        assert_eq!(now(), "2");
        assert_eq!(fs::read_to_string(&g).unwrap(), G);
        fs::write(&g, "liquid=1\n").unwrap();
        p.hide_original(true).unwrap();
        fs::write(&f, "0").unwrap();
        p.hide_original(false).unwrap();
        assert_eq!(now(), "0", "a escolha do usuario vale");
        assert_eq!(fs::read_to_string(&g).unwrap(), "liquid=1\n", "a linha que nao existia some");
        fs::remove_file(&f).unwrap();
        p.hide_original(true).unwrap();
        p.hide_original(false).unwrap();
        assert_eq!(now(), "0");
        // As opcoes: a que existia volta, a que nao existia some, e a mudada pelo usuario fica.
        let (a, h) = (r.join("w/topbar-attention.txt"), r.join("w/topbar-hide-delay.txt"));
        let _ = (fs::remove_file(&a), fs::remove_file(&h));
        fs::write(&h, "500").unwrap();
        p.hide_original(true).unwrap();
        fs::remove_file(r.join("d/barra-opcoes.json")).unwrap();
        let _ = (fs::remove_file(&a), fs::write(&h, "500"));
        p.hide_original(true).unwrap();
        assert_eq!((fs::read_to_string(&a).unwrap(), fs::read_to_string(&h).unwrap()), ("2".into(), "1".into()), "vale para quem ja tinha a barra recolhida");
        p.hide_original(false).unwrap();
        assert_eq!((a.exists(), fs::read_to_string(&h).unwrap()), (false, "500".into()));
        p.hide_original(true).unwrap();
        fs::write(&a, "1").unwrap();
        p.hide_original(false).unwrap();
        assert_eq!(fs::read_to_string(&a).unwrap(), "1");
        let mut c = Config::default();
        c.desk.pieces[0].text = "oi".into();
        p.save_config(&c).unwrap();
        assert_eq!(p.load_config().unwrap(), c);
        let _ = fs::remove_dir_all(&r);
    }
    const TERM: &str = r##"{"defaultProfile":"{a}","profiles":{"defaults":{"colorScheme":"Vintage","font":{"weight":"bold"}},"list":[{"guid":"{a}","name":"Git Bash","colorScheme":"Meu","tabColor":"#112233"},{"guid":"{b}","name":"cmd"}]},"schemes":[{"name":"Meu"}],"themes":[]}"##;
    fn sandbox(n: &str) -> Paths {
        let r = std::env::temp_dir().join(format!("glass-total-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(r.join("winrust")).unwrap();
        fs::write(r.join("winrust/style.txt"), "oxid").unwrap();
        fs::write(r.join("settings.json"), TERM).unwrap();
        Paths { winrust: r.join("winrust"), data: r.join("data"), terminals: vec![r.join("settings.json")], sandbox: true }
    }
    fn now(p: &Paths) -> Value { load_json(&p.terminals[0]).unwrap() }
    fn orig() -> Value { serde_json::from_str(TERM).unwrap() }

    #[test]
    fn aplica_e_restaura() {
        let p = sandbox("ida");
        let mut c = Config::default();
        apply(&p, &c).unwrap();
        c.terminal.image = r"C:\fundo.png".into();
        c.terminal.unfocused = true;
        apply(&p, &c).unwrap(); // a segunda vez nao pode estragar o backup
        let v = now(&p);
        assert_eq!(v["profiles"]["defaults"]["colorScheme"], NAME);
        assert_eq!(v["profiles"]["list"], orig()["profiles"]["list"]);
        assert_eq!(p.load_config().unwrap(), c);
        assert_eq!(fs::read_to_string(p.winrust.join("style.txt")).unwrap(), "oxid", "o WinRust nao e tocado");
        restore(&p).unwrap();
        assert_eq!(now(&p), orig());
        assert!(!p.has_backup());
    }
    #[test]
    fn restaurar_mantem_mudancas_do_usuario() {
        let p = sandbox("user");
        apply(&p, &Config::default()).unwrap();
        let mut v = now(&p);
        v["copyOnSelect"] = json!(true);
        save_json(&p.terminals[0], &v).unwrap();
        restore(&p).unwrap();
        assert_eq!(now(&p)["copyOnSelect"], true);
    }
    #[test]
    fn json_com_comentario_nao_e_tocado() {
        let p = sandbox("jsonc");
        fs::write(&p.terminals[0], "{ // oi\n}").unwrap();
        assert!(apply(&p, &Config::default()).is_err());
        assert_eq!(fs::read_to_string(&p.terminals[0]).unwrap(), "{ // oi\n}");
    }
    #[test]
    fn terminal_desligado_fica_intacto() {
        let p = sandbox("off");
        let mut c = Config::default();
        c.terminal.enabled = false;
        apply(&p, &c).unwrap();
        assert_eq!(now(&p), orig());
    }
    #[test]
    fn o_nome_antigo_sai_do_terminal() {
        let p = sandbox("nome");
        let mut v = orig();
        for k in ["schemes", "themes"] { v[k] = json!([{"name": PAST[0]}, {"name": format!("{} - Git Bash", PAST[0])}, {"name": "Meu"}]); }
        fs::write(&p.terminals[0], v.to_string()).unwrap();
        apply(&p, &Config::default()).unwrap();
        let v = now(&p);
        for k in ["schemes", "themes"] { assert_eq!(v[k].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Meu", NAME]); }
        assert_eq!(v["theme"], NAME);
    }
    #[test]
    fn visual_por_perfil() {
        let p = sandbox("tp");
        let mut c = Config::default();
        c.terminal.profiles.insert("{a}".into(), TermProfile { on: true, bg: [1, 2, 3], tab: Some([9, 9, 9]), ..Default::default() });
        apply(&p, &c).unwrap();
        let v = now(&p);
        assert_eq!(v["profiles"]["list"][0]["colorScheme"], format!("{NAME} - Git Bash"));
        assert_eq!(v["profiles"]["list"][0]["tabColor"], "#090909");
        assert_eq!(v["profiles"]["list"][1], orig()["profiles"]["list"][1]);
        assert!(v["schemes"].as_array().unwrap().iter().any(|s| s["name"] == format!("{NAME} - Git Bash") && s["background"] == "#010203"));
        c.terminal.profiles.get_mut("{a}").unwrap().on = false;
        apply(&p, &c).unwrap();
        assert_eq!(now(&p)["profiles"]["list"], orig()["profiles"]["list"]);
        c.terminal.profiles.get_mut("{a}").unwrap().on = true;
        apply(&p, &c).unwrap();
        restore(&p).unwrap();
        assert_eq!(now(&p), orig());
    }
    /// Quem aplicou com a 0.1 tem um backup sem as chaves novas: atualizar nao pode perder o original.
    #[test]
    fn backup_da_versao_anterior() {
        for aplica in [true, false] {
            let p = sandbox(&format!("v1{aplica}"));
            let mut v = orig();
            v["profiles"]["defaults"] = json!({"colorScheme": NAME, "opacity": 55, "bellStyle": "none"});
            v["launchMode"] = json!("maximized");
            v["theme"] = json!(NAME);
            save_json(&p.terminals[0], &v).unwrap();
            save_json(&p.backup(), &json!({"files": {"style.txt": "terminal", "novo.txt": null}, "terminals": {p.terminals[0].to_string_lossy(): {"root": {}, "defaults": {"colorScheme": "Vintage"}}}})).unwrap();
            if aplica { apply(&p, &Config::default()).unwrap(); }
            restore(&p).unwrap();
            let v = now(&p);
            assert_eq!(v["profiles"]["defaults"], json!({"colorScheme": "Vintage", "bellStyle": "none"}));
            assert_eq!(v["launchMode"], "maximized");
            assert!(v.get("theme").is_none());
            assert_eq!(fs::read_to_string(p.winrust.join("style.txt")).unwrap(), "terminal");
        }
    }
    #[test]
    fn configuracao_da_versao_anterior_abre() {
        let p = sandbox("cfg");
        save_json(&p.config_file(), &json!({"style": "oxid", "glass": {"tint": 55}, "terminal": {"opacity": 33}})).unwrap();
        let c = p.load_config().unwrap();
        assert_eq!((c.terminal.opacity, c.layer.on), (33, false));
    }
    #[test]
    fn arquivo_estragado_nao_perde_o_resto() {
        let p = sandbox("ruim");
        let mut c = Config::default();
        c.desk.city = "Recife".into();
        c.desk.bar.height = 51.0;
        p.save_config(&c).unwrap();
        let good = fs::read_to_string(p.config_file()).unwrap();
        // Um valor que esta versao nao conhece: so ele volta ao de fabrica.
        let mut v: Value = serde_json::from_str(&good).unwrap();
        v["desk"]["bar"]["left"] = json!(["ModuloDoFuturo"]);
        fs::write(p.config_file(), v.to_string()).unwrap();
        let got = p.load_config().unwrap();
        assert_eq!((got.desk.city.as_str(), got.desk.bar.height, &got.desk.bar.left), ("Recife", 51.0, &Config::default().desk.bar.left));
        assert!(fs::read_to_string(p.data.join("config.com-erro.json")).unwrap().contains("ModuloDoFuturo"));
        assert_eq!(p.load_config().unwrap(), got, "o consertado abre direto");
        // Cortado ao meio: vale a copia anterior.
        p.save_config(&c).unwrap();
        fs::write(p.config_file(), &good[..good.len() / 2]).unwrap();
        assert_eq!(p.load_config().unwrap().desk.city, "Recife");
        // Logo depois da primeira gravacao, a copia ja existe e ja tem o ultimo ajuste.
        let q = sandbox("ruim-cedo");
        q.save_config(&c).unwrap();
        fs::write(q.config_file(), &good[..good.len() / 2]).unwrap();
        assert_eq!(q.load_config().unwrap(), c);
        // Sem copia nenhuma: abre com o de fabrica.
        fs::remove_file(p.last_config()).unwrap();
        fs::write(p.config_file(), "").unwrap();
        assert_eq!(p.load_config().unwrap(), Config::default());
        p.save_state(&State { pins: vec!["C:\\a.exe".into()], ..Default::default() }).unwrap();
        let mut v: Value = load_json(&p.state_file()).unwrap();
        v["used"] = json!(7);
        save_json(&p.state_file(), &v).unwrap();
        assert_eq!(p.load_state().pins, ["C:\\a.exe"]);
        assert!(!fs::read_dir(&p.data).unwrap().flatten().any(|f| f.file_name().to_string_lossy().contains("glass-tmp")), "sem rascunhos esquecidos");
    }
    #[test]
    fn perfis() {
        let p = sandbox("perfis");
        assert!(p.save_profile("../fora", &Config::default()).is_err());
        p.save_profile("Meu vidro", &Config::default()).unwrap();
        assert_eq!(p.profiles(), ["Meu vidro"]);
        assert_eq!(p.load_profile("Meu vidro").unwrap(), Config::default());
    }
}
