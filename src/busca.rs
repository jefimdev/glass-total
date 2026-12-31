//! O que a busca do menu acha alem dos apps: arquivos, contas e comandos.
//! Os nomes dos arquivos ficam so na memoria deste PC, e a procura roda fora da linha do desenho: digitar nunca espera o disco.
use crate::{apply::Paths, config::Menu, idioma::{en, tr}, menu::{matches, plain, power, rank, Power}};
use std::{collections::{HashMap, VecDeque}, path::{Path, PathBuf}, sync::{Arc, Condvar, Mutex, MutexGuard, Once}, time::{Duration, Instant, UNIX_EPOCH}};
use windows::Win32::{Foundation::HWND, System::{Com::CoTaskMemFree, Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN}}, UI::Shell::*};

/// Um arquivo ou pasta achado.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct File { pub name: String, /** a pasta em que ele esta */ pub folder: String, /** a pasta em poucas palavras: Documentos › Trabalho */ pub place: String, /** de quem vem o icone: um por tipo de arquivo */ pub icon: String, plain: String }
/// O tipo de um arquivo, para o desenho e a cor. None: ele usa o proprio icone.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Folder, Text, Sheet, Slides, Pdf, Image, Music, Video, Zip, Code, Other }
impl File { pub fn kind(&self) -> Option<Kind> {
        if self.icon.starts_with("shell:") { return Some(Kind::Folder); }
        Some(match self.plain.rsplit_once('.').map_or("", |e| e.1) {
            "exe" | "lnk" | "url" | "ico" | "msi" | "appref-ms" => return None,
            "doc" | "docx" | "odt" | "rtf" | "txt" | "md" => Kind::Text, "xls" | "xlsx" | "xlsm" | "ods" | "csv" => Kind::Sheet, "ppt" | "pptx" | "odp" => Kind::Slides, "pdf" => Kind::Pdf,
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "svg" | "psd" => Kind::Image, "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" => Kind::Music, "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" => Kind::Video,
            "zip" | "rar" | "7z" | "gz" | "tar" => Kind::Zip, "rs" | "js" | "ts" | "py" | "html" | "css" | "json" | "c" | "cpp" | "cs" | "java" | "bat" | "cmd" | "ps1" | "sh" => Kind::Code, _ => Kind::Other,
        })
    }
    pub fn path(&self) -> String { Path::new(&self.folder).join(&self.name).to_string_lossy().into_owned() } }
/// Um item da busca que nao e um app.
#[derive(Clone, PartialEq, Debug)]
pub enum Extra { /** o resultado, como se le e como se copia */ Sum(String, String), /** a posicao em COMMANDS */ Do(usize), /** o que foi digitado depois de > */ Run(String), File(File) }
impl Extra {
    /// Desliga, apaga ou pode apagar: so age na segunda vez.
    pub fn asks(&self) -> bool { match self { Extra::Do(n) => COMMANDS.get(*n).is_some_and(|c| c.asks), Extra::Run(s) => !harmless(s), _ => false } }
}
/// Os arquivos achados para a busca da vez.
#[derive(Clone, Default, Debug)]
pub struct Found { /** muda a cada resposta */ pub n: u64, query: String, files: Vec<File> }
impl Found {
    /// Os que ainda servem ao que esta escrito agora, enquanto a resposta nova nao chega.
    pub fn files<'a>(&'a self, query: &'a str) -> impl Iterator<Item = &'a File> { self.files.iter().filter(move |f| matches(&f.plain, query)) }
    /// Ainda falta a resposta para este texto.
    pub fn late(&self, m: &Menu, query: &str) -> bool { asked(m, query).is_some_and(|q| q != self.query) }
}

