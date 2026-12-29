//! O widget de fotos: le uma pasta e troca de foto em outra linha, para uma imagem grande nao travar a tela.
use std::{collections::HashMap, path::PathBuf, sync::{atomic::{AtomicU64, Ordering::Relaxed}, Arc, Mutex}, time::{Duration, Instant}};
use windows::{core::{Result, HSTRING}, Win32::{Foundation::GENERIC_READ, Graphics::Imaging::*, System::Com::*}};

pub struct Pic { pub n: u64, pub w: u32, pub h: u32, pub bgra: Vec<u8> }
#[derive(Clone, PartialEq)]
pub struct Want { pub id: u32, pub folder: String, pub every: u32 }
struct Slot { want: Want, at: usize, next: Instant, pic: Option<Arc<Pic>>, empty: bool }
static SLOTS: Mutex<Option<HashMap<u32, Slot>>> = Mutex::new(None);
static VER: AtomicU64 = AtomicU64::new(0);
pub fn version() -> u64 { VER.load(Relaxed) }
const SIDE: f32 = 1000.0;

/// Os widgets de fotos que existem agora.
pub fn want(v: Vec<Want>) {
    let mut g = SLOTS.lock().unwrap();
    if v.is_empty() { if g.is_some() { *g = None; } return; }
    let start = g.is_none();
    let m = g.get_or_insert_with(HashMap::new);
    m.retain(|id, s| v.iter().any(|w| w.id == *id && w.folder == s.want.folder));
    for w in v { match m.get_mut(&w.id) { Some(s) => s.want = w, None => { let at = crate::dados::now(); m.insert(w.id, Slot { at: (at.day * 24 + at.h) as usize, want: w, next: Instant::now(), pic: None, empty: false }); } } }
    if start { std::thread::spawn(run); }
}
pub fn get(id: u32) -> (Option<Arc<Pic>>, bool) { SLOTS.lock().unwrap().as_ref().and_then(|m| m.get(&id)).map_or((None, false), |s| (s.pic.clone(), s.empty)) }
pub fn next(id: u32) { if let Some(s) = SLOTS.lock().unwrap().as_mut().and_then(|m| m.get_mut(&id)) { s.next = Instant::now(); } }

pub fn files(folder: &str) -> Vec<PathBuf> {
    let ok = |p: &PathBuf| p.extension().is_some_and(|e| ["jpg", "jpeg", "png", "bmp", "webp", "gif", "heic"].contains(&e.to_string_lossy().to_lowercase().as_str()));
    let mut v: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(ok).take(5000).collect();
    v.sort();
    v
}
fn run() {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let due = { let g = SLOTS.lock().unwrap(); let Some(m) = g.as_ref() else { return }; m.values().find(|s| Instant::now() >= s.next).map(|s| (s.want.clone(), s.at)) };
        let Some((w, at)) = due else { continue };
        let list = files(&w.folder);
        // Uma foto estragada nao para a fila: tenta as seguintes.
        let got = (0..list.len().min(8)).find_map(|n| { let i = (at + n) % list.len(); load(&list[i]).ok().map(|p| (i, p)) });
        let mut g = SLOTS.lock().unwrap();
        let Some(s) = g.as_mut().and_then(|m| m.get_mut(&w.id)).filter(|s| s.want.folder == w.folder) else { continue };
        s.next = Instant::now() + Duration::from_secs(if got.is_some() { w.every.clamp(5, 86400) as u64 } else { 20 });
        s.empty = got.is_none();
        if let Some((i, (w, h, bgra))) = got { s.at = i + 1; let n = VER.fetch_add(1, Relaxed) + 1; s.pic = Some(Arc::new(Pic { n, w, h, bgra })); } else { s.pic = None; VER.fetch_add(1, Relaxed); }
    }
}
/// A imagem reduzida, ja virada como a camera marcou.
fn load(path: &std::path::Path) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
        let pic = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let turn = || -> Option<u32> { let mut v = windows::core::PROPVARIANT::default(); pic.GetMetadataQueryReader().ok()?.GetMetadataByName(windows::core::w!("/app1/ifd/{ushort=274}"), &mut v).ok()?; u32::try_from(&v).ok() };
        let to = match turn() { Some(3) => WICBitmapTransformRotate180, Some(6) => WICBitmapTransformRotate90, Some(8) => WICBitmapTransformRotate270, _ => WICBitmapTransformRotate0 };
        let (mut w, mut h) = (0, 0);
        pic.GetSize(&mut w, &mut h)?;
        let k = (SIDE / w.max(h).max(1) as f32).min(1.0);
        let small = f.CreateBitmapScaler()?;
        small.Initialize(&pic, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), WICBitmapInterpolationModeFant)?;
        let out = f.CreateFormatConverter()?;
        out.Initialize(&small, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        // Girar pede acesso fora de ordem: passa por uma copia na memoria.
        let flat = f.CreateBitmapFromSource(&out, WICBitmapCacheOnLoad)?;
        let r = f.CreateBitmapFlipRotator()?;
        r.Initialize(&flat, to)?;
        r.GetSize(&mut w, &mut h)?;
        let mut v = vec![0u8; (w * h * 4) as usize];
        r.CopyPixels(std::ptr::null(), w * 4, &mut v)?;
        Ok((w, h, v))
    }
}
