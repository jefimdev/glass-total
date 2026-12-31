//! Temas: o visual de tudo junto (barra, menu, central, widgets e bordas), sem mexer em lugares, tamanhos ou modulos.
use crate::{apply::{Paths, Res}, config::*, dados::Now, idioma::{tr, with}};
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}};

pub const EXT: &str = "glasstotal";
const MAX: u64 = 256 * 1024;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Colors { pub bg: Rgb, pub fg: Rgb, pub cursor: Rgb, pub ansi: [Rgb; 16] }
impl Default for Colors { fn default() -> Self { let t = Terminal::default(); Colors { bg: t.bg, fg: t.fg, cursor: t.cursor, ansi: t.ansi } } }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Theme {
    /// A versao do formato; e o que diz que o arquivo e um tema.
    pub glass_total: u32,
    pub bar: Skin, pub menu: Skin,
    /// `same`: as previas e a central usam o vidro da barra, nesta ordem.
    /** a troca de janelas e os avisos de volume; vazio: tema de antes deles */ #[serde(default)] pub more: Option<[Skin; 2]>,
    #[serde(default)] pub peek: Skin, #[serde(default)] pub hub: Skin, #[serde(default)] pub same: [bool; 2],
    /** as barras proprias de cada monitor */ #[serde(default)] pub screens: Vec<Skin>,
    #[serde(default)] pub piece: Skin, /** na ordem da tela; dois do mesmo tipo podem ter visuais diferentes */ #[serde(default)] pub pieces: Vec<(Kind, Skin)>,
    /// A camada viva: barra do WinRust, janela em uso, outras e terminal.
    #[serde(default)] pub layer: [Style; 4],
    #[serde(default)] pub terminal: Colors,
}

/// Um tema pronto: so cores e efeitos. Cantos e fontes ficam como a pessoa escolheu.
#[derive(Clone, PartialEq, Debug)]
pub struct Paint { pub style: Style, pub bg: Rgb, pub fg: Rgb, pub accent: Rgb, pub opacity: f32 }
pub const READY: [(&str, &str); 10] = [
    ("Boreal", "Noite roxa com luzes que fluem"), ("Neon", "Rosa e ciano sobre preto"), ("Oceano", "Azul fundo com um rastro de luz"), ("Vulcão", "Brasas, faíscas e vinho"), ("Floresta", "Verde fechado em ondas"),
    ("Cristal", "Vidro claro com arco-íris"), ("Neve", "Branco azulado, para o dia"), ("Papel", "Creme calmo, sem movimento"), ("Grafite", "Cinza discreto para trabalhar"), ("Cereja", "Vermelho e rosa quentes")];