pub enum Act { Power(Power), Open(&'static str), /** este programa, com estes argumentos */ Me(&'static [&'static str]), Trash }
pub struct Command { pub glyph: &'static str, pub name: &'static str, /** outros jeitos de procurar, ja sem acento */ words: &'static str, pub asks: bool, act: Act }
const fn cmd(glyph: &'static str, name: &'static str, words: &'static str, act: Act) -> Command { Command { glyph, name, words, asks: matches!(act, Act::Trash | Act::Power(Power::Off | Power::Restart | Power::Leave)), act } }
pub const COMMANDS: [Command; 19] = [
    cmd("\u{E72E}", "Bloquear", "travar lock", Act::Power(Power::Lock)), cmd("\u{E708}", "Suspender", "dormir sleep", Act::Power(Power::Sleep)), cmd("\u{F3B1}", "Sair da conta", "logoff sign out", Act::Power(Power::Leave)),
    cmd("\u{E777}", "Reiniciar", "restart reboot", Act::Power(Power::Restart)), cmd("\u{E7E8}", "Desligar o PC", "shutdown shut down", Act::Power(Power::Off)),
    cmd("\u{E74D}", "Esvaziar a Lixeira", "limpar lixo empty recycle bin", Act::Trash), cmd("\u{E74D}", "Abrir a Lixeira", "lixo open recycle bin", Act::Open("shell:RecycleBinFolder")),
    cmd("\u{E9D9}", "Gerenciador de Tarefas", "task manager processos", Act::Open("taskmgr.exe")), cmd("\u{E722}", "Captura de tela", "print screenshot foto", Act::Me(&["--recortar"])), cmd("\u{E8D2}", "Copiar texto da tela", "ocr copy text", Act::Me(&["--recortar", "texto"])),
    cmd("\u{E7C8}", "Gravar a tela", "video gif record screen", Act::Me(&["--recortar", "gravar"])), cmd("\u{E790}", "Painel do Glass Total", "ajustes tema glass total panel", Act::Me(&["--painel"])),
    cmd("\u{E713}", "Configurações do Windows", "ajustes settings", Act::Open("ms-settings:")), cmd("\u{E701}", "Configurações de rede", "wifi wi-fi internet network", Act::Open("ms-settings:network")), cmd("\u{E702}", "Configurações de Bluetooth", "bluetooth fone", Act::Open("ms-settings:bluetooth")),
    cmd("\u{E7F4}", "Configurações de tela", "monitor resolucao display", Act::Open("ms-settings:display")), cmd("\u{E767}", "Configurações de som", "audio volume sound", Act::Open("ms-settings:sound")),
    cmd("\u{E895}", "Atualizações do Windows", "windows update", Act::Open("ms-settings:windowsupdate")), cmd("\u{E71D}", "Desinstalar programas", "remover apps instalados uninstall", Act::Open("ms-settings:appsfeatures"))];
/// Os comandos prontos para o que foi escrito, no maximo quatro.
pub fn commands(query: &str) -> Vec<usize> {
    let q = plain(query.trim());
    if q.chars().count() < 2 { return Vec::new(); }
    let mut v: Vec<(u8, usize)> = COMMANDS.iter().enumerate().filter_map(|(i, c)| rank(&plain(&format!("{} {}", tr(c.name), c.words)), &q).filter(|r| *r < 2).map(|r| (r, i))).collect();
    v.sort();
    v.into_iter().map(|x| x.1).take(4).collect()
}
/// Comandos que so mostram algo. O que nao esta aqui, ou junta mais de um comando, pede confirmacao: nao da para listar tudo o que apaga.
fn harmless(s: &str) -> bool {
    const LOOK: [&str; 17] = ["ipconfig", "ping", "tracert", "nslookup", "systeminfo", "tasklist", "ver", "whoami", "hostname", "dir", "tree", "getmac", "netstat", "winver", "notepad", "calc", "mspaint"];
    let first = s.split_whitespace().next().unwrap_or("").to_lowercase();
    LOOK.contains(&first.strip_suffix(".exe").unwrap_or(&first)) && !s.contains(['&', '|', '<', '>', '^', '%', '"', '(', ')'])
}

/// Faz o que o item pede. Quem chama ja confirmou.
pub fn act(x: &Extra, h: HWND, paths: &Paths) {
    if let Extra::Do(n) = x { if let Some(Command { act: Act::Power(p), .. }) = COMMANDS.get(*n) { return power(*p, paths); } }
    // Nos testes, so anota o que faria.
    if paths.sandbox { let _ = std::fs::write(paths.state_file().with_file_name("busca.txt"), format!("{x:?}")); return; }
    match x {
        Extra::Sum(_, s) => { crate::campo::copy(h, s); }
        Extra::File(f) if f.kind() == Some(Kind::Folder) => crate::mesa::open_folder(&f.path()),
        Extra::File(f) => crate::mesa::open(&f.path()),
        Extra::Run(s) => run(s),
        Extra::Do(n) => match COMMANDS.get(*n).map(|c| &c.act) {
            Some(Act::Open(t)) => crate::mesa::open(t),
            Some(Act::Me(a)) => crate::mesa::spawn(a),
            // Esvaziar pode demorar; a pessoa ja confirmou no menu.
            Some(Act::Trash) => { std::thread::spawn(|| unsafe { let _ = SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION); }); }
            _ => {}
        },
    }
}
/// Em uma janela de comando que fica aberta, na pasta da pessoa.
fn run(s: &str) {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("cmd.exe");
    if let Some(home) = std::env::var_os("USERPROFILE") { c.current_dir(home); }
    let _ = c.raw_arg(format!("/s /k \"{s}\"")).creation_flags(0x10).spawn();
}
/// O programa que abre as pastas neste PC.
fn manager() -> Option<String> {
    use windows::{core::{w, PCWSTR, PWSTR}, Win32::UI::Shell::{AssocQueryStringW, ASSOCF_NONE, ASSOCSTR_EXECUTABLE}};
    // De fabrica a acao padrao de Directory e "none", e a pergunta sem acao falha: vale a "open", a mesma que o Windows usa.
    [PCWSTR::null(), w!("open")].into_iter().find_map(|verb| {
        let (mut v, mut n) = ([0u16; 1024], 1024);
        unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, w!("Directory"), verb, PWSTR(v.as_mut_ptr()), &mut n) }.ok().ok()?;
        Some(String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0)?])).filter(|s| !s.is_empty())
    })
}
fn is_explorer(exe: &str) -> bool { exe.rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe")) }
/// Mostra o arquivo na pasta dele, no gerenciador da pessoa. So o Explorer sabe tambem marcar o arquivo.
pub fn reveal(f: &File) { show(Path::new(&f.path())); }
pub fn show(f: &Path) {
    use std::os::windows::process::CommandExt;
    if let Some(d) = f.parent().filter(|_| manager().is_some_and(|m| !is_explorer(&m))) { return crate::mesa::open_folder(&d.to_string_lossy()); }
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", f.display())).spawn();
}

/// Todos os nomes em dois textos corridos: ocupa pouco e se percorre depressa.
#[derive(Default)]
struct Index { dirs: Vec<String>, items: Vec<Item>, names: String, plains: String }
/// `name` e `plain`: onde cada um termina.
struct Item { dir: u32, name: u32, plain: u32, /** minutos desde 1970 */ when: u32, folder: bool }
/// Ao lado deste arquivo, estas pastas sao geradas: os arquivos de dentro nao sao da pessoa.
const MADE: [(&str, &[&str]); 7] = [("Cargo.toml", &["target"]), ("pom.xml", &["target"]), ("package.json", &["dist", "build", "out"]), ("build.gradle", &["build"]), ("build.gradle.kts", &["build"]), ("CMakeLists.txt", &["build"]), ("composer.json", &["vendor"])];
const MOST: usize = 200_000;
impl Index {
    fn add(&mut self, dir: u32, name: &str, when: u32, folder: bool) {
        self.names.push_str(name);
        self.plains.push_str(&plain(name));
        self.items.push(Item { dir, name: self.names.len() as u32, plain: self.plains.len() as u32, when, folder });
    }
    /// Le as pastas, as de cima primeiro: se passar do limite, fica de fora o que esta mais fundo.
    fn walk(roots: &[PathBuf], most: usize, tidy: bool) -> Index {
        use std::os::windows::fs::MetadataExt;
        let mut x = Index::default();
        let mut next: VecDeque<PathBuf> = roots.iter().cloned().collect();
        while let Some(d) = next.pop_front() {
            let Ok(all) = std::fs::read_dir(&d) else { continue };
            let all: Vec<_> = all.flatten().collect();
            let has = |n: &str| all.iter().any(|e| e.file_name().eq_ignore_ascii_case(n));
            // As marcas que as proprias ferramentas deixam no que geram.
            if tidy && !roots.contains(&d) && (has("CACHEDIR.TAG") || has("pyvenv.cfg")) { continue; }
            let made: Vec<&str> = if tidy { MADE.iter().filter(|m| has(m.0)).flat_map(|m| m.1).copied().collect() } else { Vec::new() };
            let at = x.dirs.len() as u32;
            x.dirs.push(d.to_string_lossy().into_owned());
            for e in &all {
                if x.items.len() >= most { return x.trim(); }
                let (Ok(m), name) = (e.metadata(), e.file_name()) else { continue };
                let name = name.to_string_lossy();
                // Ocultos, de sistema, e as pastas que os programas enchem sozinhos.
                if m.file_attributes() & 6 != 0 || name.starts_with(['.', '$', '~']) || m.is_symlink() { continue; }
                let when = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| (t.as_secs() / 60) as u32);
                x.add(at, &name, when, m.is_dir());
                if m.is_dir() && !(tidy && ["node_modules", "__pycache__"].contains(&&*name)) && !made.iter().any(|m| name.eq_ignore_ascii_case(m)) && !roots.contains(&e.path()) { next.push_back(e.path()); }
            }
        }
        x.trim()
    }
    fn trim(mut self) -> Index { self.dirs.shrink_to_fit(); self.items.shrink_to_fit(); self.names.shrink_to_fit(); self.plains.shrink_to_fit(); self }
    /// Os melhores para o texto; no empate, o mexido por ultimo.
    fn find(&self, q: &str, most: usize) -> Vec<File> {
        let (mut v, mut from) = (Vec::new(), 0);
        for (i, t) in self.items.iter().enumerate() {
            if let Some(r) = rank(&self.plains[from..t.plain as usize], q) { v.push((r, u32::MAX - t.when, i)); }
            from = t.plain as usize;
        }
        if v.len() > most { v.select_nth_unstable(most); v.truncate(most); }
        v.sort_unstable();
        v.into_iter().map(|(_, _, i)| {
            let (t, n) = (&self.items[i], if i == 0 { 0 } else { self.items[i - 1].name as usize });
            let name = self.names[n..t.name as usize].to_string();
            let mut f = File { plain: plain(&name), name, folder: self.dirs[t.dir as usize].clone(), place: String::new(), icon: String::new() };
            f.icon = if t.folder { "shell:::{59031A47-3F72-44A7-89C5-5595FE6B30EE}".into() } else { f.path() };
            f
        }).collect()
    }
}
/// Programas e atalhos tem icone proprio; os outros usam o do primeiro arquivo do mesmo tipo.
fn share(f: &mut File, seen: &mut HashMap<String, String>) {
    let kind = Path::new(&f.name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if f.icon.starts_with("shell:") || ["exe", "lnk", "url", "ico", "msi", "appref-ms"].contains(&kind.as_str()) { return; }
    f.icon = seen.entry(kind).or_insert_with(|| f.icon.clone()).clone();
}

/// As pastas do Windows, com o nome que a pessoa ve.
fn known() -> &'static [(PathBuf, &'static str)] {
    static ALL: std::sync::OnceLock<Vec<(PathBuf, &str)>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| [(FOLDERID_Desktop, "Área de Trabalho"), (FOLDERID_Documents, "Documentos"), (FOLDERID_Downloads, "Downloads"), (FOLDERID_Pictures, "Imagens"), (FOLDERID_Music, "Músicas"), (FOLDERID_Videos, "Vídeos")].into_iter()
        .filter_map(|(k, n)| unsafe { let p = SHGetKnownFolderPath(&k, KF_FLAG_DEFAULT, None).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); Some((PathBuf::from(s.filter(|s| !s.is_empty())?), n)) }).collect())
}
/// Documentos › Trabalho, em vez do caminho inteiro; fora das pastas da pessoa, o caminho.
fn place(folder: &str, known: &[(PathBuf, &str)]) -> String {
    for (root, name) in known {
        let Ok(rest) = Path::new(folder).strip_prefix(root) else { continue };
        return std::iter::once(tr(name).to_string()).chain(rest.iter().map(|p| p.to_string_lossy().into_owned())).collect::<Vec<_>>().join(" › ");
    }
    folder.into()
}
/// As pastas da pessoa, onde quer que o Windows as guarde, e as que ela somou.
fn roots(more: &[String]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    for d in known().iter().map(|k| k.0.clone()).chain(more.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).map(PathBuf::from)) { if !v.contains(&d) { v.push(d); } }
    // Uma dentro da outra seria lida duas vezes.
    let all = v.clone();
    v.retain(|d| !all.iter().any(|o| o != d && d.starts_with(o)));
    v
}

