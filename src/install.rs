//! Instala o mod no WinRust: copia este exe e o arquivo com os comandos da busca (Alt+Espaco).
use crate::{apply::{self, Paths, Res}, casa, idioma::{en, english, tr, with}, motor};
use std::{fs, path::{Path, PathBuf}};

const MOD: &str = include_str!("../mod/glass-total.txt");

fn exe_dir() -> Res<PathBuf> { if casa::SOLO { return casa::dir(); } std::env::var_os("LOCALAPPDATA").map(|v| PathBuf::from(v).join(r"WinRust\glass-total")).ok_or(with("variável {} ausente", "LOCALAPPDATA")) }
/// Onde fica o programa instalado.
pub fn home(p: &Paths) -> Res<PathBuf> { Ok(if p.sandbox { p.data.with_file_name("app") } else { exe_dir()? }.join(casa::EXE)) }
/// Ao lado da pasta de dados do mod.
fn mod_file(p: &Paths) -> PathBuf { p.data.with_file_name("mods").join("glass-total.txt") }
/// O arquivo do mod com os nomes da busca no idioma pedido. O que cada comando executa nao muda.
fn commands(en: bool) -> String {
    crate::idioma::brand(MOD).lines().map(|l| match l.strip_prefix("command ").and_then(|c| c.strip_prefix(casa::NAME)).and_then(|c| c.strip_prefix(": ")).and_then(|c| c.split_once(" = ")) {
        Some((name, run)) if en => format!("command {}: {} = {run}\n", casa::NAME, english(name)),
        _ => format!("{l}\n"),
    }).collect()
}
/// Os nomes da busca acompanham o idioma. O WinRust rele o arquivo ao abrir a busca.
/// So troca o que o proprio mod gravou: um arquivo mexido a mao, ou que nao existe, fica como esta.
pub fn sync(p: &Paths) -> Res<()> {
    if casa::SOLO { return Ok(()); }
    let (f, want) = (mod_file(p), commands(en()));
    let Ok(now) = fs::read_to_string(&f) else { return Ok(()) };
    let now = now.replace('\r', "");
    if now == want || now != commands(!en()) { return Ok(()); }
    fs::write(&f, want).map_err(|e| err(&f, e))
}
/// O arquivo da busca do WinRust e o que esta versao gravou: a proxima pode trocar.
pub fn untouched(p: &Paths) -> bool { !casa::SOLO && fs::read_to_string(mod_file(p)).is_ok_and(|t| { let t = t.replace('\r', ""); t == commands(false) || t == commands(true) }) }
/// Depois de uma troca de versao: o que o Windows e a busca do WinRust sabem do programa. As escolhas da pessoa (abrir no login, por exemplo) ficam.
pub fn finish(p: &Paths, search: bool) {
    if casa::SOLO { if !p.sandbox { casa::versioned(); } } else if search { let _ = fs::write(mod_file(p), commands(en())); }
}
fn err(p: &Path, e: std::io::Error) -> String { format!("{}: {e}", p.display()) }

