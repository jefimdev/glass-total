//! O fundo vivo: um papel de parede que se mexe, dentro da area de trabalho do WinRust. Roda em um processo so dele.
use crate::{apply::{Paths, Res}, clipe::{self, Clip, Veil}, config::{Config, Rgb, Skin, Wall}, dados::{self, Music, Order}, desenho::{self, area, Hit, Hits, Pen, Side, Type}, gpu::{self, Gpu}, mesa, motor, palco::{self, Now3, Stage}, sinal};
use std::{sync::{Arc, Mutex}, time::{Duration, Instant}};
use windows::{core::{w, Interface, Result, PCWSTR}, Win32::{Foundation::*, Graphics::{Direct3D::D3D_SRV_DIMENSION_TEXTURE2D, Direct3D11::*, Dxgi::{Common::*, *}, Gdi::*},
    System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*}, UI::{HiDpi::*, Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON}, WindowsAndMessaging::*}}};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Params { cor: [[f32; 4]; 4], fundo: [f32; 4], t: [f32; 4], s: [f32; 4] }

/// As cores de agora: caminham ate as novas, sem pular.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Look { colors: [[f32; 3]; 4], bg: [f32; 3] }
fn f(c: Rgb) -> [f32; 3] { c.map(|v| v as f32 / 255.0) }
impl Look {
    fn of(c: &Config, song: Option<&Music>) -> Look {
        let w = &c.desk.wall;
        let k = &c.desk.bar.skin;
        let (colors, bg) = if w.own { (w.colors, w.bg) } else { (k.style.colors, k.bg) };
        match song.filter(|m| w.cover && (m.playing || w.stage)).and_then(|m| m.colors) { Some((v, _)) => Look { colors: v.map(f), bg: f(v[0]).map(|x| x * 0.09) }, None => Look { colors: colors.map(f), bg: f(bg) } }
    }
    fn toward(&mut self, to: &Look, k: f32) {
        let go = |a: &mut [f32; 3], b: &[f32; 3]| for (a, b) in a.iter_mut().zip(b) { *a += (b - *a) * k; };
        for (a, b) in self.colors.iter_mut().zip(&to.colors) { go(a, b); }
        go(&mut self.bg, &to.bg);
    }
}
/// O desenho, em qualquer superficie.
struct Paint { gpu: Gpu, vs: ID3D11VertexShader, ps: ID3D11PixelShader, cb: ID3D11Buffer, smooth: ID3D11SamplerState, art: Option<ID3D11ShaderResourceView> }
impl Paint {
    fn new() -> Result<Paint> {
        let gpu = Gpu::new()?;
        let (mut vs, mut ps, mut cb, mut sm) = (None, None, None, None);
        unsafe {
            gpu.device.CreateVertexShader(gpu::code!("fundo-vs"), None, Some(&mut vs))?;
            gpu.device.CreatePixelShader(gpu::code!("fundo-ps"), None, Some(&mut ps))?;
            gpu.device.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: size_of::<Params>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
            gpu.device.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: 1.0, ..Default::default() }, Some(&mut sm))?;
        }
        Ok(Paint { gpu, vs: vs.unwrap(), ps: ps.unwrap(), cb: cb.unwrap(), smooth: sm.unwrap(), art: None })
    }
    /// A capa em 64 x 64: para o fundo desfocado basta.
    fn cover(&mut self, px: Option<Vec<u8>>) -> Result<()> {
        self.art = None;
        let Some(px) = px else { return Ok(()) };
        let d = D3D11_TEXTURE2D_DESC { Width: 64, Height: 64, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
        let (mut t, mut v) = (None, None);
        unsafe {
            self.gpu.device.CreateTexture2D(&d, Some(&D3D11_SUBRESOURCE_DATA { pSysMem: px.as_ptr() as _, SysMemPitch: 256, SysMemSlicePitch: 0 }), Some(&mut t))?;
            let mut s = D3D11_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT_B8G8R8A8_UNORM, ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D, ..Default::default() };
            s.Anonymous.Texture2D = D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 };
            self.gpu.device.CreateShaderResourceView(t.as_ref().unwrap(), Some(&s), Some(&mut v))?;
        }
        self.art = v;
        Ok(())
    }
    fn draw(&self, tex: &ID3D11Texture2D, size: (u32, u32), p: &Params) -> Result<()> {
        let (c, rtv) = (&self.gpu.ctx, self.gpu.target(tex)?);
        unsafe {
            c.UpdateSubresource(&self.cb, 0, None, p as *const _ as _, 0, 0);
            c.OMSetRenderTargets(Some(&[Some(rtv)]), None);
            c.OMSetBlendState(None, None, u32::MAX);
            c.RSSetState(None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: size.0 as f32, Height: size.1 as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.smooth.clone())]));
            c.PSSetShaderResources(0, Some(&[self.art.clone()]));
            c.Draw(3, 0);
            c.OMSetRenderTargets(None, None);
        }
        Ok(())
    }
}
/// `s`: graves, medios e agudos; `art`: quanto da capa aparece.
fn params(w: &Wall, k: &Look, time: f32, size: (u32, u32), s: [f32; 3], art: f32) -> Params {
    let v = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
    Params { cor: k.colors.map(v), fundo: [k.bg[0], k.bg[1], k.bg[2], w.back() as f32], t: [time, size.0 as f32, size.1 as f32, w.strength.clamp(0.0, 2.0)], s: [s[0], s[1], s[2], art] }
}
/// O tocador no fundo: a capa grande, o nome e o andamento.
fn player(p: &mut Pen, m: &Music, k: &Skin, spot: u8, size: f32, screen: (f32, f32)) {
    let (w, h) = (430.0 * size, 150.0 * size);
    let (x, y) = sinal::spot(spot, (0, 0, screen.0 as i32, screen.1 as i32), (w as i32, h as i32), 70);
    let (x, y) = (x as f32, y as f32);
    let ty = |s: f32, bold: bool, alpha: f32, dark: bool| Type { font: &k.font, size: s * size, bold, color: if dark { [0; 3] } else { [255; 3] }, alpha };
    p.art(m, area(x, y, h, h), 18.0 * size, k);
    let (l, wide) = (x + h + 22.0 * size, w - h - 22.0 * size);
    // Uma sombra curta: o nome se le em qualquer cor de fundo.
    for (d, dark) in [(1.5, true), (0.0, false)] {
        let a = if dark { 0.45 } else { 1.0 };
        p.text(&m.title, area(l + d, y + 22.0 * size + d, wide, 38.0 * size), &ty(26.0, true, a, dark), Side::Left);
        p.text(&m.artist, area(l + d, y + 62.0 * size + d, wide, 26.0 * size), &ty(16.0, false, a * 0.85, dark), Side::Left);
    }
    if m.len > 0.0 {
        let r = area(l, y + 106.0 * size, wide, 5.0 * size);
        p.fill(r, r.h / 2.0, [255; 3], 0.25);
        p.fill(area(r.x, r.y, r.w * crate::musica::part(m), r.h), r.h / 2.0, m.colors.map_or(k.accent, |c| c.1), 1.0);
    }
}