pub fn ready(name: &str) -> Option<Paint> {
    let p = |s: &str, bg, fg, accent, opacity| Paint { style: preset(s).unwrap(), bg: c(bg), fg: c(fg), accent: c(accent), opacity };
    let calm = |colors: [Rgb; 4], opacity: f32| Style { colors, border_opacity: opacity, mouse_color: colors[0], ..preset("Discreto").unwrap() };
    Some(match name {
        "Boreal" => p("Aurora", 0x12101C, 0xF4F1FF, 0x8B5CFF, 0.55),
        "Neon" => p("Neon Líquido", 0x09060F, 0xFFF0FA, 0xFF2E9A, 0.6),
        "Oceano" => p("Cometa", 0x06162A, 0xE8F6FF, 0x2E9BFF, 0.6),
        "Vulcão" => p("Brasa", 0x1C0B0A, 0xFFF1E6, 0xFF5A1F, 0.62),
        "Floresta" => p("Esmeralda", 0x07180F, 0xEAFFF4, 0x12B57A, 0.6),
        "Cristal" => p("Prisma", 0x1A1D2B, 0xF7F8FF, 0x7A8CFF, 0.4),
        "Neve" => p("Gelo Vivo", 0xEAF3FB, 0x14202E, 0x2F7FD6, 0.72),
        "Papel" => Paint { style: calm([c(0xB08D57), c(0xD9C4A0), c(0xB08D57), c(0xE5D6BC)], 0.6), ..p("Discreto", 0xF6EFE2, 0x2C2419, 0xB5652B, 0.82) },
        "Grafite" => p("Discreto", 0x17181B, 0xF1F2F4, 0x7D8794, 0.72),
        "Cereja" => Paint { style: Style { colors: [c(0xFF3B5C), c(0xFF8FA3), c(0xD81E4A), c(0xFFB3C1)], ..preset("Aurora").unwrap() }, ..p("Aurora", 0x1D0A11, 0xFFF0F3, 0xF0365A, 0.6) },
        _ => return None,
    })
}
impl Paint {
    pub fn on(&self, c: &mut Config) {
        let skin = |k: &mut Skin, extra: f32| { (k.style, k.bg, k.fg, k.accent, k.bg_opacity) = (self.style.clone(), self.bg, self.fg, self.accent, (self.opacity + extra).min(1.0)); };
        for b in c.desk.bars_mut() { skin(&mut b.skin, 0.0); }
        skin(&mut c.desk.menu.skin, 0.1);
        skin(&mut c.desk.peek.skin, 0.1);
        skin(&mut c.desk.hub.skin, 0.05);
        skin(&mut c.desk.swap.skin, 0.15);
        skin(&mut c.desk.osd.skin, 0.15);
        for p in &mut c.desk.pieces { skin(&mut p.skin, 0.0); }
        let quiet = Style { glow: self.style.glow * 0.6, sheen: 0.0, mouse_inside: 0.0, sparks: 0.0, ..self.style.clone() };
        (c.layer.bar.style, c.layer.active.style, c.layer.terminal.style) = (self.style.clone(), quiet.clone(), quiet);
        c.layer.others.style.colors = self.style.colors;
        (c.terminal.bg, c.terminal.fg, c.terminal.cursor, c.terminal.ansi) = (self.bg, self.fg, self.accent, if light(self.bg) { ANSI_LIGHT } else { Terminal::default().ansi });
    }
}
fn light(c: Rgb) -> bool { c[0] as u32 * 3 + c[1] as u32 * 6 + c[2] as u32 > 1500 }
/// As cores comuns do terminal, escuras o bastante para um fundo claro.
const ANSI_LIGHT: [Rgb; 16] = [c(0x2A2D3A), c(0xB3203A), c(0x1B7A45), c(0x8A5A00), c(0x1F54B8), c(0x7A34B5), c(0x0B7280), c(0x5C6070),
    c(0x4A4F60), c(0xCC2F4B), c(0x23894F), c(0x9A6700), c(0x2B66D4), c(0x8E45CC), c(0x0F8291), c(0x1B1D26)];

