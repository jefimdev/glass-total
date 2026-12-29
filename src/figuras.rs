//! Os icones dos apps, lidos fora da linha do desenho: ler um pode levar dezenas de milissegundos.
use std::{collections::{HashMap, HashSet}, sync::{Condvar, Mutex, MutexGuard, Once}};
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

fn work() {
    static ONE: Once = Once::new();
    ONE.call_once(|| { let _ = std::thread::Builder::new().name("figuras".into()).spawn(|| {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); }
        let mut s = shelf();
        loop {
            let Some(t) = s.as_mut().and_then(Shelf::next) else { s = BELL.wait(s).unwrap_or_else(|e| e.into_inner()); continue };
            drop(s);
            let f = crate::desenho::shell_icon(&t).ok();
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
