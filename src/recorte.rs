//! Captura de tela: congela o monitor do mouse, deixa escolher a parte, marcar em cima, e copia ou salva em PNG.
use crate::{apply::{Paths, Res}, copias, idioma::{tr, with}, motor};
use eframe::egui::{self, pos2, vec2, Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui};
use std::{path::PathBuf, time::{Duration, Instant}};
use windows::{core::HSTRING, Win32::{Foundation::*, Graphics::{Gdi::*, Imaging::*}, System::{Com::*, Threading::CreateMutexW}, UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*}}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool { Area, Box, Arrow, Pen, Marker, Text, Hide }
pub const TOOLS: [(Tool, &str); 7] = [(Tool::Area, "Escolher a parte"), (Tool::Box, "Quadro"), (Tool::Arrow, "Seta"), (Tool::Pen, "Caneta"), (Tool::Marker, "Marca-texto"), (Tool::Text, "Texto"), (Tool::Hide, "Esconder")];
const COLORS: [Color32; 6] = [Color32::from_rgb(255, 59, 72), Color32::from_rgb(255, 204, 0), Color32::from_rgb(52, 199, 89), Color32::from_rgb(10, 132, 255), Color32::WHITE, Color32::from_rgb(20, 20, 24)];
/// O lado de cada quadradinho do "Esconder", em pixels: grande o bastante para o texto nao poder ser lido de volta.
const BLOCK: usize = 22;

struct Mark { tool: Tool, pts: Vec<Pos2>, color: Color32, wide: f32, text: String }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Out { Copy, Save }
/// Para que a tela foi congelada.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode { Shot, Text, Rec }

/// Os pixels de um pedaco da tela.
fn grab(r: RECT) -> Option<ColorImage> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 { return None; }
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp);
        let ok = BitBlt(dc, 0, 0, w, h, screen, r.left, r.top, SRCCOPY | CAPTUREBLT).is_ok();
        SelectObject(dc, old);
        let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut v = vec![0u8; (w * h * 4) as usize];
        let n = GetDIBits(dc, bmp, 0, h as u32, Some(v.as_mut_ptr() as _), &mut i, DIB_RGB_COLORS);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        (ok && n == h).then(|| ColorImage { size: [w as usize, h as usize], pixels: v.chunks_exact(4).map(|p| Color32::from_rgb(p[2], p[1], p[0])).collect() })
    }
}
/// A media de cada bloco: o que o "Esconder" mostra no lugar da imagem.
fn mosaic(i: &ColorImage) -> ColorImage {
    let (w, h) = (i.size[0].div_ceil(BLOCK), i.size[1].div_ceil(BLOCK));
    let px = |bx: usize, by: usize| {
        let (mut s, mut n) = ([0u32; 3], 0);
        for y in (by * BLOCK..((by + 1) * BLOCK).min(i.size[1])).step_by(2) { for x in (bx * BLOCK..((bx + 1) * BLOCK).min(i.size[0])).step_by(2) { let c = i.pixels[y * i.size[0] + x]; s[0] += c.r() as u32; s[1] += c.g() as u32; s[2] += c.b() as u32; n += 1; } }
        Color32::from_rgb((s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8)
    };
    ColorImage { size: [w, h], pixels: (0..w * h).map(|n| px(n % w, n / w)).collect() }
}
/// Corta `r` (em pontos da tela de tamanho `full`) da imagem.
fn crop(i: &ColorImage, r: Rect, full: egui::Vec2) -> ColorImage {
    let (kx, ky) = (i.size[0] as f32 / full.x, i.size[1] as f32 / full.y);
    let a = |v: f32, k: f32, top: usize| ((v * k).round().max(0.0) as usize).min(top);
    let (x0, x1, y0, y1) = (a(r.min.x, kx, i.size[0]), a(r.max.x, kx, i.size[0]), a(r.min.y, ky, i.size[1]), a(r.max.y, ky, i.size[1]));
    ColorImage { size: [x1 - x0, y1 - y0], pixels: (y0..y1).flat_map(|y| i.pixels[y * i.size[0] + x0..y * i.size[0] + x1].iter().copied()).collect() }
}
fn dib(i: &ColorImage) -> Vec<u8> {
    let [w, h] = i.size;
    let mut v = Vec::with_capacity(40 + w * h * 4);
    for n in [40, w as u32, h as u32, 1 | 32 << 16, 0, (w * h * 4) as u32, 0, 0, 0, 0] { v.extend(n.to_le_bytes()); }
    // De baixo para cima, como o formato pede.
    for y in (0..h).rev() { for c in &i.pixels[y * w..(y + 1) * w] { v.extend([c.b(), c.g(), c.r(), 255]); } }
    v
}
pub fn png(path: &std::path::Path, i: &ColorImage) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
        let s = f.CreateStream()?;
        s.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let (mut fr, mut bag) = (None, None);
        e.CreateNewFrame(&mut fr, &mut bag)?;
        let fr = fr.unwrap();
        fr.Initialize(None)?;
        fr.SetSize(i.size[0] as u32, i.size[1] as u32)?;
        let mut kind = GUID_WICPixelFormat24bppBGR;
        fr.SetPixelFormat(&mut kind)?;
        let v: Vec<u8> = i.pixels.iter().flat_map(|c| [c.b(), c.g(), c.r()]).collect();
        fr.WritePixels(i.size[1] as u32, i.size[0] as u32 * 3, &v)?;
        fr.Commit()?;
        e.Commit()
    }
}
/// Poe a imagem na area de transferencia.
pub fn to_clipboard(i: &ColorImage) -> bool { copias::image(dib(i)).is_some_and(|x| copias::copy(HWND::default(), &x)) }
/// A pasta escolhida, ou Imagens\Capturas.
pub fn folder(own: &str) -> PathBuf {
    if !own.trim().is_empty() { return own.trim().into(); }
    let pics = unsafe { SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok().map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }) }.filter(|s| !s.is_empty());
    PathBuf::from(pics.unwrap_or_else(|| std::env::var("USERPROFILE").unwrap_or_default())).join("Capturas")
}
/// Um nome que ainda nao existe: nunca grava por cima.
fn name(dir: &std::path::Path, n: crate::dados::Now) -> PathBuf { fresh(dir, n, "captura", "png") }
pub fn fresh(dir: &std::path::Path, n: crate::dados::Now, what: &str, ext: &str) -> PathBuf {
    let base = format!("{what}-{}-{:02}-{:02}-{:02}{:02}{:02}", n.year, n.month, n.day, n.h, n.m, n.s);
    (0..).map(|i| dir.join(if i == 0 { format!("{base}.{ext}") } else { format!("{base}-{i}.{ext}") })).find(|p| !p.exists()).unwrap()
}

