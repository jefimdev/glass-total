//! Os apps que a pessoa ja tinha fixado na barra do Windows: entram uma vez na barra nova, se ela ainda nao tem nenhum.
//! Nada muda no Windows: aqui so se le.
use crate::apply::Paths;
use std::{fs, path::{Path, PathBuf}};
use windows::{core::{w, Interface, GUID}, Win32::{Foundation::MAX_PATH, System::{Com::{StructuredStorage::PropVariantToStringAlloc, *}, Registry::*}, UI::Shell::{PropertiesSystem::{IPropertyStore, PROPERTYKEY}, *}}};

/// Um atalho lido: o que ele abre.
#[derive(Clone, PartialEq, Debug, Default)]
struct Link { path: String, args: String, /** a identidade do app */ id: String }
const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };

/// A lista do Windows, na ordem da barra: o tamanho de cada atalho e o atalho. Nao e documentada: no primeiro trecho estranho, para.
fn split(mut b: &[u8]) -> Vec<&[u8]> {
    const MARK: [u8; 8] = [0x4C, 0, 0, 0, 1, 0x14, 2, 0];
    let mut v = Vec::new();
    while let Some((n, rest)) = b.split_first_chunk::<4>() {
        let n = u32::from_le_bytes(*n) as usize;
        if n > rest.len() || !rest[..n].starts_with(&MARK) { break; }
        v.push(&rest[..n]);
        b = &rest[n..];
    }
    v
}
fn listed() -> Vec<u8> {
    let (key, name) = (w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband"), w!("FavoritesResolve"));
    let mut n = 0u32;
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_BINARY, None, None, Some(&mut n)).is_err() { return Vec::new(); }
        let mut v = vec![0u8; n as usize];
        if RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_BINARY, None, Some(v.as_mut_ptr() as _), Some(&mut n)).is_err() { return Vec::new(); }
        v.truncate(n as usize);
        v
    }
}
/// Os atalhos da pasta de fixados: (nome, conteudo). Sem ordem, e sem os apps da loja.
fn folder() -> Vec<(String, Vec<u8>)> {
    let Some(d) = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")) else { return Vec::new() };
    let mut v: Vec<_> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), fs::read(&p).ok()?))).collect();
    v.sort();
    v
}
fn load(b: &[u8]) -> Option<Link> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistStream>().ok()?.Load(&SHCreateMemStream(Some(b))?).ok()?;
        let text = |v: &[u16]| String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(v.len())]);
        let (mut p, mut a) = ([0u16; MAX_PATH as usize], [0u16; 1024]);
        let _ = l.GetPath(&mut p, std::ptr::null_mut(), 0);
        let _ = l.GetArguments(&mut a);
        let id = || -> windows::core::Result<String> {
            let v = l.cast::<IPropertyStore>()?.GetValue(&APP_ID)?;
            let s = PropVariantToStringAlloc(&v)?;
            let t = s.to_string().unwrap_or_default();
            CoTaskMemFree(Some(s.0 as _));
            Ok(t)
        };
        // Os apps da loja nao tem caminho nem trazem a identidade no atalho: quem a sabe e o item para onde ele aponta.
        let item = || -> windows::core::Result<String> {
            let list = l.GetIDList()?;
            let s = SHCreateItemFromIDList::<IShellItem2>(list).and_then(|i| i.GetString(&APP_ID));
            CoTaskMemFree(Some(list as _));
            let s = s?;
            let t = s.to_string().unwrap_or_default();
            CoTaskMemFree(Some(s.0 as _));
            Ok(t)
        };
        let (path, mut id) = (text(&p), id().unwrap_or_default());
        if path.is_empty() && id.is_empty() { id = item().unwrap_or_default(); }
        Some(Link { path, args: text(&a).trim().into(), id })
    }
}

/// Na lista do Windows, quase todo item e um atalho para outro atalho, o que tem o programa: (nome, conteudo, atalho). None: ele nao existe mais.
fn follow(b: &[u8]) -> Option<(String, Vec<u8>, Link)> { chase(b, load, |p| fs::read(p).ok()) }
fn chase(b: &[u8], load: impl Fn(&[u8]) -> Option<Link>, file: impl Fn(&str) -> Option<Vec<u8>>) -> Option<(String, Vec<u8>, Link)> {
    let (mut l, mut b, mut name) = (load(b)?, b.to_vec(), String::new());
    for _ in 0..3 {
        if !is_link(&l.path) { break; }
        (name, b) = (Path::new(&l.path).file_stem()?.to_string_lossy().into_owned(), file(&l.path)?);
        l = load(&b)?;
    }
    if name.is_empty() { name = Path::new(&l.path).file_stem().map_or("app".into(), |s| s.to_string_lossy().into_owned()); }
    Some((name, b, l))
}
/// O que fixar para um atalho.
#[derive(PartialEq, Debug)]
enum Pin { /** um programa ou um app da loja */ Target(String), /** com opcoes, o proprio atalho: sem elas abriria outra coisa */ Keep, None }
fn pin(l: &Link, explorer: &str, real: impl Fn(&str) -> bool) -> Pin {
    // A identidade de um app da loja leva a familia e o app, separados por "!".
    if l.id.contains('!') { return Pin::Target(format!(r"shell:AppsFolder\{}", l.id)); }
    // O Explorador e fixado como uma pasta, sem programa.
    if l.path.is_empty() && l.id.eq_ignore_ascii_case("Microsoft.Windows.Explorer") { return Pin::Target(explorer.into()); }
    if !l.path.to_lowercase().ends_with(".exe") || !real(&l.path) { return Pin::None; }
    if l.args.is_empty() { Pin::Target(l.path.clone()) } else { Pin::Keep }
}
fn safe(n: &str) -> String { n.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect() }

