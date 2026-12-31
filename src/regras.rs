//! Perfis por app: enquanto um programa esta em uso, o tema, a barra e os efeitos mudam; depois tudo volta. Nada disso e gravado.
use crate::{apply::Paths, config::{Bar, Config, Module}, foco};
use serde::{Deserialize, Serialize};

pub const BARS: [&str; 3] = ["Igual", "Discreta", "Escondida"];
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule { pub on: bool, pub exe: String, /** vale tambem com ele so aberto na tela */ pub shown: bool, /** vazio: o de sempre */ pub theme: String, /** posicao em BARS */ pub bar: u8, /** desliga a camada viva */ pub still: bool, /** esconde os widgets */ pub bare: bool }
impl Default for Rule { fn default() -> Self { Rule { on: true, exe: String::new(), shown: false, theme: String::new(), bar: 0, still: false, bare: false } } }

/// A regra que vale agora: a do programa em uso vem antes da de um que so esta aberto.
pub fn pick(rules: &[Rule], front: &str, open: &[&str]) -> Option<usize> {
    let hit = |r: &Rule, exe: &str| r.on && crate::motor::same_exe(&r.exe, exe);
    rules.iter().position(|r| hit(r, front)).or_else(|| rules.iter().position(|r| r.shown && open.iter().any(|e| hit(r, e))))
}
pub fn wear(p: &Paths, c: &Config, r: &Rule) -> Config {
    let mut n = c.clone();
    if !r.theme.is_empty() { let _ = crate::tema::wear(p, &r.theme, &mut n); }
    if r.bar == 1 {
        let had = |b: &Bar| [&b.left, &b.center, &b.right].iter().any(|l| l.contains(&Module::Foco));
        let keep: Vec<bool> = std::iter::once(&n.desk.bar).chain(n.desk.screens.iter().map(|s| &s.bar)).map(had).collect();
        n.desk = foco::quiet(&n.desk);
        for (b, had) in std::iter::once(&mut n.desk.bar).chain(n.desk.screens.iter_mut().map(|s| &mut s.bar)).zip(keep) { if !had { for l in [&mut b.left, &mut b.center, &mut b.right] { l.retain(|m| *m != Module::Foco); } } }
    }
    if r.bar == 2 { for b in std::iter::once(&mut n.desk.bar).chain(n.desk.screens.iter_mut().map(|s| &mut s.bar)) { (b.tucked, b.reserve, b.pill) = (true, false, false); } }
    if r.still { n.layer.on = false; }
    if r.bare { n.desk.pieces_on = false; }
    // A barra nova ou a camada ligada continuam mantendo o motor de pe.
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_do_programa_em_uso_vence() {
        let r = |exe: &str, shown| Rule { exe: exe.into(), shown, ..Default::default() };
        let v = [r("musica.exe", true), r("Jogo", false), Rule { on: false, ..r("nota", true) }];
        assert_eq!(pick(&v, "jogo.exe", &["musica.exe", "jogo.exe"]), Some(1));
        assert_eq!(pick(&v, "code.exe", &["musica.exe", "jogo.exe"]), Some(0));
        assert_eq!((pick(&v, "code.exe", &["jogo.exe"]), pick(&v, "nota.exe", &["nota.exe"]), pick(&[r("", true)], "", &[""])), (None, None, None));
    }
    #[test]
    fn muda_e_nao_estraga_o_original() {
        let p = Paths { winrust: "x".into(), data: "x".into(), terminals: vec![], sandbox: true };
        let mut c = Config::default();
        c.desk.screens = vec![Default::default()];
        c.layer.on = true;
        let was = c.clone();
        let n = wear(&p, &c, &Rule { theme: "Vulcão".into(), bar: 2, still: true, ..Default::default() });
        assert!(n.desk.bar.tucked && n.desk.screens[0].bar.tucked && !n.layer.on && n.desk.bar.skin.bg == crate::tema::ready("Vulcão").unwrap().bg && c == was);
        let n = wear(&p, &c, &Rule { bar: 1, theme: "apagado".into(), ..Default::default() });
        assert!(!n.desk.bar.right.contains(&Module::Foco) && !n.desk.bar.right.contains(&Module::Cpu));
    }
}