/// Abre a captura; se ja houver uma aberta, nada.
pub fn run(p: &Paths, what: &str) -> Res<()> {
    let mode = match what { "texto" => Mode::Text, "gravar" => Mode::Rec, _ => Mode::Shot };
    // Ja gravando: o mesmo atalho para.
    if mode == Mode::Rec && crate::gravar::stop(p) { return Ok(()); }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _one = CreateMutexW(None, false, &motor::name(p, "Recorte")).map_err(|e| e.to_string())?;
        if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() { return Err(tr("Não consegui ver a tela").into()); }
        let r = i.rcMonitor;
        let wins = motor::frames();
        let pic = grab(r).ok_or(tr("Não consegui ver a tela"))?;
        let title = format!("Glass Total captura {}", std::process::id());
        let cfg = p.load_config().unwrap_or_default();
        let opt = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title(&title).with_decorations(false).with_resizable(false).with_always_on_top().with_taskbar(false).with_position([r.left as f32, r.top as f32]).with_inner_size([400.0, 300.0]), ..Default::default() };
        eframe::run_native(&title.clone(), crate::casa::window(opt), Box::new(move |cc| { crate::ui::look(&cc.egui_ctx); let mut s = Shoot::new(&cc.egui_ctx, pic, r, wins, title, folder(&cfg.desk.shots.folder)); (s.mode, s.sound) = (mode, cfg.desk.rec.sound); Ok(Box::new(s)) })).map_err(|e| e.to_string())
    }
}
struct Shoot { mode: Mode, sound: bool, /** a imagem original, para ler o texto */ pic: std::sync::Arc<ColorImage>, reads: Option<std::sync::mpsc::Receiver<Res<String>>>, /** a mensagem de que deu certo, e quando */ told: Option<(String, Instant)>, back: TextureHandle, blur: TextureHandle, size: [usize; 2], mon: RECT, wins: Vec<RECT>, title: String, dir: PathBuf, hwnd: isize, area: Option<Rect>, from: Option<Pos2>, tool: Tool, color: Color32, wide: f32, marks: Vec<Mark>, typing: bool, out: Option<(Out, Instant)>, note: String, end: bool }
impl Shoot {
    fn new(ctx: &egui::Context, pic: ColorImage, mon: RECT, wins: Vec<RECT>, title: String, dir: PathBuf) -> Shoot {
        let blur = ctx.load_texture("escondido", mosaic(&pic), TextureOptions::NEAREST);
        let size = pic.size;
        let pic = std::sync::Arc::new(pic);
        Shoot { mode: Mode::Shot, sound: true, pic: pic.clone(), reads: None, told: None, back: ctx.load_texture("tela", pic, TextureOptions::NEAREST), blur, size, mon, wins, title, dir, hwnd: 0, area: None, from: None, tool: Tool::Area, color: COLORS[0], wide: 4.0, marks: Vec::new(), typing: false, out: None, note: String::new(), end: false }
    }
    /// Poe a janela exatamente em cima do monitor, sem depender da escala dele.
    fn cover(&mut self) {
        unsafe {
            if self.hwnd == 0 { self.hwnd = FindWindowW(None, &HSTRING::from(&self.title)).map_or(0, |h| h.0 as isize); }
            // Um pixel a mais: do tamanho exato da tela, a placa de video tomaria o monitor para si, com uma piscada.
            let (h, r) = (HWND(self.hwnd as _), RECT { bottom: self.mon.bottom + 1, ..self.mon });
            let mut now = RECT::default();
            if self.hwnd != 0 && GetWindowRect(h, &mut now).is_ok() && now != r { let _ = SetWindowPos(h, HWND_TOPMOST, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_SHOWWINDOW); let _ = SetForegroundWindow(h); }
        }
    }
    /// A janela sob o mouse, na medida da tela do egui.
    fn under(&self, at: Pos2, k: f32) -> Option<Rect> {
        let full = Rect::from_min_size(Pos2::ZERO, vec2(self.size[0] as f32 / k, self.size[1] as f32 / k));
        self.wins.iter().map(|r| Rect::from_min_max(pos2((r.left - self.mon.left) as f32 / k, (r.top - self.mon.top) as f32 / k), pos2((r.right - self.mon.left) as f32 / k, (r.bottom - self.mon.top) as f32 / k)).intersect(full)).find(|r| r.is_positive() && r.contains(at))
    }
    fn draw(&self, p: &egui::Painter, full: Rect, clean: bool) {
        for (n, m) in self.marks.iter().enumerate() {
            let s = Stroke::new(m.wide, m.color);
            let (a, b) = (m.pts[0], *m.pts.last().unwrap());
            match m.tool {
                Tool::Box => { p.rect_stroke(Rect::from_two_pos(a, b), 3.0, s, StrokeKind::Middle); }
                Tool::Arrow => {
                    let d = (b - a).normalized();
                    let head = (m.wide * 4.5).min((b - a).length());
                    if head < 1.0 { continue; }
                    p.line_segment([a, b - d * head * 0.8], s);
                    p.add(egui::Shape::convex_polygon(vec![b, b - d * head + d.rot90() * head * 0.5, b - d * head - d.rot90() * head * 0.5], m.color, Stroke::NONE));
                }
                Tool::Pen => { p.add(egui::Shape::line(m.pts.clone(), s)); }
                // Uma faixa so, reta: em varios pedacos, a transparencia somaria nas emendas.
                Tool::Marker => { p.line_segment([a, pos2(b.x, a.y)], Stroke::new(m.wide * 5.0, Color32::from_rgba_unmultiplied(m.color.r(), m.color.g(), m.color.b(), 96))); }
                Tool::Text => {
                    let now = self.typing && n + 1 == self.marks.len() && !clean;
                    let t = if now { format!("{}|", m.text) } else { m.text.clone() };
                    let g = p.layout(t, FontId::proportional(m.wide * 5.0 + 6.0), m.color, (full.max.x - a.x).max(80.0));
                    // Uma sombra fina deixa o texto legivel em qualquer fundo.
                    let dark = m.color.r() as u32 + m.color.g() as u32 + m.color.b() as u32 > 240;
                    p.galley_with_override_text_color(a + vec2(1.2, 1.2), g.clone(), if dark { Color32::from_black_alpha(170) } else { Color32::from_white_alpha(170) });
                    p.galley(a, g, m.color);
                }
                Tool::Hide => {
                    let r = Rect::from_two_pos(a, b).intersect(full);
                    if !r.is_positive() { continue; }
                    let (bw, bh) = (self.blur.size()[0] as f32 * BLOCK as f32 / self.size[0] as f32 * full.width(), self.blur.size()[1] as f32 * BLOCK as f32 / self.size[1] as f32 * full.height());
                    p.image(self.blur.id(), r, Rect::from_min_max(pos2(r.min.x / bw, r.min.y / bh), pos2(r.max.x / bw, r.max.y / bh)), Color32::WHITE);
                }
                Tool::Area => {}
            }
        }
    }
    /// Le o texto da parte escolhida, fora desta linha; o que foi escondido nao e lido.
    fn read(&mut self, full: Rect) {
        if self.reads.is_some() { return; }
        self.stop_typing();
        self.note.clear();
        let a = self.area.unwrap_or(full).intersect(full);
        let mut cut = crop(&self.pic, a, full.size());
        let [w, h] = cut.size;
        for m in self.marks.iter().filter(|m| m.tool == Tool::Hide) {
            let r = Rect::from_two_pos(m.pts[0], *m.pts.last().unwrap()).intersect(a);
            if !r.is_positive() { continue; }
            let (kx, ky) = (w as f32 / a.width(), h as f32 / a.height());
            let (x0, x1) = (((r.min.x - a.min.x) * kx) as usize, (((r.max.x - a.min.x) * kx).ceil() as usize).min(w));
            for y in ((r.min.y - a.min.y) * ky) as usize..(((r.max.y - a.min.y) * ky).ceil() as usize).min(h) { cut.pixels[y * w + x0..y * w + x1].fill(Color32::GRAY); }
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(crate::leitura::read(&cut)); });
        self.reads = Some(rx);
    }
    /// Comeca a gravar a parte escolhida, em outro processo, e fecha esta tela.
    fn film(&mut self, full: Rect, k: f32, gif: bool) {
        let a = self.area.unwrap_or(full).intersect(full);
        let n = |v: f32| (v * k).round() as i32;
        if n(a.width()) < 64 || n(a.height()) < 64 { self.note = tr("A parte é pequena demais para gravar").into(); return; }
        let v = [self.mon.left + n(a.min.x), self.mon.top + n(a.min.y), n(a.width()), n(a.height())].map(|v| v.to_string());
        let mut args = vec!["--gravar"];
        args.extend(v.iter().map(|s| s.as_str()));
        args.push(if gif { "gif" } else { "video" });
        if self.sound && !gif { args.push("som"); }
        crate::mesa::spawn(&args);
        self.end = true;
    }
    fn ask(&mut self, ctx: &egui::Context, o: Out) {
        self.typing = false;
        self.note.clear();
        self.out = Some((o, Instant::now()));
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
    }
    fn finish(&mut self, o: Out, pic: &ColorImage, full: Rect, all: egui::Vec2) {
        let cut = crop(pic, self.area.unwrap_or(full).intersect(full), all);
        if cut.size[0] == 0 || cut.size[1] == 0 { return; }
        let r = match o {
            Out::Copy => copias::image(dib(&cut)).filter(|i| copias::copy(HWND(self.hwnd as _), i)).map(|_| ()).ok_or(tr("Não consegui copiar").to_string()),
            Out::Save => std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string()).and_then(|_| png(&name(&self.dir, crate::dados::now()), &cut).map_err(|e| e.to_string())),
        };
        match r { Ok(()) => self.end = true, Err(e) => self.note = e }
    }
    fn frame(&mut self, ctx: &egui::Context) {
        let (all, k) = (ctx.screen_rect().size(), ctx.pixels_per_point());
        // A imagem fica na medida exata dela, ponto por ponto.
        let full = Rect::from_min_size(Pos2::ZERO, vec2(self.size[0] as f32 / k, self.size[1] as f32 / k));
        let shot = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let (Some(i), Some((o, _))) = (shot, self.out) { self.out = None; self.finish(o, &i, full, all); }
        if self.out.is_some_and(|o| o.1.elapsed() > Duration::from_secs(3)) { self.out = None; self.note = tr("Não consegui montar a imagem").into(); }
        if let Some(r) = self.reads.as_ref().and_then(|r| r.try_recv().ok()) {
            self.reads = None;
            match r {
                Ok(t) => { let n = t.lines().count(); ctx.copy_text(t); self.told = Some((if n == 1 { tr("Copiado: 1 linha de texto").into() } else { with("Copiado: {} linhas de texto", &n.to_string()) }, Instant::now())); }
                Err(e) => self.note = e,
            }
        }
        if self.told.as_ref().is_some_and(|t| t.1.elapsed() > Duration::from_millis(1100)) { self.end = true; }
        // Para copiar texto basta escolher: solta o mouse e pronto.
        if self.mode == Mode::Text && self.area.is_some() && self.from.is_none() && self.reads.is_none() && self.told.is_none() && self.note.is_empty() { self.read(full); }
        let clean = self.out.is_some();
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
            let p = ui.painter().clone();
            p.image(self.back.id(), full, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
            self.draw(&p, full, clean);
            if clean { return; }
            self.act(ui, full);
        });
        if !clean && self.told.is_none() { self.tools(ctx, full); }
        if let Some((t, _)) = &self.told { self.sign(ctx, full, t); } else if self.reads.is_some() { self.sign(ctx, full, tr("Lendo o texto…")); }
        ctx.request_repaint_after(Duration::from_millis(if clean || self.typing { 30 } else { 200 }));
    }
    fn sign(&self, ctx: &egui::Context, full: Rect, t: &str) {
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, "recado".into()));
        let g = p.layout_no_wrap(t.into(), FontId::proportional(18.0), Color32::WHITE);
        let c = Rect::from_center_size(self.area.unwrap_or(full).intersect(full).center(), g.size() + vec2(36.0, 20.0));
        p.rect_filled(c, 12.0, Color32::from_black_alpha(225));
        p.galley(c.min + vec2(18.0, 10.0), g, Color32::WHITE);
    }
    fn act(&mut self, ui: &mut Ui, full: Rect) {
        let p = ui.painter().clone();
        let k = ui.ctx().pixels_per_point();
        let r = ui.interact(full, ui.id().with(1), Sense::click_and_drag());
        let at = ui.input(|i| i.pointer.latest_pos()).unwrap_or(full.center());
        let first = ui.input(|i| i.pointer.press_origin()).unwrap_or(at);
        if self.tool == Tool::Area {
            if r.drag_started_by(egui::PointerButton::Primary) { self.from = Some(first); self.note.clear(); }
            if let Some(f) = self.from { let a = Rect::from_two_pos(f, at).intersect(full); if a.width() > 4.0 && a.height() > 4.0 { self.area = Some(a); } }
            if r.drag_stopped() { self.from = None; }
            // Um clique, sem arrastar, pega a janela inteira.
            if r.clicked() { self.note.clear(); self.area = Some(self.under(at, k).unwrap_or(full)); }
        } else {
            if r.drag_started_by(egui::PointerButton::Primary) && self.tool != Tool::Text { self.typing = false; self.marks.push(Mark { tool: self.tool, pts: vec![first, at], color: self.color, wide: self.wide, text: String::new() }); self.from = Some(first); }
            if self.from.is_some() { if let Some(m) = self.marks.last_mut() { if m.tool == Tool::Pen { if m.pts.last().is_some_and(|l| l.distance(at) > 1.5) { m.pts.push(at); } } else { m.pts = vec![m.pts[0], at]; } } }
            if r.drag_stopped() { self.from = None; }
            if r.clicked() && self.tool == Tool::Text { self.stop_typing(); self.marks.push(Mark { tool: Tool::Text, pts: vec![at], color: self.color, wide: self.wide, text: String::new() }); self.typing = true; }
        }
        let hint = if self.area.is_none() && self.from.is_none() { self.under(at, k) } else { None };
        let open = self.area.or(hint);
        let dark = Color32::from_black_alpha(120);
        match open {
            Some(a) => {
                for q in [Rect::from_min_max(full.min, pos2(full.max.x, a.min.y)), Rect::from_min_max(pos2(full.min.x, a.max.y), full.max), Rect::from_min_max(pos2(full.min.x, a.min.y), pos2(a.min.x, a.max.y)), Rect::from_min_max(pos2(a.max.x, a.min.y), pos2(full.max.x, a.max.y))] { p.rect_filled(q, 0.0, dark); }
                p.rect_stroke(a, 0.0, Stroke::new(1.5_f32, Color32::from_rgb(140, 120, 255)), StrokeKind::Outside);
                let t = format!("{} × {}", (a.width() * k).round(), (a.height() * k).round());
                let g = p.layout_no_wrap(t, FontId::proportional(13.0), Color32::WHITE);
                let c = Rect::from_min_size(pos2(a.min.x, (a.min.y - 26.0).max(4.0)), g.size() + vec2(14.0, 6.0));
                p.rect_filled(c, 6.0, Color32::from_black_alpha(190));
                p.galley(c.min + vec2(7.0, 3.0), g, Color32::WHITE);
            }
            None => { p.rect_filled(full, 0.0, dark); }
        }
        if self.area.is_none() && self.from.is_none() {
            let g = p.layout_no_wrap(match self.mode { Mode::Text => tr("Copiar texto: arraste em volta dele, ou clique em uma janela. Esc fecha."), Mode::Rec => tr("Gravar: arraste para escolher a parte, ou clique em uma janela. Enter pega a tela toda e Esc fecha."), _ => tr("Arraste para escolher a parte, ou clique em uma janela. Enter pega a tela toda e Esc fecha.") }.into(), FontId::proportional(16.0), Color32::WHITE);
            let c = Rect::from_center_size(pos2(full.center().x, full.min.y + 60.0), g.size() + vec2(32.0, 18.0));
            p.rect_filled(c, 12.0, Color32::from_black_alpha(205));
            p.galley(c.min + vec2(16.0, 9.0), g, Color32::WHITE);
        }
        ui.ctx().set_cursor_icon(if self.tool == Tool::Text { egui::CursorIcon::Text } else { egui::CursorIcon::Crosshair });
        self.keys(ui.ctx(), full);
    }
    fn stop_typing(&mut self) { self.typing = false; self.marks.retain(|m| m.tool != Tool::Text || !m.text.trim().is_empty()); }
    fn keys(&mut self, ctx: &egui::Context, full: Rect) {
        for e in ctx.input(|i| i.events.clone()) {
            match e {
                egui::Event::Text(t) | egui::Event::Paste(t) if self.typing => { if let Some(m) = self.marks.last_mut() { m.text.push_str(&t); } }
                egui::Event::Copy => { if self.area.is_none() { self.area = Some(full); } self.stop_typing(); return self.ask(ctx, Out::Copy); }
                egui::Event::Key { key, pressed: true, modifiers: m, .. } => match key {
                    egui::Key::Escape if self.typing => self.stop_typing(),
                    egui::Key::Escape => self.end = true,
                    egui::Key::Backspace if self.typing => { if let Some(m) = self.marks.last_mut() { m.text.pop(); } }
                    egui::Key::Enter if self.typing && m.shift => { if let Some(m) = self.marks.last_mut() { m.text.push('\n'); } }
                    egui::Key::Enter if self.typing => self.stop_typing(),
                    egui::Key::Enter => { if self.area.is_none() { self.area = Some(full); } else if self.mode == Mode::Rec { return self.film(full, ctx.pixels_per_point(), false); } else if self.mode == Mode::Text { self.note.clear(); } else { return self.ask(ctx, Out::Copy); } }
                    egui::Key::Z if m.command => { self.typing = false; self.marks.pop(); }
                    egui::Key::S if m.command => { if self.area.is_none() { self.area = Some(full); } self.stop_typing(); return self.ask(ctx, Out::Save); }
                    _ => {}
                },
                _ => {}
            }
        }
    }
    fn tools(&mut self, ctx: &egui::Context, full: Rect) {
        let Some(a) = self.area.filter(|_| self.from.is_none()) else { return };
        // Embaixo da parte; sem espaco, em cima; sem espaco dos dois lados, dentro dela.
        let (w, h) = (if self.mode == Mode::Rec { 480.0f32 } else if self.mode == Mode::Text { 420.0 } else { 780.0 }.min(full.width() - 16.0), if self.mode == Mode::Shot { 92.0 } else { 48.0 });
        let y = if a.max.y + h + 12.0 < full.max.y { a.max.y + 10.0 } else if a.min.y - h - 38.0 > full.min.y { a.min.y - h - 34.0 } else { full.max.y - h - 90.0 };
        let x = (a.center().x - w / 2.0).clamp(full.min.x + 8.0, (full.max.x - w - 8.0).max(8.0));
        egui::Area::new("ferramentas".into()).order(egui::Order::Foreground).fixed_pos(pos2(x, y)).show(ctx, |ui| {
            egui::Frame::NONE.fill(Color32::from_rgb(24, 21, 34)).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(40))).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                ui.set_width(w - 16.0);
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                ui.spacing_mut().button_padding = vec2(8.0, 4.0);
                let k = ctx.pixels_per_point();
                let strong = |t: &str| egui::Button::new(egui::RichText::new(t).strong()).fill(Color32::from_rgb(104, 88, 236));
                if self.mode == Mode::Rec {
                    ui.horizontal(|ui| {
                        if ui.add(strong(tr("Gravar vídeo"))).on_hover_text(tr("Enter")).clicked() { self.film(full, k, false); }
                        ui.checkbox(&mut self.sound, tr("Com som"));
                        ui.separator();
                        if ui.button(tr("Gravar GIF")).on_hover_text(tr("Sem som, até um minuto")).clicked() { self.film(full, k, true); }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.button("✖").on_hover_text(tr("Fechar (Esc)")).clicked() { self.end = true; });
                    });
                    return;
                }
                if self.mode == Mode::Text {
                    ui.horizontal(|ui| {
                        ui.label(tr("Escolha outra parte, ou tente de novo."));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("✖").on_hover_text(tr("Fechar (Esc)")).clicked() { self.end = true; }
                            if ui.button(tr("De novo")).clicked() { self.read(full); }
                        });
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    for (t, n) in TOOLS { if ui.selectable_label(self.tool == t, tr(n)).clicked() { self.stop_typing(); self.tool = t; } }
                });
                ui.horizontal(|ui| {
                    for c in COLORS {
                        let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                        ui.painter().circle(r.center(), 9.0, c, Stroke::new(if self.color == c { 3.0_f32 } else { 1.0 }, if self.color == c { Color32::from_rgb(160, 145, 255) } else { Color32::from_white_alpha(90) }));
                        if resp.clicked() { self.color = c; if self.typing { if let Some(m) = self.marks.last_mut() { m.color = c; } } }
                    }
                    ui.spacing_mut().slider_width = 70.0;
                    if ui.add(egui::Slider::new(&mut self.wide, 2.0..=12.0).show_value(false)).on_hover_text(tr("Grossura")).changed() && self.typing { let w = self.wide; if let Some(m) = self.marks.last_mut() { m.wide = w; } }
                    if ui.add_enabled(!self.marks.is_empty(), egui::Button::new(tr("Desfazer"))).clicked() { self.typing = false; self.marks.pop(); }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("✖").on_hover_text(tr("Fechar (Esc)")).clicked() { self.end = true; }
                        if ui.button(tr("Salvar")).on_hover_text(with("Ctrl + S, em {}", &self.dir.to_string_lossy())).clicked() { self.stop_typing(); self.ask(ctx, Out::Save); }
                        if ui.add(egui::Button::new(egui::RichText::new(tr("Copiar")).strong()).fill(Color32::from_rgb(104, 88, 236))).on_hover_text(tr("Enter ou Ctrl + C")).clicked() { self.stop_typing(); self.ask(ctx, Out::Copy); }
                        if ui.button(tr("Gravar")).on_hover_text(tr("Vídeo ou GIF desta parte")).clicked() { self.stop_typing(); self.mode = Mode::Rec; self.tool = Tool::Area; self.marks.clear(); }
                        if ui.button(tr("Copiar texto")).on_hover_text(tr("Lê o que está escrito na imagem, neste PC")).clicked() { self.read(full); }
                    });
                });
            });
        });
        if !self.note.is_empty() { ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, "erro".into())).text(pos2(x + 8.0, y - 6.0), Align2::LEFT_BOTTOM, &self.note, FontId::proportional(14.0), Color32::from_rgb(255, 143, 160)); }
    }
}
impl eframe::App for Shoot {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.cover();
        self.frame(ctx);
        if self.end { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pic(w: usize, h: usize) -> ColorImage { ColorImage { size: [w, h], pixels: (0..w * h).map(|n| Color32::from_rgb((n % w) as u8, (n / w) as u8, 7)).collect() } }
    #[test]
    fn corta_copia_e_salva_igual() {
        let p = pic(200, 100);
        // A tela do egui a 200%: metade da medida.
        let c = crop(&p, Rect::from_min_max(pos2(10.0, 5.0), pos2(60.0, 25.0)), vec2(100.0, 50.0));
        assert_eq!((c.size, c.pixels[0], *c.pixels.last().unwrap()), ([100, 40], Color32::from_rgb(20, 10, 7), Color32::from_rgb(119, 49, 7)));
        let copias::What::Image { w, h, .. } = copias::image(dib(&c)).unwrap() else { panic!() };
        assert_eq!((w, h), (100, 40));
        let dir = std::env::temp_dir().join(format!("glass-total-recorte-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let n = crate::dados::Now { year: 2026, month: 1, day: 2, week: 0, h: 3, m: 4, s: 5 };
        let f = name(&dir, n);
        png(&f, &c).unwrap();
        assert!(f.ends_with("captura-2026-01-02-030405.png") && name(&dir, n).ends_with("captura-2026-01-02-030405-1.png") && std::fs::read(&f).unwrap().starts_with(b"\x89PNG"));
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn o_escondido_nao_guarda_o_original() {
        let mut p = pic(64, 44);
        for (n, c) in p.pixels.iter_mut().enumerate() { *c = if n % 2 == 0 { Color32::WHITE } else { Color32::BLACK }; }
        assert_eq!(mosaic(&p).size, [3, 2]);
        let ctx = egui::Context::default();
        let mut s = Shoot::new(&ctx, pic(400, 300), RECT { left: 0, top: 0, right: 400, bottom: 300 }, vec![RECT { left: 50, top: 50, right: 150, bottom: 150 }], "x".into(), "x".into());
        let step = |s: &mut Shoot, ev: Vec<egui::Event>| { let _ = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), events: ev, ..Default::default() }, |c| s.frame(c)); };
        let b = |x: f32, y: f32, pressed| egui::Event::PointerButton { pos: pos2(x, y), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mv = |x, y| egui::Event::PointerMoved(pos2(x, y));
        step(&mut s, vec![mv(100.0, 100.0)]);
        step(&mut s, vec![b(100.0, 100.0, true)]);
        step(&mut s, vec![b(100.0, 100.0, false)]);
        assert_eq!(s.area, Some(Rect::from_min_max(pos2(50.0, 50.0), pos2(150.0, 150.0))), "o clique pega a janela");
        for (t, n) in [(Tool::Hide, 1), (Tool::Arrow, 2)] {
            s.tool = t;
            step(&mut s, vec![mv(60.0, 60.0)]); step(&mut s, vec![b(60.0, 60.0, true)]); step(&mut s, vec![mv(110.0, 90.0)]); step(&mut s, vec![mv(120.0, 95.0)]); step(&mut s, vec![b(120.0, 95.0, false)]);
            assert_eq!((s.marks.len(), s.marks[n - 1].pts[0], *s.marks[n - 1].pts.last().unwrap()), (n, pos2(60.0, 60.0), pos2(120.0, 95.0)));
        }
        s.tool = Tool::Text;
        step(&mut s, vec![mv(70.0, 70.0)]); step(&mut s, vec![b(70.0, 70.0, true)]); step(&mut s, vec![b(70.0, 70.0, false)]);
        step(&mut s, vec![egui::Event::Text("olá".into())]);
        assert_eq!((s.marks[2].text.as_str(), s.typing), ("olá", true));
        s.ask(&ctx, Out::Copy);
        assert!(!s.typing && s.out.is_some());
    }
}