/// As cores do palco: as da capa que toca, as proprias ou as do tema.
fn tones(c: &Config, m: &Music) -> ([Rgb; 4], Rgb) {
    let (w, k) = (&c.desk.wall, &c.desk.bar.skin);
    m.colors.filter(|_| w.cover).unwrap_or(if w.own { (w.colors, w.colors[0]) } else { (k.style.colors, k.accent) })
}
/// O mouse na area de trabalho: onde, e se o botao esta apertado. A janela do fundo nao recebe cliques; olha o proprio mouse.
#[derive(Default)]
struct Hand { at: Option<POINT>, down: bool, pressed: bool, released: bool, held: Option<f32>, on: Option<Hit> }
impl Hand {
    unsafe fn look(&mut self, root: HWND) {
        let mut c = POINT::default();
        let on = GetCursorPos(&mut c).is_ok() && { let h = WindowFromPoint(c); !h.is_invalid() && GetAncestor(h, GA_ROOT) == root };
        self.at = on.then_some(c);
        let key = GetAsyncKeyState(if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON }.0 as i32);
        // O bit de baixo conta um clique rapido, entre dois quadros.
        let (now, quick) = (key < 0, key & 1 != 0);
        self.pressed = !self.down && (now || quick);
        self.released = self.down && !now || self.pressed && !now;
        self.down = now;
    }
    /// O que foi pedido com o mouse em `p`, em unidades.
    fn ask(&mut self, p: Option<(f32, f32)>, hits: &Hits) -> Option<Hit> {
        let under = p.and_then(|p| hits.iter().find(|h| h.0.has(p))).map(|h| h.1.clone());
        if self.pressed { self.on = under.clone(); }
        if let (Some(Hit::Slide(_, r, _)), Some(p)) = (&self.on, p) { self.held = Some(desenho::slide_value(*r, false, p)); }
        if !self.released { return None; }
        let was = self.on.take();
        if let Some(v) = self.held.take() { return Some(Hit::Order(Order::Seek(v))); }
        was.filter(|w| Some(w) == under.as_ref())
    }
}
/// Onde o papel de parede do WinRust mora: a janela mais ao fundo da area de trabalho dele.
fn fake(p: &Paths) -> bool { p.sandbox && std::env::var_os("GLASS_TOTAL_MESA").is_none() }
fn desk() -> Option<HWND> { unsafe { FindWindowW(w!("Progman"), w!("rs-desktop")).ok().filter(|h| !h.is_invalid()) } }
/// Pede ao WinRust que olhe de novo as janelas do papel de parede: ele guarda a lista delas.
fn nudge() { if crate::casa::SOLO { return; } if let Some(d) = desk() { ask(d); } }
fn ask(desk: HWND) { unsafe { SendMessageTimeoutW(desk, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_ABORTIFHUNG, 1000, None); } }
/// Quem serve a area de trabalho e o Explorer: no app, sempre; no mod, com o WinRust no modo NativeDesktop, em que ele nao abre a dele.
fn native() -> bool { crate::casa::SOLO || desk().is_none() }
thread_local! { static ASKED: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) }; }
/// A janela do papel de parede dentro da area de trabalho do WinRust. Ele so a cria quando alguem pede, e a perde quando a area de
/// trabalho dele reinicia: sem ela, pede, no maximo a cada 5 s.
fn worker(desk: HWND) -> Option<HWND> {
    let look = || unsafe {
        let (mut last, mut now) = (None, HWND::default());
        while let Ok(h) = FindWindowExW(desk, now, w!("WorkerW"), PCWSTR::null()) { if h.is_invalid() { break; } if IsWindowVisible(h).as_bool() { last = Some(h); } now = h; }
        last
    };
    look().or_else(|| {
        if ASKED.get().is_some_and(|t| t.elapsed().as_secs() < 5) { return None; }
        ASKED.set(Some(Instant::now()));
        ask(desk);
        look()
    })
}
fn host(p: &Paths) -> Option<HWND> {
    unsafe {
        // Nos testes, uma janela comum faz o papel da area de trabalho.
        if fake(p) { return FindWindowW(None, w!("Alvo Fundo Glass Total")).ok(); }
        if native() { return crate::casa::desktop().map(|d| d.0); }
        worker(desk()?)
    }
}
/// Os icones do Windows novo, que dividem a janela com o fundo: ele fica logo abaixo deles.
fn icons() -> Option<HWND> { if native() { crate::casa::desktop().and_then(|d| d.1) } else { None } }
struct Pane { hwnd: HWND, mon: isize, rect: RECT, swap: IDXGISwapChain1, size: (u32, u32), covered: bool }
impl Drop for Pane { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.hwnd); } } }
impl Pane {
    fn new(g: &Gpu, host: HWND, mon: isize, rect: RECT) -> Result<Pane> {
        unsafe {
            let (wd, ht) = (rect.right - rect.left, rect.bottom - rect.top);
            let mut at = [POINT { x: rect.left, y: rect.top }];
            MapWindowPoints(None, host, &mut at);
            // No Windows 11 novo, um filho do Progman so aparece se for uma janela em camadas.
            let above = icons();
            let layered = if above.is_some() { WS_EX_LAYERED } else { WINDOW_EX_STYLE(0) };
            let hwnd = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_NOPARENTNOTIFY | layered, w!("GlassTotalFundo"), w!("Fundo Glass Total"), WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS, at[0].x, at[0].y, wd, ht, host, None, GetModuleHandleW(None)?, None)?;
            if let Some(i) = above { let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA); let _ = SetWindowPos(hwnd, i, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
            let make = || -> Result<IDXGISwapChain1> {
                let f: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
                let d = DXGI_SWAP_CHAIN_DESC1 { Width: wd as u32, Height: ht as u32, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_IGNORE, ..Default::default() };
                let s = f.CreateSwapChainForHwnd(&g.device, hwnd, &d, None, None)?;
                let _ = f.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
                Ok(s)
            };
            match make() { Ok(swap) => Ok(Pane { hwnd, mon, rect, swap, size: (wd as u32, ht as u32), covered: false }), Err(e) => { let _ = DestroyWindow(hwnd); Err(e) } }
        }
    }
    fn fit(&mut self, g: &Gpu, k: f32) -> Result<()> {
        let want = ((((self.rect.right - self.rect.left) as f32 * k) as u32).max(8), (((self.rect.bottom - self.rect.top) as f32 * k) as u32).max(8));
        if want == self.size { return Ok(()); }
        unsafe { g.ctx.ClearState(); g.ctx.Flush(); self.swap.ResizeBuffers(0, want.0, want.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?; }
        self.size = want;
        Ok(())
    }
}
/// Uma janela cobre a area util do monitor inteira: ninguem ve o fundo dele.
fn hidden(work: RECT, frames: &[RECT]) -> bool { frames.iter().any(|r| r.left <= work.left + 12 && r.top <= work.top + 12 && r.right >= work.right - 12 && r.bottom >= work.bottom - 12) }

/// O estado do fundo, em fundo.txt: vai no relato, para dar para saber por que ele nao aparece. Nenhum nome nem caminho.
fn note(p: &Paths, what: &str) { let _ = std::fs::create_dir_all(&p.data).and_then(|_| std::fs::write(p.data.join("fundo.txt"), format!("{} fundo vivo: {what}", env!("CARGO_PKG_VERSION")))); }
/// Por que ele esta parado ou nao aparece; None: esta se mexendo.
fn stuck(home: bool, battery: bool, saving: bool, covered: usize, panes: usize) -> Option<&'static str> {
    if !home { Some("area de trabalho nao encontrada") } else if panes == 0 { Some("nenhum monitor") } else if battery { Some("parado, fora da tomada") } else if saving { Some("parado, modo jogo ou economia") } else if covered == panes { Some("parado, coberto por uma janela") } else { None }
}

