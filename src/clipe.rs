//! O videoclipe do Spotify no fundo vivo, ao vivo e no tempo da musica. Do navegador, o video que estiver na janelinha flutuante dele: as outras janelas param de ser desenhadas quando algo as cobre.
//! Quem toca o video e o proprio Spotify, e quem o mostra e o proprio Windows, como nas miniaturas do Alt+Tab.
//! De vez em quando uma imagem do miniplayer e olhada, so para achar as faixas pretas do clipe e preencher a tela; se ela vier protegida, toda preta, fica como esta.
//! O Windows so faz isso em janela solta. Por isso, em cada monitor, sao duas logo acima da area de trabalho, que deixam o mouse passar:
//! a do video e, por cima, uma transparente com a fumaca e o palco. Para a imagem ter nitidez, o video vai para o miniplayer do Spotify,
//! grande e quase todo fora da tela; ele volta ao que era quando o clipe e desligado.
use crate::{apply::Paths, config::{Rgb, Wall}, gpu::{self, Gpu}, mesa};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::{mpsc::*, Arc, Mutex}, time::{Duration, Instant}};
use windows::{core::{w, Interface, Result, VARIANT}, Graphics::{Capture::*, DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat}}, Win32::{Foundation::*,
    Graphics::{Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, Direct3D11::*, DirectComposition::*, Dwm::*, Dxgi::{Common::*, *}},
    System::{Com::*, LibraryLoader::GetModuleHandleW, WinRT::{Direct3D11::*, Graphics::Capture::IGraphicsCaptureItemInterop}}, UI::{Accessibility::*, HiDpi::*, WindowsAndMessaging::*}}};

/// Os cantos do video sao redondos: fica um pouco para dentro.
const EDGE: i32 = 5;
/// "Mudar para video" como o Spotify escreve em cada idioma. Fora da lista, a pessoa muda la mesmo.
const TO_VIDEO: [&str; 14] = ["Mudar para vídeo", "Switch to video", "Cambiar a vídeo", "Cambiar a video", "Passer à la vidéo", "Zu Video wechseln", "Passa a video", "Overschakelen naar video", "Växla till video", "Przełącz na wideo", "Переключиться на видеорежим", "Videoya geç", "ビデオに切り替える", "동영상으로 전환"];
/// O botao do miniplayer, pelo nome.
fn opens_mini(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("mini") && ["player", "repro", "lect", "lett", "spieler", "speler", "spelar", "odtwarz"].iter().any(|k| n.contains(k)) || n.contains("ミニプレ") || n.contains("мини-пле") || n.contains("미니플레")
}

/// A janela, onde ela esta e onde esta o video, em pixels da tela.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Spot { window: isize, whole: RECT, frame: RECT, video: RECT, /** as faixas pretas do proprio clipe, em cada lado: a parte da largura e da altura */ trim: [f32; 2] }
/// O pedaco do video dentro da imagem que o Windows tem da janela; vazio se nao couber nela.
fn crop(s: &Spot, size: (i32, i32)) -> Option<RECT> {
    // Essa imagem vem sem a borda invisivel da janela; em algumas, com ela.
    let wide = |r: &RECT| ((r.right - r.left) - size.0).abs() + ((r.bottom - r.top) - size.1).abs();
    let o = if wide(&s.frame) <= wide(&s.whole) { s.frame } else { s.whole };
    let v = trimmed(RECT { left: s.video.left + EDGE, top: s.video.top + EDGE, right: s.video.right - EDGE, bottom: s.video.bottom - EDGE }, s.trim);
    let r = RECT { left: (v.left - o.left).max(0), top: (v.top - o.top).max(0), right: (v.right - o.left).min(size.0), bottom: (v.bottom - o.top).min(size.1) };
    (r.right - r.left > 100 && r.bottom - r.top > 60).then_some(r)
}
fn trimmed(r: RECT, t: [f32; 2]) -> RECT {
    let (x, y) = (((r.right - r.left) as f32 * t[0]).round() as i32, ((r.bottom - r.top) as f32 * t[1]).round() as i32);
    RECT { left: r.left + x, top: r.top + y, right: r.right - x, bottom: r.bottom - y }
}
/// O video e mais largo que alto (de 4:3 a cinema); no modo audio, no lugar dele fica a capa, quadrada.
fn like_video(r: &RECT) -> bool { let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32); w >= 200.0 && h > 0.0 && (1.2..2.6).contains(&(w / h)) }

/// De onde vem o video do navegador. `park`: a janelinha vai para a beira da tela; `page`: sem ela, vale a pagina do YouTube aberta.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Web { pub park: bool, pub page: bool }

#[derive(Default)]
struct Shared { /** e o navegador que toca */ web: Option<Web>, want: bool, look: bool, playing: bool, song: String, spot: Option<Spot>, /** sumiu ha um instante: no lugar dele ja e outra coisa */ hold: bool, /** a imagem vem protegida: nao da para medir as faixas */ blind: bool }

