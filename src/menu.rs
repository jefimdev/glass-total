//! O menu Iniciar: os apps instalados, a busca, o lugar de cada item e o teclado.
use crate::{apply::Paths, config::{Menu, State}, desenho::{area, Area}};
use std::{sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, Arc, Mutex}, time::Instant};
use windows::{core::{w, Result, PWSTR}, Win32::{System::{Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED}, Power::SetSuspendState, Shutdown::LockWorkStation}, UI::Shell::*}};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Entry { pub name: String, pub target: String, plain: String }
impl Entry { pub fn new(name: &str, target: &str) -> Entry { Entry { name: name.into(), target: target.into(), plain: plain(name) } } }

static LIST: Mutex<Option<Arc<Vec<Entry>>>> = Mutex::new(None);
static VERSION: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
pub fn version() -> u64 { VERSION.load(Relaxed) }
/// None: ainda procurando.
pub fn apps() -> Option<Arc<Vec<Entry>>> { LIST.lock().unwrap_or_else(|e| e.into_inner()).clone() }
/// Le de novo a lista de apps, fora da linha do desenho.
pub fn refresh() {
    if BUSY.swap(true, Relaxed) { return; }
    let go = || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        if let Ok(v) = installed() {
            let mut l = LIST.lock().unwrap_or_else(|e| e.into_inner());
            let icons: Vec<String> = v.iter().map(|e| e.target.clone()).collect();
            if l.as_deref() != Some(&v) { *l = Some(Arc::new(v)); VERSION.fetch_add(1, Relaxed); }
            drop(l);
            crate::figuras::warm(icons.into_iter());
        }
        BUSY.store(false, Relaxed);
    };
    if std::thread::Builder::new().name("apps".into()).spawn(go).is_err() { BUSY.store(false, Relaxed); }
}

/// A pasta de aplicativos do Windows: programas comuns e da loja, com o nome que a pessoa conhece.
fn installed() -> Result<Vec<Entry>> {
    unsafe {
        let text = |s: PWSTR| { let t = s.to_string().unwrap_or_default(); CoTaskMemFree(Some(s.0 as _)); t };
        let f: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let e: IEnumShellItems = f.BindToHandler(None, &BHID_EnumItems)?;
        let mut v = Vec::new();
        loop {
            let (mut one, mut n) = ([None], 0);
            if e.Next(&mut one, Some(&mut n)).is_err() || n == 0 { break; }
            let Some(i) = one[0].take() else { break };
            let (Ok(name), Ok(id)) = (i.GetDisplayName(SIGDN_NORMALDISPLAY), i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)) else { continue };
            let x = Entry::new(&text(name), &format!("shell:AppsFolder\\{}", text(id)));
            if keep(&x) { v.push(x); }
        }
        v.sort_by(|a: &Entry, b| a.plain.cmp(&b.plain));
        v.dedup_by(|a, b| a.target == b.target);
        Ok(v)
    }
}
/// Sites, manuais e desinstaladores que os programas largam no menu ficam de fora.
fn keep(e: &Entry) -> bool {
    let t = e.target.to_lowercase();
    !e.name.trim().is_empty() && !t.contains("http:") && !t.contains("https:") && !["uninstall", "desinstalar"].iter().any(|w| e.plain.starts_with(w))
        && ![".txt", ".pdf", ".htm", ".html", ".chm", ".url"].iter().any(|x| t.ends_with(x))
}

/// Sem acento e em minusculas, para a busca.
pub fn plain(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c { 'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'í' | 'ì' | 'î' | 'ï' => 'i', 'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o', 'ú' | 'ù' | 'û' | 'ü' => 'u', 'ç' => 'c', 'ñ' => 'n', c => c }).collect()
}
fn times(s: &State, e: &Entry) -> u32 { s.used.get(&e.target).copied().unwrap_or(0) }
/// Primeiro o que comeca com o texto, depois palavras que comecam com ele, depois o resto; no empate, o mais usado.
pub fn find(all: &[Entry], query: &str, s: &State) -> Vec<usize> {
    let q = plain(query.trim());
    if q.is_empty() { return Vec::new(); }
    let words: Vec<&str> = q.split_whitespace().collect();
    let rank = |e: &Entry| {
        let starts = |w: &str| e.plain.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(w));
        if e.plain.starts_with(&q) { Some(0) } else if words.iter().all(|w| starts(w)) { Some(1) } else if words.iter().all(|w| e.plain.contains(w)) { Some(2) } else { None }
    };
    let mut v: Vec<_> = all.iter().enumerate().filter_map(|(i, e)| rank(e).map(|r| (r, u32::MAX - times(s, e), i))).collect();
    v.sort();
    v.into_iter().map(|x| x.2).collect()
}

