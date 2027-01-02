//! O palco do fundo vivo: o nome da musica em relevo, a faixa em volta, o cartao de vidro com os botoes e o relogio.
use crate::{config::{Bar, Rgb, Skin, Wall}, dados::{Music, Now, Order, MONTHS, WEEK}, desenho::{area, Area, Hit, Hits, Knob, Pen, Side, Type}, gpu::{self, Gpu}, idioma::{en, tr}, musica};
use windows::{core::Result, Win32::Graphics::{Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, Direct3D11::*, Dxgi::Common::*}};

/// As letras do rodizio, na ordem: vidro, neon, chama e cromado.
const TURNS: [u8; 4] = [0, 2, 4, 1];
pub const EVERY: u8 = 5;
/// O alcance do campo de distancia, em unidades: ate onde vai o brilho em volta das letras.
const REACH: f32 = 44.0;
const RING: f32 = 345.0;
/// A maior largura do nome.
const WIDE: f32 = 760.0;
pub const CARD: (f32, f32) = (430.0, 208.0);

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Params { a: [f32; 4], b: [f32; 4], c: [f32; 4], d: [f32; 4], e: [f32; 4], front: [f32; 4], side: [f32; 4], ring: [f32; 4] }

/// Onde cada parte fica, em unidades da tela. `u`: pixels por unidade.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plan { pub u: f32, pub w: f32, pub h: f32, pub name: (f32, f32), pub card: Area }
pub fn plan(w: &Wall, size: (u32, u32)) -> Plan {
    let u = (size.0 as f32 / 1000.0).min(size.1 as f32 / 720.0) * w.scale.clamp(0.5, 1.3);
    let (sw, sh) = (size.0 as f32 / u, size.1 as f32 / u);
    let top = (sh - 280.0 - if w.card { CARD.1 } else { 0.0 }) / 2.0 - 12.0;
    Plan { u, w: sw, h: sh, name: (sw / 2.0, top + 100.0), card: area((sw - CARD.0) / 2.0, top + 280.0, CARD.0, CARD.1) }
}
/// O nome sem o que so atrapalha em letras grandes: "(feat. ...)", " - Remastered 2011".
fn short(t: &str) -> &str {
    let low = t.to_lowercase();
    let cut = [" - ", " – ", " (feat", " (ft", " [feat", " (with ", " (remaster", " (ao vivo", " (live"].iter().filter_map(|c| low.find(c)).min().filter(|n| *n > 0 && t.is_char_boundary(*n));
    cut.map_or(t, |n| t[..n].trim_end())
}
/// Em uma linha, ou nas duas mais parecidas; e a escala das letras.
fn lines(t: &str, width: &dyn Fn(&str) -> f32) -> (Vec<String>, f32) {
    let one = WIDE / width(t).max(1.0);
    if one >= 0.6 { return (vec![t.into()], one.min(1.0)); }
    let best = t.match_indices(' ').map(|(n, _)| (width(&t[..n]).max(width(&t[n + 1..])), n)).min_by(|a, b| a.0.total_cmp(&b.0));
    match best { Some((w, n)) => (vec![t[..n].into(), t[n + 1..].into()], (WIDE / w).clamp(0.38, 0.66)), None => (vec![t.into()], one.max(0.38)) }
}
/// A distancia ao quadrado ate o ponto mais proximo, em uma linha (Felzenszwalb e Huttenlocher).
fn edt(f: &mut [f32], v: &mut Vec<usize>, z: &mut Vec<f32>, out: &mut Vec<f32>) {
    let n = f.len();
    v.clear(); z.clear(); out.clear();
    v.push(0); z.push(f32::NEG_INFINITY);
    for q in 1..n {
        loop {
            let k = *v.last().unwrap();
            let s = ((f[q] + (q * q) as f32) - (f[k] + (k * k) as f32)) / (2 * (q - k)) as f32;
            if s <= *z.last().unwrap() && v.len() > 1 { v.pop(); z.pop(); } else { v.push(q); z.push(s); break; }
        }
    }
    let mut k = 0;
    for q in 0..n {
        while k + 1 < v.len() && z[k + 1] < q as f32 { k += 1; }
        let d = q as f32 - v[k] as f32;
        out.push(d * d + f[v[k]]);
    }
    f.copy_from_slice(out);
}
fn edt2(g: &mut [f32], w: usize, h: usize) {
    let (mut v, mut z, mut o, mut col) = (Vec::new(), Vec::new(), Vec::new(), vec![0.0; h]);
    for x in 0..w { for y in 0..h { col[y] = g[y * w + x]; } edt(&mut col, &mut v, &mut z, &mut o); for y in 0..h { g[y * w + x] = col[y]; } }
    for r in g.chunks_exact_mut(w) { edt(r, &mut v, &mut z, &mut o); }
}
/// `fat`: quanto as letras engordam, com os cantos redondos. Da cobertura das letras: a distancia da beirada e a
/// inclinacao da superficie, de 0 a 65535. A ideia de inflar uma letra engordada vem do View Bar; a forma aqui e outra:
/// a de uma pelicula cheia de ar (equacao de Poisson), que fica lisa e sem vinco no meio do traco.
fn relief(a: &[u8], w: usize, h: usize, px: f32, fat: f32) -> Vec<u16> {
    const FAR: f32 = 1e8;
    let half = |v: u8| v as f32 / 255.0;
    let mut out: Vec<f32> = a.iter().map(|v| { let v = half(*v); if v >= 1.0 { 0.0 } else if v <= 0.0 { FAR } else { (0.5 - v).max(0.0).powi(2) } }).collect();
    let mut ins: Vec<f32> = a.iter().map(|v| { let v = half(*v); if v <= 0.0 { 0.0 } else if v >= 1.0 { FAR } else { (v - 0.5).max(0.0).powi(2) } }).collect();
    std::thread::scope(|s| { s.spawn(|| edt2(&mut out, w, h)); edt2(&mut ins, w, h); });
    // Em pixels. O desfoque arredonda os cantos, para dentro e para fora.
    let mut sd: Vec<f32> = ins.iter().zip(&out).map(|(i, o)| i.sqrt() - o.sqrt() + fat * px).collect();
    for _ in 0..2 { soft(&mut sd, w, h, (0.55 * px * fat.min(2.0)).round() as usize); }
    let top = sd.iter().copied().fold(1.0f32, f32::max);
    let mut u: Vec<f32> = sd.iter().map(|d| { let d = d.clamp(0.0, top); (top * top - (top - d).powi(2)) / 2.0 }).collect();
    // Perto da beirada o valor sai da distancia, que e exata; dentro, da media dos vizinhos.
    let inside: Vec<Vec<u32>> = (0..2).map(|c| (1..h - 1).flat_map(|y| (1..w - 1).map(move |x| (x, y))).filter(|(x, y)| (x + y) % 2 == c && sd[y * w + x] > 1.0).map(|(x, y)| (y * w + x) as u32).collect()).collect();
    for _ in 0..(top * 2.4).clamp(20.0, 110.0) as usize { for c in &inside { for i in c { let i = *i as usize; u[i] += 1.82 * ((u[i - 1] + u[i + 1] + u[i - w] + u[i + w] + 1.0) / 4.0 - u[i]); } } }
    let (mut nx, mut ny) = (vec![0.0f32; w * h], vec![0.0f32; w * h]);
    for y in 1..h - 1 { for x in 1..w - 1 {
        let i = y * w + x;
        let (gx, gy, up) = if sd[i] > 1.5 { (u[i - 1] - u[i + 1], u[i - w] - u[i + w], 2.0 * (2.0 * u[i].max(0.0)).sqrt()) } else { (sd[i - 1] - sd[i + 1], sd[i - w] - sd[i + w], 0.0) };
        // Um pouco mais achatada que um tubo: o miolo fica calmo, e a leitura melhora.
        let l = (gx * gx + gy * gy + up * up * 1.35).sqrt().max(1e-4);
        (nx[i], ny[i]) = (gx / l, gy / l);
    } }
    for g in [&mut nx, &mut ny] { for _ in 0..2 { soft(g, w, h, (0.75 * px).round().max(1.0) as usize); } }
    let b = |v: f32| ((v * 0.5 + 0.5).clamp(0.0, 1.0) * 65535.0) as u16;
    (0..w * h).flat_map(|i| [b(sd[i] / px / REACH), b(nx[i]), b(ny[i]), 65535]).collect()
}
fn soft(g: &mut [f32], w: usize, h: usize, r: usize) {
    let run = |s: &[f32], o: &mut [f32]| {
        let n = s.len();
        let mut sum: f32 = (0..=r).map(|i| s[i.min(n - 1)]).sum::<f32>() + s[0] * r as f32;
        for i in 0..n { o[i] = sum / (2 * r + 1) as f32; sum += s[(i + r + 1).min(n - 1)] - s[i.saturating_sub(r)]; }
    };
    let mut o = vec![0.0; w];
    for l in g.chunks_exact_mut(w) { run(l, &mut o); l.copy_from_slice(&o); }
    let (mut c, mut o) = (vec![0.0; h], vec![0.0; h]);
    for x in 0..w { for y in 0..h { c[y] = g[y * w + x]; } run(&c, &mut o); for y in 0..h { g[y * w + x] = o[y]; } }
}
fn hue(c: Rgb) -> (f32, f32) {
    let v = c.map(|x| x as f32 / 255.0);
    let (a, b) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2]));
    if a - b < 0.02 { return (0.0, 0.0); }
    let h = if a == v[0] { (v[1] - v[2]) / (a - b) } else if a == v[1] { 2.0 + (v[2] - v[0]) / (a - b) } else { 4.0 + (v[0] - v[1]) / (a - b) };
    (h.rem_euclid(6.0) / 6.0, (a - b) / a)
}
/// Clara o bastante para brilhar no escuro, sem mudar de tom.
fn bright(c: Rgb, top: f32) -> [f32; 3] { let m = c.iter().copied().max().unwrap().max(1) as f32; c.map(|v| v as f32 / m * top.max(m / 255.0)) }
/// A cor das letras e a do corpo delas: da paleta, a mais distante da primeira.
pub fn pair(colors: &[Rgb; 4], accent: Rgb) -> ([f32; 3], [f32; 3]) {
    let a = hue(accent);
    let far = |c: &Rgb| { let b = hue(*c); let d = (a.0 - b.0).abs(); d.min(1.0 - d) * b.1 };
    let side = colors.iter().copied().max_by(|x, y| far(x).total_cmp(&far(y))).unwrap();
    // Uma capa de uma cor so: o corpo fica no mesmo tom, mais fundo.
    (bright(accent, 0.96), if far(&side) < 0.05 { bright(accent, 0.96).map(|v| v * 0.55) } else { bright(side, 0.8) })
}

