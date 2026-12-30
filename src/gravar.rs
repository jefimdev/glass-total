//! Grava uma parte da tela, em video (MP4) ou GIF. Tudo fica neste PC.
use crate::{apply::{Paths, Res}, config::Rec, gpu::Gpu, idioma::{tr, with}, motor, pulso, recorte};
use eframe::egui::{self, vec2, Color32, CornerRadius, RichText, Stroke};
use std::{path::{Path, PathBuf}, sync::{atomic::{AtomicU8, Ordering::Relaxed}, Arc, Mutex}, time::{Duration, Instant}};
use windows::{core::{w, Interface, Result, HSTRING, PROPVARIANT}, Graphics::{Capture::*, DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat}}, Win32::{Foundation::*,
    Graphics::{Direct3D11::*, Dxgi::{Common::*, IDXGIDevice}, Gdi::*, Imaging::*}, Media::{Audio::*, MediaFoundation::*},
    System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*, WinRT::{Direct3D11::*, Graphics::Capture::IGraphicsCaptureItemInterop}}, UI::{HiDpi::*, WindowsAndMessaging::*}}};

const RATE: u64 = 48000;
/// Um GIF mais longo que isto fica enorme.
const GIF_MAX: f32 = 60.0;

#[derive(Clone, PartialEq, Debug)]
enum State { Count(u32), On(f32), Saving, Done(PathBuf), Bad(String), Gone }
const STOP: u8 = 1;
const DROP: u8 = 2;
#[derive(Clone)]
struct Link { state: Arc<Mutex<State>>, ask: Arc<AtomicU8>, mute: Arc<Mutex<bool>> }
impl Link { fn set(&self, s: State) { *self.state.lock().unwrap() = s; } }

/// Pede para parar a gravacao em curso; `false`: nao ha nenhuma.
pub fn stop(p: &Paths) -> bool {
    if !motor::taken(p, "Gravar") { return false; }
    unsafe { if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, &motor::name(p, "PararGravar")) { let _ = SetEvent(e); let _ = CloseHandle(e); } }
    true
}

/// O monitor visto pelo Windows.Graphics.Capture, ja cortado.
struct Eye { gpu: Gpu, pool: Direct3D11CaptureFramePool, session: GraphicsCaptureSession, staging: ID3D11Texture2D, at: (u32, u32), size: (u32, u32), px: Vec<u8>, seen: bool }
impl Drop for Eye { fn drop(&mut self) { let _ = self.session.Close(); let _ = self.pool.Close(); } }
impl Eye {
    unsafe fn new(r: RECT, cursor: bool) -> Result<Eye> {
        let gpu = Gpu::new()?;
        if let Ok(m) = gpu.device.cast::<ID3D11Multithread>() { let _ = m.SetMultithreadProtected(true); }
        let mon = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(mon, &mut i).ok()?;
        let item: GraphicsCaptureItem = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForMonitor(mon)?;
        let dev: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&gpu.device.cast::<IDXGIDevice>()?)?.cast()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&dev, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size()?)?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(cursor);
        // Sem a borda amarela do Windows: a nossa ja mostra o que esta sendo gravado.
        let _ = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless).and_then(|o| o.get());
        let _ = session.SetIsBorderRequired(false);
        let size = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
        let d = D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() };
        let mut t = None;
        gpu.device.CreateTexture2D(&d, None, Some(&mut t))?;
        session.StartCapture()?;
        Ok(Eye { gpu, pool, session, staging: t.unwrap(), at: ((r.left - i.rcMonitor.left) as u32, (r.top - i.rcMonitor.top) as u32), size, px: vec![0; (size.0 * size.1 * 4) as usize], seen: false })
    }
    /// Traz a imagem mais nova para `px` (BGRA); `false`: nada mudou.
    unsafe fn look(&mut self) -> Result<bool> {
        let mut last = None;
        while let Ok(f) = self.pool.TryGetNextFrame() { last = Some(f); }
        let Some(f) = last else { return Ok(false) };
        let tex: ID3D11Texture2D = f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
        let mut d = D3D11_TEXTURE2D_DESC::default();
        tex.GetDesc(&mut d);
        // O monitor mudou de tamanho no meio: segue com a ultima imagem.
        if self.at.0 + self.size.0 > d.Width || self.at.1 + self.size.1 > d.Height { return Ok(false); }
        let b = D3D11_BOX { left: self.at.0, top: self.at.1, front: 0, right: self.at.0 + self.size.0, bottom: self.at.1 + self.size.1, back: 1 };
        let c = &self.gpu.ctx;
        c.CopySubresourceRegion(&self.staging, 0, 0, 0, 0, &tex, 0, Some(&b));
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        c.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let row = self.size.0 as usize * 4;
        for (y, o) in self.px.chunks_exact_mut(row).enumerate() { o.copy_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), row)); }
        c.Unmap(&self.staging, 0);
        let _ = f.Close();
        self.seen = true;
        Ok(true)
    }
}

