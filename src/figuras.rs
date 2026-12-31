//! Os icones dos apps, lidos fora da linha do desenho: ler um pode levar dezenas de milissegundos.
//! Quem le e outro processo, que fecha logo depois: o Windows guarda dezenas de MB em quem pede muitos icones, e so devolve quando ele sai.
use std::{io::{Read, Write}, process::{Child, ChildStdin, ChildStdout, Command, Stdio}, time::Duration, collections::{HashMap, HashSet}, sync::{Condvar, Mutex, MutexGuard, Once}};
use windows::Win32::System::{Com::{CoInitializeEx, COINIT_APARTMENTTHREADED}, Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL}};

/// Largura, altura e pontos; None: o app nao tem icone.
pub type Figure = Option<(u32, u32, Vec<u8>)>;
#[derive(Default)]
struct Shelf { /** o ultimo sai primeiro: e o que esta na tela */ asked: Vec<String>, /** para adiantar, sem pressa */ later: Vec<String>, ready: HashMap<String, Figure>, /** ja entregues a quem desenha */ given: HashSet<String>, /** em leitura agora */ busy: Option<String> }
impl Shelf {
    fn next(&mut self) -> Option<String> {
        loop {
            let t = self.asked.pop().or_else(|| self.later.pop())?;
            if !self.ready.contains_key(&t) { self.busy = Some(t.clone()); return Some(t); }
        }
    }
    fn get(&mut self, t: &str) -> Option<Figure> {
        if let Some(f) = self.ready.remove(t) { self.given.insert(t.into()); return Some(f); }
        if self.busy.as_deref() != Some(t) && self.asked.last().map(String::as_str) != Some(t) { self.asked.retain(|x| x != t); self.asked.push(t.into()); }
        None
    }
    fn warm(&mut self, all: impl Iterator<Item = String>) {
        self.later = all.filter(|t| !self.given.contains(t) && !self.ready.contains_key(t)).collect();
        self.later.reverse();
    }
}
static SHELF: Mutex<Option<Shelf>> = Mutex::new(None);
static BELL: Condvar = Condvar::new();
fn shelf() -> MutexGuard<'static, Option<Shelf>> { let mut s = SHELF.lock().unwrap_or_else(|e| e.into_inner()); s.get_or_insert_with(Default::default); s }

/// Tempo sem pedidos ate o leitor fechar.
const IDLE: Duration = Duration::from_secs(4);
struct Reader { child: Child, ask: ChildStdin, got: ChildStdout }
/// Fechar a entrada encerra o leitor; se ele estiver preso em um icone, e encerrado.
impl Drop for Reader { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
impl Reader {
    fn new() -> Option<Reader> {
        // Nos testes, este programa e o proprio teste.
        if cfg!(test) { return None; }
        let mut child = Command::new(std::env::current_exe().ok()?).arg("--figuras").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let (ask, got) = (child.stdin.take()?, child.stdout.take()?);
        Some(Reader { child, ask, got })
    }
    fn read(&mut self, t: &str) -> std::io::Result<Figure> { send(&mut self.ask, t)?; receive(&mut self.got) }
}
/// Um pedido: o tamanho e o texto. Uma resposta: largura, altura e os pontos; largura 0: sem icone.
fn send(w: &mut impl Write, t: &str) -> std::io::Result<()> { w.write_all(&(t.len() as u32).to_le_bytes())?; w.write_all(t.as_bytes())?; w.flush() }
fn number(r: &mut impl Read) -> std::io::Result<u32> { let mut b = [0; 4]; r.read_exact(&mut b)?; Ok(u32::from_le_bytes(b)) }
fn block(r: &mut impl Read, n: usize) -> std::io::Result<Vec<u8>> { let mut v = vec![0; n]; r.read_exact(&mut v)?; Ok(v) }
fn receive(r: &mut impl Read) -> std::io::Result<Figure> {
    let (w, h) = (number(r)?, number(r)?);
    if w == 0 { return Ok(None); }
    if w > 1024 || h > 1024 { return Err(std::io::ErrorKind::InvalidData.into()); }
    Ok(Some((w, h, block(r, (w * h * 4) as usize)?)))
}
fn answer(w: &mut impl Write, f: &Figure) -> std::io::Result<()> {
    let (a, b, v): (u32, u32, &[u8]) = f.as_ref().map_or((0, 0, &[]), |f| (f.0, f.1, &f.2));
    w.write_all(&a.to_le_bytes())?; w.write_all(&b.to_le_bytes())?; w.write_all(v)?; w.flush()
}
/// O processo leitor: responde ate quem o abriu fechar a entrada.
pub fn serve() {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); }
    let (mut i, mut o) = (std::io::stdin().lock(), std::io::BufWriter::new(std::io::stdout().lock()));
    while let Ok(n) = number(&mut i) {
        if n > 1 << 16 { return; }
        let Ok(t) = block(&mut i, n as usize) else { return };
        if answer(&mut o, &crate::desenho::shell_icon(&String::from_utf8_lossy(&t)).ok()).is_err() { return; }
    }
}
/// `proven`: o leitor ja respondeu alguma vez. Um icone que o derruba fica sem figura, sem derrubar a barra; se ele nunca funcionou, le aqui mesmo.
fn fetch(r: &mut Option<Reader>, proven: &mut bool, off: &mut bool, t: &str) -> Figure {
    if !*off {
        if r.is_none() { *r = Reader::new(); }
        match r.as_mut().map(|r| r.read(t)) {
            Some(Ok(f)) => { *proven = true; return f; }
            _ => { *r = None; if *proven { return None; } *off = true; }
        }
    }
    crate::desenho::shell_icon(t).ok()
}