pub struct Clip { shared: Arc<Mutex<Shared>>, stop: Option<Sender<()>>, done: Receiver<()>, comp: IDCompositionDevice, films: Vec<Film>, light: f32, trim: [f32; 2], veil: Veil, sorted: Option<Instant> }
impl Clip {
    pub fn new(g: &Gpu, p: &Paths) -> Result<Clip> {
        let shared: Arc<Mutex<Shared>> = Default::default();
        let ((stop, end), (tx, done), s, p) = (channel(), channel(), shared.clone(), p.clone());
        std::thread::spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            if let Ok(mut f) = Finder::new(end, p) { f.run(&s); }
            let _ = tx.send(());
        });
        let comp = unsafe { DCompositionCreateDevice(&g.device.cast::<IDXGIDevice>()?)? };
        Ok(Clip { shared, stop: Some(stop), done, comp, films: Vec::new(), light: 0.0, trim: [0.0; 2], veil: Veil::new(g)?, sorted: None })
    }
    /// `want`: ligado, a vista ou nao; `look`: alguem esta vendo o fundo.
    pub fn set(&mut self, want: bool, look: bool, playing: bool, song: &str, web: Option<Web>) {
        let mut s = self.shared.lock().unwrap();
        (s.want, s.look, s.playing, s.web) = (want, look, playing, web);
        if s.song != song { s.song = song.to_string(); }
    }
    /// Abre, move e fecha as janelas do clipe. `mons`: o monitor e o lugar dele; `under`: a area de trabalho.
    pub fn step(&mut self, g: &Gpu, under: HWND, mons: &[(isize, RECT)], w: &Wall, dt: f32) {
        let (mut spot, hold, blind) = { let s = self.shared.lock().unwrap(); (s.spot.filter(|_| s.want), s.hold, s.blind) };
        let on = spot.is_some() && !hold;
        // O preenchimento chega aos poucos, sem pulo; em um video que esta entrando, direto.
        if let Some(s) = &mut spot {
            if blind { s.trim[0] = w.clip_zoom.min(40) as f32 / 200.0; }
            let k = if self.light < 0.1 { 1.0 } else { 1.0 - (-dt * 3.0).exp() };
            for (a, b) in self.trim.iter_mut().zip(s.trim) { *a += (b - *a) * k; if (b - *a).abs() < 0.0005 { *a = b; } }
            s.trim = self.trim;
        }
        if on && (self.films.len() != mons.len() || self.films.iter().zip(mons).any(|(f, m)| (f.mon, f.rect) != *m || unsafe { !IsWindow(f.over).as_bool() })) {
            self.films.clear();
            self.sorted = None;
            for m in mons { if let Ok(f) = unsafe { Film::new(g, &self.comp, m.0, m.1) } { self.films.push(f); } }
        }
        // Some depressa: nessa hora, no lugar do video, o Spotify ja mostra outra coisa.
        self.light = (self.light + if on && !self.films.is_empty() { dt / 0.7 } else { -dt / 0.12 }).clamp(0.0, 1.0);
        if let Some(s) = &spot { for f in &mut self.films { f.show(s, if hold { 0.0 } else { ease(self.light) }); } }
        if self.light == 0.0 && !on { self.films.clear(); return; }
        if self.sorted.is_none_or(|t| t.elapsed() > Duration::from_millis(250)) { self.sorted = Some(Instant::now()); unsafe { self.sort(under); } }
    }
    /// Mantem as janelas coladas na area de trabalho, abaixo de todas as outras.
    unsafe fn sort(&self, under: HWND) {
        let mine: Vec<HWND> = self.films.iter().flat_map(|f| [f.over, f.video]).collect();
        let above = |h: HWND| GetWindow(h, GW_HWNDPREV).unwrap_or_default();
        let (mut at, mut ok) = (under, true);
        for h in mine.iter().rev() { at = above(at); ok &= at == *h; }
        if ok { return; }
        let mut top = above(under);
        while !top.is_invalid() && mine.contains(&top) { top = above(top); }
        for h in mine { let _ = SetWindowPos(h, if top.is_invalid() { HWND_TOP } else { top }, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW); top = h; }
    }
    pub fn on(&self) -> bool { !self.films.is_empty() }
    /// A janela por cima do video deste monitor, para o palco ser desenhado nela.
    pub fn over(&self, mon: isize) -> Option<&IDXGISwapChain1> { self.films.iter().find(|f| f.mon == mon).map(|f| &f.swap) }
    /// O escuro, a cor e a fumaca, em uma superficie transparente.
    pub fn cover(&self, g: &Gpu, vs: &ID3D11VertexShader, tex: &ID3D11Texture2D, size: (u32, u32), w: &Wall, tones: [Rgb; 2], time: f32, beat: f32) -> Result<()> { self.veil.draw(g, vs, tex, size, w, tones, time, beat, ease(self.light), true) }
}
fn ease(v: f32) -> f32 { v * v * (3.0 - 2.0 * v) }
impl Drop for Clip {
    /// Espera o miniplayer voltar ao normal antes de sair.
    fn drop(&mut self) { self.stop = None; let _ = self.done.recv_timeout(Duration::from_millis(1500)); }
}

// ---------- as janelas ----------

struct Film { mon: isize, rect: RECT, video: HWND, over: HWND, swap: IDXGISwapChain1, _target: IDCompositionTarget, thumb: isize, now: Option<(Spot, u8, SIZE)> }
impl Drop for Film { fn drop(&mut self) { unsafe { if self.thumb != 0 { let _ = DwmUnregisterThumbnail(self.thumb); } for h in [self.over, self.video] { let _ = DestroyWindow(h); } } } }
impl Film {
    unsafe fn new(g: &Gpu, comp: &IDCompositionDevice, mon: isize, r: RECT) -> Result<Film> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        // O mouse passa por elas; ficam fora do Alt+Tab e nunca pegam o foco.
        let make = || -> Result<HWND> {
            let n = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, w!("GlassTotalFundo"), w!("Clipe Glass Total"), WS_POPUP, r.left, r.top, w, h, None, None, GetModuleHandleW(None)?, None)?;
            let _ = SetLayeredWindowAttributes(n, COLORREF(0), 255, LWA_ALPHA);
            Ok(n)
        };
        let video = make()?;
        let over = match make() { Ok(o) => o, Err(e) => { let _ = DestroyWindow(video); return Err(e); } };
        let rest = || -> Result<_> {
            let f: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let d = DXGI_SWAP_CHAIN_DESC1 { Width: w as u32, Height: h as u32, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default() };
            let swap = f.CreateSwapChainForComposition(&g.device, &d, None)?;
            let (t, v) = (comp.CreateTargetForHwnd(over, true)?, comp.CreateVisual()?);
            v.SetContent(&swap)?;
            t.SetRoot(&v)?;
            comp.Commit()?;
            Ok((swap, t))
        };
        match rest() {
            Ok((swap, target)) => Ok(Film { mon, rect: r, video, over, swap, _target: target, thumb: 0, now: None }),
            Err(e) => { for h in [over, video] { let _ = DestroyWindow(h); } Err(e) }
        }
    }
    /// Mostra o pedaco do video desta janela do Spotify; `light`: de 0 a 1.
    fn show(&mut self, s: &Spot, light: f32) {
        let light = (light * 255.0) as u8;
        let of;
        unsafe {
            if self.thumb == 0 || self.now.is_none_or(|n| n.0.window != s.window) {
                if self.thumb != 0 { let _ = DwmUnregisterThumbnail(self.thumb); }
                self.thumb = DwmRegisterThumbnail(self.video, HWND(s.window as _)).unwrap_or(0);
                if self.thumb == 0 { self.now = None; return; }
            }
            // O tamanho que o Windows tem da janela muda um pouco depois dela: confere sempre.
            of = DwmQueryThumbnailSourceSize(self.thumb).unwrap_or_default();
            if self.now == Some((*s, light, of)) { return; }
            let to = (self.rect.right - self.rect.left, self.rect.bottom - self.rect.top);
            let part = crop(s, (of.cx, of.cy)).map(|r| cover(r, to));
            let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY, rcDestination: RECT { left: 0, top: 0, right: to.0, bottom: to.1 }, rcSource: part.unwrap_or_default(), opacity: light, fVisible: part.is_some().into(), fSourceClientAreaOnly: false.into() };
            let _ = DwmUpdateThumbnailProperties(self.thumb, &p);
        }
        self.now = Some((*s, light, of));
    }
}
/// O pedaco de `r` que cobre `to` sem esticar: o que sobra e cortado dos dois lados.
fn cover(r: RECT, to: (i32, i32)) -> RECT {
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let k = (to.0 as f32 / w).max(to.1 as f32 / h);
    let (x, y) = (((w - to.0 as f32 / k) / 2.0) as i32, ((h - to.1 as f32 / k) / 2.0) as i32);
    RECT { left: r.left + x, top: r.top + y, right: r.right - x, bottom: r.bottom - y }
}