/// BGRA para NV12 (BT.709, faixa de video), em varias linhas de execucao.
fn nv12(px: &[u8], w: usize, h: usize, out: &mut [u8]) {
    let (ys, uvs) = out.split_at_mut(w * h);
    let rows = (h / 2).div_ceil(4) * 2;
    std::thread::scope(|s| {
        for ((p, y), uv) in px.chunks(w * 4 * rows).zip(ys.chunks_mut(w * rows)).zip(uvs.chunks_mut(w * rows / 2)) {
            s.spawn(move || {
                for (p, o) in p.chunks_exact(4).zip(y.iter_mut()) { *o = ((47 * p[2] as i32 + 157 * p[1] as i32 + 16 * p[0] as i32 + 128) / 256 + 16) as u8; }
                for (j, o) in uv.chunks_exact_mut(w).enumerate() { for i in (0..w).step_by(2) {
                    let at = |x: usize, y: usize, n: usize| p[(y * w + x) * 4 + n] as i32;
                    let sum = |n: usize| at(i, j * 2, n) + at(i + 1, j * 2, n) + at(i, j * 2 + 1, n) + at(i + 1, j * 2 + 1, n);
                    let (b, g, r) = (sum(0), sum(1), sum(2));
                    o[i] = ((-26 * r - 87 * g + 112 * b + 512 + 128 * 1024) >> 10).clamp(0, 255) as u8;
                    o[i + 1] = ((112 * r - 102 * g - 10 * b + 512 + 128 * 1024) >> 10).clamp(0, 255) as u8;
                } }
            });
        }
    });
}
/// Reduz para a largura `to`, pela media.
fn shrink(px: &[u8], w: usize, h: usize, to: usize) -> (Vec<u8>, usize, usize) {
    if w <= to { return (px.to_vec(), w, h); }
    let (tw, th) = (to, (h * to / w).max(1));
    let mut out = Vec::with_capacity(tw * th * 4);
    for y in 0..th { let (a, b) = (y * h / th, ((y + 1) * h / th).max(y * h / th + 1)); for x in 0..tw {
        let (c, d) = (x * w / tw, ((x + 1) * w / tw).max(x * w / tw + 1));
        let (mut s, mut n) = ([0u32; 3], 0);
        for j in a..b { for i in c..d { let p = &px[(j * w + i) * 4..]; for k in 0..3 { s[k] += p[k] as u32; } n += 1; } }
        out.extend([(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8, 255]);
    } }
    (out, tw, th)
}
/// O que mudou de uma imagem para a outra: x, y, largura e altura.
fn changed(a: &[u8], b: &[u8], w: usize) -> Option<(usize, usize, usize, usize)> {
    let (mut x0, mut x1, mut y0, mut y1) = (w, 0, usize::MAX, 0);
    for (y, (p, q)) in a.chunks_exact(w * 4).zip(b.chunks_exact(w * 4)).enumerate() {
        if p == q { continue; }
        (y0, y1) = (y0.min(y), y + 1);
        let same = |i: usize| p[i * 4..i * 4 + 3] == q[i * 4..i * 4 + 3];
        if let Some(l) = (0..w).find(|i| !same(*i)) { x0 = x0.min(l); x1 = x1.max((0..w).rev().find(|i| !same(*i)).unwrap() + 1); }
    }
    (x0 < x1).then(|| (x0, y0, x1 - x0, y1 - y0))
}

struct Video { w: IMFSinkWriter, v: u32, a: Option<u32>, size: (usize, usize), fps: u32, nv: Vec<u8> }
impl Video {
    unsafe fn new(path: &Path, size: (usize, usize), fps: u32, sound: bool) -> Result<Video> { Video::open(path, size, fps, sound, true).or_else(|_| Video::open(path, size, fps, sound, false)) }
    unsafe fn open(path: &Path, size: (usize, usize), fps: u32, sound: bool, hard: bool) -> Result<Video> {
        let mut at = None;
        MFCreateAttributes(&mut at, 2)?;
        let at = at.unwrap();
        at.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hard as u32)?;
        // Sem isto a escrita espera o codificador, e a gravacao perde o passo.
        at.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        let w = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &at)?;
        let two = |a: u64, b: u64| a << 32 | b;
        let video = |kind| -> Result<IMFMediaType> {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, kind)?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, two(size.0 as u64, size.1 as u64))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, two(fps as u64, 1))?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, two(1, 1))?;
            t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            Ok(t)
        };
        let out = video(&MFVideoFormat_H264)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, (size.0 as f64 * size.1 as f64 * fps as f64 * 0.12).clamp(1.5e6, 45e6) as u32)?;
        let v = w.AddStream(&out)?;
        let inp = video(&MFVideoFormat_NV12)?;
        inp.SetUINT32(&MF_MT_DEFAULT_STRIDE, size.0 as u32)?;
        w.SetInputMediaType(v, &inp, None)?;
        let audio = |kind, bytes| -> Result<IMFMediaType> {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            t.SetGUID(&MF_MT_SUBTYPE, kind)?;
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE as u32)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)?;
            Ok(t)
        };
        let a = if sound {
            let a = w.AddStream(&audio(&MFAudioFormat_AAC, 24000)?)?;
            let t = audio(&MFAudioFormat_PCM, RATE as u32 * 4)?;
            t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            w.SetInputMediaType(a, &t, None)?;
            Some(a)
        } else { None };
        w.BeginWriting()?;
        Ok(Video { w, v, a, size, fps, nv: vec![0; size.0 * size.1 * 3 / 2] })
    }
    unsafe fn put(&self, stream: u32, data: &[u8], at: i64, long: i64) -> Result<()> {
        let b = MFCreateMemoryBuffer(data.len() as u32)?;
        let mut p = std::ptr::null_mut();
        b.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        b.Unlock()?;
        b.SetCurrentLength(data.len() as u32)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&b)?;
        s.SetSampleTime(at)?;
        s.SetSampleDuration(long)?;
        self.w.WriteSample(stream, &s)
    }
    /// A imagem de numero `n`; `new`: ela mudou desde a ultima.
    unsafe fn frame(&mut self, px: &[u8], n: u64, new: bool) -> Result<()> {
        // O codificador ficou para tras: pula esta, para a memoria nao encher.
        let mut st = MF_SINK_WRITER_STATISTICS { cb: size_of::<MF_SINK_WRITER_STATISTICS>() as u32, ..Default::default() };
        let late = self.w.GetStatistics(self.v, &mut st).is_ok() && st.qwNumSamplesReceived.saturating_sub(st.qwNumSamplesEncoded) > 45;
        if new { nv12(px, self.size.0, self.size.1, &mut self.nv); }
        if late { return Ok(()); }
        let t = |n: u64| (n * 10_000_000 / self.fps as u64) as i64;
        self.put(self.v, &self.nv, t(n), t(n + 1) - t(n))
    }
}
/// O som do PC, em 16 bits, sempre no passo do relogio.
struct Ear { client: IAudioClient, cap: IAudioCaptureClient, done: u64 }
impl Ear {
    unsafe fn new() -> Result<Ear> {
        let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        let client = pulso::programs(&f).or_else(|_| pulso::device(&f))?;
        let cap = client.GetService()?;
        client.Start()?;
        Ok(Ear { client, cap, done: 0 })
    }
    /// O que tocou desde a ultima vez. `now`: quanto ja se passou da gravacao, em amostras.
    unsafe fn hear(&mut self, now: u64) -> Result<(u64, Vec<u8>)> {
        let mut v: Vec<i16> = Vec::new();
        while self.cap.GetNextPacketSize()? > 0 {
            let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
            self.cap.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() { v.resize(v.len() + n as usize * 2, 0); }
            else { v.extend(std::slice::from_raw_parts(p as *const f32, n as usize * 2).iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)); }
            self.cap.ReleaseBuffer(n)?;
        }
        let from = self.done;
        settle(&mut v, self.done, now);
        self.done += v.len() as u64 / 2;
        Ok((from, v.iter().flat_map(|s| s.to_le_bytes()).collect()))
    }
}
impl Drop for Ear { fn drop(&mut self) { unsafe { let _ = self.client.Stop(); } } }
/// Quando nada toca, o Windows nao manda nada: completa com silencio. Se sobrar demais, corta.
fn settle(v: &mut Vec<i16>, done: u64, now: u64) {
    let have = done + v.len() as u64 / 2;
    if have + RATE / 5 < now { let miss = (now - have - RATE / 10) as usize * 2; let old = std::mem::take(v); v.resize(miss, 0); v.extend(old); }
    else if have > now + RATE / 5 { v.truncate((now + RATE / 10).saturating_sub(done) as usize * 2); }
}

