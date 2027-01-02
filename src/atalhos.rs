//! O que cada app oferece no cartao do botao direito: a lista que ele mesmo entrega ao Windows, os atalhos da pessoa e as funcoes de alguns apps.
//! Nada e enviado daqui: um link so abre o programa no lugar certo.
use crate::config::Own;
use std::{fs, path::PathBuf};
use windows::{core::{w, Interface, GUID, HSTRING, PCWSTR}, Win32::{System::Com::{StructuredStorage::PropVariantToStringAlloc, *}, UI::{Shell::{PropertiesSystem::{IPropertyStore, PROPERTYKEY}, *}, WindowsAndMessaging::SW_SHOWNORMAL}}};

/// Uma linha da lista que o app entrega.
#[derive(Clone, PartialEq, Debug, Default, Hash)]
pub struct Task { pub title: String, pub path: String, pub args: String, pub dir: String }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Kind { WhatsApp, Discord, Spotify, #[default] Other }

/// O nome do app, que continua o mesmo quando a versao (e a pasta dela) muda.
pub fn slug(target: &str) -> String {
    let t = target.to_lowercase();
    let file = t.rsplit('\\').next().unwrap_or(&t);
    if t.starts_with("shell:") { return file.split(['_', '!']).next().unwrap_or(file).into(); }
    file.trim_end_matches(".lnk").trim_end_matches(".exe").into()
}
pub fn kind(target: &str) -> Kind {
    let s = slug(target);
    if s.contains("whatsapp") { Kind::WhatsApp } else if s == "discord" { Kind::Discord } else if s == "spotify" || s.ends_with(".spotifymusic") { Kind::Spotify } else { Kind::Other }
}
/// So os numeros, com o codigo do pais. None: curto ou comprido demais para um telefone.
pub fn phone(s: &str) -> Option<String> {
    let n: String = s.chars().filter(char::is_ascii_digit).collect();
    (10..=15).contains(&n.len()).then_some(n)
}
fn coded(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
/// Abre a conversa com o texto ja escrito. Quem envia e a pessoa, no WhatsApp. Sem telefone, ele pergunta para quem e.
pub fn chat(to: Option<&str>, text: &str) -> Option<String> {
    let text = Some(text.trim()).filter(|t| !t.is_empty()).map(|t| format!("text={}", coded(t)));
    Some(match (to, text) {
        (Some(to), text) => format!("whatsapp://send?phone={}{}", phone(to)?, text.map(|t| format!("&{t}")).unwrap_or_default()),
        (None, Some(t)) => format!("whatsapp://send?{t}"),
        (None, None) => "whatsapp://".into(),
    })
}
pub const DIRECT: &str = "discord://-/channels/@me";
/// O que o atalho da pessoa abre. Um link de canal do Discord abre no programa, e nao no navegador.
pub fn address(k: Kind, to: &str) -> Option<String> {
    let to = to.trim();
    if to.is_empty() { return None; }
    if k == Kind::WhatsApp { return chat(Some(to), ""); }
    let rest = ["https://discord.com/channels/", "https://canary.discord.com/channels/", "https://ptb.discord.com/channels/"].iter().find_map(|x| to.strip_prefix(x));
    Some(match rest { Some(r) if k == Kind::Discord => format!("discord://-/channels/{r}"), _ => to.into() })
}
/// Serve para guardar?
pub fn valid(k: Kind, o: &Own) -> bool { !o.name.trim().is_empty() && address(k, &o.to).is_some() }

pub fn run(t: &Task) {
    let (path, args, dir) = (HSTRING::from(&t.path), HSTRING::from(&t.args), HSTRING::from(&t.dir));
    unsafe { ShellExecuteW(None, w!("open"), &path, &args, if t.dir.is_empty() { PCWSTR::null() } else { PCWSTR(dir.as_ptr()) }, SW_SHOWNORMAL); }
}

/// O nome do arquivo da lista sai da identidade do app.
fn crc(id: &str) -> u64 {
    id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes).fold(u64::MAX, |c, b| (0..8).fold(c ^ b as u64, |c, _| if c & 1 == 1 { c >> 1 ^ 0x92C6_4265_D321_39A4 } else { c >> 1 }))
}
const LINK: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
const END: u32 = 0xBABF_FBAB;
/// As linhas do arquivo: primeiro as tarefas, depois os itens do app. O formato nao e documentado: no primeiro trecho estranho, para com o que ja leu.
/// `load` devolve a linha (None: um separador) e quantos bytes ela ocupa.
fn parse(b: &[u8], load: impl Fn(&[u8]) -> Option<(Option<Task>, usize)>) -> Vec<Task> {
    let (mut tasks, mut items) = (Vec::new(), Vec::new());
    let _ = (|| -> Option<()> {
        let u32_at = |at: &mut usize| -> Option<u32> { let v = b.get(*at..*at + 4)?; *at += 4; Some(u32::from_le_bytes(v.try_into().ok()?)) };
        let mut at = 4;
        let groups = u32_at(&mut at)?;
        at += 4;
        for _ in 0..groups.min(64) {
            let what = u32_at(&mut at)?;
            let count = match what {
                0 => { let n = u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize; at += 2 + n * 2; u32_at(&mut at)? }
                // Os recentes e os mais usados: so a marca, sem itens.
                1 => { at += 4; 0 }
                2 => u32_at(&mut at)?,
                _ => return None,
            };
            for _ in 0..count.min(200) {
                if b.get(at..at + 16)? != LINK { return None; }
                at += 16;
                let (t, n) = load(&b[at..])?;
                if n == 0 { return None; }
                at += n;
                if let Some(t) = t { if what == 2 { &mut tasks } else { &mut items }.push(t); }
            }
            if u32_at(&mut at)? != END { return None; }
        }
        Some(())
    })();
    tasks.append(&mut items);
    tasks
}
fn load(b: &[u8]) -> Option<(Option<Task>, usize)> {
    const TITLE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xF29F85E0_4FF9_1068_AB91_08002B27B3D9), pid: 2 };
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let s = SHCreateMemStream(Some(b))?;
        l.cast::<IPersistStream>().ok()?.Load(&s).ok()?;
        let mut n = 0;
        s.Seek(0, STREAM_SEEK_CUR, Some(&mut n)).ok()?;
        let text = |v: &[u16]| String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(v.len())]);
        let (mut p, mut a, mut d) = ([0u16; 1024], [0u16; 2048], [0u16; 1024]);
        let _ = l.GetPath(&mut p, std::ptr::null_mut(), 0);
        let _ = l.GetArguments(&mut a);
        let _ = l.GetWorkingDirectory(&mut d);
        let title = || -> windows::core::Result<String> {
            let s = PropVariantToStringAlloc(&l.cast::<IPropertyStore>()?.GetValue(&TITLE)?)?;
            let t = s.to_string().unwrap_or_default();
            // O nome pode estar dentro do programa, no idioma do Windows.
            let mut out = [0u16; 512];
            let t = if t.starts_with('@') && SHLoadIndirectString(PCWSTR(s.0), &mut out, None).is_ok() { text(&out) } else { t };
            CoTaskMemFree(Some(s.0 as _));
            Ok(t)
        };
        let t = Task { title: title().unwrap_or_default().trim().into(), path: text(&p), args: text(&a), dir: text(&d) };
        // Um separador nao tem nome nem programa.
        Some(((!t.title.is_empty() && !t.title.starts_with('@') && !t.path.is_empty()).then_some(t), n as usize))
    }
}
/// O mesmo programa, mesmo que outra versao dele esteja na pasta ao lado.
fn same(path: &str, exe: &str) -> bool {
    let (a, b) = (path.to_lowercase(), exe.to_lowercase());
    let cut = |s: &str| s.rsplit_once('\\').map(|(d, f)| (d.to_string(), f.to_string()));
    let (Some((da, fa)), Some((db, fb))) = (cut(&a), cut(&b)) else { return false };
    let up = |d: &str| d.rsplit_once('\\').map(|x| x.0.to_string()).unwrap_or_default();
    fa == fb && (da == db || up(&da) == up(&db) || up(&da) == db || da == up(&db))
}
/// A lista do app. `ids`: as identidades que ele pode ter; `exe`: o programa, para quando nenhuma delas tem lista.
fn read(ids: &[String], exe: &str) -> Vec<Task> {
    let Some(d) = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Recent\CustomDestinations")) else { return Vec::new() };
    for id in ids {
        if let Ok(b) = fs::read(d.join(format!("{:x}.customDestinations-ms", crc(id)))) { let v = parse(&b, load); if !v.is_empty() { return v; } }
    }
    if !exe.to_lowercase().ends_with(".exe") { return Vec::new(); }
    let mut all: Vec<_> = fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| { let m = e.metadata().ok()?; (m.len() > 24 && m.len() < 1 << 20).then_some((m.modified().ok()?, e.path())) }).collect();
    // A mais nova vale: um app reinstalado deixa a antiga para tras.
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().take(150).filter_map(|f| fs::read(f.1).ok()).map(|b| parse(&b, load)).find(|v| !v.is_empty() && v.iter().all(|t| same(&t.path, exe))).unwrap_or_default()
}
/// Le em outra linha: sao muitos arquivos pequenos.
pub fn start(ids: Vec<String>, exe: String) -> std::sync::mpsc::Receiver<Vec<Task>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); } let _ = tx.send(read(&ids, &exe)); });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn o_arquivo_de_cada_app() {
        assert_eq!((crc("Chrome"), crc("Microsoft.Windows.Explorer")), (0x5d69_6d52_1de2_38c3, 0xf01b_4d95_cf55_d32a));
    }
    #[test]
    fn a_mensagem_abre_escrita_e_nada_escapa_do_texto() {
        assert_eq!(chat(Some("+55 (11) 91234-5678"), " Olá & até já? ").unwrap(), "whatsapp://send?phone=5511912345678&text=Ol%C3%A1%20%26%20at%C3%A9%20j%C3%A1%3F");
        assert_eq!(chat(Some("5511912345678"), "  ").unwrap(), "whatsapp://send?phone=5511912345678");
        assert_eq!((chat(None, "oi tudo").unwrap(), chat(None, " ").unwrap()), ("whatsapp://send?text=oi%20tudo".into(), "whatsapp://".into()));
        assert!(["1234", "", "1234567890123456"].iter().all(|n| chat(Some(n), "oi").is_none()));
    }
    #[test]
    fn cada_app_e_reconhecido() {
        assert_eq!(kind(r"shell:AppsFolder\5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"), Kind::WhatsApp);
        assert_eq!((kind(r"C:\L\Discord\app-1.0.9\Discord.exe"), kind(r"C:\f\Discord.lnk")), (Kind::Discord, Kind::Discord));
        assert_eq!((kind(r"C:\R\Spotify\Spotify.exe"), kind(r"shell:AppsFolder\SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify")), (Kind::Spotify, Kind::Spotify));
        assert_eq!((kind(r"C:\a\b.exe"), slug(r"C:\a\B.exe"), slug(r"shell:AppsFolder\Loja.App_1!App")), (Kind::Other, "b".into(), "loja.app".into()));
        assert_eq!(address(Kind::Discord, " https://discord.com/channels/1/2 ").unwrap(), "discord://-/channels/1/2");
        assert_eq!(address(Kind::Other, "https://discord.com/channels/1/2").unwrap(), "https://discord.com/channels/1/2");
        assert!(address(Kind::Other, "  ").is_none() && !valid(Kind::Other, &Own { name: " ".into(), to: "x".into() }));
    }
    #[test]
    fn o_programa_e_o_mesmo_em_outra_versao() {
        assert!(same(r"C:\P\Steam\steam.exe", r"c:\p\steam\Steam.exe") && same(r"C:\O\1.0\opera.exe", r"C:\O\1.1\opera.exe") && same(r"C:\O\opera.exe", r"C:\O\1.1\opera.exe"));
        assert!(!same(r"C:\P\a.exe", r"C:\P\b.exe") && !same(r"C:\A\x\app.exe", r"C:\B\y\app.exe"));
    }
    /// Um arquivo de mentira: cada linha e um byte com o nome; 0 e um separador.
    fn file(groups: &[(u32, &str)]) -> Vec<u8> {
        let mut b: Vec<u8> = [2u32, groups.len() as u32, 0].iter().flat_map(|x| x.to_le_bytes()).collect();
        for (what, names) in groups {
            b.extend(what.to_le_bytes());
            if *what == 0 { b.extend(2u16.to_le_bytes()); b.extend([b'o', 0, b'i', 0]); }
            b.extend(if *what == 1 { 1 } else { names.len() as u32 }.to_le_bytes());
            if *what != 1 { for n in names.bytes() { b.extend(LINK); b.push(n); } }
            b.extend(END.to_le_bytes());
        }
        b
    }
    #[test]
    fn as_tarefas_vem_antes_e_o_estranho_nao_derruba() {
        let load = |b: &[u8]| { let c = *b.first()?; Some(((c != b'0').then(|| Task { title: (c as char).to_string(), ..Default::default() }), 1)) };
        let names = |b: &[u8]| parse(b, load).into_iter().map(|t| t.title).collect::<String>();
        let b = file(&[(0, "xy"), (1, ""), (2, "a0b")]);
        assert_eq!(names(&b), "abxy");
        for n in 0..b.len() { names(&b[..n]); }
        assert_eq!(names(&file(&[(2, "ab"), (9, "c")])), "ab", "para no que nao conhece");
        assert!(names(&[]).is_empty() && names(&[0xFF; 90]).is_empty());
    }
    #[test]
    fn um_atalho_de_verdade_e_lido_ate_o_fim_dele() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            l.SetPath(w!(r"C:\windows\system32\notepad.exe")).unwrap();
            l.SetArguments(w!("--nova")).unwrap();
            let s = SHCreateMemStream(None).unwrap();
            l.cast::<IPersistStream>().unwrap().Save(&s, true).unwrap();
            let mut n = 0;
            s.Seek(0, STREAM_SEEK_END, Some(&mut n)).unwrap();
            s.Seek(0, STREAM_SEEK_SET, None).unwrap();
            let mut v = vec![0u8; n as usize];
            s.Read(v.as_mut_ptr() as _, n as u32, None).unwrap();
            v.extend([7; 30]);
            assert_eq!(load(&v).unwrap(), (None, n as usize), "sem nome nao aparece, mas o proximo comeca no lugar certo");
        }
    }
    /// Le as listas deste PC: `cargo test listas_deste_pc -- --ignored --nocapture`. Mostra so quantas linhas ha.
    #[test]
    #[ignore]
    fn listas_deste_pc() {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        let d = PathBuf::from(std::env::var_os("APPDATA").unwrap()).join(r"Microsoft\Windows\Recent\CustomDestinations");
        for f in fs::read_dir(d).unwrap().flatten() { let v = parse(&fs::read(f.path()).unwrap(), load); println!("{:?} {} linhas de {:?}", f.file_name(), v.len(), v.first().map(|t| slug(&t.path))); }
    }
}
