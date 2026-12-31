//! A galeria: temas de outras pessoas, testados e postos dentro do app a cada versao. O app envia o tema de quem quer participar, e nunca baixa nada daqui.
use crate::{apply::{Paths, Res}, dados, idioma::{tr, with}, tema::{self, Theme}};
use serde::Deserialize;

/// Para onde vao os temas enviados.
const DESK: (&str, &str) = ("glass-total.fhzdev.workers.dev", "/v1/temas");

#[derive(Deserialize)]
struct Raw { nome: String, autor: String, tema: serde_json::Value }
pub struct Item { pub name: String, pub author: String, pub theme: Theme }
/// Um item com defeito fica de fora, sem derrubar os outros.
fn items(s: &str) -> Vec<Item> {
    let all: Vec<Raw> = serde_json::from_str(s).unwrap_or_default();
    all.into_iter().filter_map(|r| Some(Item { theme: tema::parse(&serde_json::to_vec(&r.tema).ok()?, &r.nome).ok()?, name: r.nome, author: r.autor })).collect()
}
pub fn list() -> &'static [Item] {
    static ALL: std::sync::OnceLock<Vec<Item>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| items(include_str!("galeria.json")))
}
/// Guarda uma copia em "Meus temas". Devolve o nome.
pub fn install(p: &Paths, i: &Item) -> Res<String> { tema::add(p, &i.name, &i.theme) }

/// Da para ler o texto em todas as partes que o tema veste.
fn clear(t: &Theme) -> bool {
    let lum = |c: crate::config::Rgb| { let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]) };
    [&t.bar, &t.menu, &t.peek, &t.hub, &t.piece].into_iter().chain(t.more.iter().flatten()).chain(&t.screens).chain(t.pieces.iter().map(|p| &p.1)).all(|k| { let (a, b) = (lum(k.bg), lum(k.fg)); (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 3.0 })
}
/// O que sai do PC: o nome, o apelido e o visual. Nada mais.
fn pack(name: &str, author: &str, t: &Theme) -> Res<Vec<u8>> {
    let ok = |s: &str, max| (2..=max).contains(&s.chars().count()) && s.chars().all(|c| c.is_alphanumeric() || " -_".contains(c));
    let (name, author) = (name.trim(), author.trim());
    if !ok(name, 34) || !ok(author, 24) { return Err(tr("Use de 2 a 34 letras no nome e de 2 a 24 no apelido, sem símbolos").into()); }
    if !clear(t) { return Err(tr("O texto some no fundo de alguma parte: escolha cores mais diferentes").into()); }
    serde_json::to_vec(&serde_json::json!({ "nome": name, "autor": author, "tema": t })).map_err(|e| e.to_string())
}
pub fn send(name: &str, author: &str, t: &Theme) -> Res<()> {
    let v = pack(name, author, t)?;
    if cfg!(test) { return Ok(()); }
    match dados::http(DESK.0, DESK.1, Some(&v), 64 << 10)? {
        (200..=299, _) => Ok(()),
        // O servico explica o motivo; so o comeco dele aparece.
        (code, v) => Err(serde_json::from_slice::<serde_json::Value>(&v).ok().and_then(|v| Some(v.get("erro")?.as_str()?.chars().filter(|c| !c.is_control()).take(160).collect())).unwrap_or_else(|| with("O serviço respondeu {}", &code.to_string()))),
    }
}

/// Uma galeria de mentira, com os temas prontos.
#[cfg(test)]
pub fn sample() -> Vec<Item> {
    tema::READY.iter().take(4).enumerate().map(|(i, (n, _))| { let mut c = crate::config::Config::default(); tema::ready(n).unwrap().on(&mut c); Item { name: format!("Mar {i}"), author: "ana".into(), theme: Theme::of(&c) } }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    #[test]
    fn a_galeria_que_vai_no_app_esta_inteira() {
        let raw: Vec<serde_json::Value> = serde_json::from_str(include_str!("galeria.json")).unwrap();
        assert_eq!(list().len(), raw.len(), "algum tema nao abre");
        for i in list() { assert!(clear(&i.theme), "{}: texto ilegivel", i.name); }
        let mut names: Vec<String> = list().iter().map(|i| i.name.to_lowercase()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), raw.len(), "nome repetido");
    }
    #[test]
    fn enviar_e_leve_e_volta_igual() {
        let t = Theme::of(&Config::default());
        let v = pack(" Maré Alta ", "ana", &t).unwrap();
        println!("tamanho: {} bytes", v.len());
        assert!(v.len() < 64 << 10, "{}", v.len());
        let s = String::from_utf8(v).unwrap();
        let back = items(&format!("[{s}, {{\"nome\":\"x\",\"autor\":\"y\",\"tema\":{{}}}}]"));
        assert_eq!((back.len(), back[0].name.as_str(), back[0].author.as_str(), &back[0].theme), (1, "Maré Alta", "ana", &t));
        for (n, a) in [("x", "ana"), ("<b>oi</b>", "ana"), ("Mar", ""), ("Mar", "a@b.c")] { assert!(pack(n, a, &t).is_err(), "{n} {a}"); }
        let mut dim = t.clone();
        dim.pieces[0].1.bg = dim.pieces[0].1.fg;
        assert!(pack("Mar", "ana", &dim).is_err(), "um widget ilegivel");
        if let Ok(f) = std::env::var("GLASS_TOTAL_AMOSTRA") { std::fs::write(f, s).unwrap(); }
    }
}