/// Roda ate desligarem o fundo, ou o motor sair.
pub fn run(p: &Paths) -> Res<()> {
    let e = |e: windows::core::Error| e.to_string();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _one = CreateMutexW(None, false, &motor::name(p, "Fundo")).map_err(e)?;
        if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
        unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            match m { WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize), WM_ERASEBKGND => LRESULT(1), _ => DefWindowProcW(h, m, w, l) }
        }
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: GetModuleHandleW(None).map_err(e)?.into(), lpszClassName: w!("GlassTotalFundo"), ..Default::default() });
        motor::log_panics(p);
        clipe::rescue(p);
        let r = show(p).map_err(e);
        match &r { Err(x) => note(p, &format!("erro: {x}")), Ok(()) => { let _ = std::fs::remove_file(p.data.join("fundo.txt")); } }
        if !fake(p) { nudge(); }
        r
    }
}
unsafe fn show(p: &Paths) -> Result<()> {
    let file = p.config_file();
    let stamp = || std::fs::metadata(&file).ok().and_then(|m| m.modified().ok());
    let (mut read, mut cfg) = (stamp(), p.load_config().unwrap_or_default());
    let mut paint = Paint::new()?;
    let mut pen = Pen::new(&paint.gpu)?;
    let song: Arc<Mutex<Option<Music>>> = Default::default();
    let mut listening = false;
    let (mut panes, mut home): (Vec<Pane>, HWND) = (Vec::new(), HWND::default());
    let mut told = true;
    let (mut looked, mut time, mut last) = (None::<Instant>, 0.0f32, Instant::now());
    let mut now = Look::of(&cfg, None);
    let mut stage = Stage::new(&paint.gpu)?;
    let mut clip: Option<Clip> = None;
    let (mut hand, mut hits, mut since): (Hand, Vec<(isize, Hits)>, (String, Instant)) = (Hand::default(), Vec::new(), (String::new(), Instant::now()));
    let (mut still, mut owned) = (None::<Instant>, false);
    let (mut art, mut mix, mut sound, mut fresh) = (String::new(), 0.0f32, [0.0f32; 3], true);
    // `rest`: parado, na bateria ou com um jogo aberto; `still_at`: o que o ultimo desenho mostrava.
    let level = paint.gpu.device.GetFeatureLevel().0;
    let (mut wrote, mut frames_done, mut wrote_at) = (String::new(), 0u32, Instant::now());
    let (mut rest, mut slow, mut still_at) = (false, false, None::<(u32, String)>);
    loop {
        let began = Instant::now();
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&msg); }
        if looked.is_none_or(|t| t.elapsed() > Duration::from_millis(250)) {
            looked = Some(began);
            if !motor::running(p) { return Ok(()); }
            let s = stamp();
            if s != read { if let Ok(c) = p.load_config() { (cfg, read, fresh) = (c, s, true); } }
            let w = &cfg.desk.wall;
            if !w.on { return Ok(()); }
            dados::first(&cfg.desk.play.first);
            if (w.cover || w.stage || w.clip || w.player || w.look == 5) && !listening { listening = true; dados::song(&song); }
            // A area de trabalho do WinRust pode reiniciar, e os monitores mudar.
            let h = host(p).unwrap_or_default();
            let mons: Vec<(isize, RECT, RECT)> = mesa::rects().into_iter().filter(|_| !h.is_invalid()).map(|m| if fake(p) { let mut r = RECT::default(); let _ = GetClientRect(h, &mut r); let mut a = [POINT::default()]; MapWindowPoints(h, None, &mut a); let r = RECT { left: a[0].x, top: a[0].y, right: a[0].x + r.right, bottom: a[0].y + r.bottom }; (m.0, r, r) } else { m }).take(if fake(p) { 1 } else { 16 }).collect();
            if h != home || panes.len() != mons.len() || panes.iter().zip(&mons).any(|(a, b)| (a.mon, a.rect) != (b.0, b.1) || !IsWindow(a.hwnd).as_bool()) {
                panes.clear();
                home = h;
                if !fake(p) { nudge(); }
                for m in &mons { panes.push(Pane::new(&paint.gpu, h, m.0, m.1)?); }
                fresh = true;
                told = false;
            }
            let frames = motor::frames();
            let saving = (cfg.save.game || cfg.save.battery) && crate::poupar::on(p);
            slow = saving;
            rest = w.saver && crate::poupar::unplugged() || saving && cfg.save.wall;
            for (a, m) in panes.iter_mut().zip(&mons) { let c = rest || !fake(p) && hidden(m.2, &frames); if a.covered && !c { fresh = true; } a.covered = c; }
            // O clipe: so do Spotify, e so com alguem vendo.
            let why = stuck(!h.is_invalid(), w.saver && crate::poupar::unplugged(), rest, panes.iter().filter(|a| a.covered).count(), panes.len());
            let state = format!("{}, {}, Direct3D {}.{}{}", why.unwrap_or("em movimento"), if w.stage { "palco" } else { "so o fundo" }, level >> 12, level >> 8 & 15, if paint.gpu.soft() { ", sem placa de video" } else { "" });
            let spent = wrote_at.elapsed().as_secs_f32();
            // Os quadros de verdade, medidos depois de um tempo no mesmo estado: uma placa lenta aparece aqui.
            if state != wrote { note(p, &state); (wrote, frames_done, wrote_at) = (state, 0, Instant::now()); }
            else if spent >= 10.0 { if why.is_none() { note(p, &format!("{state}, {:.0} de {} quadros por segundo", frames_done as f32 / spent, w.fps)); } (frames_done, wrote_at) = (0, Instant::now()); }
            if w.clip && clip.is_none() { clip = Clip::new(&paint.gpu, p).ok(); } else if !w.clip { clip = None; }
            if let Some(k) = &mut clip {
                let m = song.lock().unwrap().clone().filter(|m| fake(p) || m.app.to_lowercase().contains("spotify"));
                let (playing, name) = m.as_ref().map_or((false, String::new()), |m| (m.playing || fake(p), format!("{}\n{}", m.title, m.artist)));
                k.set(m.is_some() || fake(p), panes.iter().any(|a| !a.covered), playing || fake(p), &name);
            }
            crate::pulso::want(w.music && !(saving && cfg.save.sound) && panes.iter().any(|a| !a.covered));
        }
        let w = &cfg.desk.wall;
        let dt = last.elapsed().as_secs_f32().min(0.2);
        last = Instant::now();
        // Parado na bateria ou com um jogo: desenha uma vez, para nao ficar preto, e espera. So o relogio e a musica nova pedem outro desenho.
        if rest {
            let k = (dados::now().m, song.lock().unwrap().as_ref().map(|m| format!("{}\n{}\n{}\n{}", m.title, m.artist, m.playing, m.art.is_some())).unwrap_or_default());
            if still_at.as_ref() != Some(&k) { (still_at, fresh) = (Some(k), true); }
        } else { still_at = None; }
        if panes.iter().all(|a| a.covered) && !fresh { std::thread::sleep(Duration::from_millis(250)); continue; }
        let music = song.lock().unwrap().clone();
        let to = Look::of(&cfg, music.as_ref());
        now.toward(&to, if rest { 1.0 } else { 1.0 - (-dt * 2.2).exp() });
        let key = music.as_ref().map(|m| format!("{}\n{}\n{}", m.title, m.artist, m.art.is_some())).unwrap_or_default();
        if key != art { art = key; let px = music.as_ref().and_then(|m| m.art.as_ref()).and_then(|v| crate::tema::thumb(v)); if px.is_some() { paint.cover(px)?; } }
        let want = if paint.art.is_some() && music.as_ref().is_some_and(|m| m.art.is_some()) { 1.0 } else { 0.0 };
        mix += (want - mix) * if rest { 1.0 } else { 1.0 - (-dt * 1.6).exp() };
        let b = if w.music { crate::pulso::bands() } else { [0.0; 8] };
        let ears = [b[0].max(b[1]), (b[2] + b[3] + b[4]) / 3.0, (b[5] + b[6] + b[7]) / 3.0];
        for (s, e) in sound.iter_mut().zip(ears) { *s += (e - *s) * (1.0 - (-dt * if e > *s { 18.0 } else { 5.0 }).exp()); }
        // O som tambem empurra o tempo, de leve: a imagem anda com a musica, sem tremer.
        time += dt * w.speed.clamp(0.0, 4.0) * (1.0 + 0.8 * sound[0]);
        if let Some(m) = &music { let k = format!("{}\n{}", m.title, m.artist); if since.0 != k { since = (k, Instant::now()); } }
        // Uma folga: entre uma musica e outra, o tocador some por um instante.
        if music.as_ref().is_some_and(|m| m.playing) { still = None; } else if still.is_none() { still = Some(Instant::now()); }
        let own = w.own_title(still.is_some_and(|t| t.elapsed() > Duration::from_secs(3)));
        if owned != own { owned = own; since.1 = Instant::now(); }
        // Sem musica, o texto fica sozinho, no meio da tela.
        let bare;
        let w = if w.stage && w.card && music.is_none() { bare = Wall { card: false, ..w.clone() }; &bare } else { w };
        let (whole, none) = (w.stage && (music.is_some() || own), Music::default());
        if whole && w.card { hand.look(GetAncestor(home, GA_ROOT)); } else { hand = Hand::default(); }
        // Em que monitor o mouse esta, na medida do palco dele.
        let mouse = |a: &Pane| hand.at.filter(|c| PtInRect(&a.rect, *c).as_bool()).map(|c| { let u = palco::plan(w, a.size).u; ((c.x - a.rect.left) as f32 / u, (c.y - a.rect.top) as f32 / u) });
        let spot = panes.iter().filter(|a| !a.covered).find_map(|a| mouse(a).map(|p| (a.mon, p)));
        let ask = { let none = Vec::new(); let h = spot.and_then(|s| hits.iter().find(|h| h.0 == s.0)).map_or(&none, |h| &h.1); hand.ask(spot.map(|s| s.1), h) };
        match ask {
            Some(Hit::Order(o)) => {
                // A resposta aparece ja; o tocador confirma depois.
                if let Some(m) = song.lock().unwrap().as_mut() { match o { Order::Play => { m.pos = m.now(); m.at = Some(Instant::now()); m.playing = !m.playing; } Order::Seek(v) => { m.pos = v * m.len; m.at = Some(Instant::now()); } Order::Shuffle => m.shuffle = m.shuffle.map(|v| !v), Order::Repeat => m.repeat = m.repeat.map(|v| (v + 1) % 3), _ => {} } }
                dados::send(o);
            }
            Some(Hit::Raise) => if let Some(v) = music.as_ref().and_then(|m| m.voice.as_ref()) { mesa::open(&v.path); },
            _ => {}
        }
        if let Some(k) = &mut clip { k.step(&paint.gpu, GetAncestor(home, GA_ROOT), &panes.iter().map(|a| (a.mon, a.rect)).collect::<Vec<_>>(), &cfg.desk.wall, dt); }
        let film = clip.as_ref().filter(|k| k.on());
        for a in &mut panes {
            if a.covered && !fresh { continue; }
            let shown = !w.stage && (w.player || w.look == 5) && music.is_some();
            a.fit(&paint.gpu, if shown || whole || film.is_some() || w.stage && w.clock { 1.0 } else { 0.6 })?;
            let tex: ID3D11Texture2D = a.swap.GetBuffer(0)?;
            paint.draw(&tex, a.size, &params(w, &now, time, a.size, sound, mix))?;
            // Com o clipe, tudo o que fica por cima vai para a janela transparente sobre ele; as letras de vidro mostram o desenho.
            let sheet = film.and_then(|k| Some((k, k.over(a.mon)?)));
            let (tex, under) = match &sheet {
                Some((k, s)) => {
                    let t: ID3D11Texture2D = s.GetBuffer(0)?;
                    let c = now.colors.map(|c| c.map(|v| (v * 255.0) as u8));
                    k.cover(&paint.gpu, &paint.vs, &t, a.size, w, [c[0], c[1]], time, if w.music { sound[0] } else { 0.0 })?;
                    (t, Some(tex))
                }
                None => (tex, None),
            };
            if let (true, Some(m)) = (shown, &music) {
                let k = mesa::dpi(HMONITOR(a.mon as _));
                pen.put(&tex, k, false, |q| player(q, m, &cfg.desk.bar.skin, w.spot, w.size.clamp(0.5, 3.0), (a.size.0 as f32 / k, a.size.1 as f32 / k)))?;
            }
            if whole {
                let m = music.as_ref().unwrap_or(&none);
                let (colors, accent) = tones(&cfg, m);
                let n = Now3 { music: m, name: if own { &w.title } else { "" }, band: if own { &w.band } else { "" }, bar: &cfg.desk.bar, colors, accent, time, beat: if w.music { sound[0] } else { 0.0 }, bands: b, age: if rest { 9.0 } else { since.1.elapsed().as_secs_f32() }, cursor: spot.filter(|s| s.0 == a.mon).map(|s| s.1), held: hand.held };
                let h = stage.draw(&paint.gpu, &paint.vs, &mut pen, &tex, under.as_ref(), a.size, w, &n)?;
                match hits.iter_mut().find(|x| x.0 == a.mon) { Some(x) => x.1 = h, None => hits.push((a.mon, h)) }
            }
            if w.stage && w.clock { let q = palco::plan(w, a.size); pen.put(&tex, q.u, false, |p| palco::clock(p, q.w, q.h, &cfg.desk.bar.skin, dados::now(), cfg.desk.bar.h12))?; }
            if let Some((_, s)) = &sheet { s.Present(0, DXGI_PRESENT(0)).ok()?; }
            a.swap.Present(0, DXGI_PRESENT(0)).ok()?;
            if !IsWindowVisible(a.hwnd).as_bool() { let _ = SetWindowPos(a.hwnd, icons().unwrap_or(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS); }
        }
        // Depois do primeiro desenho, ele entra na lista.
        if !told && !fake(p) && !panes.is_empty() { nudge(); }
        told = true;
        fresh = false;
        frames_done += 1;
        std::thread::sleep(Duration::from_secs_f32(1.0 / (if slow { w.fps.min(cfg.save.fps) } else { w.fps }).clamp(10, 60) as f32).saturating_sub(began.elapsed()).max(Duration::from_millis(2)));
    }
}