/// Le os fixados do Windows. Os atalhos com opcoes ganham uma copia nos dados do programa: a do Windows some se a pessoa desafixar la.
pub fn read(p: &Paths) -> Vec<String> {
    let raw = listed();
    let mut all: Vec<(String, Vec<u8>, Link)> = split(&raw).into_iter().filter_map(follow).collect();
    if all.iter().all(|x| x.2 == Link::default()) { all = folder().into_iter().filter_map(|(n, b)| { let (_, b, l) = follow(&b)?; Some((n, b, l)) }).collect(); }
    let explorer = std::env::var("WINDIR").unwrap_or(r"C:\Windows".into()) + r"\explorer.exe";
    let mut out: Vec<String> = Vec::new();
    for (name, b, l) in all {
        let t = match pin(&l, &explorer, |f| Path::new(f).is_file()) {
            Pin::Target(t) => t,
            Pin::None => continue,
            Pin::Keep => {
                let f = p.data.join("fixados").join(format!("{}.lnk", safe(&name)));
                if out.iter().any(|o| Path::new(o) == f) || crate::apply::atomic_bytes(&f, &b).is_err() { continue; }
                f.to_string_lossy().into_owned()
            }
        };
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&t)) { out.push(t); }
    }
    out
}

/// O programa por tras de um atalho fixado. Ha instaladores que fixam um "Update.exe" que so chama o programa de verdade, em uma pasta que muda a cada versao.
#[derive(Clone, PartialEq, Debug)]
pub struct Home { dir: String, exe: String }
fn home(l: &Link) -> Option<Home> {
    let (dir, own) = l.path.rsplit_once('\\')?;
    let mut words = l.args.split([' ', '=']).skip_while(|w| !w.eq_ignore_ascii_case("--processStart")).skip(1);
    Some(Home { dir: format!("{}\\", dir.to_lowercase()), exe: words.next().unwrap_or(own).trim_matches('"').to_lowercase() })
}
impl Home {
    pub fn of(pin: &str) -> Option<Home> { if !is_link(pin) { return None; } home(&load(&fs::read(pin).ok()?)?) }
    /// O programa, como se estivesse na pasta do atalho.
    pub fn exe(&self) -> String { format!("{}{}", self.dir, self.exe) }
    /// O programa aberto e o deste atalho?
    pub fn owns(&self, target: &str) -> bool { let t = target.to_lowercase(); t.starts_with(&self.dir) && t.rsplit('\\').next() == Some(&self.exe) }
}
pub fn is_link(t: &str) -> bool { t.len() > 4 && t.to_lowercase().ends_with(".lnk") }