/// O motor avisa que saiu um pouco antes de o Windows soltar o exe: insiste um pouco. Com o painel aberto,
/// o exe antigo so muda de nome (o Windows deixa) e some na proxima instalacao.
fn swap(from: &Path, to: &Path) -> std::io::Result<()> {
    // Um arquivo baixado "somente leitura" passaria a marca para o instalado, e a proxima troca seria negada.
    unlock(to);
    let r = swap_in(from, to);
    unlock(to);
    r
}
fn unlock(f: &Path) {
    if let Ok(m) = fs::metadata(f) { let mut p = m.permissions(); if p.readonly() { p.set_readonly(false); let _ = fs::set_permissions(f, p); } }
}
fn swap_in(from: &Path, to: &Path) -> std::io::Result<()> {
    let start = std::time::Instant::now();
    let old = |n: u32| to.with_extension(format!("velho{n}"));
    for n in 0..9 { let _ = fs::remove_file(old(n)); }
    loop {
        match fs::copy(from, to) {
            Ok(_) => return Ok(()),
            Err(e) if e.raw_os_error() != Some(32) => return Err(e),
            Err(e) if start.elapsed().as_secs() >= 3 => {
                let Some(aside) = (0..9).map(old).find(|o| !o.exists()) else { return Err(e) };
                fs::rename(to, &aside)?;
                return match fs::copy(from, to) { Ok(_) => Ok(()), Err(e) => { let _ = fs::remove_file(to); let _ = fs::rename(&aside, to); Err(e) } };
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
}

/// Troca o exe instalado, mesmo aberto. O novo vai inteiro para o disco antes: uma queda de luz deixa o antigo ou o novo, nunca um pedaco.
pub fn replace(new: &[u8], to: &Path) -> Res<()> {
    use std::io::Write;
    let e = |x| err(to, x);
    let old = |n: u32| to.with_extension(format!("velho{n}"));
    for n in 0..9 { let _ = fs::remove_file(old(n)); }
    let tmp = to.with_extension("novo");
    fs::File::create(&tmp).and_then(|mut f| { f.write_all(new)?; f.sync_all() }).map_err(e)?;
    let aside = (0..9).map(old).find(|o| !o.exists()).ok_or_else(|| with("{} (feche o painel antes)", &to.display().to_string()))?;
    // Um antivirus pode segurar o arquivo por um instante.
    let calm = |a: &Path, b: &Path| { for _ in 0..30 { if fs::rename(a, b).is_ok() { return Ok(()); } std::thread::sleep(std::time::Duration::from_millis(100)); } fs::rename(a, b) };
    unlock(to);
    let had = to.exists();
    if had { calm(to, &aside).map_err(e)?; }
    if let Err(x) = calm(&tmp, to) { if had { let _ = calm(&aside, to); } let _ = fs::remove_file(&tmp); return Err(e(x)); }
    let _ = fs::remove_file(&aside);
    Ok(())
}

pub fn install(p: &Paths) -> Res<String> {
    casa::blocked(p)?;
    // Quem vem do mod traz os ajustes; a pasta do app ainda vazia.
    if casa::SOLO && !p.sandbox { if let Some(a) = p.data.parent() { casa::bring(&a.join(r"WinRust\glass-total"), &p.data)?; } }
    p.load_config()?; // o idioma
    // Instalacao nova: nada e novidade.
    if !p.config_file().exists() { crate::ui::novidades::mark(p); }
    let (dir, modfile) = (exe_dir()?, mod_file(p));
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = dir.join(casa::EXE);
    fs::create_dir_all(&dir).map_err(|e| err(&dir, e))?;
    let was = motor::running(p);
    motor::stop(p); // o exe em uso nao pode ser trocado
    let swap = if me != exe { swap(&me, &exe) } else { Ok(()) };
    // Com ou sem a troca, a barra volta.
    if was { std::process::Command::new(&exe).arg("--motor").spawn().map_err(|e| err(&exe, e))?; }
    swap.map_err(|e| with("{} (feche o painel antes)", &err(&exe, e)))?;
    if casa::SOLO {
        casa::register(&exe)?;
        if !was { motor::start_at(&exe)?; }
        return Ok(format!("{}\n{}", with("Instalado em {}", &exe.display().to_string()), tr("Abra a busca (Alt+Espaço) e digite: Glass Total")));
    }
    if let Some(d) = modfile.parent() { fs::create_dir_all(d).map_err(|e| err(d, e))?; }
    fs::write(&modfile, commands(en())).map_err(|e| err(&modfile, e))?;
    Ok(format!("{}\n{}", with("Instalado em {}", &exe.display().to_string()), tr("Abra a busca (Alt+Espaço) e digite: Glass Total")))
}

/// Restaura o visual e tira o mod. Perfis salvos ficam; o exe em uso nao pode apagar a si mesmo.
pub fn uninstall(p: &Paths) -> Res<String> {
    if casa::SOLO && !p.sandbox { casa::close(); }
    motor::stop(p);
    // O que falhar aqui nao pode prender o programa no PC: termina de tirar, e conta no fim.
    let mut left = Vec::new();
    left.extend(p.hide_original(false).err());
    if p.has_backup() { left.extend(apply::restore(p).err()); }
    if casa::SOLO { left.extend(casa::unregister().err()); }
    let said = |m: String| std::iter::once(m).chain(left.iter().cloned()).collect::<Vec<_>>().join("\n");
    let (dir, modfile) = (exe_dir()?, mod_file(p));
    if !casa::SOLO && modfile.exists() { fs::remove_file(&modfile).map_err(|e| err(&modfile, e))?; }
    let exe = dir.join(casa::EXE);
    for n in 0..9 { let _ = fs::remove_file(exe.with_extension(format!("velho{n}"))); }
    if casa::SOLO && !p.sandbox && exe.exists() && fs::remove_file(&exe).is_err() { casa::sweep(&exe); return Ok(said(tr("Mod removido").into())); }
    if exe.exists() && fs::remove_file(&exe).is_err() { return Ok(said(with("Mod removido. Falta apagar {}", &exe.display().to_string()))); }
    let _ = fs::remove_dir(&dir);
    Ok(said(tr("Mod removido").into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(not(feature = "solo"))]
    fn a_busca_acompanha_o_idioma() {
        use crate::{config::Lang, idioma};
        let (pt, us) = (commands(false), commands(true));
        assert_eq!(pt, crate::idioma::brand(MOD).replace('\r', ""));
        assert_eq!(pt.lines().count(), us.lines().count());
        for (a, b) in pt.lines().zip(us.lines()) {
            assert_eq!(a.split_once(" = ").map(|x| x.1), b.split_once(" = ").map(|x| x.1), "o que roda e o mesmo");
            if a.starts_with("command") && !a.contains("Aurora") { assert_ne!(a, b, "sem traducao"); }
        }
        let d = std::env::temp_dir().join(format!("glass-total-busca-{}", std::process::id()));
        fs::create_dir_all(d.join("mods")).unwrap();
        let p = Paths { winrust: d.join("w"), data: d.join("data"), terminals: vec![], sandbox: true };
        let f = d.join("mods").join("glass-total.txt");
        let read = || fs::read_to_string(&f).unwrap();
        idioma::set(Lang::En);
        sync(&p).unwrap(); assert!(!f.exists(), "sem o mod na busca, nada a criar");
        fs::write(&f, &pt).unwrap();
        sync(&p).unwrap(); assert_eq!(read(), us);
        idioma::set(Lang::Pt);
        sync(&p).unwrap(); assert_eq!(read(), pt);
        idioma::set(Lang::En);
        fs::write(&f, "command meu = x").unwrap();
        sync(&p).unwrap(); assert_eq!(read(), "command meu = x");
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn somente_leitura_nao_trava_a_proxima_troca() {
        let d = std::env::temp_dir().join(format!("glass-total-leitura-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("baixado.exe"), d.join("instalado.exe"));
        fs::write(&a, "1").unwrap();
        let lock = |f: &Path| { let mut p = fs::metadata(f).unwrap().permissions(); p.set_readonly(true); fs::set_permissions(f, p).unwrap(); };
        lock(&a);
        swap(&a, &b).unwrap();
        assert!(!fs::metadata(&b).unwrap().permissions().readonly());
        lock(&b); // quem instalou com uma versao anterior
        swap(&a, &b).unwrap();
        assert!(!fs::metadata(&b).unwrap().permissions().readonly() && fs::metadata(&a).unwrap().permissions().readonly(), "o baixado fica como estava");
        unlock(&a);
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn espera_o_exe_ser_solto() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("glass-total-troca-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a"), d.join("b"));
        fs::write(&a, "novo").unwrap(); fs::write(&b, "velho").unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(&b).unwrap();
        let t = std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(600)); drop(held); });
        swap(&a, &b).unwrap(); t.join().unwrap();
        assert_eq!(fs::read_to_string(&b).unwrap(), "novo");
        // Presa o tempo todo, mas deixando renomear, como um exe aberto.
        let (a, b) = (d.join("a"), d.join("b"));
        fs::write(&b, "velho").unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(1 | 4).open(&b).unwrap();
        swap(&a, &b).unwrap();
        assert_eq!((fs::read_to_string(&b).unwrap().as_str(), fs::read_to_string(d.join("b.velho0")).unwrap().as_str()), ("novo", "velho"));
        drop(held);
        swap(&a, &b).unwrap();
        assert!(!d.join("b.velho0").exists());
        let held = fs::OpenOptions::new().read(true).share_mode(1 | 4).open(&b).unwrap();
        replace(b"outro", &b).unwrap();
        assert_eq!(fs::read_to_string(&b).unwrap(), "outro", "aberto, muda de nome");
        drop(held);
        replace(b"mais um", &b).unwrap();
        assert!(fs::read_to_string(&b).unwrap() == "mais um" && !d.join("b.velho0").exists() && !d.join("b.novo").exists());
        fs::remove_dir_all(&d).unwrap();
    }
}
