//! O cartao da semana: o que mais tocou e os apps mais usados. Desligado ate a pessoa ligar; tudo fica em um arquivo so, neste PC, e nada sai dele.
use crate::{apply::{Paths, Res}, cartaz::{Poster, Sign}, dados::{self, Music, Now}, idioma::{en, tr, with}, motor};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, HashMap}, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex}, time::{Duration, Instant}};
use windows::Win32::{System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED}, UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId}};

/// Os ajustes. `shine`: o brilho por cima de tudo, em %.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Week { pub on: bool, pub title: String, /** posicao em cartaz::COLORS */ pub color: u8, pub shine: u8, pub kind: bool, pub songs: bool, pub apps: bool, pub time: bool, /** os apps que ficam de fora: nem contados, nem mostrados */ pub hide: Vec<String> }
impl Default for Week { fn default() -> Self { Week { on: false, title: String::new(), color: 0, shine: 100, kind: true, songs: true, apps: true, time: true, hide: Vec::new() } } }

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Used { pub name: String, pub target: String, pub secs: u32 }
/// Um dia: segundos de uso em cada hora, e quantos deles com musica.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Day { pub hours: [u32; 24], pub tuned: [u32; 24], pub apps: BTreeMap<String, Used>, /** titulo e artista, em duas linhas: quantas vezes */ pub songs: BTreeMap<String, u32> }
impl Day {
    fn add(&mut self, o: &Day) {
        for i in 0..24 { self.hours[i] += o.hours[i]; self.tuned[i] += o.tuned[i]; }
        for (k, u) in &o.apps { let a = self.apps.entry(k.clone()).or_default(); a.secs += u.secs; if !u.name.is_empty() { (a.name, a.target) = (u.name.clone(), u.target.clone()); } }
        for (k, n) in &o.songs { *self.songs.entry(k.clone()).or_default() += n; }
    }
    fn total(&self) -> u32 { self.hours.iter().sum() }
}
/// Pelo numero do dia, contado de 1970.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Book { pub days: BTreeMap<i64, Day> }
/// Quantos dias ficam guardados: esta semana e as quatro de antes.
const KEEP: i64 = 35;
impl Book {
    fn add(&mut self, new: &Book) {
        for (k, d) in &new.days { self.days.entry(*k).or_default().add(d); }
        if let Some(last) = new.days.keys().next_back().copied() { self.days.retain(|k, _| *k > last - KEEP && *k <= last + 1); }
    }
    /// O app sai de todos os dias. O tempo total fica.
    pub fn forget(&mut self, app: &str) { for d in self.days.values_mut() { d.apps.remove(app); } }
}
pub fn today(n: Now) -> i64 { number(n.year, n.month, n.day) }
/// `dados::days` conta de outro ponto.
fn number(y: u32, m: u32, d: u32) -> i64 { dados::days(y, m, d) - 719468 }
/// A segunda-feira da semana de `day`.
pub fn monday(day: i64) -> i64 { day - (day + 3).rem_euclid(7) }
/// Dia e mes de um numero.
fn date(n: i64) -> (u32, u32) {
    let z = n + 719468;
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let m = (5 * doy + 2) / 153;
    ((doy - (153 * m + 2) / 5 + 1) as u32, (if m < 10 { m + 3 } else { m - 9 }) as u32)
}

// ---- o arquivo

fn file(p: &Paths) -> std::path::PathBuf { p.data.join("semana.json") }
pub fn stamp(p: &Paths) -> Option<std::time::SystemTime> { std::fs::metadata(file(p)).ok()?.modified().ok() }
pub fn load(p: &Paths) -> Book { std::fs::read(file(p)).ok().and_then(|v| serde_json::from_slice(&v).ok()).unwrap_or_default() }
/// Grava ao lado e troca: uma queda no meio nao estraga o que ja havia.
fn save(p: &Paths, b: &Book) -> Res<()> {
    let (f, side) = (file(p), p.data.join("semana.novo"));
    std::fs::create_dir_all(&p.data).and_then(|_| std::fs::write(&side, serde_json::to_vec(b).unwrap_or_default())).and_then(|_| std::fs::rename(&side, &f)).map_err(|e| format!("{}: {e}", f.display()))
}
/// Apaga tudo o que foi contado.
pub fn erase(p: &Paths) -> Res<()> {
    let _turn = p.turn();
    let _ = std::fs::remove_file(p.data.join("semana.novo"));
    match std::fs::remove_file(file(p)) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()), _ => Ok(()) }
}
pub fn forget(p: &Paths, app: &str) -> Res<()> { let _turn = p.turn(); if stamp(p).is_none() { return Ok(()); } let mut b = load(p); b.forget(app); save(p, &b) }