#[derive(Clone, PartialEq, Debug)]
pub enum Cell { Title(&'static str), Hint(&'static str), Tile(usize), Row(usize) }
impl Cell { pub fn app(&self) -> Option<usize> { match self { Cell::Tile(i) | Cell::Row(i) => Some(*i), _ => None } } }

/// O lugar de cada item na lista, e a altura total. A lista rola dentro da janela.
pub fn layout(m: &Menu, all: Option<&[Entry]>, s: &State, query: &str, w: f32) -> (Vec<(Area, Cell)>, f32) {
    let (mut v, mut y) = (Vec::new(), 0.0);
    let line = m.icon.max(20.0) * 0.72 + 14.0;
    let Some(all) = all else { return (vec![(area(0.0, 0.0, w, 40.0), Cell::Hint("Procurando os apps"))], 40.0) };
    if !query.trim().is_empty() {
        for i in find(all, query, s).into_iter().take(60) { v.push((area(0.0, y, w, line), Cell::Row(i))); y += line; }
        if v.is_empty() { v.push((area(0.0, 0.0, w, 40.0), Cell::Hint("Nenhum app com esse nome"))); y = 40.0; }
        return (v, y);
    }
    let cols = m.cols.clamp(2, 12) as usize;
    let (cw, ch) = (w / cols as f32, m.icon + 40.0);
    let grid = |v: &mut Vec<(Area, Cell)>, y: &mut f32, t: &'static str, list: &[usize]| {
        v.push((area(0.0, *y, w, 28.0), Cell::Title(t)));
        *y += 28.0;
        for (n, i) in list.iter().enumerate() { v.push((area((n % cols) as f32 * cw, *y + (n / cols) as f32 * ch, cw, ch), Cell::Tile(*i))); }
        *y += list.len().div_ceil(cols) as f32 * ch + 6.0;
    };
    let pins: Vec<usize> = s.start.iter().filter_map(|t| all.iter().position(|e| e.target == *t)).collect();
    grid(&mut v, &mut y, "Fixados", &pins);
    if pins.is_empty() { v.push((area(0.0, y - 6.0, w, 34.0), Cell::Hint("Botão direito em um app para fixar aqui"))); y += 34.0; }
    if m.frequent {
        let mut u: Vec<usize> = (0..all.len()).filter(|i| times(s, &all[*i]) > 0 && !pins.contains(i)).collect();
        u.sort_by_key(|i| u32::MAX - times(s, &all[*i]));
        u.truncate(cols);
        if !u.is_empty() { grid(&mut v, &mut y, "Mais usados", &u); }
    }
    if m.all {
        v.push((area(0.0, y, w, 28.0), Cell::Title("Todos os apps")));
        y += 28.0;
        for i in 0..all.len() { v.push((area(0.0, y, w, line), Cell::Row(i))); y += line; }
    }
    (v, y)
}
/// O proximo item na direcao da seta; `sel` conta so os itens que abrem algo.
pub fn step(cells: &[(Area, Cell)], sel: usize, dx: i32, dy: i32) -> usize {
    let v: Vec<Area> = cells.iter().filter(|c| c.1.app().is_some()).map(|c| c.0).collect();
    let Some(a) = v.get(sel) else { return 0 };
    if dx != 0 { return (sel as i64 + dx as i64).clamp(0, v.len() as i64 - 1) as usize; }
    let far = |b: &Area| ((b.y - a.y).abs(), (b.x + b.w / 2.0 - a.x - a.w / 2.0).abs());
    v.iter().enumerate().filter(|(_, b)| (b.y - a.y) * dy as f32 > 1.0).min_by(|x, y| far(x.1).partial_cmp(&far(y.1)).unwrap()).map_or(sel, |x| x.0)
}

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
pub enum Power { Lock, Sleep, Leave, Restart, Off }
/// Botao, simbolo, nome e a pergunta (vazia: age no primeiro clique).
pub const POWER: [(Power, &str, &str, &str); 5] = [(Power::Lock, "\u{E72E}", "Bloquear", ""), (Power::Sleep, "\u{E708}", "Suspender", ""), (Power::Leave, "\u{F3B1}", "Sair da conta", "Clique de novo para sair da conta"),
    (Power::Restart, "\u{E777}", "Reiniciar", "Clique de novo para reiniciar"), (Power::Off, "\u{E7E8}", "Desligar o PC", "Clique de novo para desligar")];