fn work() {
    static ONE: Once = Once::new();
    ONE.call_once(|| { let _ = std::thread::Builder::new().name("figuras".into()).spawn(|| {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); }
        let (mut reader, mut proven, mut off) = (None, false, false);
        let mut s = shelf();
        loop {
            let Some(t) = s.as_mut().and_then(Shelf::next) else {
                if reader.is_none() { s = BELL.wait(s).unwrap_or_else(|e| e.into_inner()); continue; }
                let (g, late) = BELL.wait_timeout(s, IDLE).unwrap_or_else(|e| e.into_inner());
                s = g;
                if late.timed_out() { drop(s); reader = None; s = shelf(); }
                continue;
            };
            drop(s);
            let f = fetch(&mut reader, &mut proven, &mut off, &t);
            s = shelf();
            if let Some(x) = s.as_mut() { x.busy = None; x.ready.insert(t, f); }
        }
    }); });
}
/// O icone, se ja foi lido; senao pede e devolve None. Quem recebe guarda: a copia daqui sai.
pub fn get(target: &str) -> Option<Figure> {
    work();
    let f = shelf().as_mut().and_then(|s| s.get(target));
    if f.is_none() { BELL.notify_one(); }
    f
}
/// Adianta os icones da lista, na ordem.
pub fn warm(all: impl Iterator<Item = String>) {
    work();
    if let Some(s) = shelf().as_mut() { s.warm(all); }
    BELL.notify_one();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_conversa_com_o_leitor() {
        let mut b = Vec::new();
        send(&mut b, "ação").unwrap();
        let mut r = &b[..];
        let n = number(&mut r).unwrap() as usize;
        assert_eq!(block(&mut r, n).unwrap(), "ação".as_bytes());
        let f = Some((2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]));
        let mut b = Vec::new();
        answer(&mut b, &f).unwrap(); answer(&mut b, &None).unwrap();
        let mut r = &b[..];
        assert_eq!((receive(&mut r).unwrap(), receive(&mut r).unwrap()), (f, None));
        assert!(receive(&mut r).is_err() && receive(&mut &[255u8; 64][..]).is_err(), "cortada ou estranha");
    }
    #[test]
    fn o_que_esta_na_tela_vem_primeiro() {
        let mut s = Shelf::default();
        s.warm(["a", "b", "c"].into_iter().map(String::from));
        assert!(s.get("c").is_none() && s.get("z").is_none() && s.get("c").is_none());
        let order: Vec<_> = std::iter::from_fn(|| { let t = s.next()?; s.busy = None; s.ready.insert(t.clone(), None); Some(t) }).collect();
        assert_eq!(order, ["c", "z", "a", "b"], "cada um uma vez");
        assert_eq!(s.get("a"), Some(None));
        s.warm(["a", "b", "d"].into_iter().map(String::from));
        assert_eq!(s.later, ["d"], "entregue ou pronto nao e lido de novo");
        assert!(s.get("a").is_none(), "pedido de novo por quem perdeu o seu");
        assert_eq!(s.next().as_deref(), Some("a"));
    }
}