impl Theme {
    pub fn of(c: &Config) -> Theme {
        let d = &c.desk;
        let pieces: Vec<(Kind, Skin)> = d.pieces.iter().map(|p| (p.kind, p.skin.clone())).collect();
        Theme { glass_total: 1, more: Some([d.swap.skin.clone(), d.osd.skin.clone()]), bar: d.bar.skin.clone(), menu: d.menu.skin.clone(), screens: d.screens.iter().map(|s| s.bar.skin.clone()).collect(), peek: d.peek.skin.clone(), hub: d.hub.skin.clone(), same: [d.peek.same, d.hub.same],
            piece: pieces.first().map_or_else(|| Skin { radius: 24.0, ..d.bar.skin.clone() }, |p| p.1.clone()), pieces,
            layer: [&c.layer.bar, &c.layer.active, &c.layer.others, &c.layer.terminal].map(|s| s.style.clone()), terminal: Colors { bg: c.terminal.bg, fg: c.terminal.fg, cursor: c.terminal.cursor, ansi: c.terminal.ansi } }
    }
    pub fn on(&self, c: &mut Config) {
        let d = &mut c.desk;
        (d.bar.skin, d.menu.skin, d.peek.skin, d.hub.skin, [d.peek.same, d.hub.same]) = (self.bar.clone(), self.menu.clone(), self.peek.clone(), self.hub.clone(), self.same);
        if let Some([a, b]) = &self.more { (d.swap.skin, d.osd.skin) = (a.clone(), b.clone()); }
        for (n, s) in d.screens.iter_mut().enumerate() { s.bar.skin = self.screens.get(n).unwrap_or(&self.bar).clone(); }
        let mut seen: Vec<Kind> = Vec::new();
        for p in &mut d.pieces {
            let of = || self.pieces.iter().filter(|x| x.0 == p.kind);
            p.skin = of().nth(seen.iter().filter(|k| **k == p.kind).count()).or(of().next()).map_or(&self.piece, |x| &x.1).clone();
            seen.push(p.kind);
        }
        let l = &mut c.layer;
        for (s, new) in [&mut l.bar, &mut l.active, &mut l.others, &mut l.terminal].into_iter().zip(&self.layer) { s.style = new.clone(); }
        let t = &self.terminal;
        (c.terminal.bg, c.terminal.fg, c.terminal.cursor, c.terminal.ansi) = (t.bg, t.fg, t.cursor, t.ansi);
    }
    /// Um arquivo de outra pessoa pode trazer qualquer numero: cada um volta para a faixa que o painel aceita.
    fn sane(&mut self) {
        let skins = [&mut self.bar, &mut self.menu, &mut self.piece, &mut self.peek, &mut self.hub].into_iter().chain(self.more.iter_mut().flatten()).chain(&mut self.screens).chain(self.pieces.iter_mut().map(|p| &mut p.1));
        for k in skins {
            k.radius = k.radius.clamp(0.0, 60.0);
            (k.blur, k.bg_opacity) = (k.blur.clamp(0.0, 1.0), k.bg_opacity.clamp(0.0, 1.0));
            if !font_ok(&k.font) { k.font = Skin::default().font; }
            style(&mut k.style);
        }
        self.layer.iter_mut().for_each(style);
        self.screens.truncate(16);
        self.pieces.truncate(64);
    }
}
fn style(s: &mut Style) {
    for v in [&mut s.border_opacity, &mut s.glow, &mut s.inner, &mut s.breathe, &mut s.bevel, &mut s.prism, &mut s.sheen, &mut s.tint, &mut s.grain, &mut s.mouse, &mut s.mouse_inside, &mut s.sparks] { *v = v.clamp(0.0, 1.0); }
    for (v, a, b) in [(&mut s.border, 0.0, 16.0), (&mut s.speed, 0.0, 5.0), (&mut s.radius, -1.0, 60.0), (&mut s.shape, 2.0, 8.0), (&mut s.offset, -20.0, 20.0), (&mut s.liquid, 0.0, 8.0), (&mut s.glow_size, 2.0, 90.0), (&mut s.inner_size, 2.0, 120.0),
        (&mut s.sheen_width, 5.0, 400.0), (&mut s.sheen_angle, -90.0, 90.0), (&mut s.sheen_every, 0.5, 30.0), (&mut s.mouse_radius, 20.0, 500.0)] { *v = v.clamp(a, b); }
    (s.repeat, s.waves, s.mode) = (s.repeat.clamp(1, 8), s.waves.clamp(1, 30), s.mode.min(MODES.len() as u8 - 1));
}