// ---------- o desenho por cima ----------

#[repr(C)]
#[derive(Default)]
struct Params { t: [f32; 4], a: [f32; 4], cor: [[f32; 4]; 2] }
/// O escuro, a cor e a fumaca; o painel usa o mesmo na previa.
pub struct Veil { ps: ID3D11PixelShader, cb: ID3D11Buffer, mix: ID3D11BlendState }
impl Veil {
    pub fn new(g: &Gpu) -> Result<Veil> {
        let (mut ps, mut cb, mut mix) = (None, None, None);
        let mut b = D3D11_BLEND_DESC::default();
        b.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC { BlendEnable: true.into(), SrcBlend: D3D11_BLEND_ONE, DestBlend: D3D11_BLEND_INV_SRC_ALPHA, BlendOp: D3D11_BLEND_OP_ADD, SrcBlendAlpha: D3D11_BLEND_ONE, DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA, BlendOpAlpha: D3D11_BLEND_OP_ADD, RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8 };
        unsafe {
            g.device.CreatePixelShader(gpu::code!("clipe-ps"), None, Some(&mut ps))?;
            g.device.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: size_of::<Params>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
            g.device.CreateBlendState(&b, Some(&mut mix))?;
        }
        Ok(Veil { ps: ps.unwrap(), cb: cb.unwrap(), mix: mix.unwrap() })
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, g: &Gpu, vs: &ID3D11VertexShader, tex: &ID3D11Texture2D, size: (u32, u32), w: &Wall, tones: [Rgb; 2], time: f32, beat: f32, light: f32, clear: bool) -> Result<()> {
        let (c, rtv) = (&g.ctx, g.target(tex)?);
        let k = |v: u8| v.min(100) as f32 / 100.0;
        let p = Params { t: [size.0 as f32, size.1 as f32, time, light], a: [k(w.clip_dim), k(w.clip_tint), k(w.clip_smoke), beat], cor: tones.map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0]) };
        unsafe {
            c.ClearState();
            if clear { c.ClearRenderTargetView(&rtv, &[0.0; 4]); }
            c.UpdateSubresource(&self.cb, 0, None, &p as *const _ as _, 0, 0);
            c.OMSetRenderTargets(Some(&[Some(rtv)]), None);
            c.OMSetBlendState(&self.mix, None, u32::MAX);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: size.0 as f32, Height: size.1 as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(vs, None);
            c.PSSetShader(&self.ps, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            c.Draw(3, 0);
            c.ClearState();
        }
        Ok(())
    }
}

// ---------- as faixas pretas ----------

/// Que colunas e linhas do video ja tiveram luz nesta musica. As que nunca tiveram, nas beiradas, sao as faixas.
#[derive(Default)]
struct Bars { cols: Vec<bool>, rows: Vec<bool>, n: u32 }
impl Bars {
    fn add(&mut self, cols: &[bool], rows: &[bool]) {
        // Cena escura ou imagem protegida nao dizem nada.
        if cols.iter().filter(|c| **c).count() * 3 < cols.len() || rows.iter().filter(|c| **c).count() * 3 < rows.len() { return; }
        if (self.cols.len(), self.rows.len()) != (cols.len(), rows.len()) { *self = Bars { cols: vec![false; cols.len()], rows: vec![false; rows.len()], n: 0 }; }
        for (a, b) in self.cols.iter_mut().zip(cols).chain(self.rows.iter_mut().zip(rows)) { *a |= b; }
        self.n += 1;
    }
    /// Quanto cortar de cada lado, na largura e na altura.
    fn trim(&self) -> [f32; 2] {
        if self.n < 3 { return [0.0; 2]; }
        [&self.cols, &self.rows].map(|v| {
            let (a, b) = (v.iter().take_while(|x| !**x).count() as f32 / v.len() as f32, v.iter().rev().take_while(|x| !**x).count() as f32 / v.len() as f32);
            // Faixas de verdade sao iguais dos dois lados.
            if a.min(b) < 0.01 || (a - b).abs() > 0.03 || a + b > 0.6 { 0.0 } else { a.max(b) + 0.002 }
        })
    }
}
/// Olha uma imagem da janela: em que colunas e linhas do video ha luz. Nada e guardado.
unsafe fn glance(g: &Gpu, spot: &Spot) -> Result<Option<(Vec<bool>, Vec<bool>)>> {
    // O Windows 10 nao deixa tirar a borda amarela: ela piscaria no Spotify a cada olhada. As faixas pretas ficam.
    if crate::casa::ten() { return Ok(None); }
    let item: GraphicsCaptureItem = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(HWND(spot.window as _))?;
    let dev: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&g.device.cast::<IDXGIDevice>()?)?.cast()?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&dev, DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, item.Size()?)?;
    let session = pool.CreateCaptureSession(&item)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    // Sem isto o Windows desenha uma borda amarela na janela.
    let _ = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless).and_then(|o| o.get());
    let _ = session.SetIsBorderRequired(false);
    session.StartCapture()?;
    let (mut frame, end) = (None, Instant::now() + Duration::from_millis(250));
    while frame.is_none() && Instant::now() < end { frame = pool.TryGetNextFrame().ok(); if frame.is_none() { std::thread::sleep(Duration::from_millis(8)); } }
    let look = || -> Result<Option<(Vec<bool>, Vec<bool>)>> {
        let Some(f) = &frame else { return Ok(None) };
        let size = f.ContentSize()?;
        let Some(r) = crop(&Spot { trim: [0.0; 2], ..*spot }, (size.Width, size.Height)) else { return Ok(None) };
        let tex: ID3D11Texture2D = f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
        let (w, h) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
        let d = D3D11_TEXTURE2D_DESC { Width: w as u32, Height: h as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() };
        let mut t = None;
        g.device.CreateTexture2D(&d, None, Some(&mut t))?;
        let t = t.unwrap();
        g.ctx.CopySubresourceRegion(&t, 0, 0, 0, 0, &tex, 0, Some(&D3D11_BOX { left: r.left as u32, top: r.top as u32, front: 0, right: r.right as u32, bottom: r.bottom as u32, back: 1 }));
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        g.ctx.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        const STEP: usize = 4;
        let (nx, ny) = (w / STEP, h / STEP);
        let (mut cols, mut rows) = (vec![0usize; nx], vec![0usize; ny]);
        for (y, row) in rows.iter_mut().enumerate() {
            let line = std::slice::from_raw_parts((m.pData as *const u8).add(y * STEP * m.RowPitch as usize), w * 4);
            for (x, col) in cols.iter_mut().enumerate() { if line[x * STEP * 4..x * STEP * 4 + 3].iter().any(|v| *v > 30) { *col += 1; *row += 1; } }
        }
        g.ctx.Unmap(&t, 0);
        // Um ponto ou outro e ruido do video, nao luz.
        Ok(Some((cols.iter().map(|n| *n * 33 > ny).collect(), rows.iter().map(|n| *n * 33 > nx).collect())))
    };
    let out = look();
    if let Some(f) = &frame { let _ = f.Close(); }
    let _ = session.Close();
    let _ = pool.Close();
    out
}

