//! O campo de texto da busca: cursor, selecao, atalhos e area de transferencia. As posicoes contam letras, nao bytes.
use std::{ops::Range, time::{Duration, Instant}};
use windows::Win32::{Foundation::{HANDLE, HWND}, System::DataExchange::*, UI::Input::KeyboardAndMouse::*};

/// Cabe um caminho inteiro: um comando cortado no meio poderia apagar a pasta errada.
pub const MAX: usize = 260;
/// Teclas de apoio apertadas junto.
pub const SHIFT: u8 = 1;
pub const CTRL: u8 = 2;
pub const ALT: u8 = 4;

#[derive(Clone, Default, Debug)]
pub struct Field { pub text: String, /** onde se escreve */ pub caret: usize, /** a outra ponta da selecao */ pub anchor: usize, /** quanto o texto esta deslocado, quando nao cabe */ pub shift: f32, /** o mouse esta marcando */ pub marking: bool, last: Option<(Instant, usize, u8)> }
#[derive(PartialEq, Debug)]
pub enum Done { /** a tecla nao e do campo */ No, /** so o cursor ou a selecao */ Moved, /** o texto mudou */ Changed, Copy, Cut, Paste }

impl Field {
    pub fn len(&self) -> usize { self.text.chars().count() }
    pub fn marked(&self) -> Range<usize> { self.caret.min(self.anchor)..self.caret.max(self.anchor) }
    fn byte(&self, i: usize) -> usize { self.text.char_indices().nth(i).map_or(self.text.len(), |c| c.0) }
    pub fn part(&self, r: Range<usize>) -> &str { &self.text[self.byte(r.start)..self.byte(r.end)] }
    fn go(&mut self, i: usize, keep: bool) { self.caret = i.min(self.len()); if !keep { self.anchor = self.caret; } }
    fn cut(&mut self, r: Range<usize>) -> bool {
        if r.is_empty() { return false; }
        let (a, b) = (self.byte(r.start), self.byte(r.end));
        self.text.replace_range(a..b, "");
        self.go(r.start, false);
        true
    }
    /// Escreve no lugar do cursor, por cima do que estiver marcado.
    pub fn put(&mut self, s: &str) -> bool {
        let gone = self.cut(self.marked());
        let s: String = s.trim_matches(['\r', '\n']).chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX.saturating_sub(self.len())).collect();
        self.text.insert_str(self.byte(self.caret), &s);
        self.go(self.caret + s.chars().count(), false);
        gone || !s.is_empty()
    }
    /// O comeco da palavra antes de `i`, ou o da seguinte.
    fn word(&self, i: usize, ahead: bool) -> usize {
        let c: Vec<char> = self.text.chars().collect();
        let mut i = i.min(c.len());
        if ahead {
            while i < c.len() && c[i].is_alphanumeric() { i += 1; }
            while i < c.len() && !c[i].is_alphanumeric() { i += 1; }
        } else {
            while i > 0 && !c[i - 1].is_alphanumeric() { i -= 1; }
            while i > 0 && c[i - 1].is_alphanumeric() { i -= 1; }
        }
        i
    }
    /// A tecla de apagar: a selecao, uma letra ou, com Ctrl, a palavra.
    pub fn erase(&mut self, ahead: bool, word: bool) -> bool {
        let mut r = self.marked();
        if r.is_empty() {
            let to = if word { self.word(self.caret, ahead) } else if ahead { (self.caret + 1).min(self.len()) } else { self.caret.saturating_sub(1) };
            r = to.min(self.caret)..to.max(self.caret);
        }
        self.cut(r)
    }
    pub fn key(&mut self, k: VIRTUAL_KEY, mods: u8) -> Done {
        let (keep, ctrl) = (mods & SHIFT != 0, mods & CTRL != 0);
        let changed = |b| if b { Done::Changed } else { Done::Moved };
        // Ctrl + Alt e o AltGr, que escreve.
        if ctrl && mods & ALT == 0 {
            match k {
                VK_A => { (self.anchor, self.caret) = (0, self.len()); return Done::Moved; }
                VK_C | VK_INSERT => return Done::Copy,
                VK_X => return Done::Cut,
                VK_V => return Done::Paste,
                _ => {}
            }
        }
        match k {
            VK_INSERT if keep => Done::Paste,
            VK_DELETE => changed(self.erase(true, ctrl)),
            // Sem texto, estas teclas andam pelos apps.
            _ if self.text.is_empty() => Done::No,
            VK_LEFT | VK_RIGHT => {
                let (r, ahead) = (self.marked(), k == VK_RIGHT);
                let to = if ctrl { self.word(self.caret, ahead) } else if !r.is_empty() && !keep { if ahead { r.end } else { r.start } } else if ahead { self.caret + 1 } else { self.caret.saturating_sub(1) };
                self.go(to, keep);
                Done::Moved
            }
            VK_HOME => { self.go(0, keep); Done::Moved }
            VK_END => { self.go(usize::MAX, keep); Done::Moved }
            _ => Done::No,
        }
    }
    /// Um clique na letra `i`: poe o cursor; dois marcam a palavra; tres, tudo.
    pub fn press(&mut self, i: usize, keep: bool, now: Instant, twice: Duration) {
        let n = match self.last { Some((t, j, n)) if now - t <= twice && i.abs_diff(j) <= 1 && !keep => n % 3 + 1, _ => 1 };
        self.last = Some((now, i, n));
        self.marking = n == 1;
        match n {
            1 => self.go(i, keep),
            2 => {
                let c: Vec<char> = self.text.chars().collect();
                let i = i.min(c.len().saturating_sub(1));
                let Some(kind) = c.get(i).map(|c| c.is_alphanumeric()) else { return };
                self.anchor = (0..i).rev().find(|j| c[*j].is_alphanumeric() != kind).map_or(0, |j| j + 1);
                self.caret = (i..c.len()).find(|j| c[*j].is_alphanumeric() != kind).unwrap_or(c.len());
            }
            _ => (self.anchor, self.caret) = (0, self.len()),
        }
    }
    pub fn drag(&mut self, i: usize) { if self.marking { self.go(i, true); } }
    /// Desloca o texto o bastante para o cursor aparecer. `x`: onde ele esta no texto.
    pub fn follow(&mut self, x: f32, total: f32, w: f32) {
        self.shift = self.shift.min(x).max(x - w).clamp(0.0, (total - w).max(0.0));
    }
}