pub fn power(p: Power, paths: &Paths) {
    // Nos testes, so anota o que faria.
    if paths.sandbox { let _ = std::fs::write(paths.state_file().with_file_name("energia.txt"), format!("{p:?}")); return; }
    // Sem forcar: um programa com trabalho por salvar ainda pode segurar.
    let run = |a: &[&str]| { use std::os::windows::process::CommandExt; let _ = std::process::Command::new("shutdown.exe").args(a).creation_flags(0x0800_0000).spawn(); };
    match p {
        Power::Lock => unsafe { let _ = LockWorkStation(); },
        Power::Sleep => { std::thread::spawn(|| unsafe { let _ = SetSuspendState(false, false, false); }); }
        Power::Leave => run(&["/l"]),
        Power::Restart => run(&["/r", "/t", "0"]),
        Power::Off => run(&["/s", "/t", "0"]),
    }
}

/// O app de configuracoes do WinRust; sem ele, o do Windows.
pub fn settings() -> String {
    let app = std::env::var_os("ProgramFiles").map(|p| std::path::PathBuf::from(p).join(r"rust-settings\rust-settings.exe"));
    app.filter(|p| p.is_file()).map_or("ms-settings:".into(), |p| p.to_string_lossy().into_owned())
}

/// O menu aberto.
#[derive(Clone)]
pub struct Open { pub mon: isize, /** o botao que abriu, na tela */ pub x: i32, pub field: crate::campo::Field, pub sel: usize, /** onde a lista deve parar */ pub scroll: f32, /** onde ela esta agora */ pub drawn: f32, pub moved: Instant, /** a barra de rolagem na mao: a distancia do mouse ao alto dela */ pub grip: Option<f32>, /** o clique comecou na busca ou na barra de rolagem */ pub held: bool, pub armed: Option<(Power, Instant)>, pub focused: bool, pub born: Instant, /** o cursor de texto comeca aceso daqui */ pub blink: Instant }
impl Open {
    pub fn new(mon: isize, x: i32) -> Open { Open { mon, x, field: Default::default(), sel: 0, scroll: 0.0, drawn: 0.0, moved: Instant::now(), grip: None, held: false, armed: None, focused: false, born: Instant::now(), blink: Instant::now() } }
    /// Pega a barra de rolagem: nela, segue o mouse; fora dela, vem para o mouse.
    pub fn grab(&mut self, l: Area, total: f32, y: f32) {
        let Some(t) = crate::desenho::menu_thumb(l, total, self.drawn) else { return };
        self.grip = Some(if y >= t.y && y < t.y + t.h { y - t.y } else { t.h / 2.0 });
        self.pull(l, total, y);
    }
    pub fn pull(&mut self, l: Area, total: f32, y: f32) {
        if let Some(g) = self.grip { self.scroll = crate::desenho::menu_scroll(l, total, y - g); self.drawn = self.scroll; }
    }
    /// Desliza ate `scroll`, no mesmo tempo em qualquer taxa de quadros.
    pub fn glide(&mut self, now: Instant) {
        let t = (now - self.moved).as_secs_f32().min(0.05);
        self.moved = now;
        let left = self.scroll - self.drawn;
        self.drawn = if left.abs() < 0.5 { self.scroll } else { self.drawn + left * (1.0 - (-t / 0.05).exp()) };
    }
    /// Um botao de energia: true quando e para agir.
    pub fn press(&mut self, p: Power, now: Instant) -> bool {
        let ask = POWER.iter().any(|x| x.0 == p && !x.3.is_empty());
        if !ask || self.armed.is_some_and(|a| a.0 == p && now - a.1 < ARMED) { return true; }
        self.armed = Some((p, now));
        false
    }
    /// Rola ate o item escolhido aparecer.
    pub fn reveal(&mut self, cells: &[(Area, Cell)], tall: f32, total: f32) {
        if let Some(a) = cells.iter().filter(|c| c.1.app().is_some()).nth(self.sel).map(|c| c.0) {
            if a.y < self.scroll { self.scroll = if self.sel == 0 { 0.0 } else { a.y }; }
            if a.y + a.h > self.scroll + tall { self.scroll = a.y + a.h - tall; }
        }
        self.scroll = self.scroll.clamp(0.0, (total - tall).max(0.0));
    }
}
pub const ARMED: std::time::Duration = std::time::Duration::from_secs(4);