/// Le em outra linha: um atalho pode apontar para um disco que demora.
pub fn start(p: &Paths) -> std::sync::mpsc::Receiver<Vec<String>> {
    let ((tx, rx), p) = (std::sync::mpsc::channel(), p.clone());
    std::thread::spawn(move || { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); } let _ = tx.send(read(&p)); });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::HSTRING;
    fn link(path: &str, args: &str, id: &str) -> Link { Link { path: path.into(), args: args.into(), id: id.into() } }
    fn made(path: &str, args: &str) -> Vec<u8> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            l.SetPath(&HSTRING::from(path)).unwrap();
            l.SetArguments(&HSTRING::from(args)).unwrap();
            let s = SHCreateMemStream(None).unwrap();
            l.cast::<IPersistStream>().unwrap().Save(&s, true).unwrap();
            let mut n = 0;
            s.Seek(0, STREAM_SEEK_END, Some(&mut n)).unwrap();
            s.Seek(0, STREAM_SEEK_SET, None).unwrap();
            let mut v = vec![0u8; n as usize];
            s.Read(v.as_mut_ptr() as _, n as u32, None).unwrap();
            v
        }
    }
    #[test]
    fn a_lista_para_no_trecho_estranho() {
        let (a, b) = (made(r"C:\windows\system32\notepad.exe", ""), made(r"C:\windows\explorer.exe", "--x 1"));
        let mut raw = Vec::new();
        for x in [&a, &b] { raw.extend((x.len() as u32).to_le_bytes()); raw.extend(x); }
        assert_eq!(split(&raw), [&a[..], &b[..]]);
        assert_eq!(load(&b).unwrap().args, "--x 1");
        assert!(load(&a).unwrap().path.to_lowercase().ends_with("notepad.exe"));
        raw.extend([9, 0, 0, 0, 1, 2]);
        assert_eq!(split(&raw).len(), 2, "cortada no fim");
        assert!(split(&[]).is_empty() && split(&[0xFF; 40]).is_empty() && split(&[0; 40]).is_empty());
    }
    #[test]
    fn o_atalho_de_um_atalho() {
        let load = |b: &[u8]| Some(match b { b"fora" => link(r"C:\f\Meu App.lnk", "", ""), b"dentro" => link(r"C:\a\b.exe", "--x 1", ""), b"volta" => link(r"C:\f\volta.lnk", "", ""), _ => link(r"C:\f\sumiu.lnk", "", "") });
        let file = |p: &str| match p { r"C:\f\Meu App.lnk" => Some(b"dentro".to_vec()), r"C:\f\volta.lnk" => Some(b"volta".to_vec()), _ => None };
        assert_eq!(chase(b"fora", load, file).unwrap(), ("Meu App".into(), b"dentro".to_vec(), link(r"C:\a\b.exe", "--x 1", "")));
        assert_eq!(chase(b"dentro", load, file).unwrap().0, "b", "direto no programa");
        assert!(chase(b"outro", load, file).is_none(), "o apontado nao existe mais");
        assert!(is_link(&chase(b"volta", load, file).unwrap().2.path), "um atalho para ele mesmo nao prende");
    }
    #[test]
    fn o_que_cada_atalho_vira() {
        let go = |l: &Link| pin(l, r"C:\Windows\explorer.exe", |f| !f.contains("sumiu"));
        assert_eq!(go(&link("", "", "Loja.App_123!App")), Pin::Target(r"shell:AppsFolder\Loja.App_123!App".into()));
        assert_eq!(go(&link("", "", "Microsoft.Windows.Explorer")), Pin::Target(r"C:\Windows\explorer.exe".into()));
        assert_eq!(go(&link(r"C:\a\b.EXE", "", "b")), Pin::Target(r"C:\a\b.EXE".into()));
        assert_eq!(go(&link(r"C:\a\b.exe", "--perfil 2", "")), Pin::Keep);
        assert_eq!(go(&link(r"C:\sumiu\b.exe", "", "")), Pin::None);
        assert_eq!((go(&link(r"C:\a\nota.txt", "", "")), go(&link("", "", ""))), (Pin::None, Pin::None));
        assert_eq!(safe("a:b/c"), "a_b_c");
    }
    #[test]
    fn o_app_aberto_cai_no_proprio_atalho() {
        let h = home(&link(r"C:\L\Discord\Update.exe", "--processStart Discord.exe", "")).unwrap();
        assert!(h.owns(r"C:\L\Discord\app-1.0.9\Discord.exe") && !h.owns(r"C:\L\Discord\Update.exe") && !h.owns(r"C:\L\Outro\Discord.exe"));
        assert_eq!(home(&link(r"C:\L\x\Update.exe", r#"--processStart="X.exe" --a"#, "")).unwrap().exe, "x.exe");
        let h = home(&link(r"C:\a\b.exe", "--perfil 2", "")).unwrap();
        assert!(h.owns(r"C:\a\B.exe") && !h.owns(r"C:\a\c.exe"), "sem --processStart, o proprio programa");
    }
    /// O PC de verdade: so le. Com GLASS_TOTAL_TEXTOS, mostra a contagem.
    #[test]
    fn le_os_do_pc() {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        let d = std::env::temp_dir().join(format!("glass-total-fixados-{}", std::process::id()));
        let v = read(&Paths { winrust: d.join("w"), data: d.clone(), terminals: vec![], sandbox: true });
        if std::env::var_os("GLASS_TOTAL_TEXTOS").is_some() { println!("na lista do Windows: {}, na pasta: {}, trazidos: {}, com copia: {}", split(&listed()).len(), folder().len(), v.len(), v.iter().filter(|t| is_link(t)).count()); }
        let alive = split(&listed()).into_iter().filter_map(load).any(|l| l.id.contains('!') || Path::new(&l.path).is_file());
        assert!(!alive || !v.is_empty(), "ha fixados no Windows, e nenhum veio");
        assert!(v.iter().filter(|t| is_link(t)).all(|t| Path::new(t).is_file()));
        let _ = fs::remove_dir_all(&d);
    }
}