// ---- a contagem, no motor

/// O que ainda nao foi para o arquivo, e se ele existia na ultima vez.
#[derive(Default)]
struct Tally { new: Book, had: bool, hide: Vec<String> }
impl Tally {
    fn flush(&mut self, p: &Paths) {
        if self.new.days.is_empty() { return; }
        let _turn = p.turn();
        let here = stamp(p).is_some();
        // A pessoa apagou tudo ha um instante: o que estava na mao vai junto.
        if self.had && !here { (self.new, self.had) = Default::default(); return; }
        let mut b = load(p);
        b.add(&self.new);
        // Um app que acabou de ser escondido nao volta pela sobra.
        for h in &self.hide { b.forget(h); }
        if save(p, &b).is_ok() { (self.new, self.had) = (Book::default(), true); }
    }
}
/// A musica que esta tocando, e quanto dela ja foi ouvido.
#[derive(Default)]
struct Ear { song: String, heard: f32, done: bool, pos: f32 }
impl Ear {
    /// Devolve a musica quando ela passa a contar: 30 segundos ouvidos, ou a metade de uma curta.
    fn step(&mut self, m: Option<&Music>, dt: f32) -> Option<String> {
        let m = m.filter(|m| m.playing && is_song(m))?;
        let (key, pos) = (format!("{}\n{}", m.title.trim(), m.artist.trim()), m.now());
        // Voltou ao comeco depois de contar: e outra vez.
        if key != self.song || self.done && pos < 10.0 && pos + 15.0 < self.pos { *self = Ear { song: key, ..Default::default() }; }
        self.pos = pos;
        self.heard += dt;
        let need = if m.len > 0.0 { (m.len / 2.0).clamp(5.0, 30.0) } else { 30.0 };
        if self.done || self.heard < need { return None; }
        self.done = true;
        Some(self.song.clone())
    }
}
const WEB: [&str; 9] = ["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "zen", "librewolf"];
/// Um video do navegador tambem aparece como musica: so conta se vier de um disco.
fn is_song(m: &Music) -> bool {
    let a = m.app.to_lowercase();
    // O Firefox se apresenta com um numero.
    let web = WEB.iter().any(|w| a.contains(w) && (w.len() > 3 || a.trim_end_matches(".exe") == *w)) || a.len() == 16 && a.chars().all(|c| c.is_ascii_hexdigit());
    !m.title.trim().is_empty() && (!web || !m.album.trim().is_empty())
}
/// O que nao e um app que a pessoa usa: a area de trabalho, a busca do Windows, este programa.
fn is_app(key: &str, class: &str) -> bool { !key.is_empty() && !["Progman", "WorkerW", "Shell_TrayWnd", "XamlExplorerHostIslandWindow"].contains(&class) && !["searchhost", "searchapp", "shellexperiencehost", "startmenuexperiencehost", "textinputhost", "applicationframehost", "topbar", "rs-launcher", "rs-overlay", "reshell", "glass-total", "glass-total-app"].contains(&key) }

static ON: AtomicBool = AtomicBool::new(false);
static TALLY: Mutex<Option<Tally>> = Mutex::new(None);
fn tally() -> std::sync::MutexGuard<'static, Option<Tally>> { TALLY.lock().unwrap_or_else(|e| e.into_inner()) }
/// Liga ou desliga a contagem. Ao desligar, o que estava na mao vai para o arquivo.
pub fn want(p: &Paths, w: &Week) {
    if w.on { tally().get_or_insert_with(|| Tally { had: stamp(p).is_some(), ..Default::default() }).hide = w.hide.clone(); }
    if ON.swap(w.on, Relaxed) == w.on { return; }
    if !w.on { if let Some(mut t) = tally().take() { t.flush(p); } return; }
    let p = p.clone();
    let _ = std::thread::Builder::new().name("semana".into()).spawn(move || count(&p));
}
fn count(p: &Paths) {
    static ONE: Mutex<()> = Mutex::new(());
    // Desligar e ligar depressa: a linha de antes sai antes de esta comecar.
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    let song = Arc::new(Mutex::new(None::<Music>));
    dados::song(&song);
    let (mut ear, mut names, mut last, mut wrote) = (Ear::default(), HashMap::<String, String>::new(), Instant::now(), Instant::now());
    while ON.load(Relaxed) {
        std::thread::sleep(Duration::from_secs(1));
        // O PC pode ter dormido no meio: esse tempo nao conta.
        let dt = last.elapsed().as_secs_f32();
        if dt < 2.0 { continue; }
        last = Instant::now();
        let secs = dt.min(4.0).round() as u32;
        let m = song.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let heard = ear.step(m.as_ref(), dt.min(4.0));
        let playing = m.as_ref().is_some_and(|m| m.playing && is_song(m));
        let front = unsafe { GetForegroundWindow() };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(front, Some(&mut pid)); }
        let target = if pid == 0 { String::new() } else { crate::mesa::target_of(front, pid) };
        let key = crate::atalhos::slug(&target);
        // Cinco minutos sem mexer, ou a tela bloqueada, e ninguem esta usando; um video ou jogo em tela cheia conta.
        let there = !key.is_empty() && key != "lockapp" && key != "logonui" && (crate::atualiza::idle() < 300_000 || !motor::fulls(front).is_empty());
        let app = is_app(&key, &motor::class_of(front));
        if there && app && !names.contains_key(&target) { names.insert(target.clone(), crate::menu::title(&target)); }
        let mut g = tally();
        let Some(t) = g.as_mut() else { break };
        if there || heard.is_some() {
            let n = dados::now();
            let d = t.new.days.entry(today(n)).or_default();
            if there {
                let h = n.h.min(23) as usize;
                d.hours[h] += secs;
                if playing { d.tuned[h] += secs; }
                if app && !t.hide.contains(&key) { let a = d.apps.entry(key).or_default(); a.secs += secs; (a.name, a.target) = (names.get(&target).cloned().unwrap_or_default(), target); }
            }
            if let Some(s) = heard { *d.songs.entry(s).or_default() += 1; }
        }
        if wrote.elapsed().as_secs() >= 60 { wrote = Instant::now(); t.flush(p); }
    }
}

