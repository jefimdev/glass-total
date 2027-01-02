//! Relatar um problema: junta o que ajuda a achar o erro, a pessoa le e muda o texto, e so entao ele sai.
//! Nada e enviado sozinho. Nomes, cidade, notas, apps e caminhos da pessoa ficam de fora.
use crate::{apply::{Paths, Res}, casa, config::*, dados, idioma::{tr, with}, mesa};
use std::{fs, path::PathBuf};

/// Para onde o relato vai (`https://...`). Vazio: so da para copiar ou salvar.
const DESK: &str = match option_env!("GLASS_TOTAL_RELATOS") { Some(s) => s, None => "https://glass-total.fhzdev.workers.dev/v1/relatos" };
/// O maior texto que sai daqui.
pub const MAX: usize = 20_000;
pub fn able() -> bool { !DESK.is_empty() }

/// O que a pessoa escreveu e escolheu incluir.
#[derive(Clone, PartialEq, Debug)]
pub struct Draft { pub what: String, pub contact: String, /** o Windows, a placa de video e os monitores */ pub pc: bool, /** os erros anotados */ pub log: bool, /** o que esta ligado */ pub setup: bool }
impl Default for Draft { fn default() -> Self { Draft { what: String::new(), contact: String::new(), pc: true, log: true, setup: true } } }