/// Letras sendo preparadas em outra linha: o fundo nao para enquanto isso.
struct Next { name: Name, size: (u32, u32), rx: std::sync::mpsc::Receiver<Vec<u16>> }
struct Name { /** o tipo das letras */ look: u8, key: String, field: Option<ID3D11ShaderResourceView>, half: (f32, f32), strip: ID3D11ShaderResourceView, high: f32, times: f32, /** ha o que escrever na faixa */ ring: bool }
pub struct Stage { ps: [ID3D11PixelShader; 3], cb: ID3D11Buffer, smooth: ID3D11SamplerState, blend: ID3D11BlendState, name: Option<Name>, /** a musica da vez no rodizio, e a posicao em TURNS */ turn: (String, usize), next: Option<Next>, /** espera as letras ficarem prontas */ pub wait: bool, back: Option<((u32, u32), ID3D11Texture2D, ID3D11ShaderResourceView)>, cover: Option<(String, ID3D11ShaderResourceView)>, layer: Option<((u32, u32), ID3D11Texture2D, ID3D11ShaderResourceView)> }
/// O que o palco precisa saber em cada quadro.
pub struct Now3<'a> { pub music: &'a Music, /** o texto da pessoa no lugar do nome da musica, e o da faixa; vazios: os da musica */ pub name: &'a str, pub band: &'a str, pub bar: &'a Bar, pub colors: [Rgb; 4], pub accent: Rgb, pub time: f32, pub beat: f32, pub bands: [f32; 8], /** ha quanto tempo esta musica entrou */ pub age: f32, /** o mouse, em unidades */ pub cursor: Option<(f32, f32)>, /** o ponto que esta sendo arrastado */ pub held: Option<f32> }