// ---------- achar o video no Spotify ----------

/// O miniplayer que foi para a beira da tela, e onde ele estava. Fica em arquivo: se este processo cair, o proximo devolve.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
struct Parked { window: isize, was: Option<[i32; 4]>, /** e a janelinha do navegador: volta ao lugar, sem fechar */ #[serde(default)] web: bool }
fn note(p: &Paths) -> PathBuf { p.data.join("clipe.json") }
/// Devolve o miniplayer que uma execucao encerrada a forca deixou na beira da tela.
pub fn rescue(p: &Paths) {
    let Ok(t) = std::fs::read(note(p)) else { return };
    if let Ok(k) = serde_json::from_slice::<Parked>(&t) { if if k.web { floats().iter().any(|h| h.0 as isize == k.window) } else { windows_of(p).iter().any(|h| h.0 as isize == k.window && small(*h)) } { put_back(&k); } }
    let _ = std::fs::remove_file(note(p));
}
fn put_back(k: &Parked) {
    unsafe {
        let h = HWND(k.window as _);
        if !IsWindow(h).as_bool() { return; }
        if k.web { if let Some(r) = k.was { let _ = SetWindowPos(h, None, r[0], r[1], r[2], r[3], SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS); } return; }
        let (w, z) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let r = k.was.unwrap_or([w - 380, z - 420, 340, 320]);
        // Sem esperar por um Spotify travado.
        let _ = SetWindowPos(h, HWND_TOP, r[0], r[1], r[2], r[3], SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS);
        let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}
fn rect(h: HWND) -> Option<RECT> { let mut r = RECT::default(); unsafe { GetWindowRect(h, &mut r).ok()?; } Some(r) }
/// O miniplayer nao tem os botoes de minimizar e maximizar.
fn small(h: HWND) -> bool { unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & (WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) == 0 } }
/// As janelas abertas do Spotify. Nos testes, so as do processo que o teste indicar: o Spotify da pessoa fica em paz.
fn windows_of(p: &Paths) -> Vec<HWND> { all_of(p).into_iter().filter(|h| unsafe { !IsIconic(*h).as_bool() }).collect() }
/// Tambem as minimizadas.
fn all_of(p: &Paths) -> Vec<HWND> {
    struct Find { only: Option<u32>, test: bool, known: Vec<(u32, bool)>, all: Vec<HWND> }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let f = &mut *(l.0 as *mut Find);
        if IsWindowVisible(h).as_bool() {
            let mut b = [0u16; 32];
            let n = GetClassNameW(h, &mut b).max(0) as usize;
            if String::from_utf16_lossy(&b[..n]) == "Chrome_WidgetWin_1" {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let ok = if f.test { f.only == Some(pid) } else {
                    match f.known.iter().find(|k| k.0 == pid) { Some(k) => k.1, None => { let v = mesa::path_of(pid).to_lowercase().ends_with("\\spotify.exe"); f.known.push((pid, v)); v } }
                };
                if ok { f.all.push(h); }
            }
        }
        true.into()
    }
    let mut f = Find { only: std::env::var("GLASS_TOTAL_CLIPE").ok().and_then(|v| v.parse().ok()), test: p.sandbox, known: Vec::new(), all: Vec::new() };
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut f as *mut _ as isize)); }
    f.all
}
/// Depois de crescer, o miniplayer as vezes segue informando a medida antiga do video, e a tela mostraria so um canto dele.
/// As margens dele sao fixas: se a medida nao enche a largura, o lugar certo sai da largura da janela.
fn grown(v: RECT, frame: RECT) -> RECT {
    let (w, h, all, side) = (v.right - v.left, v.bottom - v.top, frame.right - frame.left, v.left - frame.left);
    if w * 100 >= all * 85 || side < 0 || side * 10 > all { return v; }
    let wide = all - 2 * side;
    RECT { left: v.left, top: v.top, right: v.left + wide, bottom: v.top + (wide as i64 * h as i64 / w as i64) as i32 }
}
/// O nome que o Windows da ao tocador e de um navegador. O Firefox se apresenta com um numero.
pub fn browser(app: &str) -> bool {
    let a = app.to_lowercase();
    ["chrome", "msedge", "microsoftedge", "firefox", "brave", "opera", "vivaldi", "librewolf", "waterfox", "zen"].iter().any(|n| a.contains(n)) || a.len() == 16 && a.chars().all(|c| c.is_ascii_hexdigit())
}
const BROWSERS: [&str; 9] = ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "librewolf.exe", "waterfox.exe", "zen.exe"];
/// As janelinhas flutuantes dos navegadores: sempre no topo, com titulo, sem dono e sem os botoes de minimizar e maximizar. Os menus e as dicas deles nao tem titulo.
fn floats() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let on = |v: u32| GetWindowLongW(h, GWL_EXSTYLE) as u32 & v != 0;
        if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && on(WS_EX_TOPMOST.0) && GetWindowTextLengthW(h) > 0 && GetWindow(h, GW_OWNER).unwrap_or_default().is_invalid() {
            let mut b = [0u16; 32];
            let n = GetClassNameW(h, &mut b).max(0) as usize;
            let class = String::from_utf16_lossy(&b[..n]);
            if class.starts_with("Chrome_WidgetWin_") && small(h) || class == "MozillaDialogClass" {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let exe = mesa::path_of(pid).to_lowercase();
                if BROWSERS.iter().any(|b| exe.rsplit('\\').next() == Some(*b)) { (*(l.0 as *mut Vec<HWND>)).push(h); }
            }
        }
        true.into()
    }
    let mut v = Vec::new();
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
    v
}
/// O video da pagina do YouTube, pela classe dele.
const TUBE: &str = "video-stream html5-main-video";
fn title_of(h: HWND) -> String { let mut b = [0u16; 512]; let n = unsafe { GetWindowTextW(h, &mut b) }.max(0) as usize; String::from_utf16_lossy(&b[..n]) }
/// O titulo da janela e o da aba que esta na frente nela: assim so se olha a pagina do que esta tocando.
fn names(window: &str, title: &str) -> bool {
    let t: String = title.trim().chars().take(40).collect();
    !t.trim().is_empty() && window.contains(t.trim())
}
fn titled(h: HWND, title: &str) -> bool { names(&title_of(h), title) }
/// As janelas normais dos navegadores com esse titulo na frente.
fn pages(title: &str) -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let f = &mut *(l.0 as *mut (&str, Vec<HWND>));
        if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !small(h) && titled(h, f.0) {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let exe = mesa::path_of(pid).to_lowercase();
            if BROWSERS.iter().any(|b| exe.rsplit('\\').next() == Some(*b)) { f.1.push(h); }
        }
        true.into()
    }
    let mut f = (title, Vec::new());
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut f as *mut _ as isize)); }
    f.1
}
/// Quase todo o video cabe na parte da pagina que esta a vista.
fn inside(v: &RECT, page: &RECT) -> bool { like_video(v) && v.top >= page.top - 8 && v.bottom <= page.bottom + 8 && v.left >= page.left - 8 && v.right <= page.right + 8 }
/// Pontos espalhados pela janela, e nas quatro beiradas dela.
fn points(r: &RECT) -> Vec<POINT> {
    const N: i32 = 8;
    let (w, h) = (r.right - r.left - 7, r.bottom - r.top - 7);
    (0..=N).flat_map(|y| (0..=N).map(move |x| (x, y))).map(|(x, y)| POINT { x: r.left + 3 + w * x / N, y: r.top + 3 + h * y / N }).collect()
}
/// Algum pedaco da janela esta a vista.
fn shows(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return false; }
        let mut r = RECT::default();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() { return false; }
        points(&r).into_iter().any(|p| { let w = WindowFromPoint(p); !w.is_invalid() && GetAncestor(w, GA_ROOT) == h })
    }
}
/// A janelinha e toda video.
fn floating(h: HWND) -> Option<Spot> {
    let whole = rect(h)?;
    let mut frame = whole;
    unsafe { let _ = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut frame as *mut _ as _, size_of::<RECT>() as u32); }
    (frame.right - frame.left >= 120 && frame.bottom - frame.top >= 70).then_some(Spot { window: h.0 as isize, whole, frame, video: frame, trim: [0.0; 2] })
}
fn meets(a: &RECT, b: &RECT) -> bool { a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom }
/// Onde guardar o miniplayer: ao lado de um monitor, para fora de todos, so com uma tira a vista. Sem nada a vista o Spotify para de desenhar.
/// `mons`: o principal primeiro; `strip`: a largura da tira; `pad`: o que a janela tem em volta do video; `shape`: a largura dele pela altura. Devolve x, y, largura, altura.
fn park_at(mons: &[RECT], strip: i32, pad: (i32, i32), shape: f32) -> Option<[i32; 4]> {
    for m in mons {
        // Em volta do video o miniplayer tem as margens e o rodape. Mais que 1080 linhas de video o Spotify nao tem.
        let h = (m.bottom - m.top).min(1080 + pad.1);
        let w = ((h - pad.1) as f32 * shape).round() as i32 + pad.0;
        for x in [m.right, m.left - w] {
            let out = RECT { left: x, top: m.top, right: x + w, bottom: m.top + h };
            if !mons.iter().any(|o| meets(o, &out)) { return Some([if x == m.right { x - strip } else { x + strip }, m.top, w, h]); }
        }
    }
    None
}