#[link(name = "kernel32")]
extern "system" { fn GlobalAlloc(f: u32, n: usize) -> isize; fn GlobalLock(h: isize) -> *mut u16; fn GlobalUnlock(h: isize) -> i32; fn GlobalFree(h: isize) -> isize; fn GlobalSize(h: isize) -> usize; }
const TEXT: u32 = 13; // CF_UNICODETEXT
/// Outro programa pode estar com ela aberta: tenta algumas vezes.
fn board<T>(h: HWND, f: impl FnOnce() -> Option<T>) -> Option<T> {
    for _ in 0..5 {
        if unsafe { OpenClipboard(h) }.is_ok() { let r = f(); unsafe { let _ = CloseClipboard(); } return r; }
        std::thread::sleep(Duration::from_millis(4));
    }
    None
}
pub fn copy(h: HWND, s: &str) -> bool {
    let v: Vec<u16> = s.encode_utf16().chain([0]).collect();
    board(h, || unsafe {
        let m = GlobalAlloc(2, v.len() * 2);
        let p = if m == 0 { return None } else { GlobalLock(m) };
        if p.is_null() { GlobalFree(m); return None; }
        std::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len());
        GlobalUnlock(m);
        // Aceita, a memoria passa a ser do Windows.
        if EmptyClipboard().is_err() || SetClipboardData(TEXT, HANDLE(m as _)).is_err() { GlobalFree(m); return None; }
        Some(())
    }).is_some()
}
pub fn paste(h: HWND) -> Option<String> {
    board(h, || unsafe {
        let m = GetClipboardData(TEXT).ok()?.0 as isize;
        let p = GlobalLock(m);
        if p.is_null() { return None; }
        // So o comeco: o campo e curto.
        let v = std::slice::from_raw_parts(p, (GlobalSize(m) / 2).min(4 * MAX));
        let s = String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(v.len())]);
        GlobalUnlock(m);
        Some(s)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escreve_marca_e_apaga_no_meio() {
        let mut f = Field::default();
        assert_eq!((f.key(VK_LEFT, 0), f.key(VK_HOME, 0), f.key(VK_DOWN, 0)), (Done::No, Done::No, Done::No), "vazio: as setas sao dos apps");
        assert!(f.put("configuração do som"));
        f.key(VK_HOME, 0); f.key(VK_RIGHT, 0); f.put("X");
        assert_eq!((f.text.as_str(), f.caret), ("cXonfiguração do som", 2));
        assert!(f.erase(false, false) && f.erase(true, false));
        assert_eq!(f.text, "cnfiguração do som");
        f.put("o");
        f.key(VK_RIGHT, CTRL); assert_eq!(f.caret, 13, "comeco de 'do'");
        f.key(VK_END, SHIFT); assert_eq!(f.part(f.marked()), "do som");
        assert_eq!(f.key(VK_LEFT, 0), Done::Moved); assert_eq!((f.caret, f.anchor), (13, 13), "a seta solta a selecao na ponta");
        f.key(VK_LEFT, CTRL | SHIFT); assert_eq!(f.part(f.marked()), "configuração ");
        f.put("é"); assert_eq!((f.text.as_str(), f.caret), ("édo som", 1), "escreve por cima do marcado");
        f.key(VK_END, 0); assert!(f.erase(false, true)); assert_eq!(f.text, "édo ");
        assert_eq!((f.key(VK_A, CTRL), f.key(VK_C, CTRL), f.key(VK_C, CTRL | ALT)), (Done::Moved, Done::Copy, Done::No));
        assert_eq!(f.marked(), 0..4);
        f.put("a\r\nb\n"); assert_eq!(f.text, "a  b", "colar nao traz linhas");
        f.put(&"z".repeat(400)); assert_eq!(f.len(), MAX);
    }
    /// Troca o que esta copiado: so roda em uma area de transferencia separada, com GLASS_TOTAL_AREA.
    #[test]
    fn copia_e_cola() {
        if std::env::var_os("GLASS_TOTAL_AREA").is_none() { return; }
        let h = HWND::default();
        assert_eq!(paste(h), None, "a area separada comeca vazia");
        for t in ["ação 🙂", "outra"] { assert!(copy(h, t)); assert_eq!(paste(h).as_deref(), Some(t)); }
        println!("copiou e colou");
    }
    #[test]
    fn cliques_do_mouse() {
        let mut f = Field::default();
        f.put("abrir bloco notas");
        let (t, twice) = (Instant::now(), Duration::from_millis(500));
        let ms = |n| t + Duration::from_millis(n);
        f.press(8, false, ms(0), twice); assert!(f.marking && f.marked().is_empty() && f.caret == 8);
        f.drag(3); assert_eq!(f.part(f.marked()), "ir bl"); f.drag(12); assert_eq!(f.part(f.marked()), "oco ");
        f.press(8, false, ms(100), twice); assert_eq!(f.part(f.marked()), "bloco"); f.drag(0); assert_eq!(f.part(f.marked()), "bloco");
        f.press(8, false, ms(200), twice); assert_eq!(f.marked(), 0..17);
        f.press(2, false, ms(2000), twice); f.press(5, true, ms(2100), twice); assert_eq!(f.part(f.marked()), "rir", "Shift + clique estende");
        f.press(17, false, ms(4000), twice); f.press(17, false, ms(4100), twice); assert_eq!(f.part(f.marked()), "notas", "no fim, a ultima palavra");
        f.follow(300.0, 400.0, 100.0); assert_eq!(f.shift, 200.0);
        f.follow(250.0, 400.0, 100.0); assert_eq!(f.shift, 200.0, "ja aparece: nao anda");
        f.follow(10.0, 400.0, 100.0); assert_eq!(f.shift, 10.0);
        f.follow(50.0, 60.0, 100.0); assert_eq!(f.shift, 0.0);
    }
}