/// O texto inteiro, igual ao que vai ser enviado.
pub fn text(p: &Paths, c: &Config, d: &Draft) -> String {
    let mut out = vec![format!("{} {} ({})", casa::NAME, env!("CARGO_PKG_VERSION"), if casa::SOLO { "app" } else { "mod" }), format!("\n[{}]\n{}", tr("O que aconteceu"), d.what.trim())];
    if !d.contact.trim().is_empty() { out.push(format!("\n[{}]\n{}", tr("Contato"), d.contact.trim())); }
    let who = names();
    let mut add = |on: bool, title: &str, body: String| if on && !body.trim().is_empty() { out.push(format!("\n[{}]\n{}", tr(title), clean(body.trim_end(), &who))); };
    add(d.pc, "Este PC", pc());
    add(d.setup, "O que está ligado", setup(c));
    add(d.log, "Erros anotados", log(p));
    clip(&out.join("\n"), MAX)
}
fn clip(s: &str, max: usize) -> String { if s.len() <= max { return s.into(); } let mut i = max; while !s.is_char_boundary(i) { i -= 1; } s[..i].into() }
/// O nome da conta, da pasta dela e do PC.
fn names() -> Vec<String> {
    let v = |n: &str| std::env::var(n).ok();
    let folder = v("USERPROFILE").and_then(|p| p.rsplit('\\').next().map(String::from));
    [v("USERNAME"), folder, v("COMPUTERNAME")].into_iter().flatten().filter(|n| n.chars().count() >= 3).collect()
}
/// Tira os nomes e as pastas de usuario de um texto do programa.
fn clean(s: &str, who: &[String]) -> String {
    s.lines().map(|l| {
        let mut l = l.to_string();
        for key in ["\\Users\\", "/Users/", "/home/"] {
            let mut from = 0;
            while let Some(i) = l[from..].to_ascii_lowercase().find(&key.to_ascii_lowercase()) {
                let a = from + i + key.len();
                let b = l[a..].find(['\\', '/', '"', ':']).map_or(l.len(), |n| a + n);
                l.replace_range(a..b, "***");
                from = a + 3;
            }
        }
        for n in who {
            // Letra por letra, para nao errar o lugar com acentos.
            let (chars, want): (Vec<char>, Vec<char>) = (l.chars().collect(), n.chars().collect());
            let same = |a: &char, b: &char| a.to_lowercase().eq(b.to_lowercase());
            let (mut o, mut i) = (String::new(), 0);
            while i < chars.len() {
                if chars[i..].len() >= want.len() && chars[i..].iter().zip(&want).all(|(a, b)| same(a, b)) { o += "***"; i += want.len(); } else { o.push(chars[i]); i += 1; }
            }
            l = o;
        }
        l
    }).collect::<Vec<_>>().join("\n")
}
fn windows() -> String {
    use windows::{core::{w, PCWSTR}, Win32::System::Registry::*};
    let read = |name: PCWSTR| { let (mut b, mut n) = ([0u16; 64], 128u32); unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.is_ok().then(|| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)])) };
    let build = crate::casa::build();
    format!("Windows {} {} ({build})", if build >= 22000 { 11 } else { 10 }, read(w!("DisplayVersion")).unwrap_or_default())
}
fn cards() -> Vec<String> {
    use windows::Win32::Graphics::Dxgi::*;
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return Vec::new() };
        (0..8).map_while(|i| f.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok()).map(|d| String::from_utf16_lossy(&d.Description[..d.Description.iter().position(|c| *c == 0).unwrap_or(0)])).collect()
    }
}
fn pc() -> String {
    use windows::Win32::Graphics::Gdi::*;
    let mut v = vec![windows()];
    v.extend(cards().into_iter().map(|c| with("Placa de vídeo: {}", &c)));
    for (h, _, first) in mesa::screens() {
        let m = HMONITOR(h as _);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(m, &mut i) }.as_bool() { let r = i.rcMonitor; v.push(with("Monitor: {}", &format!("{} x {}, {:.0}%{}", r.right - r.left, r.bottom - r.top, mesa::dpi(m) * 100.0, if first { " *" } else { "" }))); }
    }
    v.join("\n")
}
/// So o que esta ligado, em palavras do programa: nenhum texto escrito pela pessoa.
fn setup(c: &Config) -> String {
    let (l, d) = (&c.layer, &c.desk);
    let on = |v: &[(bool, &str)]| { let v: Vec<&str> = v.iter().filter(|x| x.0).map(|x| tr(x.1)).collect(); if v.is_empty() { "-".into() } else { v.join(", ") } };
    let mut v = vec![on(&[(d.bar.on, "Barra nova"), (d.pieces_on, "Widgets"), (l.on, "Camada viva"), (d.wall.on, "Fundo vivo"), (d.zones.on, "Organizar janelas"), (d.menu.on, "Menu Iniciar"), (d.swap.on, "Alt + Tab"), (d.clips.on, "Área de transferência"), (d.notices.on, "Notificações"), (d.osd.on, "Avisos na tela"), (l.pulse.on, "Pulsar com o som do PC")])];
    if d.bar.on { v.push(format!("{}: {}, {:.0} px", tr("Barra nova"), on(&[(d.bar.top, "Em cima"), (!d.bar.top, "Embaixo"), (d.bar.all_monitors, "Mostrar em todos os monitores"), (d.bar.pill, "Virar uma cápsula de vidro com janela maximizada"), (d.bar.reserve, "Janelas não ficam embaixo da barra")]), d.bar.height)); }
    if d.wall.on { v.push(format!("{}: {}, {} {}", tr("Fundo vivo"), tr(WALLS.get(d.wall.back() as usize).copied().unwrap_or("-")), d.wall.fps, tr(" qps").trim())); }
    if d.pieces_on { v.push(format!("{}: {}", tr("Widgets"), d.pieces.iter().filter(|p| p.on).map(|p| p.kind.label()).collect::<Vec<_>>().join(", "))); }
    v.push(format!("{}: {}", tr("Quadros por segundo"), l.fps));
    v.join("\n")
}
fn errors(p: &Paths) -> PathBuf { p.data.join("erros.txt") }
fn log(p: &Paths) -> String {
    let tail = |f: &str, n: usize| { let t = fs::read(p.data.join(f)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default(); let l: Vec<&str> = t.lines().collect(); l[l.len().saturating_sub(n)..].iter().map(|l| clip(l, 300)).collect::<Vec<_>>() };
    let mut v = tail("erros.txt", 20);
    v.extend(tail("fundo.txt", 1));
    v.extend(tail("abertura.txt", 9));
    if let Some(l) = crate::atualiza::status(p).last.filter(|l| !l.why.is_empty()) { v.push(format!("{} > {}: {}", l.from, l.version, l.why)); }
    v.join("\n")
}
fn mark(p: &Paths) -> PathBuf { p.data.join("relatado.txt") }
/// O programa quebrou depois do ultimo relato (ou de a pessoa dispensar o aviso).
pub fn fresh(p: &Paths) -> bool { let at = |f: PathBuf| fs::metadata(f).and_then(|m| m.modified()).ok(); at(errors(p)).is_some_and(|e| at(mark(p)).is_none_or(|m| e > m)) }
pub fn seen(p: &Paths) { let _ = fs::create_dir_all(&p.data).and_then(|_| fs::write(mark(p), "")); }
/// Envia exatamente o texto que a pessoa leu.
pub fn send(text: &str) -> Res<()> {
    let (host, path) = DESK.strip_prefix("https://").map(|r| r.split_at(r.find('/').unwrap_or(r.len()))).ok_or("https://?")?;
    match dados::http(host, if path.is_empty() { "/" } else { path }, Some(&body(text)?), 64 << 10)? { (200..=299, _) => Ok(()), (429, _) => Err(tr("Muitos relatos em pouco tempo. Tente mais tarde ou salve em um arquivo.").into()), (code, _) => Err(with("O serviço respondeu {}", &code.to_string())) }
}
fn body(text: &str) -> Res<Vec<u8>> { serde_json::to_vec(&serde_json::json!({ "app": casa::EXE.trim_end_matches(".exe"), "version": env!("CARGO_PKG_VERSION"), "text": clip(text, MAX) })).map_err(|e| e.to_string()) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nada_da_pessoa_vai_junto() {
        let d = std::env::temp_dir().join(format!("glass-total-relato-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let p = Paths { winrust: d.join("w"), data: d.clone(), terminals: vec![], sandbox: true };
        assert!(!fresh(&p));
        fs::write(d.join("erros.txt"), "0.18.3 30/12 10:00 C:\\Users\\Segredo\\x\\src\\mesa.rs:10\n").unwrap();
        fs::write(d.join("fundo.txt"), "0.18.4 fundo vivo: area de trabalho nao encontrada").unwrap();
        assert!(fresh(&p));
        let mut c = Config::default();
        (c.desk.bar.on, c.desk.pieces_on, c.desk.city) = (true, true, "Cidade Secreta".into());
        c.desk.pieces = vec![Piece { kind: Kind::Notas, text: "nota secreta".into(), folder: "D:\\pasta secreta".into(), ..Default::default() }];
        c.layer.apps = vec![AppRule { exe: "secreto.exe".into(), ..Default::default() }];
        c.desk.shots.folder = "D:\\secreta".into();
        let t = text(&p, &c, &Draft { what: "A barra sumiu".into(), ..Default::default() });
        assert!(t.contains("A barra sumiu") && t.contains("Barra nova") && t.contains("Notas") && t.contains("mesa.rs:10") && t.contains("fundo vivo: area de trabalho") && t.contains("Windows 1"), "{t}");
        assert!(!t.to_lowercase().contains("secret") && !t.contains("Segredo"), "{t}");
        let t = text(&p, &c, &Draft { what: "x".into(), pc: false, log: false, setup: false, ..Default::default() });
        assert!(!t.contains("Windows 1") && !t.contains("mesa.rs") && !t.contains("Barra nova"), "so o que foi escolhido: {t}");
        std::thread::sleep(std::time::Duration::from_millis(30));
        seen(&p); assert!(!fresh(&p));
        fs::remove_dir_all(d).unwrap();
    }
    /// Usa a internet e deixa um relato na caixa: GLASS_TOTAL_REDE=1 cargo test relato_de_verdade
    #[test]
    fn relato_de_verdade() {
        if std::env::var_os("GLASS_TOTAL_REDE").is_none() { return; }
        send("Teste automático do envio: pode apagar.").unwrap();
        assert!(send("").is_err(), "o servico recusa um relato vazio");
    }
    #[test]
    fn tira_nomes_e_pastas() {
        let who = vec!["José".to_string()];
        assert_eq!(clean("c:\\users\\Ana Lima\\a.rs:3 JOSÉ-PC é", &who), "c:\\users\\***\\a.rs:3 ***-PC é");
        assert_eq!(clean("/home/ana/x C:\\Users\\b", &who), "/home/***/x C:\\Users\\***");
        assert_eq!(clip("aé", 2), "a");
        let v: serde_json::Value = serde_json::from_slice(&body("oi \"você\"").unwrap()).unwrap();
        assert_eq!(v["text"], "oi \"você\"");
    }
}
