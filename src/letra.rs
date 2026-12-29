//! A letra da musica que esta tocando. Desligada de fabrica: ligada, o nome da musica e do artista vao ao servico gratuito LRCLIB.
use crate::{dados::{self, Info, Music}, desenho::{area, Area, Pen, Side, Type, View}, config::Skin, idioma::tr};
use std::{collections::VecDeque, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Mutex, Weak}, time::{Duration, Instant}};

#[derive(Default, Debug, PartialEq)]
pub struct Lyrics { /** segundo em que comeca e o verso, em ordem */ pub lines: Vec<(f32, String)> }
impl Lyrics {
    /// O verso de agora; antes do primeiro, nenhum.
    pub fn at(&self, s: f32) -> Option<usize> { self.lines.partition_point(|l| l.0 <= s).checked_sub(1) }
}
/// O formato LRC: [mm:ss.cc] verso. Uma linha pode ter varios tempos.
pub fn parse(s: &str) -> Lyrics {
    let mut lines = Vec::new();
    for l in s.lines() {
        let (mut rest, mut at) = (l.trim(), Vec::new());
        while let Some((t, r)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some((m, s)) = t.split_once(':') { if let (Ok(m), Ok(s)) = (m.parse::<f32>(), s.parse::<f32>()) { at.push(m * 60.0 + s); } }
            rest = r.trim_start();
        }
        for t in at { lines.push((t, rest.trim().chars().take(200).collect::<String>())); }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines.truncate(2000);
    Lyrics { lines }
}
fn code(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
/// O melhor resultado: com tempos, e com a duracao mais perto.
fn best(v: &serde_json::Value, len: f32) -> Option<Lyrics> {
    let all = v.as_array()?;
    all.iter().filter_map(|x| Some((x["syncedLyrics"].as_str().filter(|s| !s.is_empty())?, x["duration"].as_f64().unwrap_or(0.0) as f32))).min_by(|a, b| (a.1 - len).abs().total_cmp(&(b.1 - len).abs())).filter(|b| len <= 0.0 || (b.1 - len).abs() < 12.0).map(|b| parse(b.0)).filter(|l| !l.lines.is_empty())
}
fn find(m: &Music) -> Result<Option<Lyrics>, String> {
    // Os tocadores juntam enfeites ao nome: "(Remasterizado 2011)", "- Ao Vivo".
    let short = m.title.split(['(', '[']).next().unwrap_or("").split(" - ").next().unwrap_or("").trim();
    let artist = m.artist.split([',', ';']).next().unwrap_or("").trim();
    for t in [m.title.as_str(), short] {
        if t.is_empty() { continue; }
        let v = dados::get("lrclib.net", &format!("/api/search?track_name={}&artist_name={}", code(t), code(artist)))?;
        if let Some(l) = best(&v, m.len) { return Ok(Some(l)); }
        if t == short { break; }
    }
    Ok(None)
}
pub fn start(info: Weak<Mutex<Info>>, on: std::sync::Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut had: VecDeque<(String, std::sync::Arc<Lyrics>)> = VecDeque::new();
        let (mut key, mut since, mut again) = (String::new(), Instant::now(), None::<Instant>);
        loop {
            std::thread::sleep(Duration::from_millis(400));
            let Some(i) = info.upgrade() else { return };
            let music = i.lock().unwrap().music.clone().filter(|m| on.load(Relaxed) && !m.artist.is_empty());
            let now = music.as_ref().map_or(String::new(), |m| format!("{}\n{}", m.title, m.artist));
            let put = |l: Option<std::sync::Arc<Lyrics>>, note: &str| { let mut g = i.lock().unwrap(); (g.lyrics, g.lyrics_note) = (l, note.into()); g.ver += 1; };
            if now != key { (key, since, again) = (now, Instant::now(), Some(Instant::now())); let old = had.iter().find(|h| h.0 == key).map(|h| h.1.clone()); if old.is_some() { again = None; } put(old, if key.is_empty() || again.is_none() { "" } else { "Buscando a letra" }); continue; }
            // Quem pula musicas depressa nao gera uma busca para cada uma.
            if again.is_none_or(|t| Instant::now() < t) || since.elapsed() < Duration::from_millis(1500) { continue; }
            let Some(m) = music else { continue };
            match find(&m) {
                Ok(l) => { again = None; let found = l.is_some(); let l = std::sync::Arc::new(l.unwrap_or_default()); had.push_front((key.clone(), l.clone())); had.truncate(40); put(Some(l), if found { "" } else { "Letra não encontrada" }); }
                Err(_) => { again = Some(Instant::now() + Duration::from_secs(60)); put(None, "Sem resposta do serviço de letras"); }
            }
        }
    });
}
/// O verso de agora, para a barra.
pub fn line(i: &Info) -> Option<&str> { let m = i.music.as_ref()?; let l = i.lyrics.as_ref()?; Some(l.lines[l.at(m.now())?].1.as_str()).filter(|s| !s.is_empty()) }
pub fn index(i: &Info) -> Option<usize> { i.lyrics.as_ref()?.at(i.music.as_ref()?.now()) }
/// O widget: o verso de agora no meio, os vizinhos em volta.
pub fn draw(p: &mut Pen, k: &Skin, v: &View, r: Area, size: f32) {
    let ty = |size: f32, bold: bool, alpha: f32| Type { font: &k.font, size, bold, color: k.fg, alpha };
    let i = v.info;
    let say = |p: &mut Pen, s: &str| p.write(s, area(r.x, r.y + r.h / 2.0 - 24.0, r.w, 48.0), &ty(14.0, false, 0.65), Side::Center, true);
    let (Some(_), Some(l)) = (&i.music, i.lyrics.as_ref().filter(|l| !l.lines.is_empty())) else { return say(p, if i.music.is_none() { tr("Nada tocando") } else if i.lyrics_note.is_empty() { tr("Ligue a letra no painel, em Widgets") } else { tr(&i.lyrics_note) }) };
    let at = index(i);
    let rh = size * 2.7;
    let c = r.y + r.h / 2.0;
    let near = ((r.h / 2.0 / rh) as i32 + 1).min(6);
    p.clip(r, true);
    for d in -near..=near {
        let Some((_, t)) = at.map_or(d - 1, |a| a as i32 + d).try_into().ok().and_then(|n: usize| l.lines.get(n)) else { continue };
        let now = d == 0 && at.is_some();
        let (s, a) = if now { (size * 1.12, 1.0) } else { (size, 0.5 / (d.abs().max(1) as f32).sqrt()) };
        let y = c + d as f32 * rh;
        let wrap = p.width(t, &k.font, s, now) > r.w;
        let tall = s * 1.4 * if wrap { 2.0 } else { 1.0 };
        p.write(if t.is_empty() { "♪" } else { t }, area(r.x, y - tall / 2.0, r.w, tall), &Type { color: if now { k.accent_ink() } else { k.fg }, ..ty(s, now, a) }, Side::Center, wrap);
    }
    p.clip(r, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Pergunta por uma musica conhecida, nao pela que esta tocando: cargo test na_rede -- --ignored --nocapture
    #[test]
    #[ignore]
    fn na_rede() {
        let m = Music { title: "Bohemian Rhapsody - Remastered 2011".into(), artist: "Queen".into(), len: 354.0, ..Default::default() };
        let l = find(&m).unwrap().unwrap();
        println!("versos: {}, primeiro em {} s, ultimo em {} s", l.lines.len(), l.lines[0].0, l.lines.last().unwrap().0);
        println!("inexistente: {:?}", find(&Music { title: "zzqx nao existe 8841".into(), artist: "zzqx".into(), ..Default::default() }).map(|l| l.is_some()));
    }
    #[test]
    fn os_versos_na_hora_certa() {
        let l = parse("[ar:Alguem]\n[00:10.50] um\n[00:20.00][01:00.00] refrao\n[00:30.00]\nsem tempo");
        assert_eq!(l.lines.iter().map(|x| (x.0, x.1.as_str())).collect::<Vec<_>>(), [(10.5, "um"), (20.0, "refrao"), (30.0, ""), (60.0, "refrao")]);
        assert_eq!((l.at(3.0), l.at(10.5), l.at(25.0), l.at(500.0)), (None, Some(0), Some(1), Some(3)));
        let v = serde_json::json!([{"syncedLyrics": null, "duration": 100}, {"syncedLyrics": "[00:01.00] a", "duration": 180}, {"syncedLyrics": "[00:01.00] b", "duration": 101}]);
        assert_eq!(best(&v, 100.0).unwrap().lines[0].1, "b");
        assert_eq!((best(&v, 300.0), code("A é&b")), (None, "A%20%C3%A9%26b".into()));
    }
}