#[derive(Default)]
struct Desk { index: Option<Arc<Index>>, /** as pastas a mais da ultima leitura, e se pulou os arquivos gerados */ more: (Vec<String>, bool), read: Option<Instant>, walking: bool, /** o texto da vez, quantos mostrar, e se falta responder */ ask: Option<(String, usize)>, due: bool, found: Arc<Found>, icons: HashMap<String, String> }
static DESK: Mutex<Option<Desk>> = Mutex::new(None);
static BELL: Condvar = Condvar::new();
/// De quanto em quanto tempo os nomes sao lidos de novo, com o menu aberto.
const FRESH: Duration = Duration::from_secs(120);
fn desk() -> MutexGuard<'static, Option<Desk>> { let mut d = DESK.lock().unwrap_or_else(|e| e.into_inner()); d.get_or_insert_with(Default::default); d }
pub fn found() -> Arc<Found> { desk().as_ref().map(|d| d.found.clone()).unwrap_or_default() }
/// O texto a procurar nos arquivos. Com uma letra so viria quase tudo.
fn asked(m: &Menu, text: &str) -> Option<String> {
    let q = plain(text.trim());
    (m.files && !q.starts_with('>') && q.chars().count() >= 2).then_some(q)
}
/// Chamada a cada quadro com o menu aberto: pede o que mudou, sem esperar.
pub fn follow(text: &str, m: &Menu) {
    let mut g = desk();
    let Some(d) = g.as_mut() else { return };
    if !m.files { if d.index.is_some() || d.found.n > 0 { let walking = d.walking; *d = Desk { walking, ..Default::default() }; } return; }
    if !d.walking && (d.more.0 != m.folders || d.more.1 != m.tidy || d.read.is_none_or(|t| t.elapsed() > FRESH)) {
        (d.walking, d.more) = (true, (m.folders.clone(), m.tidy));
        let (more, tidy) = d.more.clone();
        let go = move || {
            // Sem pressa: nem o processador nem o disco sentem.
            unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN); }
            let x = Arc::new(Index::walk(&roots(&more), MOST, tidy));
            // Desligada no meio da leitura, a busca nao guarda nada: `follow` limpa no quadro seguinte.
            if let Some(d) = desk().as_mut() { (d.index, d.walking, d.read, d.due) = (Some(x), false, Some(Instant::now()), d.ask.is_some()); }
            BELL.notify_all();
        };
        if std::thread::Builder::new().name("arquivos".into()).spawn(go).is_err() { (d.walking, d.read) = (false, Some(Instant::now())); }
    }
    let ask = asked(m, text).map(|q| (q, m.files_max.clamp(1, 50) as usize));
    if ask == d.ask { return; }
    if ask.is_none() { d.found = Arc::new(Found { n: d.found.n + 1, ..Default::default() }); }
    (d.due, d.ask) = (ask.is_some(), ask);
    drop(g);
    static ONE: Once = Once::new();
    ONE.call_once(|| { let _ = std::thread::Builder::new().name("busca".into()).spawn(answer); });
    BELL.notify_all();
}
fn answer() {
    let mut g = desk();
    loop {
        let job = g.as_mut().and_then(|d| if d.due { Some((d.index.clone()?, d.ask.clone()?)) } else { None });
        let Some((x, ask)) = job else { g = BELL.wait(g).unwrap_or_else(|e| e.into_inner()); continue };
        if let Some(d) = g.as_mut() { d.due = false; }
        drop(g);
        let mut files = x.find(&ask.0, ask.1);
        drop(x);
        g = desk();
        // Escreveram outra coisa enquanto isso: esta resposta ja nao serve.
        if let Some(d) = g.as_mut().filter(|d| d.ask.as_ref() == Some(&ask)) {
            for f in &mut files { share(f, &mut d.icons); f.place = place(&f.folder, known()); }
            d.found = Arc::new(Found { n: d.found.n + 1, query: ask.0, files });
        }
    }
}
/// A conta do texto, no idioma do momento.
pub fn sum(query: &str) -> Option<Extra> { crate::conta::solve(query, en()).map(|(a, b)| Extra::Sum(a, b)) }
/// Arquivos de mentira para os testes de desenho.
#[cfg(test)]
pub fn sample(query: &str) -> Found {
    // Vazios, mas de verdade: o Windows so da o icone do que existe.
    let d = std::env::temp_dir().join("glass-total-amostra");
    let _ = std::fs::create_dir_all(&d);
    let f = |name: &str, folder: &str| { let real = d.join(name); let _ = std::fs::write(&real, ""); File { name: name.into(), folder: folder.into(), place: place(folder, &[(r"C:\Users\Pessoa\Documents".into(), "Documentos"), (r"C:\Users\Pessoa\Pictures".into(), "Imagens")]), icon: real.to_string_lossy().into_owned(), plain: plain(name) } };
    Found { n: 1, query: plain(query), files: vec![f("Relatório de vendas.xlsx", r"C:\Users\Pessoa\Documents"), f("relatório final.docx", r"C:\Users\Pessoa\Documents\Trabalho\2026\Projetos"), f("Capa do relatório.png", r"C:\Users\Pessoa\Pictures")] }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acha_arquivos_nas_pastas() {
        let d = std::env::temp_dir().join(format!("glass-total-arquivos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for p in ["a/Relatório.docx", "a/b/relatorio antigo.pdf", "a/b/meu relatório.txt", "node_modules/relatorio.js", ".git/relatorio", "foto.png"] { let f = d.join(p); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, "x").unwrap(); }
        let x = Index::walk(&[d.clone()], MOST, true);
        let names = |q: &str, n| x.find(&plain(q), n).into_iter().map(|f| f.name).collect::<Vec<_>>();
        let mut two = names("relatorio", 9);
        assert_eq!(two.pop().as_deref(), Some("meu relatório.txt"), "o que comeca com o texto vem antes");
        two.sort(); assert_eq!(two, ["Relatório.docx", "relatorio antigo.pdf"]);
        assert_eq!((names("relatorio", 1).len(), names("pdf", 9), names("meu rel", 9)), (1, vec!["relatorio antigo.pdf".into()], vec!["meu relatório.txt".into()]));
        assert_eq!(names("node_modules", 9), ["node_modules"], "a pasta aparece, o que ha nela nao");
        let f = &x.find("foto", 9)[0];
        assert_eq!((f.path(), f.icon.clone()), (d.join("foto.png").to_string_lossy().into_owned(), f.path()));
        assert_eq!(Index::walk(&[d.clone()], 2, true).items.len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn arquivos_gerados_ficam_de_fora() {
        let d = std::env::temp_dir().join(format!("glass-total-gerados-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for p in ["app/Cargo.toml", "app/src/nota.rs", "app/target/debug/nota.d", "app/saida/CACHEDIR.TAG", "app/saida/nota.o", "site/package.json", "site/dist/nota.js", "py/env/pyvenv.cfg", "py/env/nota.py", "Fotos/target/nota.png", "Fotos/build/nota.jpg"] { let f = d.join(p); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, "x").unwrap(); }
        let see = |tidy| { let mut v: Vec<_> = Index::walk(&[d.clone()], MOST, tidy).find("nota", 50).into_iter().map(|f| f.name).collect(); v.sort(); v };
        assert_eq!(see(true), ["nota.jpg", "nota.png", "nota.rs"], "target e build comuns continuam");
        assert_eq!(see(false).len(), 7);
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn conhece_o_explorer() {
        assert!(is_explorer(r"C:\Windows\Explorer.EXE") && is_explorer("explorer.exe") && !is_explorer(r"C:\Program Files\Files\files.exe") && !is_explorer(r"C:\meu-explorer.exe"));
        println!("gerenciador de arquivos: {:?}", manager());
    }
    /// Digitar rapido com o limite cheio: a procura roda fora do desenho, e mesmo assim tem de ser curta.
    #[test]
    fn duzentos_mil_nomes() {
        let mut x = Index { dirs: vec![r"C:\d".into()], ..Default::default() };
        for n in 0..MOST { x.add(0, &format!("Relatório de vendas número {n}.xlsx"), n as u32, false); }
        let t = Instant::now();
        assert_eq!(x.find("relatorio 199999", 6)[0].name, "Relatório de vendas número 199999.xlsx");
        let one = t.elapsed();
        assert_eq!(x.find("re", 6).len(), 6);
        println!("200 mil nomes: {one:?} e {:?}; {} MB", t.elapsed() - one, (x.names.len() + x.plains.len() + x.items.len() * size_of::<Item>()) >> 20);
    }
    #[test]
    fn so_o_inofensivo_vai_direto() {
        let asks = |s: &str| Extra::Run(s.into()).asks();
        assert!(!asks("ipconfig /all") && !asks("PING.exe 8.8.8.8") && !asks("dir"));
        for s in ["shutdown /s", "del a.txt", "rd /s /q pasta", "format d:", "powershell", "algo.bat", "dir & del a.txt", "dir > a.txt", "ping %X%", "ping(1", "dir\"&del a\""] { assert!(asks(s), "{s}"); }
        for c in &COMMANDS { assert_eq!(c.asks, ["Sair da conta", "Reiniciar", "Desligar o PC", "Esvaziar a Lixeira"].contains(&c.name), "{}", c.name); }
        let names = |q: &str| commands(q).into_iter().map(|i| COMMANDS[i].name).collect::<Vec<_>>();
        assert_eq!((names("deslig"), names("shutdown"), names("lixeira").len(), names("d").len()), (vec!["Desligar o PC"], vec!["Desligar o PC"], 2, 0));
    }
    #[test]
    fn so_o_que_esta_ligado_procura() {
        let mut m = Menu::default();
        assert_eq!((asked(&m, " Ação "), asked(&m, "a"), asked(&m, "> dir")), (Some("acao".into()), None, None));
        m.files = false;
        assert_eq!(asked(&m, "acao"), None);
        let f = sample("relatorio");
        assert_eq!((f.files("relatorio").count(), f.files("relatorio final").count(), f.files("zzz").count()), (3, 1, 0));
        assert!(f.late(&Menu::default(), "relatorio f") && !f.late(&Menu::default(), "Relatório"));
    }
    #[test]
    fn pasta_em_poucas_palavras() {
        let k = [(PathBuf::from(r"C:\U\Eu\Documents"), "Documentos")];
        assert_eq!((place(r"C:\U\Eu\Documents", &k), place(r"C:\U\Eu\Documents\A\B", &k), place(r"D:\x", &k), place(r"C:\U\Eu\Documents2", &k)), ("Documentos".into(), "Documentos › A › B".into(), r"D:\x".into(), r"C:\U\Eu\Documents2".into()));
        let kind = |n: &str| File { plain: plain(n), ..Default::default() }.kind();
        assert_eq!((kind("A.XLSX"), kind("b.exe"), kind("sem ponto"), kind("c.tar.gz")), (Some(Kind::Sheet), None, Some(Kind::Other), Some(Kind::Zip)));
    }
    #[test]
    fn um_icone_por_tipo() {
        let (mut seen, f) = (HashMap::new(), |n: &str| File { name: n.into(), icon: n.into(), ..Default::default() });
        let mut v = [f("a.TXT"), f("b.txt"), f("c.exe"), f("d.exe")];
        for x in &mut v { share(x, &mut seen); }
        assert_eq!(v.map(|x| x.icon), ["a.TXT", "a.TXT", "c.exe", "d.exe"]);
    }
}