struct Finder { ui: IUIAutomation, up: IUIAutomationTreeWalker, all: IUIAutomationCondition, press: IUIAutomationCondition, video: IUIAutomationCondition, cache: IUIAutomationCacheRequest, end: Receiver<()>, paths: Paths, mini: Option<Parked>, /** a janelinha do navegador */ web: Option<isize>, /** a janela com a pagina do YouTube, e o video nela */ tab: Option<(isize, IUIAutomationElement)>, lost: u32, /** como achar esse video */ tube: IUIAutomationCondition, gpu: Option<Gpu>, /** quando o miniplayer abriu: no comeco o Spotify ainda muda o lugar dele */ born: Instant }
impl Finder {
    fn new(end: Receiver<()>, paths: Paths) -> Result<Finder> {
        unsafe {
            let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let mut video: Option<IUIAutomationCondition> = None;
            for n in TO_VIDEO { let c = ui.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(n))?; video = Some(match video { Some(v) => ui.CreateOrCondition(&v, &c)?, None => c }); }
            let all = ui.RawViewCondition()?;
            let cache = ui.CreateCacheRequest()?;
            cache.AddProperty(UIA_NamePropertyId)?;
            cache.AddProperty(UIA_ClassNamePropertyId)?;
            cache.SetTreeFilter(&all)?;
            Ok(Finder { tube: ui.CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from(TUBE))?, up: ui.RawViewWalker()?, press: ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ButtonControlTypeId.0))?, all, video: video.unwrap(), cache, ui, end, paths, mini: None, web: None, tab: None, lost: 0, gpu: None, born: Instant::now() })
        }
    }
    /// Espera; `true`: hora de sair.
    fn over(&self, ms: u64) -> bool { !matches!(self.end.recv_timeout(Duration::from_millis(ms)), Err(RecvTimeoutError::Timeout)) }

    fn run(&mut self, shared: &Mutex<Shared>) {
        let mut found: Option<(HWND, IUIAutomationElement)> = None;
        let (mut miss, mut off, mut enlarged, mut n) = (99u32, 0u32, false, 0u32);
        let (mut bars, mut seen, mut dark) = (Bars::default(), Instant::now(), 0u32);
        // O Spotify minimizado: a musica em que ja tentou, e se a pessoa fechou o miniplayer.
        let (mut woke, mut had, mut shut) = (String::new(), false, false);
        let mut from = None;
        let (mut song, mut asked, mut when) = (String::new(), 0u8, Instant::now());
        while !self.over(100) {
            n = n.wrapping_add(1);
            let (want, look, playing, now, web) = { let s = shared.lock().unwrap(); (s.want, s.look, s.playing, s.song.clone(), s.web) };
            // Do Spotify para o navegador, ou de volta: comeca do zero.
            if want && from != Some(web.is_some()) { if from.is_some() { shared.lock().unwrap().spot = None; self.give_back(); } from = Some(web.is_some()); (found, enlarged, miss) = (None, false, 99); (woke, had, shut) = (String::new(), false, false); }
            off = if want { 0 } else { off + 1 };
            // Um instante de folga: na troca de musica o tocador some e volta.
            if off == 24 { shared.lock().unwrap().spot = None; (found, enlarged, miss) = (None, false, 99); (woke, had, shut) = (String::new(), false, false); self.give_back(); }
            if n % 50 == 0 || self.born.elapsed() < Duration::from_secs(5) { self.park(); }
            if !want || !look { continue; }
            if song != now { (song, asked, self.lost) = (now, 0, 0); (bars, seen, dark) = (Bars::default(), Instant::now(), 0); }
            if n % 10 == 0 && playing && web.is_none() {
                let all = all_of(&self.paths);
                let mini = all.iter().any(|h| small(*h));
                if had && !mini { shut = true; self.mini = None; let _ = std::fs::remove_file(note(&self.paths)); }
                had = mini;
                if !mini && !shut && woke != song {
                    if let Some(h) = all.first().filter(|_| all.iter().all(|h| unsafe { IsIconic(*h).as_bool() })) { woke = song.clone(); if self.wake(*h) { enlarged = true; } }
                }
            }
            let mut spot = if let Some(w) = web { self.float(w.park, n).or_else(|| if w.page { self.page(&song, n) } else { None }) } else { found.as_ref().and_then(|(h, e)| self.place(*h, e, n % 5 == 0)) };
            // A busca inteira pesa: logo que o video some e, depois, de dois em dois segundos. Em pausa, nada muda.
            if web.is_none() && spot.is_none() && playing && (miss < 16 && n % 4 == 0 || n % 20 == 0) {
                found = self.search();
                spot = found.as_ref().and_then(|(h, e)| self.measure(*h, e));
                // O Spotify fica no audio depois de uma musica sem clipe, mesmo se a seguinte tiver.
                if spot.is_none() && miss > 10 && asked < 3 && (asked == 0 || when.elapsed() > Duration::from_secs(6)) && self.ask_video() { asked += 1; when = Instant::now(); }
            }
            if spot.is_some() {
                // Ja apareceu nesta musica: quem voltar para o audio fica no audio.
                (miss, asked) = (0, 3);
                // Uma vez por video: quem fechar o miniplayer fica sem ele.
                if web.is_none() && !enlarged && found.as_ref().is_some_and(|f| !small(f.0)) { enlarged = true; if self.enlarge(found.as_ref().unwrap().0) { found = None; } }
            } else { miss = miss.saturating_add(1); }
            if miss == 80 { enlarged = false; }
            // As faixas pretas: algumas olhadas no comeco, depois de vez em quando. So no miniplayer, que nada cobre.
            match &mut spot {
                Some(s) if small(HWND(s.window as _)) => {
                    let wait = if bars.n < 12 { 700 } else { 6000 };
                    if playing && seen.elapsed() > Duration::from_millis(wait) {
                        seen = Instant::now();
                        if self.gpu.is_none() { self.gpu = Gpu::new().ok(); }
                        let got = self.gpu.as_ref().map(|g| unsafe { glance(g, s) });
                        if std::env::var_os("GLASS_TOTAL_DIARIO").is_some() { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.paths.data.join("diario.txt")) { let _ = writeln!(f, "{:?} n {} {:?} {s:?}", got.as_ref().map(|r| r.as_ref().map(|o| o.as_ref().map(|(c, r)| (c.len(), c.iter().take_while(|x| !**x).count(), c.iter().rev().take_while(|x| !**x).count(), r.len(), r.iter().filter(|x| **x).count())))), bars.n, bars.trim()); } }
                        if let Some((c, r)) = got.and_then(|r| r.ok().flatten()) { bars.add(&c, &r); if !c.contains(&true) { dark += 1; } }
                    }
                    s.trim = bars.trim();
                }
                None if miss == 3 => (bars, seen, dark) = (Bars::default(), Instant::now(), 0),
                _ => {}
            }
            let mut s = shared.lock().unwrap();
            s.hold = spot.is_none();
            s.blind = bars.n == 0 && dark >= 4;
            if spot.is_some() || (playing || web.is_some()) && miss > 12 { s.spot = spot; }
        }
        shared.lock().unwrap().spot = None;
        self.give_back();
    }

    /// O video na pagina do YouTube, na janela normal do navegador. So enquanto algum pedaco dela esta a vista: coberta ou minimizada, ela para de ser desenhada.
    fn page(&mut self, song: &str, n: u32) -> Option<Spot> {
        let title = song.lines().next().unwrap_or_default();
        if let Some((h, e)) = &self.tab {
            let h = HWND(*h as _);
            // Outra aba na frente, ou outra pagina: procura de novo.
            if !titled(h, title) { self.tab = None; } else if let Some(s) = self.tube(h, e) { self.lost = 0; return Some(s); } else if !shows(h) { return None; }
        }
        // A primeira busca so liga a leitura da pagina no navegador. Depois de varias sem achar, com mais calma.
        if n % if self.lost < 8 { 10 } else { 50 } != 0 { return None; }
        self.tab = None;
        for h in pages(title) {
            self.lost = self.lost.saturating_add(1);
            let Ok(e) = (unsafe { self.ui.ElementFromHandle(h).and_then(|e| e.FindFirst(TreeScope_Descendants, &self.tube)) }) else { continue };
            if let Some(s) = self.tube(h, &e) { self.tab = Some((h.0 as isize, e)); return Some(s); }
        }
        None
    }
    /// O lugar do video na pagina; vazio se ele foi rolado para fora.
    fn tube(&self, h: HWND, e: &IUIAutomationElement) -> Option<Spot> {
        unsafe {
            if !shows(h) { return None; }
            let (whole, video) = (rect(h)?, e.CurrentBoundingRectangle().ok()?);
            let mut frame = whole;
            let _ = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut frame as *mut _ as _, size_of::<RECT>() as u32);
            let mut sheet = frame;
            let mut at = e.clone();
            for _ in 0..40 {
                let Ok(p) = self.up.GetParentElement(&at) else { break };
                at = p;
                if at.CurrentControlType().is_ok_and(|t| t == UIA_DocumentControlTypeId) { if let Ok(r) = at.CurrentBoundingRectangle() { sheet = r; } break; }
            }
            inside(&video, &sheet).then_some(Spot { window: h.0 as isize, whole, frame, video, trim: [0.0; 2] })
        }
    }
    /// O video na janelinha do navegador. `park`: guarda a janelinha na beira da tela.
    fn float(&mut self, park: bool, n: u32) -> Option<Spot> {
        let open = |k: &Parked| unsafe { IsWindow(HWND(k.window as _)).as_bool() && IsWindowVisible(HWND(k.window as _)).as_bool() };
        // A pessoa fechou, ou o navegador a escondeu para usar depois: nao ha para onde voltar.
        if self.mini.is_some_and(|k| !open(&k)) { self.mini = None; self.web = None; let _ = std::fs::remove_file(note(&self.paths)); }
        if !park { self.give_back(); }
        if self.web.is_none_or(|h| n % 10 == 0 && self.mini.is_none_or(|k| k.window != h)) { if self.web.is_some() || n % 5 == 0 { self.web = floats().into_iter().map(|h| h.0 as isize).find(|h| floating(HWND(*h as _)).is_some()); } }
        let h = HWND(self.web? as _);
        let s = floating(h)?;
        if park && self.mini.is_none() {
            let r = s.whole;
            let k = Parked { window: h.0 as isize, was: Some([r.left, r.top, r.right - r.left, r.bottom - r.top]), web: true };
            let _ = std::fs::write(note(&self.paths), serde_json::to_vec(&k).unwrap_or_default());
            (self.mini, self.born) = (Some(k), Instant::now());
            self.park();
            return floating(h);
        }
        Some(s)
    }
    fn list(&self, h: HWND, what: &IUIAutomationCondition) -> Vec<IUIAutomationElement> {
        unsafe {
            let Ok(a) = self.ui.ElementFromHandle(h).and_then(|e| e.FindAllBuildCache(TreeScope_Descendants, what, &self.cache)) else { return Vec::new() };
            (0..a.Length().unwrap_or(0)).filter_map(|i| a.GetElement(i).ok()).collect()
        }
    }
    fn search(&self) -> Option<(HWND, IUIAutomationElement)> {
        let class = |e: &IUIAutomationElement| unsafe { e.CachedClassName() }.map(|c| c.to_string()).unwrap_or_default();
        let mut all = windows_of(&self.paths);
        all.sort_by_key(|h| !small(*h));
        for h in all {
            // O miniplayer e pequeno: da para olhar tudo. Na janela grande, so os botoes desenhados sobre o video, e o quadro em volta deles.
            if small(h) { if let Some(e) = self.list(h, &self.all).into_iter().find(|e| class(e).contains("VideoPlayer") && self.measure(h, e).is_some()) { return Some((h, e)); } continue; }
            for b in self.list(h, &self.press).into_iter().filter(|b| class(b).contains("over-media")) {
                let mut e = b;
                for _ in 0..8 {
                    let Ok(p) = (unsafe { self.up.GetParentElement(&e) }) else { break };
                    e = p;
                    if unsafe { e.CurrentBoundingRectangle() }.is_ok_and(|r| like_video(&r)) { return Some((h, e)); }
                }
            }
        }
        None
    }
    /// Onde o video esta agora; vazio: sem clipe, em audio, minimizado ou rolado para fora da vista.
    fn measure(&self, h: HWND, e: &IUIAutomationElement) -> Option<Spot> { self.place(h, e, true) }
    /// `deep`: confere tambem se nada em volta corta o video; pesa mais.
    fn place(&self, h: HWND, e: &IUIAutomationElement, deep: bool) -> Option<Spot> {
        unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return None; }
            let (whole, video) = (rect(h)?, e.CurrentBoundingRectangle().ok()?);
            if !like_video(&video) { return None; }
            let mut frame = whole;
            let _ = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut frame as *mut _ as _, size_of::<RECT>() as u32);
            // Na janela grande, se um quadro em volta corta o video, o que se ve no lugar e outra coisa. No miniplayer nada rola, e o cabecalho dele empurra os quadros.
            let mut at = e.clone();
            for _ in 0..if deep && !small(h) { 24 } else { 0 } {
                let Ok(p) = self.up.GetParentElement(&at) else { break };
                at = p;
                if at.CurrentControlType().is_ok_and(|t| t == UIA_DocumentControlTypeId) { break; }
                if let Ok(r) = at.CurrentBoundingRectangle() { if r.bottom - r.top > 60 && (r.top > video.top + 3 || r.bottom < video.bottom - 3 || r.right <= video.left || r.left >= video.right) { return None; } }
            }
            Some(Spot { window: h.0 as isize, whole, frame, video: if self.mini.is_some_and(|k| k.window == h.0 as isize) { grown(video, frame) } else { video }, trim: [0.0; 2] })
        }
    }

    /// Aperta um botao do Spotify; se ele tomar a frente, devolve a vez a janela em que a pessoa estava.
    fn push(&self, b: &IUIAutomationElement, of: HWND) -> bool {
        unsafe {
            let (front, above) = (GetForegroundWindow(), GetWindow(of, GW_HWNDPREV).unwrap_or_default());
            // O do miniplayer e de ligar e desligar; os outros, de apertar.
            let done = b.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|k| k.Invoke()).or_else(|_| b.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId).and_then(|k| k.Toggle()));
            if done.is_err() { return false; }
            let owner = |h: HWND| { let mut p = 0; GetWindowThreadProcessId(h, Some(&mut p)); p };
            let (his, mut back) = (owner(of), 0);
            for _ in 0..40 {
                if self.over(25) { break; }
                let f = GetForegroundWindow();
                // A frente pode ficar com uma janela interna dele, ou voltar para ele logo depois: confere por um instante.
                if back > 0 && f == front { back += 1; if back > 8 { break; } continue; }
                if f != front && !f.is_invalid() && owner(f) == his {
                    if owner(front) == his || front.is_invalid() { break; }
                    mesa::to_front(front);
                    back = 1;
                    if front != of && !above.is_invalid() && GetWindowLongW(above, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 { let _ = SetWindowPos(of, above, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS); }
                }
            }
            true
        }
    }
    fn ask_video(&self) -> bool { windows_of(&self.paths).into_iter().any(|h| self.list(h, &self.video).iter().any(|b| self.push(b, h))) }

    /// Com o Spotify minimizado nao ha video: abre a janela um instante, atras de todas, aciona o miniplayer e minimiza de novo.
    fn wake(&mut self, main: HWND) -> bool {
        unsafe {
            let mut was = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            if GetWindowPlacement(main, &mut was).is_err() { return false; }
            let _ = ShowWindow(main, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(main, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let mut done = false;
            for _ in 0..10 {
                if self.over(300) { break; }
                if self.enlarge(main) { done = true; break; }
            }
            // Se nesse meio tempo a pessoa foi para o Spotify, a janela fica aberta.
            if GetForegroundWindow() != main { was.showCmd = SW_SHOWMINNOACTIVE.0 as u32; let _ = SetWindowPlacement(main, &was); }
            done
        }
    }
    /// Abre o miniplayer pelo botao do Spotify e o guarda na beira da tela, grande.
    fn enlarge(&mut self, main: HWND) -> bool {
        let before = windows_of(&self.paths);
        let Some(b) = self.list(main, &self.press).into_iter().find(|b| unsafe { b.CachedName() }.is_ok_and(|n| opens_mini(&n.to_string()))) else { return false };
        if !self.push(&b, main) { return false; }
        for _ in 0..80 {
            if let Some(h) = windows_of(&self.paths).into_iter().find(|h| !before.contains(h) && small(*h)) {
                let k = Parked { window: h.0 as isize, was: rect(h).map(|r| [r.left, r.top, r.right - r.left, r.bottom - r.top]), web: false };
                let _ = std::fs::write(note(&self.paths), serde_json::to_vec(&k).unwrap_or_default());
                self.mini = Some(k);
                self.born = Instant::now();
                self.park();
                return true;
            }
            if self.over(25) { break; }
        }
        false
    }
    /// Mantem o miniplayer no lugar, tambem quando os monitores mudam.
    fn park(&self) {
        let Some(k) = self.mini else { return };
        let mut mons = mesa::rects();
        mons.sort_by_key(|m| (m.1.left, m.1.top) != (0, 0));
        let Some(first) = mons.first() else { return };
        let scale = mesa::dpi(windows::Win32::Graphics::Gdi::HMONITOR(first.0 as _));
        let strip = unsafe { GetSystemMetricsForDpi(SM_CXSIZEFRAME, (scale * 96.0) as u32) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, (scale * 96.0) as u32) } + (2.0 * scale).ceil() as i32;
        // Em volta do video, o miniplayer do Spotify tem as margens e o rodape; a janelinha do navegador e so ele.
        let (pad, shape) = match k.was.filter(|_| k.web) { Some(r) => ((0, 0), (r[2] as f32 / r[3].max(1) as f32).clamp(0.4, 3.0)), None => (((24.0 * scale) as i32, (77.0 * scale) as i32), 16.0 / 9.0) };
        let Some(to) = park_at(&mons.iter().map(|m| m.1).collect::<Vec<_>>(), strip, pad, shape) else { return };
        // Em monitor de outra escala o Spotify refaz o proprio tamanho: confere e repete.
        for _ in 0..3 {
            if rect(HWND(k.window as _)).is_none_or(|r| [r.left, r.top, r.right - r.left, r.bottom - r.top] == to) { return; }
            unsafe { let _ = SetWindowPos(HWND(k.window as _), HWND_BOTTOM, to[0], to[1], to[2], to[3], SWP_NOACTIVATE | SWP_NOSENDCHANGING | if k.web { SWP_NOZORDER } else { Default::default() }); }
        }
    }
    fn give_back(&mut self) { if let Some(k) = self.mini.take() { put_back(&k); let _ = std::fs::remove_file(note(&self.paths)); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(l: i32, t: i32, w: i32, h: i32) -> RECT { RECT { left: l, top: t, right: l + w, bottom: t + h } }
    #[test]
    fn guarda_o_miniplayer_fora_de_todos_os_monitores() {
        // Um monitor: sai pela direita. Outro a direita: sai pela esquerda. Cercado: usa a beira do vizinho.
        let (pad, wide) = ((24, 77), 16.0 / 9.0);
        let one = park_at(&[r(0, 0, 1920, 1080)], 10, pad, wide).unwrap();
        assert_eq!((one[0], one[1], one[3]), (1910, 0, 1080));
        let two = park_at(&[r(0, 0, 1920, 1080), r(1920, 0, 1920, 1080)], 10, pad, wide).unwrap();
        assert_eq!(two[0] + two[2], 10);
        let three = park_at(&[r(0, 0, 1920, 1080), r(1920, 0, 1920, 1080), r(-1920, 0, 1920, 1080)], 10, pad, wide).unwrap();
        assert_eq!(three[0], 3830);
        // Em 4K o miniplayer nao passa de 1080 linhas de video.
        assert_eq!(park_at(&[r(0, 0, 3840, 2160)], 14, (36, 115), wide).unwrap()[3], 1080 + 115);
        // A do navegador e so video, na forma dele: um video em pe continua em pe.
        assert_eq!(park_at(&[r(0, 0, 1920, 1080)], 10, (0, 0), 0.5625).unwrap(), [1910, 0, 608, 1080]);
    }
    #[test]
    fn reconhece_os_navegadores() {
        assert!(["Chrome", "MSEdge", "308046B0AF4A39CB", "Brave", "Chrome._crx_agimnkijcaahngcdmfeangaknmldooml", "firefox.exe"].iter().all(|a| browser(a)));
        assert!(names("(2) Uma Música - Ao Vivo - YouTube - Opera", "Uma Música - Ao Vivo") && !names("Outra aba - Google Chrome", "Uma Música") && !names("Qualquer", " "));
        let page = RECT { left: 0, top: 120, right: 1600, bottom: 1000 };
        let at = |y| RECT { left: 100, top: y, right: 1060, bottom: y + 540 };
        assert!(inside(&at(190), &page) && !inside(&at(-100), &page) && !inside(&at(700), &page), "rolado para fora, nao");
        let p = points(&page);
        assert!(p.len() == 81 && p.iter().all(|p| p.x > 0 && p.x < 1600 && p.y > 120 && p.y < 1000) && p.iter().any(|p| p.x > 1592), "uma tira na beirada conta");
        assert!(!["Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "", "vlc.exe"].iter().any(|a| browser(a)));
        let k: Parked = serde_json::from_str(r#"{"window":5,"was":null}"#).unwrap();
        assert!(!k.web, "uma nota da versao de antes");
    }
    #[test]
    fn recorta_so_o_video() {
        let s = Spot { window: 1, whole: r(100, 100, 816, 608), frame: r(108, 100, 800, 600), video: r(208, 200, 480, 270), trim: [0.0; 2] };
        assert_eq!(crop(&s, (800, 600)), Some(RECT { left: 105, top: 105, right: 575, bottom: 365 }));
        assert_eq!(crop(&s, (816, 608)).unwrap().left, 113);
        assert_eq!(crop(&s, (120, 90)), None);
        assert!(like_video(&r(0, 0, 480, 270)) && !like_video(&r(0, 0, 300, 300)) && !like_video(&r(0, 0, 160, 90)));
    }
    #[test]
    fn corrige_a_medida_velha_do_miniplayer() {
        let f = r(1917, 0, 1793, 1073);
        assert_eq!(grown(r(1930, 46, 660, 372), f), r(1930, 46, 1767, 995));
        assert_eq!(grown(r(1922, 5, 1783, 1003), f), r(1922, 5, 1783, 1003));
    }
    #[test]
    fn cobre_a_tela_sem_esticar() {
        assert_eq!(cover(r(5, 5, 1280, 720), (1920, 1080)), r(5, 5, 1280, 720));
        // Em pe: a altura toda, e so o meio da largura.
        let u = cover(r(0, 0, 1280, 720), (1080, 1920));
        assert!((u.top, u.bottom) == (0, 720) && (u.right - u.left - 405).abs() <= 2 && u.left == 1280 - u.right);
    }
    #[test]
    fn acha_o_botao_do_miniplayer() {
        for s in ["Abrir minireprodutor", "Open Miniplayer", "Miniplayer öffnen", "Abrir minirreproductor", "ミニプレイヤーを開く"] { assert!(opens_mini(s), "{s}"); }
        for s in ["Reproduzir", "Minimizar", "Tela cheia", "Play", "Administrar playlist"] { assert!(!opens_mini(s), "{s}"); }
    }
    #[test]
    fn acha_as_faixas_pretas() {
        // 4:3 dentro de 16:9: um oitavo de cada lado. Um lado escuro so por acaso nao conta.
        let mut b = Bars::default();
        let lit = |from: usize, to: usize| (0..400).map(|n| (from..to).contains(&n)).collect::<Vec<_>>();
        for _ in 0..3 { b.add(&lit(50, 350), &lit(0, 400)); }
        let t = b.trim();
        assert!((t[0] - 0.125).abs() < 0.01 && t[1] == 0.0, "{t:?}");
        // A cena clareou: nao eram faixas.
        b.add(&lit(0, 400), &lit(0, 400));
        assert_eq!(b.trim(), [0.0, 0.0]);
        let mut b = Bars::default();
        for _ in 0..5 { b.add(&lit(120, 400), &lit(0, 400)); }
        assert_eq!(b.trim(), [0.0, 0.0]);
        // Tudo preto (video protegido, ou cena escura): nada a dizer.
        let mut b = Bars::default();
        for _ in 0..5 { b.add(&lit(0, 0), &lit(0, 0)); }
        assert_eq!((b.trim(), b.n), ([0.0, 0.0], 0));
        let s = trimmed(r(100, 0, 1600, 900), [0.125, 0.0]);
        assert_eq!(s, r(300, 0, 1200, 900));
    }
}
