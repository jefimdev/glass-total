//! Um download que terminou na pasta Downloads. Os navegadores baixam com um nome provisorio e o trocam no fim: e essa troca que conta.
//! So o nome e o tamanho, so na memoria deste PC.
use crate::dados::Info;
use std::{path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex, Weak}, time::Duration};
use windows::{core::{Result, HSTRING}, Win32::{Foundation::*, Storage::FileSystem::*, System::{Com::CoTaskMemFree, Threading::{CreateEventW, ResetEvent, WaitForSingleObject}, IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED}}, UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT}}};

/// `n`: conta os downloads, para notar um novo.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct File { pub n: u64, pub name: String, pub path: String, pub size: u64 }

/// O nome provisorio dos navegadores e gerenciadores.
fn temp(name: &str) -> bool { let n = name.to_lowercase(); [".crdownload", ".part", ".partial", ".opdownload", ".download", ".tmp", ".!ut", ".!qb", ".aria2"].iter().any(|e| n.ends_with(e)) }
/// As mudancas de nome de uma leva de avisos do Windows; `old` guarda o nome antigo entre uma leva e outra.
fn done(list: &[(u32, String)], old: &mut Option<String>) -> Vec<String> {
    let mut out = Vec::new();
    for (what, name) in list {
        if *what == FILE_ACTION_RENAMED_OLD_NAME.0 { *old = Some(name.clone()); }
        else if *what == FILE_ACTION_RENAMED_NEW_NAME.0 { if old.take().is_some_and(|o| temp(&o)) && !temp(name) { out.push(name.clone()); } }
    }
    out
}
/// Os registros que o Windows entrega: onde comeca o proximo, o que houve, o tamanho do nome e o nome.
fn parse(b: &[u8]) -> Vec<(u32, String)> {
    let (mut v, mut at) = (Vec::new(), 0usize);
    let n = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    while let (Some(next), Some(what), Some(len)) = (n(at), n(at + 4), n(at + 8)) {
        let Some(name) = b.get(at + 12..at + 12 + len as usize) else { break };
        v.push((what, String::from_utf16_lossy(&name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())));
        if next == 0 { break; }
        at += next as usize;
    }
    v
}
/// 340 MB, 1,2 GB.
pub fn size(n: u64) -> String {
    let v = n as f64;
    let s = if v >= 1e9 { format!("{:.1} GB", v / 1e9) } else if v >= 1e6 { format!("{:.0} MB", v / 1e6) } else { format!("{:.0} KB", (v / 1e3).ceil()) };
    if crate::idioma::en() { s } else { s.replace('.', ",") }
}
fn folder() -> Option<PathBuf> { unsafe { let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s.map(Into::into) } }

