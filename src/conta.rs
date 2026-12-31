//! A calculadora da busca: resolve a conta digitada, com virgula ou ponto conforme o idioma.

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tok { Num(f64), Op(char), Open, Close, Pct, Of, Fun(Fun) }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fun { Root, Log, Ln }

/// Um numero como a pessoa escreve. Em portugues, 1.500 e mil e quinhentos e 1,5 e um e meio; em ingles, o contrario.
fn number(s: &str, en: bool) -> Option<f64> {
    let (dots, commas) = (s.matches('.').count(), s.matches(',').count());
    // Milhares: grupos de tres depois do primeiro.
    let grouped = |s: &str, c: char| { let mut g = s.split(c); g.next().is_some_and(|h| (1..=3).contains(&h.len()) && h != "0") && g.all(|x| x.len() == 3) };
    let dec = match (dots, commas) {
        (0, 0) => None,
        (d, c) if d > 0 && c > 0 => Some(if s.rfind('.') > s.rfind(',') { '.' } else { ',' }),
        (d, c) => { let (here, many) = if d > 0 { ('.', d > 1) } else { (',', c > 1) }; let usual = here == if en { '.' } else { ',' }; if many || !usual && grouped(s, here) { None } else { Some(here) } }
    };
    let (whole, part) = match dec { Some(d) => s.rsplit_once(d)?, None => (s, "") };
    let sep = if whole.contains('.') { '.' } else { ',' };
    if whole.contains(sep) && !grouped(whole, sep) || part.contains(['.', ',']) || whole.is_empty() && part.is_empty() { return None; }
    format!("0{}.{part}0", whole.replace(sep, "")).parse().ok()
}
fn tokens(s: &str, en: bool) -> Option<Vec<Tok>> {
    let c: Vec<char> = s.chars().collect();
    let (mut v, mut i) = (Vec::new(), 0);
    while i < c.len() {
        let from = i;
        i += 1;
        v.push(match c[from] {
            ' ' => continue,
            '0'..='9' | '.' | ',' => { while i < c.len() && matches!(c[i], '0'..='9' | '.' | ',') { i += 1; } Tok::Num(number(&c[from..i].iter().collect::<String>(), en)?) }
            '*' if c.get(i) == Some(&'*') => { i += 1; Tok::Op('^') }
            '+' | '/' | '^' | '*' | '-' => Tok::Op(c[from]),
            '×' | '·' => Tok::Op('*'), '÷' => Tok::Op('/'), '−' | '–' => Tok::Op('-'),
            '(' => Tok::Open, ')' => Tok::Close, '%' => Tok::Pct, '√' => Tok::Fun(Fun::Root), 'π' => Tok::Num(std::f64::consts::PI),
            a if a.is_alphabetic() => {
                while i < c.len() && c[i].is_alphabetic() { i += 1; }
                match c[from..i].iter().collect::<String>().to_lowercase().as_str() {
                    "x" => Tok::Op('*'), "de" | "of" => Tok::Of, "pi" => Tok::Num(std::f64::consts::PI),
                    "raiz" | "sqrt" => Tok::Fun(Fun::Root), "log" => Tok::Fun(Fun::Log), "ln" => Tok::Fun(Fun::Ln),
                    _ => return None,
                }
            }
            _ => return None,
        });
    }
    Some(v)
}
/// `pct`: o valor e uma porcentagem solta, que na soma vale sobre o que veio antes.
struct Read { v: Vec<Tok>, i: usize }
impl Read {
    fn peek(&self) -> Option<Tok> { self.v.get(self.i).copied() }
    fn take(&mut self, t: Tok) -> bool { let y = self.peek() == Some(t); self.i += y as usize; y }
    fn sum(&mut self) -> Option<(f64, bool)> {
        let (mut a, mut pct) = self.times()?;
        loop {
            let sign = if self.take(Tok::Op('+')) { 1.0 } else if self.take(Tok::Op('-')) { -1.0 } else { return Some((a, pct)) };
            let (b, p) = self.times()?;
            a += sign * if p && !pct { a * b } else { b };
            pct &= p;
        }
    }
    fn times(&mut self) -> Option<(f64, bool)> {
        let (mut a, mut pct) = self.minus()?;
        loop {
            if self.take(Tok::Op('*')) || pct && self.take(Tok::Of) { a *= self.minus()?.0; } else if self.take(Tok::Op('/')) { a /= self.minus()?.0; } else { return Some((a, pct)) }
            pct = false;
        }
    }
    fn minus(&mut self) -> Option<(f64, bool)> {
        if self.take(Tok::Op('-')) { return self.minus().map(|(a, p)| (-a, p)); }
        if self.take(Tok::Op('+')) { return self.minus(); }
        let (a, pct) = self.unit()?;
        if self.take(Tok::Op('^')) { return Some((a.powf(self.minus()?.0), false)); }
        Some((a, pct))
    }
    fn unit(&mut self) -> Option<(f64, bool)> {
        let t = self.peek()?;
        self.i += 1;
        let a = match t {
            Tok::Num(n) => n,
            // O parentese que falta no fim fecha sozinho, para o resultado aparecer enquanto se digita.
            Tok::Open => { let a = self.sum()?.0; if !self.take(Tok::Close) && self.i < self.v.len() { return None; } a }
            Tok::Fun(f) => { let _ = self.take(Tok::Of); let a = self.unit()?.0; match f { Fun::Root => a.sqrt(), Fun::Log => a.log10(), Fun::Ln => a.ln() } }
            _ => return None,
        };
        if self.take(Tok::Pct) { Some((a / 100.0, true)) } else { Some((a, false)) }
    }
}
/// 30/12/2026 e 2026-12-30 sao datas no nome de um arquivo, e nao contas.
fn date(s: &str) -> bool {
    ['/', '-', '.'].iter().any(|c| { let p: Vec<&str> = s.split(*c).map(str::trim).collect(); p.len() == 3 && p.iter().all(|x| !x.is_empty() && x.len() <= 4 && x.bytes().all(|b| b.is_ascii_digit())) && (p[0].len() == 4 || p[2].len() == 4) && p[1].len() <= 2 })
}
/// O resultado para mostrar (com milhares) e para copiar (sem). None: nao e uma conta.
pub fn solve(text: &str, en: bool) -> Option<(String, String)> {
    let s = text.trim().trim_start_matches('=').trim();
    if !s.contains(|c: char| c.is_ascii_digit()) || date(s) { return None; }
    let v = tokens(s, en)?;
    // Um numero sozinho, ou so com sinal, nao tem o que resolver.
    if !v.iter().skip(1).any(|t| matches!(t, Tok::Op(_) | Tok::Pct | Tok::Of)) && !v.iter().any(|t| matches!(t, Tok::Fun(_))) { return None; }
    let mut r = Read { v, i: 0 };
    let n = r.sum()?.0;
    if r.i < r.v.len() || !n.is_finite() { return None; }
    Some(show(n, en))
}
fn show(n: f64, en: bool) -> (String, String) {
    let (dec, sep) = if en { (".", ",") } else { (",", ".") };
    // Doze algarismos: esconde o resto da conta em binario (0,1 + 0,2).
    let n: f64 = format!("{n:.11e}").parse().unwrap_or(n);
    if n != 0.0 && !(1e-9..1e15).contains(&n.abs()) { let s = format!("{n:e}").replace('.', dec); return (s.clone(), s); }
    let s = format!("{}", if n == 0.0 { 0.0 } else { n });
    let (sign, s) = s.strip_prefix('-').map_or(("", s.as_str()), |s| ("-", s));
    let (whole, part) = s.split_once('.').unwrap_or((s, ""));
    let tail = if part.is_empty() { String::new() } else { format!("{dec}{part}") };
    let groups: Vec<&str> = whole.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or("")).collect();
    (format!("{sign}{}{tail}", groups.join(sep)), format!("{sign}{whole}{tail}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolve_contas() {
        let pt = |s: &str| solve(s, false).map(|r| r.0);
        for (s, r) in [("2+2", "4"), ("2 + 3 * 4", "14"), ("(2+3)*4", "20"), ("(2+3", "5"), ("10/4", "2,5"), ("0,1+0,2", "0,3"), ("1.500 x 2", "3.000"), ("3x4", "12"), ("1.234,56 + 1", "1.235,56"), ("1.5*2", "3"),
            ("-2^2", "-4"), ("2^3^2", "512"), ("2^-1", "0,5"), ("2**10", "1.024"), ("15% de 200", "30"), ("200 + 10%", "220"), ("200 - 10%", "180"), ("50%", "0,5"), ("10% + 5%", "0,15"), ("raiz(16)", "4"), ("√9 + 1", "4"), ("raiz de 81", "9"),
            ("= 7 - 10", "-3"), ("1000000*1000", "1.000.000.000"), ("2 * pi", "6,28318530718"), ("10^20", "1e20"), ("1/3", "0,333333333333"), ("5-5", "0"), ("6 ÷ 3 × 2", "4")] { assert_eq!(pt(s).as_deref(), Some(r), "{s}"); }
        for s in ["", "7", "-7", "=", "3,5", "7-zip", "word 2024", "2+", "1/0", "raiz(-1)", "30/12/2026", "2026-12-30", "1.2.3", "a+b", "2 2", ")", "()", "%", "5 de 3", "log", "10,,2+1"] { assert_eq!(pt(s), None, "{s}"); }
        assert_eq!(solve("1,500.5 * 2", true).unwrap(), ("3,001".into(), "3001".into()));
        assert_eq!(solve("1,500 + 0.5", true).unwrap(), ("1,500.5".into(), "1500.5".into()));
        assert_eq!(solve("1234,5+1", false).unwrap(), ("1.235,5".into(), "1235,5".into()));
        assert_eq!(solve(&"(".repeat(300), false), None);
    }
}