fn texture(g: &Gpu, w: u32, h: u32, f: DXGI_FORMAT, bind: i32, data: Option<(&[u8], u32)>) -> Result<ID3D11Texture2D> {
    let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: f, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: bind as u32, ..Default::default() };
    let s = data.map(|(v, p)| D3D11_SUBRESOURCE_DATA { pSysMem: v.as_ptr() as _, SysMemPitch: p, SysMemSlicePitch: 0 });
    let mut t = None;
    unsafe { g.device.CreateTexture2D(&d, s.as_ref().map(|s| s as *const _), Some(&mut t))?; }
    Ok(t.unwrap())
}
fn view(g: &Gpu, t: &ID3D11Texture2D) -> Result<ID3D11ShaderResourceView> { let mut v = None; unsafe { g.device.CreateShaderResourceView(t, None, Some(&mut v))?; } Ok(v.unwrap()) }
const BOTH: i32 = D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0;
/// O alfa de uma textura, de volta para a memoria.
unsafe fn alpha(g: &Gpu, t: &ID3D11Texture2D, w: usize, h: usize) -> Result<Vec<u8>> {
    let d = D3D11_TEXTURE2D_DESC { Width: w as u32, Height: h as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() };
    let mut b = None;
    g.device.CreateTexture2D(&d, None, Some(&mut b))?;
    let b = b.unwrap();
    g.ctx.CopyResource(&b, t);
    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
    g.ctx.Map(&b, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
    let v = (0..h).flat_map(|y| std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w * 4).iter().skip(3).step_by(4).copied()).collect();
    g.ctx.Unmap(&b, 0);
    Ok(v)
}
impl Stage {
    pub fn new(g: &Gpu) -> Result<Stage> {
        let make = |b: &[u8]| -> Result<ID3D11PixelShader> { let mut p = None; unsafe { g.device.CreatePixelShader(b, None, Some(&mut p))?; } Ok(p.unwrap()) };
        let (mut cb, mut sm, mut bl) = (None, None, None);
        let mut d = D3D11_BLEND_DESC::default();
        d.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC { BlendEnable: true.into(), SrcBlend: D3D11_BLEND_ONE, DestBlend: D3D11_BLEND_INV_SRC_ALPHA, BlendOp: D3D11_BLEND_OP_ADD, SrcBlendAlpha: D3D11_BLEND_ONE, DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA, BlendOpAlpha: D3D11_BLEND_OP_ADD, RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8 };
        unsafe {
            g.device.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: size_of::<Params>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
            g.device.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: 1.0, ..Default::default() }, Some(&mut sm))?;
            g.device.CreateBlendState(&d, Some(&mut bl))?;
        }
        Ok(Stage { ps: [make(gpu::code!("palco-ps_nome"))?, make(gpu::code!("palco-ps_capa"))?, make(gpu::code!("palco-ps_cola"))?], cb: cb.unwrap(), smooth: sm.unwrap(), blend: bl.unwrap(), name: None, turn: (String::new(), TURNS.len() - 1), next: None, wait: false, back: None, cover: None, layer: None })
    }
    /// Prepara as letras e a capa; so refaz quando algo muda.
    fn ready(&mut self, g: &Gpu, pen: &mut Pen, w: &Wall, n: &Now3, u: f32) -> Result<()> {
        let (m, font) = (n.music, &n.bar.skin.font);
        if w.letters == EVERY {
            // Na previa do painel a musica nao muda: troca com o tempo.
            let song = if self.wait { ((n.time / 4.0) as i64).to_string() } else { format!("{}\n{}", m.title, m.artist) };
            if self.turn.0 != song { self.turn = (song, (self.turn.1 + 1) % TURNS.len()); }
        }
        let look = if w.letters == EVERY { TURNS[self.turn.1] } else { w.letters };
        // Automatica: a pesada no contorno aceso, a arredondada nas infladas.
        let choice = match w.face { 0 if matches!(look, 2 | 4) => 1, 3 => 0, v => v };
        // O espaco compensa o que elas engordam. Em escritas ligadas (arabe e outras) ele separaria as letras.
        let song = short(&m.title);
        let title = if n.name.trim().is_empty() { song } else { n.name.trim() };
        let air = if title.chars().all(|c| !('\u{590}'..'\u{1100}').contains(&c)) { 0.035 } else { 0.0 };
        let round = ["Arial Rounded MT Bold", "Arial Rounded MT"].into_iter().find(|f| pen.has(f));
        let (face, fat) = match (choice, round) { (0, Some(f)) => (format!("{f}|700|{air}"), 2.6), (0, None) => (format!("Segoe UI|800|{air}"), 3.0), (1, _) => (format!("Segoe UI|900|{air}"), if matches!(look, 2 | 4) { 0.5 } else { 1.6 }), _ => (format!("{font}|650|{air}"), 2.6) };
        let face = face.as_str();
        let px = (u * 1.15).clamp(0.5, 2.6);
        // Dois monitores de medidas parecidas usam as mesmas letras.
        let px = (px * 4.0).ceil() / 4.0;
        let same = format!("{title}\n{}\n{}\n{}\n{}\n{font}\n", n.band, m.title, m.artist, m.album) + face + "\n";
        let old = self.next.as_ref().map(|x| &x.name).or(self.name.as_ref()).and_then(|x| x.key.strip_prefix(&same)).and_then(|k| k.parse::<f32>().ok());
        if old.is_none_or(|o| o < px) {
            let (l, k) = lines(title, &|s| pen.width(s, face, 100.0, true) * 1.03);
            let size = 104.0 * k;
            let (w, h) = (l.iter().map(|s| pen.width(s, face, size, true)).fold(40.0, f32::max) + 12.0, size * 1.16 * l.len() as f32);
            let (hw, hh) = (w / 2.0 + REACH, h / 2.0 + REACH);
            let (tw, th) = ((hw * 2.0 * px).ceil() as u32, (hh * 2.0 * px).ceil() as u32);
            let t = texture(g, tw, th, DXGI_FORMAT_B8G8R8A8_UNORM, BOTH, None)?;
            pen.put(&t, px, true, |p| for (i, s) in l.iter().enumerate() { p.text(s, area(REACH, REACH + size * 1.16 * i as f32, w, size * 1.16), &Type { font: face, size, bold: true, color: [255; 3], alpha: 1.0 }, Side::Center); })?;
            let ink = unsafe { alpha(g, &t, tw as usize, th as usize)? };
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || { let _ = tx.send(relief(&ink, tw as usize, th as usize, px, fat * k)); });
            // A faixa: artista e album, quantas vezes couber na volta.
            let second = if m.album.trim().is_empty() || m.album.eq_ignore_ascii_case(&m.title) { song } else { short(&m.album) };
            let band = n.band.trim();
            let text = if band.is_empty() { [m.artist.as_str(), second] } else { [band, ""] }.iter().filter(|s| !s.trim().is_empty()).map(|s| format!("{}  ★  ", s.to_uppercase())).collect::<String>();
            let round = std::f32::consts::TAU * RING;
            let wide = pen.width(&text, font, 27.0, true).max(60.0);
            let fit = (round / wide).min(1.0);
            let (rw, rh) = (((wide * px * 1.3).min(8000.0)) as u32, (36.0 * px * 1.3) as u32);
            let t = texture(g, rw.max(8), rh.max(8), DXGI_FORMAT_B8G8R8A8_UNORM, BOTH, None)?;
            pen.put(&t, rw as f32 / wide, true, |p| p.text(&text, area(0.0, 0.0, wide + 40.0, 36.0), &Type { font, size: 27.0, bold: true, color: [255; 3], alpha: 1.0 }, Side::Left))?;
            self.next = Some(Next { size: (tw, th), rx, name: Name { look, key: format!("{same}{px}"), field: None, half: (hw, hh), strip: view(g, &t)?, high: 18.0 * fit, times: (round / wide).round().max(1.0), ring: !text.is_empty() } });
        }
        let done = self.next.as_ref().and_then(|x| if self.wait { x.rx.recv().ok() } else { x.rx.try_recv().ok() });
        if let Some(v) = done {
            let x = self.next.take().unwrap();
            let raw = unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2) };
            let field = view(g, &texture(g, x.size.0, x.size.1, DXGI_FORMAT_R16G16B16A16_UNORM, D3D11_BIND_SHADER_RESOURCE.0, Some((raw, x.size.0 * 8)))?)?;
            self.name = Some(Name { field: Some(field), ..x.name });
        }
        if let (None, Some(x)) = (&self.next, &mut self.name) { x.look = look; }
        let key = format!("{}\n{}\n{}\n{:?}", m.title, m.artist, m.art.is_some(), if m.art.is_some() { [[0; 3]; 4] } else { n.colors });
        if self.cover.as_ref().is_none_or(|c| c.0 != key) {
            const N: u32 = 384;
            let own = || -> Vec<u8> { (0..N * N).flat_map(|i| {
                // Sem capa: um degrade com as cores do tema.
                let (x, y) = ((i % N) as f32 / N as f32, (i / N) as f32 / N as f32);
                let c = |k: usize| 255.0f32.min((n.colors[0][k] as f32 * (1.0 - x) + n.colors[2][k] as f32 * x) * (1.0 - y * 0.6) + n.colors[3][k] as f32 * y * 0.4) as u8;
                [c(2), c(1), c(0), 255]
            }).collect() };
            let v = m.art.as_ref().and_then(|a| crate::tema::square(a, N)).unwrap_or_else(own);
            self.cover = Some((key, view(g, &texture(g, N, N, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_SHADER_RESOURCE.0, Some((&v, N * 4)))?)?));
        }
        Ok(())
    }
    fn pass(&self, g: &Gpu, tex: &ID3D11Texture2D, vs: &ID3D11VertexShader, n: usize, r: (f32, f32, f32, f32), p: &Params, views: [Option<ID3D11ShaderResourceView>; 3]) -> Result<()> {
        let (c, rtv) = (&g.ctx, g.target(tex)?);
        unsafe {
            c.ClearState();
            c.UpdateSubresource(&self.cb, 0, None, p as *const _ as _, 0, 0);
            c.OMSetRenderTargets(Some(&[Some(rtv)]), None);
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: r.0.floor(), TopLeftY: r.1.floor(), Width: r.2.ceil(), Height: r.3.ceil(), MinDepth: 0.0, MaxDepth: 1.0 }]));
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(vs, None);
            c.PSSetShader(&self.ps[n], None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.smooth.clone())]));
            c.PSSetShaderResources(0, Some(&views));
            c.Draw(3, 0);
            c.ClearState();
        }
        Ok(())
    }
    /// Desenha por cima do fundo; `behind`: o que as letras de vidro mostram, se nao for o proprio `tex`. Devolve os botoes, em unidades.
    pub fn draw(&mut self, g: &Gpu, vs: &ID3D11VertexShader, pen: &mut Pen, tex: &ID3D11Texture2D, behind: Option<&ID3D11Texture2D>, size: (u32, u32), w: &Wall, n: &Now3) -> Result<Hits> {
        let q = plan(w, size);
        self.ready(g, pen, w, n, q.u)?;
        let v4 = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
        let (front, side) = pair(&n.colors, n.accent);
        // A musica nova entra crescendo.
        let come = 1.0 - (1.0 - (n.age / 0.7).clamp(0.0, 1.0)).powi(3);
        let mut p = Params { front: v4(front), side: v4(side), ring: v4(side.map(|v| (v * 1.1 + 0.16).min(1.0))), ..Default::default() };
        let t = n.time;
        if self.back.as_ref().is_none_or(|b| b.0 != size) {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            unsafe { tex.GetDesc(&mut d); }
            let t = texture(g, size.0, size.1, d.Format, D3D11_BIND_SHADER_RESOURCE.0, None)?;
            let v = view(g, &t)?;
            self.back = Some((size, t, v));
        }
        unsafe { g.ctx.ClearState(); g.ctx.CopyResource(&self.back.as_ref().unwrap().1, behind.unwrap_or(tex)); }
        if let Some(m) = &self.name {
            let u = q.u * (0.86 + 0.14 * come) * (1.0 + 0.018 * n.beat);
            p.a = [q.name.0 * q.u, q.name.1 * q.u, u, t];
            p.b = [m.half.0, m.half.1, REACH, m.look as f32];
            p.c = [RING, m.high, m.times, (w.ring && m.ring) as u8 as f32];
            p.d = [0.13 * (t * 0.42).sin(), 0.05 * (t * 0.31).cos() - 0.03, n.beat, come];
            p.e = [48.0, w.orbs as u8 as f32, size.0 as f32, size.1 as f32];
            let (hw, up, down) = (470.0 * u, 215.0 * u, 230.0 * u);
            self.pass(g, tex, vs, 0, (p.a[0] - hw, p.a[1] - up, hw * 2.0, up + down), &p, [m.field.clone(), Some(m.strip.clone()), self.back.as_ref().map(|b| b.2.clone())])?;
        }
        if !w.card { return Ok(Vec::new()); }
        let k = &Skin { accent: front.map(|v| (v * 255.0) as u8), ..n.bar.skin.clone() };
        let r = q.card;
        pen.put(tex, q.u, false, |p| p.glass(r, &Skin { radius: k.radius.clamp(0.0, 40.0), bg_opacity: k.bg_opacity.max(0.35), ..k.clone() }))?;
        // A borda viva da barra, com as cores da vez.
        let mut st = k.overlay();
        if w.cover && n.music.colors.is_some() { st.colors = n.colors; }
        let m = st.margin() + 2.0;
        let (lw, lh) = (((r.w + m * 2.0) * q.u).ceil() as u32, ((r.h + m * 2.0) * q.u).ceil() as u32);
        if self.layer.as_ref().is_none_or(|l| l.0 != (lw, lh)) { let t = texture(g, lw, lh, DXGI_FORMAT_B8G8R8A8_UNORM, BOTH, None)?; let v = view(g, &t)?; self.layer = Some(((lw, lh), t, v)); }
        let (_, lt, lv) = self.layer.as_ref().unwrap();
        let cur = n.cursor.map(|c| ((c.0 - r.x + m) * q.u, (c.1 - r.y + m) * q.u));
        unsafe { g.ctx.ClearState(); }
        g.draw(&g.target(lt)?, lw, lh, &gpu::params(&st, [m * q.u, m * q.u, r.w * q.u, r.h * q.u], 0.0, q.u, t, cur, 1.0));
        let at = (((r.x - m) * q.u).round(), ((r.y - m) * q.u).round());
        p.a = [at.0, at.1, q.u, t];
        p.d[3] = 1.0;
        self.pass(g, tex, vs, 2, (at.0, at.1, lw as f32, lh as f32), &p, [None, Some(lv.clone()), None])?;
        let art = cover_at(r);
        p.a = [(art.x + art.w / 2.0) * q.u, (art.y + art.h / 2.0) * q.u, q.u, t];
        p.b[0] = art.w / 2.0;
        p.d = [0.36 + 0.10 * (t * 0.5).sin(), 0.05 * (t * 0.37).sin(), n.beat, come];
        let half = art.w * 0.85 * q.u;
        self.pass(g, tex, vs, 1, (p.a[0] - half, p.a[1] - half, half * 2.0, half * 2.0), &p, [None, self.cover.as_ref().map(|c| c.1.clone()), None])?;
        pen.put(tex, q.u, false, |p| card(p, r, k, n))
    }
}
fn cover_at(r: Area) -> Area { area(r.x + 26.0, r.y + 40.0, 126.0, 126.0) }
/// A altura de cada risco da onda: um desenho proprio de cada musica.
fn wave(seed: &str, i: usize) -> f32 {
    let h = seed.bytes().chain([i as u8, 77]).fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    let x = i as f32 / 35.0;
    (0.25 + 0.75 * ((h >> 9) % 1000) as f32 / 1000.0) * (0.35 + 0.65 * (x * std::f32::consts::PI).sin())
}
fn card(p: &mut Pen, r: Area, k: &Skin, n: &Now3) -> Hits {
    let m = n.music;
    let ty = |size: f32, bold: bool, alpha: f32| Type { font: &k.font, size, bold, color: k.fg, alpha };
    let over = |a: Area| n.cursor.is_some_and(|c| a.has(c));
    let (x, w) = (r.x + 188.0, r.w - 188.0 - 22.0);
    let mut hits = Vec::new();
    p.fill(area(x, r.y + 23.0, 6.0, 6.0), 3.0, if m.playing { [52, 211, 120] } else { k.fg }, if m.playing { 1.0 } else { 0.5 });
    p.text(if m.playing { tr("Tocando agora") } else { tr("Em pausa") }, area(x + 12.0, r.y + 16.0, w - 12.0, 20.0), &ty(11.5, false, 0.85), Side::Left);
    p.text(&m.title, area(x, r.y + 35.0, w, 28.0), &ty(20.0, true, 1.0), Side::Left);
    p.text(&m.artist, area(x, r.y + 61.0, w, 18.0), &ty(12.5, false, 0.8), Side::Left);
    let now = n.held.unwrap_or(musica::part(m));
    let step = w / 36.0;
    for i in 0..36 {
        let live = if m.playing { 0.45 + 0.95 * n.bands[(i * 5 + 3) % 8] } else { 0.4 };
        let h = (wave(&m.title, i) * live * 32.0).clamp(3.0, 32.0);
        p.fill(area(x + i as f32 * step, r.y + 98.0 - h / 2.0, 2.6, h), 1.3, k.accent, if (i as f32 + 0.5) / 36.0 <= now { 1.0 } else { 0.42 });
    }
    let line = area(x, r.y + 123.0, w, 4.0);
    p.fill(line, 2.0, k.fg, 0.24);
    p.fill(area(line.x, line.y, line.w * now, 4.0), 2.0, k.fg, 0.95);
    if m.seek && m.len > 0.0 {
        let hit = area(line.x, line.y - 8.0, line.w, 20.0);
        let s = if over(hit) || n.held.is_some() { 12.0 } else { 9.0 };
        p.fill(area(line.x + line.w * now - s / 2.0, line.y + 2.0 - s / 2.0, s, s), s / 2.0, [255; 3], 1.0);
        hits.push((hit, Hit::Slide(Knob::Seek, line, false)));
    }
    if m.len > 0.0 {
        p.text(&musica::clock(now * m.len), area(x, r.y + 130.0, 70.0, 16.0), &ty(10.5, false, 0.8), Side::Left);
        p.text(&musica::clock(m.len), area(x + w - 70.0, r.y + 130.0, 70.0, 16.0), &ty(10.5, false, 0.8), Side::Right);
    }
    let y = r.y + 170.0;
    let ink = if k.accent.iter().map(|v| *v as u32).sum::<u32>() > 430 { [18, 16, 26] } else { [255; 3] };
    let mut button = |cx: f32, g: &str, on: bool, big: bool, o: Order| {
        let s = if big { 40.0 } else { 30.0 };
        let a = area(cx - s / 2.0, y - s / 2.0, s, s);
        if big { p.fill(a, 20.0, k.accent, if over(a) { 1.0 } else { 0.9 }); } else { p.fill(a, 8.0, if on { k.accent } else { k.fg }, if over(a) { 0.26 } else if on { 0.24 } else { 0.1 }); }
        p.symbol(g, a, if big { 16.0 } else { 13.0 }, if big { ink } else if on { k.accent } else { k.fg }, 0.95);
        hits.push((a, Hit::Order(o)));
    };
    let c = |i: f32| x + 15.0 + (w - 30.0) / 4.0 * i;
    if let Some(on) = m.shuffle { button(c(0.0), "\u{E8B1}", on, false, Order::Shuffle); }
    button(c(1.0), "\u{E892}", false, false, Order::Prev);
    button(c(2.0), if m.playing { "\u{E769}" } else { "\u{E768}" }, false, true, Order::Play);
    button(c(3.0), "\u{E893}", false, false, Order::Next);
    if let Some(v) = m.repeat { button(c(4.0), if v == 2 { "\u{E8ED}" } else { "\u{E8EE}" }, v > 0, false, Order::Repeat); }
    hits.push((cover_at(r), Hit::Raise));
    hits
}
/// O relogio, no canto de baixo.
pub fn clock(p: &mut Pen, w: f32, h: f32, k: &Skin, now: Now, h12: bool) {
    let ty = |size: f32, alpha: f32, color: Rgb| Type { font: if size > 30.0 { "Segoe UI Light" } else { &k.font }, size, bold: false, color, alpha };
    let (d, m) = (tr(WEEK[now.week as usize % 7]), tr(MONTHS[(now.month as usize + 11) % 12]));
    let date = if en() { format!("{d}, {m} {}", now.day) } else { format!("{d}, {} de {m}", now.day) };
    for (o, c, a) in [(1.2, [0; 3], 0.5), (0.0, k.fg, 0.95)] {
        p.text(&now.clock(false, h12), area(w - 442.0 + o, h - 150.0 + o, 400.0, 52.0), &ty(43.0, a, c), Side::Right);
        p.text(&date, area(w - 442.0 + o, h - 98.0 + o, 400.0, 22.0), &ty(13.5, a, c), Side::Right);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn o_nome_cabe_e_perde_o_excesso() {
        assert_eq!((short("Noite (feat. Alguém)"), short("Rua - Remastered 2011"), short("Live Wire"), short("(feat. x)"), short("Da uma - Remix")), ("Noite", "Rua", "Live Wire", "(feat. x)", "Da uma"));
        let w = |s: &str| s.chars().count() as f32 * 55.0;
        assert_eq!(lines("Midnight Circuit", &w), (vec!["Midnight Circuit".into()], WIDE / 880.0));
        let (l, k) = lines("Quem Não É Visto Não É Lembrado", &w);
        assert!(l.len() == 2 && l.join(" ") == "Quem Não É Visto Não É Lembrado" && l.iter().all(|s| w(s) * k <= WIDE + 0.1), "{l:?} {k}");
        assert_eq!(lines("Oi", &w), (vec!["Oi".into()], 1.0));
        assert_eq!(lines("", &|_| 0.0).0.len(), 1);
    }
    #[test]
    fn o_relevo_sobe_do_contorno_ao_meio() {
        // Uma barra de 20 pixels de largura.
        let (w, h) = (80, 60);
        let a: Vec<u8> = (0..w * h).map(|i| if (30..50).contains(&(i % w)) && (10..50).contains(&(i / w)) { 255 } else { 0 }).collect();
        let v = relief(&a, w, h, 1.0, 0.0);
        let at = |x: usize, c: usize| v[(30 * w + x) * 4 + c] as f32 / 65535.0 * 2.0 - 1.0;
        assert!((at(40, 0) * REACH - 10.0).abs() < 1.6 && (at(20, 0) * REACH + 10.0).abs() < 1.6, "{} {}", at(40, 0), at(20, 0));
        // Aponta para fora de cada lado, cada vez menos, e para a frente no meio: sem vinco.
        assert!(at(32, 1) < -0.5 && at(48, 1) > 0.5 && at(40, 1).abs() < 0.12, "{} {} {}", at(32, 1), at(48, 1), at(40, 1));
        for x in 32..48 { assert!(at(x + 1, 1) >= at(x, 1) && at(x + 1, 1) - at(x, 1) < 0.25, "{x}"); }
        assert!(at(40, 2).abs() < 0.05);
    }
    #[test]
    fn o_rodizio_passa_por_todas() {
        assert_eq!(crate::config::LETTERS[EVERY as usize], "Trocar a cada música");
        let mut s = TURNS.to_vec(); s.sort(); s.dedup();
        assert!(s.len() == 4 && s.iter().all(|v| *v < EVERY && *v != 3));
        // Na previa, uma letra por vez; a mesma hora nao troca.
        let g = Gpu::new().unwrap();
        let (mut pen, mut stage) = (Pen::new(&g).unwrap(), Stage::new(&g).unwrap());
        stage.wait = true;
        let (bar, music) = (Bar::default(), Music { title: "Oi".into(), artist: "Eu".into(), ..Default::default() });
        let w = Wall { letters: EVERY, ..Default::default() };
        let mut look = |time| {
            let n = Now3 { music: &music, name: "", band: "", bar: &bar, colors: [[200, 40, 40]; 4], accent: [200, 40, 40], time, beat: 0.0, bands: [0.0; 8], age: 9.0, cursor: None, held: None };
            stage.ready(&g, &mut pen, &w, &n, 0.5).unwrap();
            stage.name.as_ref().unwrap().look
        };
        assert_eq!([0.0, 1.0, 4.0, 8.0, 12.0, 16.0].map(&mut look), [0, 0, 2, 4, 1, 0]);
    }
    #[test]
    fn tudo_dentro_da_tela() {
        for size in [(1920, 1080), (1080, 1920), (1280, 720), (3440, 1440), (640, 270)] { for card in [true, false] {
            let q = plan(&Wall { card, ..Default::default() }, size);
            assert!(q.name.1 - 60.0 > 0.0 && q.card.x > 0.0 && (!card || q.card.y + q.card.h < q.h - 20.0), "{size:?} {q:?}");
        } }
    }
    #[test]
    fn as_duas_cores_se_destacam() {
        let (a, b) = pair(&[[40, 30, 5], [200, 170, 20], [20, 60, 120], [90, 80, 10]], [210, 170, 20]);
        assert!(a[0] > 0.9 && a[2] < 0.3 && b[2] > b[0] && b[2] > 0.75, "{a:?} {b:?}");
        let (a, b) = pair(&[[200, 10, 10]; 4], [200, 10, 10]);
        assert!(b[0] < a[0]);
    }
}