/// Termina sozinha quando o `Info` some.
pub fn start(info: Weak<Mutex<Info>>, on: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let alive = || on.load(Relaxed) && info.strong_count() > 0;
        loop {
            std::thread::sleep(Duration::from_millis(700));
            if info.strong_count() == 0 { return; }
            if !on.load(Relaxed) { continue; }
            if let Some(f) = folder() { let _ = unsafe { watch(&f, &alive, &|name| tell(&info, &f, name)) }; }
            // Sem a pasta (um disco fora do lugar), tenta de novo mais tarde.
            for _ in 0..40 { if alive() { std::thread::sleep(Duration::from_millis(250)); } }
        }
    });
}
fn tell(info: &Weak<Mutex<Info>>, dir: &Path, name: String) {
    let path = dir.join(&name);
    let (Ok(m), Some(i)) = (std::fs::metadata(&path), info.upgrade()) else { return };
    if !m.is_file() { return; }
    let mut g = i.lock().unwrap();
    let n = g.file.as_ref().map_or(1, |f| f.n + 1);
    g.file = Some(Arc::new(File { n, name, path: path.to_string_lossy().into(), size: m.len() }));
    g.ver += 1;
}
unsafe fn watch(dir: &Path, alive: &dyn Fn() -> bool, tell: &dyn Fn(String)) -> Result<()> {
    let h = CreateFileW(&HSTRING::from(dir), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED, None)?;
    let r = (|| -> Result<()> {
        let e = CreateEventW(None, true, false, None)?;
        // De 4 em 4 bytes, como o Windows pede.
        let (mut buf, mut old) = (vec![0u32; 4096], None);
        let r = loop {
            let _ = ResetEvent(e);
            let mut o = OVERLAPPED { hEvent: e, ..Default::default() };
            if let Err(x) = ReadDirectoryChangesW(h, buf.as_mut_ptr() as _, 16384, false, FILE_NOTIFY_CHANGE_FILE_NAME, None, Some(&mut o), None) { break Err(x); }
            let mut go = true;
            while WaitForSingleObject(e, 500) != WAIT_OBJECT_0 { if !alive() { go = false; let _ = CancelIoEx(h, Some(&o)); break; } }
            // Espera sempre: ate aqui o Windows ainda pode escrever em `buf` e em `o`.
            let mut n = 0;
            let got = GetOverlappedResult(h, &o, &mut n, true);
            if !go { break Ok(()); }
            if let Err(x) = got { break Err(x); }
            for name in done(&parse(std::slice::from_raw_parts(buf.as_ptr() as *const u8, (n as usize).min(16384))), &mut old) { tell(name); }
        };
        let _ = CloseHandle(e);
        r
    })();
    let _ = CloseHandle(h);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn so_conta_o_que_terminou() {
        let (old, new) = (FILE_ACTION_RENAMED_OLD_NAME.0, FILE_ACTION_RENAMED_NEW_NAME.0);
        let r = |a: &str, b: &str| vec![(old, a.to_string()), (new, b.to_string())];
        let mut o = None;
        assert_eq!(done(&r("Unconfirmed 12.crdownload", "jogo.zip"), &mut o), vec!["jogo.zip"]);
        assert_eq!(done(&r("jogo.ab12.zip.part", "jogo.zip"), &mut o), vec!["jogo.zip"]);
        assert!(done(&r("Unconfirmed 12.crdownload", "jogo.zip.crdownload"), &mut o).is_empty(), "ainda baixando");
        assert!(done(&r("foto.png", "ferias.png"), &mut o).is_empty(), "a pessoa mudou o nome");
        assert!(done(&[(FILE_ACTION_ADDED.0, "a.zip".into())], &mut o).is_empty());
        // O nome antigo em uma leva e o novo na seguinte.
        assert!(done(&[(old, "a.crdownload".into())], &mut o).is_empty());
        assert_eq!(done(&[(new, "a.pdf".into())], &mut o), vec!["a.pdf"]);
    }
    #[test]
    fn nota_um_download_de_verdade() {
        let dir = std::env::temp_dir().join(format!("glass-baixados-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (on, seen) = (Arc::new(AtomicBool::new(true)), Arc::new(Mutex::new(Vec::new())));
        let (d, o, s) = (dir.clone(), on.clone(), seen.clone());
        let t = std::thread::spawn(move || unsafe { watch(&d, &|| o.load(Relaxed), &|n| s.lock().unwrap().push(n)) });
        std::thread::sleep(Duration::from_millis(400));
        std::fs::write(dir.join("x.crdownload"), b"oi").unwrap();
        std::fs::rename(dir.join("x.crdownload"), dir.join("ação.txt")).unwrap();
        for _ in 0..40 { if !seen.lock().unwrap().is_empty() { break; } std::thread::sleep(Duration::from_millis(100)); }
        on.store(false, Relaxed);
        t.join().unwrap().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(*seen.lock().unwrap(), vec!["ação.txt"]);
    }
    #[test]
    fn tamanhos() { assert_eq!((size(340_000_000).as_str(), size(1).as_str()), ("340 MB", "1 KB")); }
}