struct Gif { f: IWICImagingFactory, e: IWICBitmapEncoder, _s: IWICStream, size: (usize, usize), last: Vec<u8>, hold: Option<(Vec<u8>, (usize, usize, usize, usize), f32)>, spent: f32 }
#[repr(C)]
struct Bytes { vt: u16, pad: [u16; 3], n: u32, data: *const u8 }
impl Gif {
    unsafe fn new(path: &Path, size: (usize, usize)) -> Result<Gif> {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
        let s = f.CreateStream()?;
        s.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatGif, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let q = e.GetMetadataQueryWriter()?;
        // Repete sem parar.
        for (k, v) in [(w!("/appext/application"), &b"NETSCAPE2.0"[..]), (w!("/appext/data"), &[3, 1, 0, 0, 0][..])] {
            let b = Bytes { vt: 0x1011, pad: [0; 3], n: v.len() as u32, data: v.as_ptr() };
            q.SetMetadataByName(k, &b as *const Bytes as *const PROPVARIANT)?;
        }
        Ok(Gif { f, e, _s: s, size, last: Vec::new(), hold: None, spent: 0.0 })
    }
    /// So guarda o pedaco que mudou: o arquivo fica bem menor.
    unsafe fn frame(&mut self, px: Vec<u8>, at: f32) -> Result<()> {
        let r = if self.last.is_empty() { Some((0, 0, self.size.0, self.size.1)) } else { changed(&self.last, &px, self.size.0) };
        let Some(r) = r else { return Ok(()) };
        self.flush(at)?;
        let cut = (r.1..r.1 + r.3).flat_map(|y| px[(y * self.size.0 + r.0) * 4..(y * self.size.0 + r.0 + r.2) * 4].iter().copied()).collect();
        (self.hold, self.last) = (Some((cut, r, at)), px);
        Ok(())
    }
    unsafe fn flush(&mut self, now: f32) -> Result<()> {
        let Some((px, (x, y, w, h), _)) = self.hold.take() else { return Ok(()) };
        // O tempo do GIF anda em centesimos: a sobra passa para a proxima.
        let delay = ((now - self.spent) * 100.0).round().clamp(2.0, 65000.0) as u16;
        self.spent += delay as f32 / 100.0;
        let b = self.f.CreateBitmapFromMemory(w as u32, h as u32, &GUID_WICPixelFormat32bppBGR, w as u32 * 4, &px)?;
        let pal = self.f.CreatePalette()?;
        pal.InitializeFromBitmap(&b, 256, false)?;
        let c = self.f.CreateFormatConverter()?;
        c.Initialize(&b, &GUID_WICPixelFormat8bppIndexed, WICBitmapDitherTypeErrorDiffusion, &pal, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut fr, mut bag) = (None, None);
        self.e.CreateNewFrame(&mut fr, &mut bag)?;
        let fr: IWICBitmapFrameEncode = fr.unwrap();
        fr.Initialize(None)?;
        fr.SetSize(w as u32, h as u32)?;
        let mut kind = GUID_WICPixelFormat8bppIndexed;
        fr.SetPixelFormat(&mut kind)?;
        fr.SetPalette(&pal)?;
        let q = fr.GetMetadataQueryWriter()?;
        q.SetMetadataByName(w!("/grctlext/Delay"), &PROPVARIANT::from(delay))?;
        q.SetMetadataByName(w!("/grctlext/Disposal"), &PROPVARIANT::from(1u8))?;
        q.SetMetadataByName(w!("/imgdesc/Left"), &PROPVARIANT::from(x as u16))?;
        q.SetMetadataByName(w!("/imgdesc/Top"), &PROPVARIANT::from(y as u16))?;
        fr.WriteSource(&c, std::ptr::null())?;
        fr.Commit()
    }
}