/// So o nome de uma fonte instalada: nada que pareca um caminho ou um endereco, nem marcas invisiveis.
fn font_ok(f: &str) -> bool { !f.trim().is_empty() && f.chars().count() <= 64 && f.chars().all(|c| c.is_alphanumeric() || " -_.,&'()+".contains(c)) }
/// Nomes que o Windows guarda para aparelhos (CON, NUL, COM1...), mesmo com extensao.
fn device(n: &str) -> bool {
    let n = n.trim().to_uppercase();
    ["CON", "PRN", "AUX", "NUL"].contains(&n.as_str()) || ["COM", "LPT"].iter().any(|d| n.strip_prefix(d).is_some_and(|x| x.chars().count() == 1 && "0123456789¹²³".contains(x)))
}
fn folder(p: &Paths) -> PathBuf { p.data.join("temas") }
fn file(p: &Paths, name: &str) -> Res<PathBuf> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 40 || !n.chars().all(|c| c.is_alphanumeric() || " -_".contains(c)) { return Err(tr("use só letras, números, espaço, - e _ no nome do tema").into()); }
    if device(n) { return Err(tr("o Windows não aceita esse nome; escolha outro").into()); }
    if READY.iter().any(|r| r.0.to_lowercase() == n.to_lowercase() || tr(r.0).to_lowercase() == n.to_lowercase()) { return Err(tr("esse nome já é de um tema pronto").into()); }
    Ok(folder(p).join(format!("{n}.{EXT}")))
}
pub fn write(path: &Path, t: &Theme) -> Res<()> {
    crate::apply::atomic_bytes(path, serde_json::to_string_pretty(t).map_err(|e| e.to_string())?.as_bytes())
}
pub fn read(path: &Path) -> Res<Theme> {
    use std::io::Read;
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut v = Vec::new();
    // Le no maximo um byte alem do limite, mesmo que o arquivo cresca no meio.
    fs::File::open(path).and_then(|f| f.take(MAX + 1).read_to_end(&mut v)).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&v, &name)
}
/// Um tema que veio de qualquer lugar, ja conferido. `name`: como chamar o arquivo no aviso de erro.
pub fn parse(v: &[u8], name: &str) -> Res<Theme> {
    let bad = || with("{} não é um tema do Glass Total", name);
    if v.len() as u64 > MAX { return Err(bad()); }
    let mut t: Theme = serde_json::from_slice(v).map_err(|_| bad())?;
    if t.glass_total != 1 { return Err(tr("esse tema é de uma versão mais nova do Glass Total").into()); }
    t.sane();
    Ok(t)
}
pub fn list(p: &Paths) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(folder(p)).into_iter().flatten().flatten().map(|e| e.path()).filter(|f| f.extension().is_some_and(|x| x == EXT)).filter_map(|f| Some(f.file_stem()?.to_string_lossy().into_owned())).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}
pub fn save(p: &Paths, name: &str, t: &Theme) -> Res<()> { write(&file(p, name)?, t) }
pub fn load(p: &Paths, name: &str) -> Res<Theme> { read(&file(p, name)?) }
pub fn delete(p: &Paths, name: &str) -> Res<()> { fs::remove_file(file(p, name)?).map_err(|e| e.to_string()) }
/// Guarda um tema que veio de fora, com um nome que ainda nao exista. Devolve o nome.
pub fn import(p: &Paths, from: &Path) -> Res<String> { let t = read(from)?; add(p, &from.file_stem().unwrap_or_default().to_string_lossy(), &t) }
pub fn add(p: &Paths, name: &str, t: &Theme) -> Res<String> {
    let base: String = name.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(34).collect();
    let base = if base.trim().is_empty() { "Tema".to_string() } else { base.trim().to_string() };
    let base = if device(&base) { format!("Tema {base}") } else { base };
    let free = |n: &String| file(p, n).is_ok_and(|f| !f.exists());
    let name = std::iter::once(base.clone()).chain((2..100).map(|n| format!("{base} {n}"))).find(free).ok_or(tr("já há temas demais com esse nome"))?;
    save(p, &name, t)?;
    Ok(name)
}
/// Veste a configuracao com o tema `name`, pronto ou salvo.
pub fn wear(p: &Paths, name: &str, c: &mut Config) -> Res<()> {
    match ready(name) { Some(t) => t.on(c), None => load(p, name)?.on(c) }
    Ok(())
}
fn last(p: &Paths) -> PathBuf { p.data.join(format!("tema-anterior.{EXT}")) }
pub fn can_undo(p: &Paths) -> bool { last(p).is_file() }
/// Guarda o visual de agora, para voltar a ele.
pub fn keep(p: &Paths, c: &Config) -> Res<()> { write(&last(p), &Theme::of(c)) }
/// Troca o visual de agora pelo anterior; de novo, volta.
pub fn undo(p: &Paths, c: &mut Config) -> Res<()> { let old = read(&last(p))?; keep(p, c)?; old.on(c); Ok(()) }

/// Um tema de dia e outro de noite.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Auto { pub on: bool, pub day: String, pub night: String, /** minutos do dia */ pub from: u32, pub to: u32, /** o ultimo que entrou sozinho: so troca na virada, e uma mudanca feita a mao fica ate la */ pub now: Option<bool> }
impl Default for Auto { fn default() -> Self { Auto { on: false, day: "Neve".into(), night: "Boreal".into(), from: 7 * 60, to: 19 * 60, now: None } } }
impl Auto {
    pub fn is_day(&self, t: Now) -> bool { let m = t.h * 60 + t.m; if self.from <= self.to { m >= self.from && m < self.to } else { m >= self.from || m < self.to } }
    /// A troca que falta fazer agora.
    pub fn due(&self, t: Now) -> Option<bool> { let day = self.is_day(t); (self.on && self.now != Some(day)).then_some(day) }
}
/// Faz a troca de dia e noite na configuracao. Verdadeiro: mudou, e precisa gravar. O terminal fica como esta.
pub fn turn(p: &Paths, c: &mut Config, t: Now) -> bool {
    let Some(day) = c.auto.due(t) else { return false };
    let (name, term) = (if day { c.auto.day.clone() } else { c.auto.night.clone() }, c.terminal.clone());
    // Um tema apagado nao pode fazer tentar para sempre.
    let _ = wear(p, &name, c);
    c.terminal = term;
    c.auto.now = Some(day);
    true
}