// ---- a semana pronta

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sort { Web, Play, Talk, Make, Other }
/// O tipo do app, pelo nome do programa; um jogo, pela pasta das lojas.
fn sort(key: &str, target: &str) -> Sort {
    let t = target.to_lowercase();
    let is = |l: &[&str]| l.iter().any(|n| key == *n || n.len() > 4 && key.contains(n));
    if [r"\steamapps\common\", r"\epic games\", r"\riot games\", r"\xboxgames\", r"\gog galaxy\games\", r"\gog games\", r"\ubisoft game launcher\games\", r"\ea games\", r"\battle.net\"].iter().any(|f| t.contains(f)) || is(&["minecraft", "roblox", "robloxplayerbeta", "javaw", "cs2", "valorant", "fortnite", "leagueclientux", "retroarch"]) { Sort::Play }
    else if WEB.contains(&key) { Sort::Web }
    else if is(&["discord", "whatsapp", "telegram", "ms-teams", "teams", "slack", "signal", "skype", "messenger", "zoom", "element", "thunderbird", "outlook", "olk"]) { Sort::Talk }
    else if is(&["photoshop", "illustrator", "afterfx", "premiere", "blender", "figma", "gimp", "krita", "inkscape", "coreldrw", "resolve", "capcut", "lightroom", "affinity", "canva", "aseprite", "fl64", "ableton", "reaper", "audacity", "obs64", "code", "cursor", "devenv", "rider64", "idea64", "pycharm64", "webstorm64", "sublime_text", "notepad++", "godot", "unity", "unrealeditor", "zbrush", "3dsmax", "maya", "clipstudiopaint", "paintdotnet", "mspaint"]) { Sort::Make }
    else { Sort::Other }
}
pub fn span(secs: u32) -> String {
    let m = (secs + 30) / 60;
    if m < 60 { format!("{m} min") } else if en() { format!("{}h {:02}m", m / 60, m % 60) } else { format!("{}h{:02}", m / 60, m % 60) }
}
/// O perfil, por regras fixas e nesta ordem: vale a primeira que servir. Com menos de uma hora contada, nenhum.
fn kind(all: &Day, weekend: u32) -> Option<(Sign, [String; 3])> {
    let total = all.total();
    if total < 3600 { return None; }
    let pct = |n: u32| (n as u64 * 100 / total as u64).to_string();
    let half = |n: u32| n as u64 * 2 > total as u64;
    let sum = |h: &[u32; 24], f: fn(usize) -> bool| (0..24).filter(|i| f(*i)).map(|i| h[i]).sum::<u32>();
    let night = |h: usize| !(5..20).contains(&h);
    let (late, sung, early) = (sum(&all.hours, night), sum(&all.tuned, night), sum(&all.hours, |h| (5..12).contains(&h)));
    let mut of = [0u32; 4];
    let mut other = 0;
    for (k, u) in &all.apps { match sort(k, &u.target) { Sort::Other => other = other.max(u.secs), s => of[s as usize] += u.secs } }
    let first = |s: Sort| of[s as usize] > 0 && of[s as usize] > other && (0..4).all(|i| i == s as usize || of[i] < of[s as usize]);
    let most = all.songs.values().copied().max().unwrap_or(0);
    let (s, name, why) = if half(late) && sung * 2 >= late { (Sign::Owl, tr("Coruja sonora"), with("{}% do meu tempo no PC foi depois das 20h, a maior parte com música tocando.", &pct(late))) }
        else if half(early) { (Sign::Sun, tr("Sol da manhã"), with("{}% do meu tempo no PC foi antes do meio-dia.", &pct(early))) }
        else if half(of[0]) { (Sign::Compass, tr("Explorador de abas"), with("{}% do meu tempo no PC foi no navegador.", &pct(of[0]))) }
        else if first(Sort::Play) { (Sign::Pad, tr("Mestre do controle"), with("Os jogos ficaram na frente de tudo, com {}.", &span(of[1]))) }
        else if most >= 50 { (Sign::Again, tr("Modo repetição"), with("A mesma música tocou {} vezes.", &most.to_string())) }
        else if first(Sort::Talk) { (Sign::Chat, tr("Bom de papo"), with("As conversas ficaram na frente de tudo, com {}.", &span(of[2]))) }
        else if first(Sort::Make) { (Sign::Pen, tr("Mente criativa"), with("Os apps de criação ficaram na frente de tudo, com {}.", &span(of[3]))) }
        else if half(weekend) { (Sign::Calendar, tr("Dono do sábado"), with("{}% do meu tempo no PC foi no fim de semana.", &pct(weekend))) }
        else { (Sign::Star, tr("Faz de tudo"), tr("Um pouco de cada coisa, sem nada passar na frente.").to_string()) };
    Some((s, [tr("Meu perfil da semana").into(), name.into(), why]))
}
fn dates(from: i64) -> String {
    let ((a, m), (b, n)) = (date(from), date(from + 6));
    let say = |d: u32, m: u32| { let t = tr(dados::MONTHS[m as usize - 1]); if en() { format!("{t} {d}") } else { format!("{d} de {t}") } };
    format!("{} {} {}", say(a, m), tr("a"), say(b, n))
}
/// A semana inteira em um dia so, sem os apps escondidos.
pub fn total(b: &Book, from: i64, hide: &[String]) -> Day {
    let mut all = Day::default();
    for (_, d) in b.days.range(from..from + 7) { all.add(d); }
    all.apps.retain(|k, _| !hide.contains(k));
    all
}
/// Os apps, do mais usado para o menos.
pub fn ranked(d: &Day) -> Vec<(&String, &Used)> { let mut v: Vec<_> = d.apps.iter().filter(|a| a.1.secs >= 60).collect(); v.sort_by(|a, b| b.1.secs.cmp(&a.1.secs).then(a.0.cmp(b.0))); v }
/// O cartao da semana que comeca em `from`, ainda sem os icones; None: nada contado nela.
pub fn poster(b: &Book, from: i64, w: &Week) -> Option<Poster> {
    let all = total(b, from, &w.hide);
    if all.total() < 60 && all.songs.is_empty() { return None; }
    let each: Vec<u32> = (0..7).map(|i| b.days.get(&(from + i)).map_or(0, Day::total)).collect();
    let top = each.iter().copied().max().unwrap_or(0).max(1);
    let best = each.iter().position(|n| *n == top);
    let mut songs: Vec<(&String, &u32)> = all.songs.iter().collect();
    songs.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let songs = songs.into_iter().take(4).map(|(k, n)| { let (t, a) = k.split_once('\n').unwrap_or((k, "")); [t.to_string(), a.to_string(), if *n == 1 { tr("1 vez").into() } else { with("{} vezes", &n.to_string()) }] }).collect();
    let apps = ranked(&all);
    let most = apps.first().map_or(1, |a| a.1.secs).max(1) as f32;
    const SHORT: [&str; 7] = ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"];
    let title = w.title.trim();
    Some(Poster {
        title: if title.is_empty() { tr("Minha semana").into() } else { title.into() },
        dates: dates(from), tag: String::new(),
        kind: if w.kind { kind(&all, each[5] + each[6]) } else { None },
        songs: (tr("Mais ouvidas").into(), if w.songs { songs } else { Vec::new() }),
        apps: (tr("Apps mais usados").into(), if w.apps { apps.iter().take(3).map(|(k, u)| (if u.name.is_empty() { k.to_string() } else { u.name.clone() }, span(u.secs), u.secs as f32 / most, None)).collect() } else { Vec::new() }),
        time: (w.time && all.total() >= 60).then(|| ([tr("Tempo no PC").into(), span(all.total()), with("Dia mais ativo: {}", tr(dados::WEEK[(best.unwrap_or(0) + 1) % 7]))], (0..7).map(|i| (tr(SHORT[i]).to_string(), span(each[i]), each[i] as f32 / top as f32)).collect())),
        foot: [crate::casa::NAME.into(), tr("Feito no meu PC").into()], color: w.color, shine: 0.68 * w.shine.min(200) as f32 / 100.0,
    })
}
/// Uma semana de mentira, para a pessoa ver como fica antes de ligar.
pub fn sample(from: i64) -> Book {
    let mut b = Book::default();
    for (i, m) in [250u32, 300, 220, 270, 140, 370, 330].into_iter().enumerate() {
        let mut d = Day::default();
        let late = m * 58 / 100;
        for (h, n) in [(15, m - late), (20, late / 3), (21, late / 3), (22, late - late / 3 * 2)] { d.hours[h] = n * 60; if h >= 20 { d.tuned[h] = n * 50; } }
        for (k, name, part) in [("a1", tr("Navegador"), 372), ("a2", tr("Jogos"), 261), ("a3", tr("Conversas"), 162)] { d.apps.insert(k.into(), Used { name: name.into(), target: String::new(), secs: m * 60 * part / 1000 }); }
        b.days.insert(from + i as i64, d);
    }
    for (t, n) in [("Noite de Vidro\nBanda Aurora", 42), ("Maré Lilás\nLia Neon", 35), ("Depois da Chuva\nOs Satélites", 28), ("Luz na Janela\nDuo Prisma", 21)] { b.days.get_mut(&from).unwrap().songs.insert(t.into(), n); }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    fn day(hours: &[(usize, u32, u32)], apps: &[(&str, &str, u32)], songs: &[(&str, u32)]) -> Day {
        let mut d = Day::default();
        for (h, all, tuned) in hours { (d.hours[*h], d.tuned[*h]) = (*all, *tuned); }
        for (k, t, s) in apps { d.apps.insert(k.to_string(), Used { name: k.to_uppercase(), target: t.to_string(), secs: *s }); }
        for (k, n) in songs { d.songs.insert(k.to_string(), *n); }
        d
    }
    fn paths(n: &str) -> Paths {
        let r = std::env::temp_dir().join(format!("glass-total-semana-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        Paths { winrust: r.join("winrust"), data: r.join("data"), terminals: vec![], sandbox: true }
    }
    /// A contagem de verdade, por pouco mais de um minuto, e os cartoes prontos: GLASS_TOTAL_SEMANA=pasta cargo test conta_de_verdade
    #[test]
    fn conta_de_verdade() {
        let Some(dir) = std::env::var_os("GLASS_TOTAL_SEMANA").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let p = paths("de-verdade");
        want(&p, &Week { on: true, ..Default::default() });
        std::thread::sleep(Duration::from_secs(75));
        want(&p, &Week::default());
        let b = load(&p);
        for d in b.days.values() { println!("{} s no PC, {} s com musica, {} apps, {} musicas", d.total(), d.tuned.iter().sum::<u32>(), d.apps.len(), d.songs.len()); }
        let from = monday(today(dados::now()));
        for (n, b, color) in [("contado", b, 0), ("exemplo", sample(from), 3)] {
            let Some(c) = poster(&b, from, &Week { color, ..Default::default() }) else { continue };
            let t = Instant::now();
            let px = crate::cartaz::draw(&c);
            println!("{n}: {} ms", t.elapsed().as_millis());
            crate::recorte::png(&dir.join(format!("{n}.png")), &eframe::egui::ColorImage::from_rgba_unmultiplied([crate::cartaz::W, crate::cartaz::H], &px)).unwrap();
        }
        let _ = std::fs::remove_dir_all(p.data.parent().unwrap());
    }
    #[test]
    fn a_semana_comeca_na_segunda() {
        let n = number;
        assert_eq!((n(1970, 1, 1), n(2027, 1, 2)), (0, 20820));
        assert_eq!((monday(n(2027, 1, 2)), monday(n(2026, 12, 28)), monday(n(2027, 1, 3)), monday(n(2027, 1, 4))), (n(2026, 12, 28), n(2026, 12, 28), n(2026, 12, 28), n(2027, 1, 4)));
        for d in [n(2026, 12, 31), n(2027, 1, 1), n(2028, 2, 29), n(2028, 3, 1)] { let (a, m) = date(d); assert!([n(2026, m, a), n(2027, m, a), n(2028, m, a)].contains(&d)); }
        assert_eq!(dates(n(2026, 12, 28)), "28 de dezembro a 3 de janeiro");
    }
    #[test]
    fn cada_perfil_sai_da_sua_regra() {
        let is = |d: &Day, weekend| kind(d, weekend).map(|k| k.0);
        let mid = (14, 10_000, 0);
        assert_eq!(is(&day(&[(14, 3000, 0)], &[], &[]), 0), None, "menos de uma hora");
        assert_eq!(is(&day(&[(14, 4000, 0), (22, 3000, 2000), (1, 3000, 1500)], &[], &[]), 0), Some(Sign::Owl));
        assert_eq!(is(&day(&[(14, 4000, 0), (22, 6000, 100)], &[], &[]), 0), Some(Sign::Star), "de noite, mas sem musica");
        assert_eq!(is(&day(&[(8, 6000, 0), (15, 4000, 0)], &[], &[]), 0), Some(Sign::Sun));
        assert_eq!(is(&day(&[mid], &[("chrome", "", 4000), ("firefox", "", 1500)], &[]), 0), Some(Sign::Compass), "os navegadores somam");
        assert_eq!(is(&day(&[mid], &[("chrome", "", 3000), ("hades", r"D:\Steam\steamapps\common\Hades\hades.exe", 4000)], &[]), 0), Some(Sign::Pad));
        assert_eq!(is(&day(&[mid], &[("chrome", "", 3000)], &[("a\nb", 50)]), 0), Some(Sign::Again));
        assert_eq!(is(&day(&[mid], &[("discord", "", 3000), ("5319275a.whatsappdesktop", "", 1500), ("chrome", "", 4000)], &[]), 0), Some(Sign::Chat));
        assert_eq!(is(&day(&[mid], &[("code", "", 4000), ("chrome", "", 3000)], &[]), 0), Some(Sign::Pen));
        assert_eq!(is(&day(&[mid], &[("code", "", 4000), ("banco", "", 4500)], &[]), 0), Some(Sign::Star), "outro app na frente");
        assert_eq!(is(&day(&[mid], &[], &[]), 6000), Some(Sign::Calendar));
    }
    #[test]
    fn uma_musica_conta_depois_de_ouvida() {
        let m = |t: &str, pos: f32, playing, app: &str, album: &str| Music { title: t.into(), artist: "x".into(), album: album.into(), playing, pos, len: 200.0, app: app.into(), ..Default::default() };
        let mut e = Ear::default();
        let mut go = |m: &Music, n: usize| (0..n).filter_map(|_| e.step(Some(m), 2.0)).count();
        assert_eq!(go(&m("a", 5.0, true, "Spotify.exe", ""), 14), 0, "28 segundos ainda nao");
        assert_eq!(go(&m("a", 40.0, false, "Spotify.exe", ""), 50), 0, "em pausa nao conta");
        assert_eq!(go(&m("a", 40.0, true, "Spotify.exe", ""), 50), 1, "uma vez so");
        assert_eq!(go(&m("a", 190.0, true, "Spotify.exe", ""), 3), 0);
        assert_eq!(go(&m("a", 1.0, true, "Spotify.exe", ""), 20), 1, "recomecou");
        assert_eq!(go(&m("b", 1.0, true, "Spotify.exe", ""), 20), 1);
        assert_eq!(go(&m("video", 1.0, true, "Chrome", ""), 60), 0, "video do navegador");
        assert_eq!(go(&m("faixa", 1.0, true, "308046B0AF4A39CB", "Disco"), 20), 1, "YouTube Music no Firefox");
    }
    #[test]
    fn guarda_junta_e_apaga() {
        let p = paths("arquivo");
        let d = |n| { let mut b = Book::default(); b.days.insert(n, day(&[(10, 60, 30)], &[("a", "x", 60), ("b", "y", 60)], &[("s\nt", 1)])); b };
        let mut t = Tally { new: d(100), ..Default::default() };
        t.flush(&p);
        assert!(t.had && t.new.days.is_empty() && load(&p) == d(100));
        t.new = d(100);
        t.flush(&p);
        assert_eq!((load(&p).days[&100].hours[10], load(&p).days[&100].apps["a"].secs, load(&p).days[&100].songs["s\nt"]), (120, 120, 2));
        // Escondido: sai do que ja foi contado e do que estava na mao.
        forget(&p, "a").unwrap();
        (t.new, t.hide) = (d(101), vec!["a".into()]);
        t.flush(&p);
        assert!(load(&p).days.values().all(|d| !d.apps.contains_key("a") && d.apps.contains_key("b")) && load(&p).days.len() == 2);
        // Apagado: a sobra do ultimo minuto nao traz nada de volta, e a contagem recomeca do zero.
        t.new = d(101);
        erase(&p).unwrap();
        erase(&p).unwrap();
        t.flush(&p);
        assert!(stamp(&p).is_none());
        t.new = d(140);
        t.flush(&p);
        assert_eq!(load(&p).days.len(), 1);
        // So as ultimas semanas ficam.
        t.new = d(140 + KEEP);
        t.flush(&p);
        assert_eq!(load(&p).days.keys().copied().collect::<Vec<_>>(), [140 + KEEP]);
        std::fs::write(file(&p), "estragado").unwrap();
        assert_eq!(load(&p), Book::default());
        let _ = std::fs::remove_dir_all(p.data.parent().unwrap());
    }
    #[test]
    fn o_cartao_segue_os_ajustes() {
        let from = number(2026, 12, 28);
        let (b, mut w) = (sample(from), Week::default());
        let p = poster(&b, from, &w).unwrap();
        assert_eq!((p.title.as_str(), p.kind.as_ref().unwrap().0, p.songs.1.len(), p.apps.1.len()), ("Minha semana", Sign::Owl, 4, 3));
        let (head, days) = p.time.as_ref().unwrap();
        assert_eq!((head[1].as_str(), head[2].as_str(), days[5].2, days[5].1.as_str()), ("31h20", "Dia mais ativo: sábado", 1.0, "6h10"));
        assert_eq!((p.songs.1[0][2].as_str(), p.apps.1[0].1.as_str()), ("42 vezes", "11h39"));
        (w.title, w.kind, w.songs, w.hide, w.time) = (" Jeff ".into(), false, false, vec!["a1".into()], false);
        let p = poster(&b, from, &w).unwrap();
        assert!(p.title == "Jeff" && p.kind.is_none() && p.songs.1.is_empty() && p.time.is_none() && p.apps.1[0].0 == "Jogos" && p.apps.1[0].2 == 1.0);
        assert!(poster(&b, from + 7, &w).is_none(), "semana sem nada");
    }
}