enum To { Video(Video, Option<Ear>), Gif(Gif) }
/// Grava ate pedirem para parar. Devolve se e para guardar.
unsafe fn record(r: RECT, gif: bool, sound: bool, o: &Rec, path: &Path, link: &Link, bell: HANDLE) -> Result<bool> {
    let mut eye = Eye::new(r, o.cursor)?;
    let (w, h) = (eye.size.0 as usize, eye.size.1 as usize);
    let began = Instant::now();
    while !eye.look()? { if began.elapsed() > Duration::from_secs(4) { return Err(windows::core::Error::from(ERROR_TIMEOUT)); } std::thread::sleep(Duration::from_millis(5)); }
    let wide = (o.gif_wide as usize).clamp(120, 1920);
    let mut to = if gif { let s = shrink(&eye.px, w, h, wide); To::Gif(Gif::new(path, (s.1, s.2))?) } else {
        let ear = if sound { Ear::new().ok() } else { None };
        *link.mute.lock().unwrap() = sound && ear.is_none();
        To::Video(Video::new(path, (w, h), o.fps.clamp(10, 60) as u32, ear.is_some())?, ear)
    };
    let fps = if gif { o.gif.clamp(4, 25) as f32 } else { o.fps.clamp(10, 60) as f32 };
    // O que tocou enquanto tudo abria fica de fora.
    if let To::Video(_, Some(e)) = &mut to { let _ = e.hear(0); e.done = 0; }
    let start = Instant::now();
    let (mut n, mut new) = (0u64, true);
    loop {
        let t = start.elapsed().as_secs_f32();
        link.set(State::On(t));
        let ask = link.ask.load(Relaxed);
        if ask == DROP { return Ok(false); }
        if ask == STOP || WaitForSingleObject(bell, 0) == WAIT_OBJECT_0 || gif && t > GIF_MAX { break; }
        new |= eye.look()?;
        match &mut to {
            To::Video(v, ear) => {
                v.frame(&eye.px, n, new)?;
                if let (Some(e), Some(a)) = (ear, v.a) { let (from, b) = e.hear((t * RATE as f32) as u64)?; if !b.is_empty() { v.put(a, &b, (from * 10_000_000 / RATE) as i64, (b.len() as u64 / 4 * 10_000_000 / RATE) as i64)?; } }
            }
            To::Gif(g) => if new { g.frame(shrink(&eye.px, w, h, wide).0, t)?; },
        }
        new = false;
        // Se atrasou, pula para a imagem da hora: o video nunca fica mais lento que a realidade.
        n = (n + 1).max((start.elapsed().as_secs_f32() * fps) as u64);
        std::thread::sleep(Duration::from_secs_f32(n as f32 / fps).saturating_sub(start.elapsed()));
    }
    link.set(State::Saving);
    let end = start.elapsed().as_secs_f32();
    match to { To::Video(v, _) => v.w.Finalize()?, To::Gif(mut g) => { g.flush(end)?; g.e.Commit()?; } }
    Ok(true)
}