/// As cores de uma imagem viram um tema. `px`: pontos em BGRA.
pub fn paint_of(px: &[u8]) -> Option<Paint> {
    const N: usize = 24;
    let (mut bins, mut sum, mut n) = ([(0.0f32, 0.0f32); N], [0.0f32; 3], 0.0f32);
    for q in px.chunks_exact(4).filter(|q| q[3] > 40) {
        let [r, g, b] = [q[2], q[1], q[0]].map(|v| v as f32 / 255.0);
        for (s, v) in sum.iter_mut().zip([r, g, b]) { *s += v; }
        n += 1.0;
        let (h, s, v) = hsv([r, g, b]);
        let i = (h / 360.0 * N as f32) as usize % N;
        let w = s * s * v;
        bins[i].0 += w;
        bins[i].1 += w * (h - i as f32 * 360.0 / N as f32);
    }
    if n < 1.0 { return None; }
    let mut order: Vec<usize> = (0..N).collect();
    order.sort_by(|a, b| bins[*b].0.total_cmp(&bins[*a].0));
    let far = |a: usize, b: usize| a.abs_diff(b).min(N - a.abs_diff(b)) >= 2;
    let mut hues: Vec<f32> = Vec::new();
    let mut used: Vec<usize> = Vec::new();
    for i in order { if hues.len() < 4 && bins[i].0 > n * 0.004 && used.iter().all(|u| far(*u, i)) { used.push(i); hues.push(i as f32 * 360.0 / N as f32 + bins[i].1 / bins[i].0); } }
    let (mh, ms, _) = hsv(sum.map(|s| s / n));
    let gray = hues.is_empty();
    let colors: [Rgb; 4] = std::array::from_fn(|i| if gray { [c(0xFFFFFF), c(0xB9C0CC), c(0xE6E9EF), c(0x8C94A3)][i] } else {
        let h = hues[i % hues.len()];
        // Poucas cores na imagem: varia a claridade delas.
        rgb(h, if i >= hues.len() { 0.45 } else { 0.75 }, 1.0)
    });
    let accent = if gray { c(0x7D8794) } else { rgb(hues[0], 0.72, 0.92) };
    Some(Paint { style: Style { colors, mouse_color: colors[1], ..preset("Aurora").unwrap() }, bg: rgb(if gray { 0.0 } else { mh }, if gray { 0.0 } else { ms.clamp(0.25, 0.6) }, 0.12), fg: c(0xF5F5FA), accent, opacity: 0.58 })
}
fn hsv([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d < 1e-5 { 0.0 } else if max == r { 60.0 * ((g - b) / d).rem_euclid(6.0) } else if max == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
    (h, if max > 0.0 { d / max } else { 0.0 }, max)
}
fn rgb(h: f32, s: f32, v: f32) -> Rgb { [5.0, 3.0, 1.0].map(|n: f32| { let k = (n + h / 60.0).rem_euclid(6.0); ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8 }) }
/// As cores de uma imagem que ja esta na memoria: a capa da musica.
pub fn of_bytes(v: &[u8]) -> Option<Paint> { paint_of(&thumb(v)?) }
/// Uma imagem na memoria reduzida a 64 x 64, em BGRA.
pub fn thumb(v: &[u8]) -> Option<Vec<u8>> { square(v, 64) }
/// O quadrado do meio de uma imagem, em `n` x `n`, BGRA.
pub fn square(v: &[u8], n: u32) -> Option<Vec<u8>> {
    use windows::Win32::{Graphics::Imaging::*, System::Com::*};
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL).ok()?;
        let s = f.CreateStream().ok()?;
        s.InitializeFromMemory(v).ok()?;
        let pic = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        pic.GetSize(&mut w, &mut h).ok()?;
        let (s, c) = (w.min(h) as i32, f.CreateBitmapClipper().ok()?);
        c.Initialize(&pic, &WICRect { X: (w as i32 - s) / 2, Y: (h as i32 - s) / 2, Width: s, Height: s }).ok()?;
        small(&f, &c.into(), n).ok()
    }
}
unsafe fn small(f: &windows::Win32::Graphics::Imaging::IWICImagingFactory, pic: &windows::Win32::Graphics::Imaging::IWICBitmapSource, n: u32) -> windows::core::Result<Vec<u8>> {
    use windows::Win32::Graphics::Imaging::*;
    let small = f.CreateBitmapScaler()?;
    small.Initialize(pic, n, n, WICBitmapInterpolationModeFant)?;
    let out = f.CreateFormatConverter()?;
    out.Initialize(&small, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut v = vec![0u8; (n * n * 4) as usize];
    out.CopyPixels(std::ptr::null(), n * 4, &mut v)?;
    Ok(v)
}
pub fn of_image(path: &str) -> Res<Paint> {
    use windows::{core::HSTRING, Win32::{Foundation::GENERIC_READ, Graphics::Imaging::*, System::Com::*}};
    let go = || -> windows::core::Result<Vec<u8>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
            let pic = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            small(&f, &pic.into(), 64)
        }
    };
    go().ok().and_then(|v| paint_of(&v)).ok_or_else(|| tr("não consegui ler essa imagem").into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sand(n: &str) -> Paths { let r = std::env::temp_dir().join(format!("glass-total-tema-{n}-{}", std::process::id())); let _ = fs::remove_dir_all(&r); Paths { winrust: r.join("w"), data: r.join("d"), terminals: vec![], sandbox: true } }
    #[test]
    fn todos_os_prontos_vestem_tudo_e_se_leem() {
        for (n, _) in READY {
            let (mut c, t) = (Config::default(), ready(n).unwrap());
            c.desk.bar.skin.radius = 3.0;
            let lists = (c.desk.bar.left.clone(), c.desk.hub.tiles.clone(), c.desk.menu.width);
            t.on(&mut c);
            assert_eq!((c.desk.bar.skin.accent, c.desk.menu.skin.bg, c.desk.pieces[1].skin.fg, c.desk.bar.skin.radius), (t.accent, t.bg, t.fg, 3.0), "{n}");
            assert_eq!((c.desk.bar.left.clone(), c.desk.hub.tiles.clone(), c.desk.menu.width), lists, "o tema nao mexe em lugares");
            let lum = |c: Rgb| { let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]) };
            let k = |a: Rgb, b: Rgb| { let (a, b) = (lum(a), lum(b)); (a.max(b) + 0.05) / (a.min(b) + 0.05) };
            assert!(k(t.bg, t.fg) > 7.0, "{n}: texto {}", k(t.bg, t.fg));
            assert!(c.terminal.ansi.iter().skip(1).all(|a| k(t.bg, *a) > 2.5), "{n}: cores do terminal");
        }
    }
    #[test]
    fn salvar_mandar_e_receber() {
        let p = sand("ida");
        let mut c = Config::default();
        (c.desk.bar.skin.accent, c.desk.hub.same, c.desk.pieces[0].skin.radius) = ([1, 2, 3], false, 7.0);
        let mine = Theme::of(&c);
        save(&p, "Meu", &mine).unwrap();
        assert!(save(&p, "../fora", &mine).is_err() && save(&p, "boreal", &mine).is_err());
        let out = p.data.join("Meu.glasstotal");
        write(&out, &mine).unwrap();
        assert_eq!(import(&p, &out).unwrap(), "Meu 2");
        assert_eq!(list(&p), ["Meu", "Meu 2"]);
        let mut d = Config::default();
        d.desk.city = "Recife".into();
        keep(&p, &d).unwrap();
        wear(&p, "Meu 2", &mut d).unwrap();
        assert_eq!((Theme::of(&d), d.desk.city.as_str()), (mine.clone(), "Recife"));
        undo(&p, &mut d).unwrap();
        assert_eq!(Theme::of(&d), Theme::of(&Config::default()));
        undo(&p, &mut d).unwrap();
        assert_eq!(Theme::of(&d), mine, "de novo, volta");
        delete(&p, "Meu").unwrap();
        assert_eq!(list(&p), ["Meu 2"]);
        let _ = fs::remove_dir_all(p.data.parent().unwrap());
    }
    #[test]
    fn arquivo_estranho_nao_entra() {
        let p = sand("ruim");
        fs::create_dir_all(&p.data).unwrap();
        let f = p.data.join("x.glasstotal");
        for bad in ["", "{}", "[]", "{\"desk\":{}}"] { fs::write(&f, bad).unwrap(); assert!(read(&f).is_err(), "{bad}"); }
        let mut t = Theme::of(&Config::default());
        (t.bar.radius, t.bar.style.glow_size, t.bar.style.repeat, t.bar.style.mode, t.bar.font, t.layer[1].border) = (9e9, 1e30, 0, 200, "x".repeat(5000), -5.0);
        write(&f, &t).unwrap();
        let g = read(&f).unwrap();
        assert_eq!((g.bar.radius, g.bar.style.glow_size, g.bar.style.repeat, g.bar.style.mode, g.bar.font == Skin::default().font, g.layer[1].border), (60.0, 90.0, 1, 5, true, 0.0));
        for (font, ok) in [("Segoe UI Variable Display", true), ("源ノ角ゴシック", true), ("\\\\pc\\pasta\\x.ttf", false), ("C:/x.ttf", false), ("https://x.y/z", false), ("a\u{202E}b", false), ("  ", false)] { assert_eq!(font_ok(font), ok, "{font}"); }
        for n in ["NUL", "con", "Com1", "LPT9"] { assert!(save(&p, n, &t).is_err(), "{n}"); }
        assert!(!device("Concha") && !device("COM10") && !device("Lpt"));
        let odd = p.data.join("au.x.glasstotal");
        write(&odd, &t).unwrap();
        assert_eq!(import(&p, &odd).unwrap(), "Tema aux", "sem o ponto, viraria o nome de um aparelho");
        fs::write(&f, vec![b' '; MAX as usize + 1]).unwrap();
        assert!(read(&f).is_err());
        let _ = fs::remove_dir_all(p.data.parent().unwrap());
    }
    #[test]
    fn dia_e_noite_so_na_virada() {
        let p = sand("dia");
        let at = |h, m| Now { h, m, ..crate::dados::now() };
        let mut c = Config::default();
        assert!(!turn(&p, &mut c, at(12, 0)), "desligado");
        c.auto.on = true;
        let term = c.terminal.clone();
        assert!(turn(&p, &mut c, at(12, 0)) && c.desk.bar.skin.bg == ready("Neve").unwrap().bg && c.terminal == term);
        c.desk.bar.skin.bg = [9, 9, 9];
        assert!(!turn(&p, &mut c, at(18, 59)) && c.desk.bar.skin.bg == [9, 9, 9], "o que a pessoa mudou fica");
        assert!(turn(&p, &mut c, at(19, 0)) && c.desk.bar.skin.bg == ready("Boreal").unwrap().bg);
        c.auto.day = "apagado".into();
        assert!(turn(&p, &mut c, at(7, 0)) && !turn(&p, &mut c, at(7, 1)), "tenta uma vez so");
        let a = Auto { from: 1200, to: 300, ..Default::default() };
        assert!(a.is_day(at(23, 0)) && a.is_day(at(2, 0)) && !a.is_day(at(12, 0)), "atravessa a meia-noite");
    }
    #[test]
    fn cores_de_uma_imagem() {
        let of = |v: &[[u8; 3]]| paint_of(&v.iter().cycle().take(400).flat_map(|c| [c[2], c[1], c[0], 255]).collect::<Vec<_>>()).unwrap();
        let p = of(&[[250, 30, 30], [250, 30, 30], [20, 60, 240]]);
        assert!(p.accent[0] > 200 && p.accent[2] < 120, "{:?}", p.accent);
        assert!(p.style.colors[1][2] > 200, "a segunda cor e o azul: {:?}", p.style.colors);
        let g = of(&[[90, 90, 90], [200, 200, 200]]);
        assert!(g.accent == c(0x7D8794) && !light(g.bg));
        assert!(paint_of(&[0; 64]).is_none(), "tudo transparente");
        assert_eq!((rgb(0.0, 1.0, 1.0), rgb(120.0, 1.0, 1.0), rgb(240.0, 1.0, 1.0)), ([255, 0, 0], [0, 255, 0], [0, 0, 255]));
    }
}