/// O desenho fora da tela, para a previa do painel: RGBA.
pub struct Preview { film: Option<Veil>, pen: Pen, stage: Stage, music: Music, paint: Paint, size: (u32, u32), tex: Option<(ID3D11Texture2D, ID3D11Texture2D)>, art: Option<Vec<u8>> }
impl Preview {
    pub fn new() -> Result<Preview> { let paint = Paint::new()?; Ok(Preview { film: None, pen: Pen::new(&paint.gpu)?, stage: { let mut s = Stage::new(&paint.gpu)?; s.wait = true; s }, music: desenho::sample().0.music.unwrap_or_default(), paint, size: (0, 0), tex: None, art: None }) }
    pub fn render(&mut self, c: &Config, size: (u32, u32), time: f32, s: [f32; 3]) -> Result<Vec<u8>> {
        // Sem musica no painel: uma capa de exemplo, feita das cores do tema.
        let look = Look::of(c, None);
        let sample: Vec<u8> = (0..64 * 64).flat_map(|n| { let dim = 0.35 + 0.65 * ((n % 64) as f32 / 64.0 - (n / 64) as f32 / 64.0).abs(); let k = look.colors[(n % 64 / 32 + n / 64 / 32 * 2) as usize].map(|v| (v * dim * 255.0) as u8); [k[2], k[1], k[0], 255] }).collect();
        if self.art.as_ref() != Some(&sample) { self.paint.cover(Some(sample.clone()))?; self.art = Some(sample); }
        unsafe {
            if self.size != size || self.tex.is_none() {
                let mut d = D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_R8G8B8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, ..Default::default() };
                let (mut a, mut b) = (None, None);
                self.paint.gpu.device.CreateTexture2D(&d, None, Some(&mut a))?;
                (d.Usage, d.BindFlags, d.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
                self.paint.gpu.device.CreateTexture2D(&d, None, Some(&mut b))?;
                (self.tex, self.size) = (Some((a.unwrap(), b.unwrap())), size);
            }
            let (a, b) = self.tex.as_ref().unwrap();
            self.paint.draw(a, size, &params(&c.desk.wall, &look, time * c.desk.wall.speed, size, s, 1.0))?;
            let w = &c.desk.wall;
            // O clipe so existe com o Spotify tocando: a previa mostra os ajustes dele sobre o desenho.
            if w.clip {
                if self.film.is_none() { self.film = Some(Veil::new(&self.paint.gpu)?); }
                if let Some(b) = &self.film { let k = look.colors.map(|c| c.map(|v| (v * 255.0) as u8)); b.draw(&self.paint.gpu, &self.paint.vs, a, size, w, [k[0], k[1]], time, s[0], 1.0, false)?; }
            }
            if w.stage {
                let (colors, accent) = tones(c, &self.music);
                self.stage.draw(&self.paint.gpu, &self.paint.vs, &mut self.pen, a, None, size, w, &Now3 { music: &self.music, name: if w.own_title(true) { &w.title } else { "" }, band: if w.own_title(true) { &w.band } else { "" }, bar: &c.desk.bar, colors, accent, time: time * w.speed, beat: s[0], bands: crate::pulso::bands(), age: 9.0, cursor: None, held: None })?;
                if w.clock { let q = palco::plan(w, size); self.pen.put(a, q.u, false, |p| palco::clock(p, q.w, q.h, &c.desk.bar.skin, dados::now(), c.desk.bar.h12))?; }
            } else if w.player || w.look == 5 { self.pen.put(a, 0.5, false, |p| player(p, &self.music, &c.desk.bar.skin, w.spot, w.size.clamp(0.5, 3.0), (size.0 as f32 * 2.0, size.1 as f32 * 2.0)))?; }
            let ctx = &self.paint.gpu.ctx;
            ctx.CopyResource(b, a);
            let r: ID3D11Resource = b.cast()?;
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&r, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut out = Vec::with_capacity((size.0 * size.1 * 4) as usize);
            for y in 0..size.1 as usize { out.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), size.0 as usize * 4)); }
            ctx.Unmap(&r, 0);
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Uma area de trabalho de mentira que, como a do WinRust, so cria a janela do papel de parede quando pedem.
    #[test]
    fn pede_a_janela_do_papel_de_parede() {
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == 0x052C { let _ = CreateWindowExW(WINDOW_EX_STYLE(0), w!("WorkerW"), None, WS_CHILD | WS_VISIBLE, 0, 0, 10, 10, h, None, None, None); return LRESULT(0); }
            DefWindowProcW(h, m, w, l)
        }
        unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }
        unsafe {
            let inst = GetModuleHandleW(None).unwrap().into();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("GlassTotalMesaTeste"), ..Default::default() });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: inst, lpszClassName: w!("WorkerW"), ..Default::default() });
            let d = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("GlassTotalMesaTeste"), None, WS_POPUP | WS_VISIBLE, -32000, -32000, 64, 64, None, None, inst, None).unwrap();
            let h = worker(d).expect("pediu, e achou");
            assert_eq!(worker(d), Some(h), "a mesma, sem pedir de novo");
            let _ = DestroyWindow(h);
            assert_eq!(worker(d), None, "nao insiste antes de 5 s");
            ASKED.set(None);
            assert!(worker(d).is_some(), "a area de trabalho reiniciou: pede outra vez");
            let _ = DestroyWindow(d);
        }
    }
    #[test]
    fn diz_por_que_parou() {
        assert_eq!(stuck(false, true, true, 0, 0), Some("area de trabalho nao encontrada"));
        assert_eq!(stuck(true, true, true, 1, 1), Some("parado, fora da tomada"));
        assert_eq!(stuck(true, false, true, 1, 1), Some("parado, modo jogo ou economia"));
        assert_eq!(stuck(true, false, false, 2, 2), Some("parado, coberto por uma janela"));
        assert_eq!(stuck(true, false, false, 1, 2), None, "um monitor ainda mostra");
    }
    #[test]
    fn cada_desenho_se_mexe_e_segue_as_cores() {
        let mut v = Preview::new().unwrap();
        let mut c = Config::default();
        let mean = |v: &[u8], n: usize| v.chunks_exact(4).map(|p| p[n] as f32).sum::<f32>() / (v.len() / 4) as f32;
        for look in 0..crate::config::WALLS.len() as u8 {
            c.desk.wall = Wall { look, own: true, colors: [[255, 0, 0]; 4], bg: [10, 10, 10], ..Default::default() };
            let a = v.render(&c, (240, 136), 3.0, [0.0; 3]).unwrap();
            let b = v.render(&c, (240, 136), 9.0, [0.0; 3]).unwrap();
            let moved = a.iter().zip(&b).filter(|(x, y)| x.abs_diff(**y) > 6).count();
            assert!(moved > 300, "{look}: parado ({moved})");
            assert!(a.chunks_exact(4).all(|p| p[3] == 255));
            assert!(mean(&a, 0) > mean(&a, 2) + 8.0, "{look}: sem a cor escolhida");
            c.desk.wall.colors = [[0, 60, 255]; 4];
            let b = v.render(&c, (240, 136), 3.0, [0.0; 3]).unwrap();
            assert!(mean(&b, 2) > mean(&b, 0) + 8.0, "{look}");
        }
        if let Some(dir) = std::env::var_os("GLASS_TOTAL_FOLHA") {
            crate::idioma::set(crate::config::Lang::En);
            let mut all = eframe::egui::ColorImage::new([3 * 640, 4 * 360], eframe::egui::Color32::BLACK);
            for look in 0..11u8 {
                c.desk.wall = if look < 7 { Wall { look, ..Default::default() } } else { Wall { stage: true, letters: look - 7, ..Default::default() } };
                let a = v.render(&c, (640, 360), 21.0, [0.35, 0.3, 0.3]).unwrap();
                for (n, p) in a.chunks_exact(4).enumerate() { let (x, y) = (n % 640 + look as usize % 3 * 640, n / 640 + look as usize / 3 * 360); all.pixels[y * 1920 + x] = eframe::egui::Color32::from_rgb(p[0], p[1], p[2]); }
            }
            crate::recorte::png(&std::path::Path::new(&dir).join("fundos.png"), &all).unwrap();
            c.desk.wall = Wall { stage: true, ..Default::default() };
            (v.music.title, v.music.artist, v.music.album) = ("Midnight Circuit".into(), "Neon Tigers".into(), "City Lights".into());
            v.music.colors = Some(([[205, 160, 30], [30, 80, 190], [120, 90, 30], [40, 50, 90]], [225, 180, 40]));
            for letters in 0..5u8 { for face in 0..4u8 {
                c.desk.wall = Wall { stage: true, letters, face, ..Default::default() };
                let a = v.render(&c, (1280, 720), 21.0, [0.35, 0.3, 0.3]).unwrap();
                let img = eframe::egui::ColorImage::from_rgba_unmultiplied([1280, 720], &a).region(&eframe::egui::Rect::from_min_max(eframe::egui::pos2(230.0, 80.0), eframe::egui::pos2(1060.0, 350.0)), None);
                crate::recorte::png(&std::path::Path::new(&dir).join(format!("letra{letters}{face}.png")), &img).unwrap();
            } }
            c.desk.wall = Wall { stage: true, ..Default::default() };
            for (name, size, title) in [("palco.png", (1920u32, 1080u32), "Midnight Circuit"), ("palco2.png", (1080, 1920), "Quem Não É Visto Não É Lembrado (feat. Alguém)")] {
                v.music.title = title.into();
                let a = v.render(&c, size, 21.0, [0.35, 0.3, 0.3]).unwrap();
                crate::recorte::png(&std::path::Path::new(&dir).join(name), &eframe::egui::ColorImage::from_rgba_unmultiplied([size.0 as usize, size.1 as usize], &a)).unwrap();
            }
        }
    }
    #[test]
    fn os_botoes_do_fundo() {
        let (a, bar) = (area(0.0, 0.0, 30.0, 30.0), area(100.0, 0.0, 200.0, 4.0));
        let hits: Hits = vec![(a, Hit::Order(Order::Next)), (bar, Hit::Slide(desenho::Knob::Seek, bar, false))];
        let mut h = Hand::default();
        let mut step = |down: bool, p| { h.pressed = down && !h.down; h.released = !down && h.down; h.down = down; h.ask(Some(p), &hits) };
        assert!(step(true, (5.0, 5.0)).is_none());
        assert!(matches!(step(false, (6.0, 5.0)), Some(Hit::Order(Order::Next))));
        // Apertou no botao e soltou fora, ou o contrario: nada.
        assert!(step(true, (5.0, 5.0)).is_none() && step(false, (60.0, 50.0)).is_none());
        assert!(step(true, (60.0, 50.0)).is_none() && step(false, (5.0, 5.0)).is_none());
        // O ponto da musica vai so quando solta, mesmo fora da linha.
        assert!(step(true, (150.0, 2.0)).is_none() && step(true, (180.0, 60.0)).is_none());
        assert!(matches!(step(false, (200.0, 60.0)), Some(Hit::Order(Order::Seek(v))) if (v - 0.5).abs() < 0.01));
        // Um clique rapido, entre dois quadros.
        (h.pressed, h.released) = (true, true);
        assert!(matches!(h.ask(Some((5.0, 5.0)), &hits), Some(Hit::Order(Order::Next))));
    }
    #[test]
    fn o_classico_continua_igual() {
        let w: Wall = serde_json::from_str(r#"{"on":true,"look":4,"player":true,"spot":2,"size":1.4}"#).unwrap();
        assert!(w.on && w.player && !w.stage && (w.back(), w.spot, w.size) == (4, 2, 1.4));
        let p = Wall { stage: true, ..w.clone() };
        assert_eq!((p.back(), p.look, p.player), (6, 4, true));
    }
    #[test]
    fn para_quando_ninguem_ve() {
        let work = RECT { left: 0, top: 50, right: 1920, bottom: 1080 };
        let r = |a, b, c, d| RECT { left: a, top: b, right: c, bottom: d };
        assert!(hidden(work, &[r(0, 50, 1920, 1080)]) && hidden(work, &[r(5, 5, 9, 9), r(-8, 42, 1928, 1088)]));
        assert!(!hidden(work, &[r(0, 50, 960, 1080), r(960, 50, 1920, 1080)]) && !hidden(work, &[]), "duas lado a lado: na duvida, desenha");
    }
}