pub fn sample() -> (Vec<Entry>, State) {
    let win = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
    let v: Vec<Entry> = [(crate::idioma::tr("Bloco de Notas"), "notepad.exe"), (crate::idioma::tr("Calculadora"), "x1"), (crate::idioma::tr("Configurações"), "x2"), (crate::idioma::tr("Editor de Registro"), "regedit.exe"), (crate::idioma::tr("Explorador"), "explorer.exe"), (crate::idioma::tr("Fotos"), "x3"), (crate::idioma::tr("Música"), "x4"), ("Terminal", "x5")]
        .iter().map(|(n, t)| Entry::new(n, &format!("{win}\\{t}"))).collect();
    let s = State { start: v.iter().take(5).map(|e| e.target.clone()).collect(), used: v.iter().skip(5).map(|e| (e.target.clone(), 3)).collect(), ..Default::default() };
    (v, s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn busca_ignora_acento_e_aprende() {
        let all: Vec<Entry> = ["Configurações", "Gerenciador de Configuração", "Paint", "Microsoft Paint 3D", "Reconfigurar"].iter().map(|n| Entry::new(n, n)).collect();
        let mut s = State::default();
        assert_eq!(find(&all, "configuraco", &s), [0]);
        assert_eq!(find(&all, "CONFIG", &s), [0, 1, 4]);
        assert_eq!(find(&all, "paint micro", &s), [3]);
        assert!(find(&all, "  ", &s).is_empty() && find(&all, "zzz", &s).is_empty());
        assert_eq!(find(&all, "pa", &s), [2, 3]);
        let all: Vec<Entry> = ["Nota A", "Nota B"].iter().map(|n| Entry::new(n, n)).collect();
        s.used.insert("Nota B".into(), 2);
        assert_eq!(find(&all, "nota", &s), [1, 0], "o mais usado vem antes");
    }
    #[test]
    fn menu_teclado_e_rolagem() {
        let (all, s) = sample();
        let m = Menu { cols: 3, ..Default::default() };
        let (c, total) = layout(&m, Some(&all), &s, "", 300.0);
        // 5 fixados (3 + 2), 3 usados, 8 na lista.
        assert_eq!(c.iter().filter(|x| x.1.app().is_some()).count(), 16);
        assert_eq!((step(&c, 0, 1, 0), step(&c, 0, -1, 0), step(&c, 1, 0, 1), step(&c, 4, 0, 1), step(&c, 0, 0, -1), step(&c, 15, 0, 1)), (1, 0, 4, 6, 0, 15));
        let mut o = Open::new(0, 0);
        o.sel = 15;
        o.reveal(&c, 200.0, total);
        assert!((o.scroll - (total - 200.0)).abs() < 0.1);
        o.sel = 0;
        o.reveal(&c, 200.0, total);
        assert_eq!(o.scroll, 0.0);
        // Arrastar a barra: pegar nela nao pula, o fim chega no fim, e fora dela vai ate o mouse.
        let l = area(16.0, 74.0, 300.0, 200.0);
        let t = crate::desenho::menu_thumb(l, total, 0.0).unwrap();
        o.grab(l, total, t.y + 5.0); assert_eq!((o.grip, o.drawn), (Some(5.0), 0.0));
        o.pull(l, total, 9999.0); assert!((o.drawn - (total - 200.0)).abs() < 0.1 && o.scroll == o.drawn);
        o.pull(l, total, -50.0); assert_eq!(o.drawn, 0.0);
        o.grip = None; o.pull(l, total, 200.0); assert_eq!(o.drawn, 0.0, "solta");
        o.grab(l, total, 174.0); assert!((o.drawn - (total - 200.0) / 2.0).abs() < 0.5, "meio da faixa, meio da lista");
        let t = crate::desenho::menu_thumb(l, total, o.drawn).unwrap(); assert!((t.y + t.h / 2.0 - 174.0).abs() < 0.5);
        assert!(crate::desenho::menu_thumb(l, 150.0, 0.0).is_none());
        o.grip = None;
        // Desliza sem passar do ponto, e chega.
        (o.scroll, o.drawn) = (90.0, 0.0);
        let (mut at, mut last) = (o.moved, 0.0);
        for n in 0..30 { at += std::time::Duration::from_millis(16); o.glide(at); assert!(o.drawn >= last && o.drawn <= 90.0); if n == 0 { assert!(o.drawn > 15.0 && o.drawn < 45.0); } last = o.drawn; }
        assert_eq!(o.drawn, 90.0);
        assert!(matches!(layout(&m, Some(&all), &s, "zzz", 300.0).0[0].1, Cell::Hint(_)));
        assert!(matches!(layout(&m, None, &s, "", 300.0).0[0].1, Cell::Hint(_)));
    }
    #[test]
    fn energia_pede_confirmacao() {
        let (mut o, t) = (Open::new(0, 0), Instant::now());
        assert!(o.press(Power::Lock, t));
        assert!(!o.press(Power::Off, t));
        assert!(!o.press(Power::Restart, t), "outro botao pede de novo");
        assert!(!o.press(Power::Off, t));
        assert!(!o.press(Power::Off, t + ARMED), "passou o tempo");
        assert!(o.press(Power::Off, t + ARMED + ARMED / 2));
    }
    #[test]
    fn acha_os_apps_do_windows() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let v = installed().unwrap();
        assert!(v.len() > 10 && v.iter().all(|e| e.target.starts_with("shell:AppsFolder\\")), "{}", v.len());
    }
}