/// Onde a tirinha de controle fica, em pixels: embaixo da parte, em cima, ou dentro dela.
fn beside(r: RECT, screen: RECT, size: (i32, i32)) -> (i32, i32) {
    let x = ((r.left + r.right - size.0) / 2).clamp(screen.left + 8, (screen.right - size.0 - 8).max(screen.left + 8));
    let y = if r.bottom + 10 + size.1 <= screen.bottom { r.bottom + 10 } else if r.top - 10 - size.1 >= screen.top { r.top - 10 - size.1 } else { r.bottom - size.1 - 24 };
    (x, y)
}
/// `--gravar x y largura altura video|gif [som]`
pub fn run(p: &Paths, args: &[String]) -> Res<()> {
    let n: Vec<i32> = args.iter().take(4).filter_map(|a| a.parse().ok()).collect();
    let [x, y, w, h] = n[..] else { return Err(tr("Use --recortar gravar para escolher a parte").into()) };
    let (gif, sound) = (args.get(4).is_some_and(|a| a == "gif"), args.iter().any(|a| a == "som"));
    // O video pede medidas pares.
    let (w, h) = (w & !1, h & !1);
    if w < 64 || h < 64 { return Err(tr("A parte é pequena demais para gravar").into()); }
    let e = |e: windows::core::Error| e.message().trim().to_string();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _one = CreateMutexW(None, false, &motor::name(p, "Gravar")).map_err(e)?;
        if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        let bell = CreateEventW(None, true, false, &motor::name(p, "PararGravar")).map_err(e)?;
        let r = RECT { left: x, top: y, right: x + w, bottom: y + h };
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mon = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(mon, &mut i).ok().map_err(e)?;
        let m = i.rcMonitor;
        let r = RECT { left: r.left.max(m.left), top: r.top.max(m.top), right: r.right.min(m.right), bottom: r.bottom.min(m.bottom) };
        let r = RECT { right: r.left + ((r.right - r.left) & !1), bottom: r.top + ((r.bottom - r.top) & !1), ..r };
        if r.right - r.left < 64 || r.bottom - r.top < 64 { return Err(tr("A parte é pequena demais para gravar").into()); }
        let c = p.load_config().unwrap_or_default().desk;
        let dir = recorte::folder(&c.shots.folder);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = recorte::fresh(&dir, crate::dados::now(), "gravacao", if gif { "gif" } else { "mp4" });
        let link = Link { state: Arc::new(Mutex::new(State::Count(3))), ask: Default::default(), mute: Default::default() };
        let (l, bell, o) = (link.clone(), bell.0 as isize, c.rec.clone());
        let work = std::thread::spawn(move || {
            let bell = HANDLE(bell as _);
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            if let Err(x) = MFStartup(MF_VERSION, MFSTARTUP_FULL) { return l.set(State::Bad(e(x))); }
            // Tempo para a tela da captura sumir, e para a pessoa se ajeitar.
            for n in (1..=if o.count { 30 } else { 4 }).rev() { l.set(State::Count(if o.count { (n + 9) / 10 } else { 0 })); std::thread::sleep(Duration::from_millis(100)); if l.ask.load(Relaxed) != 0 || WaitForSingleObject(bell, 0) == WAIT_OBJECT_0 { return l.set(State::Gone); } }
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| record(r, gif, sound, &o, &file, &l, bell))).unwrap_or_else(|_| Err(windows::core::Error::from(E_FAIL)));
            // O arquivo e deste programa, criado agora: descartar e apagar so ele.
            if !matches!(end, Ok(true)) { let _ = std::fs::remove_file(&file); }
            l.set(match end { Ok(true) => State::Done(file), Ok(false) => State::Gone, Err(x) => State::Bad(with("Não consegui gravar: {}", &e(x))) });
        });
        let title = format!("Glass Total gravacao {}", std::process::id());
        let opt = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title(&title).with_decorations(false).with_resizable(false).with_always_on_top().with_taskbar(false).with_active(false).with_position([m.left as f32, m.top as f32]).with_inner_size([WIDE, 52.0]), ..Default::default() };
        let l = link.clone();
        let out = eframe::run_native(&title.clone(), crate::casa::window(opt), Box::new(move |cc| { crate::ui::look(&cc.egui_ctx); Ok(Box::new(Strip { link: l, title, hwnd: 0, edge: edge(r), area: r, screen: m, scale: crate::mesa::dpi(mon), ended: None, max: gif.then_some(GIF_MAX) })) })).map_err(|e| e.to_string());
        // A janela fechou com a gravacao em curso: guarda o que ja tem.
        if link.ask.load(Relaxed) == 0 { link.ask.store(STOP, Relaxed); }
        let _ = work.join();
        out
    }
}
const WIDE: f32 = 460.0;
/// Fora da gravacao; nos testes, da para pedir que apareca.
unsafe fn hide(h: HWND) { if std::env::var_os("GLASS_TOTAL_VISTO").is_none() { let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE); } }
/// Uma moldura vermelha em volta da parte, que nao pega o mouse nem sai na gravacao.
unsafe fn edge(r: RECT) -> isize {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { if m == WM_NCHITTEST { LRESULT(HTTRANSPARENT as isize) } else { DefWindowProcW(h, m, w, l) } }
    let Ok(me) = GetModuleHandleW(None) else { return 0 };
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me.into(), hbrBackground: CreateSolidBrush(COLORREF(0x483BFF)), lpszClassName: w!("GlassTotalMoldura"), ..Default::default() });
    let t = 3;
    let (w, h) = (r.right - r.left + t * 2, r.bottom - r.top + t * 2);
    let Ok(hwnd) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, w!("GlassTotalMoldura"), w!("Moldura da gravação"), WS_POPUP, r.left - t, r.top - t, w, h, None, None, me, None) else { return 0 };
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 235, LWA_ALPHA);
    let (all, hole) = (CreateRectRgn(0, 0, w, h), CreateRectRgn(t, t, w - t, h - t));
    CombineRgn(all, all, hole, RGN_DIFF);
    let _ = DeleteObject(hole);
    SetWindowRgn(hwnd, all, true);
    hide(hwnd);
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    hwnd.0 as isize
}
struct Strip { link: Link, title: String, hwnd: isize, edge: isize, area: RECT, screen: RECT, scale: f32, ended: Option<Instant>, max: Option<f32> }
impl Strip {
    fn setup(&mut self) {
        if self.hwnd != 0 { return; }
        unsafe {
            let Ok(h) = FindWindowW(None, &HSTRING::from(&self.title)) else { return };
            self.hwnd = h.0 as isize;
            hide(h);
            SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE) | (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize);
            let size = ((WIDE * self.scale) as i32, (52.0 * self.scale) as i32);
            let at = beside(self.area, self.screen, size);
            let _ = SetWindowPos(h, HWND_TOPMOST, at.0, at.1, size.0, size.1, SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }
}
impl eframe::App for Strip {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.setup();
        let state = self.link.state.lock().unwrap().clone();
        let over = matches!(state, State::Done(_) | State::Bad(_) | State::Gone);
        if over && self.edge != 0 { unsafe { let _ = DestroyWindow(HWND(self.edge as _)); } self.edge = 0; }
        let mut close = state == State::Gone;
        if over { let hover = ctx.input(|i| i.pointer.has_pointer()); let t = self.ended.get_or_insert(Instant::now()); if hover { *t = Instant::now(); } close |= t.elapsed() > Duration::from_secs(12); }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::from_rgb(24, 21, 34)).stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(40))).corner_radius(CornerRadius::ZERO).inner_margin(egui::Margin::symmetric(14, 0))).show(ctx, |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let say = |ui: &mut egui::Ui, t: &str| { ui.add(egui::Label::new(RichText::new(t).size(14.0)).truncate().selectable(false)); };
                match &state {
                    State::Count(n) => {
                        say(ui, &if *n > 0 { with("Começa em {}…", &n.to_string()) } else { tr("Começando…").to_string() });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.button(tr("Cancelar")).clicked() { self.link.ask.store(DROP, Relaxed); });
                    }
                    State::On(t) => {
                        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 6.0, Color32::from_rgb(255, 59, 72).gamma_multiply(if t.fract() < 0.6 { 1.0 } else { 0.35 }));
                        ui.label(RichText::new(crate::musica::clock(*t)).size(17.0).strong());
                        if let Some(m) = self.max { ui.weak(format!("/ {}", crate::musica::clock(m))); }
                        if *self.link.mute.lock().unwrap() { ui.weak(tr("sem som")); }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(tr("Descartar")).clicked() { self.link.ask.store(DROP, Relaxed); }
                            if ui.add(egui::Button::new(RichText::new(tr("Parar e salvar")).strong().color(Color32::WHITE)).fill(Color32::from_rgb(210, 40, 60))).clicked() { self.link.ask.store(STOP, Relaxed); }
                        });
                    }
                    State::Saving => { ui.spinner(); say(ui, tr("Salvando…")); }
                    State::Done(f) => {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("✖").clicked() { close = true; }
                            if ui.button(tr("Abrir a pasta")).clicked() { let _ = std::process::Command::new("explorer.exe").arg("/select,").arg(f).spawn(); close = true; }
                            if ui.add(egui::Button::new(RichText::new(tr("Abrir")).strong()).fill(Color32::from_rgb(104, 88, 236))).clicked() { crate::mesa::open(&f.to_string_lossy()); close = true; }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| say(ui, &with("Salvo: {}", &f.file_name().unwrap_or_default().to_string_lossy())));
                        });
                    }
                    State::Bad(e) => {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("✖").clicked() { close = true; }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| say(ui, e));
                        });
                    }
                    State::Gone => {}
                }
            });
        });
        if close { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Grava a tela de verdade por dois segundos: cargo test grava_mesmo -- --ignored --nocapture
    #[test]
    #[ignore]
    fn grava_mesmo() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            for (hard, sound) in [(false, false), (true, false), (false, true), (true, true)] {
                let f = std::env::temp_dir().join(format!("glass-total-grava-{}-{hard}-{sound}.mp4", std::process::id()));
                let t = Instant::now();
                let mut v = Video::open(&f, (640, 360), 30, sound, hard).unwrap();
                println!("{hard} {sound}: abriu {:?}", t.elapsed());
                let px = [40u8, 90, 200, 255].repeat(640 * 360);
                for n in 0..60u64 { v.frame(&px, n, true).unwrap(); if let Some(a) = v.a { v.put(a, &[0; 6400], (n * 1600 * 10_000_000 / RATE) as i64, 333_333).unwrap(); } }
                println!("  escreveu {:?}", t.elapsed());
                let (tx, rx) = std::sync::mpsc::channel();
                struct S(IMFSinkWriter); unsafe impl Send for S {}
                let w = S(v.w.clone());
                std::thread::spawn(move || { let w = w; let _ = tx.send(w.0.Finalize()); });
                println!("  fechou {:?} {:?} {:?} bytes", rx.recv_timeout(Duration::from_secs(8)), t.elapsed(), std::fs::metadata(&f).map(|m| m.len()));
                let _ = std::fs::remove_file(&f);
            }
        }
    }
    #[test]
    fn as_contas_da_imagem_e_do_som() {
        let px = |c: [u8; 4], n: usize| c.repeat(n);
        let mut o = vec![0; 16 * 16 * 3 / 2];
        for (c, want) in [([255, 255, 255, 255], [235, 128, 128]), ([0, 0, 0, 255], [16, 128, 128]), ([0, 0, 255, 255], [63, 102, 240])] {
            nv12(&px(c, 256), 16, 16, &mut o);
            for (a, b) in [(o[0], want[0]), (o[255], want[0]), (o[256], want[1]), (o[383], want[2])] { assert!(a.abs_diff(b) <= 2, "{c:?}: {a} {b}"); }
        }
        let (s, w, h) = shrink(&px([10, 20, 30, 255], 400 * 100), 400, 100, 200);
        assert_eq!((w, h, s.len(), &s[..4]), (200, 50, 200 * 50 * 4, &[10, 20, 30, 255][..]));
        let a = px([0; 4], 100);
        let mut b = a.clone();
        assert_eq!(changed(&a, &b, 10), None);
        for n in [23, 57] { b[n * 4] = 9; }
        assert_eq!(changed(&a, &b, 10), Some((3, 2, 5, 4)));
        // Um segundo de silencio: completa, e deixa uma folga.
        let mut v = vec![1; 200];
        settle(&mut v, 0, RATE);
        assert_eq!((v.len() as u64 / 2, v[0], *v.last().unwrap()), (RATE - RATE / 10, 0, 1));
        let mut v = vec![1; RATE as usize];
        settle(&mut v, 0, RATE / 4);
        assert_eq!(v.len() as u64 / 2, RATE / 4 + RATE / 10);
        let scr = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let r = |a, b, c, d| RECT { left: a, top: b, right: c, bottom: d };
        assert_eq!((beside(r(100, 100, 900, 500), scr, (400, 50)), beside(r(0, 0, 1920, 1080), scr, (400, 50)), beside(r(0, 600, 200, 1070), scr, (400, 50))), ((300, 510), (760, 1006), (8, 540)));
    }
}
