//! O texto que esta em uma imagem, lido pelo proprio Windows, neste PC.
use crate::{apply::Res, idioma::tr};
use eframe::egui::{Color32, ColorImage};
use windows::{Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap}, Media::Ocr::OcrEngine, Storage::Streams::DataWriter, Win32::System::Com::*};

/// Aumenta `n` vezes: letras pequenas se leem melhor.
fn grow(i: &ColorImage, n: usize) -> ColorImage {
    let [w, h] = i.size;
    if n <= 1 { return i.clone(); }
    let at = |x: usize, y: usize| i.pixels[y.min(h - 1) * w + x.min(w - 1)];
    let mix = |a: u8, b: u8, t: f32| a as f32 + (b as f32 - a as f32) * t;
    let mut px = Vec::with_capacity(w * h * n * n);
    for y in 0..h * n { for x in 0..w * n {
        let (fx, fy) = ((x % n) as f32 / n as f32, (y % n) as f32 / n as f32);
        let (a, b, c, d) = (at(x / n, y / n), at(x / n + 1, y / n), at(x / n, y / n + 1), at(x / n + 1, y / n + 1));
        let f = |g: fn(&Color32) -> u8| { let (t, u) = (mix(g(&a), g(&b), fx), mix(g(&c), g(&d), fx)); (t + (u - t) * fy) as u8 };
        px.push(Color32::from_rgb(f(|c| c.r()), f(|c| c.g()), f(|c| c.b())));
    } }
    ColorImage { size: [w * n, h * n], pixels: px }
}
/// Demora um pouco: chame de outra linha.
pub fn read(i: &ColorImage) -> Res<String> {
    let bad = |e: windows::core::Error| e.message().trim().to_string();
    let go = || -> windows::core::Result<Option<String>> {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let e = OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| OcrEngine::TryCreateFromLanguage(&OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?));
        let Ok(e) = e else { return Ok(None) };
        let top = OcrEngine::MaxImageDimension()? as usize;
        let side = i.size[0].max(i.size[1]);
        let n = if side * 3 <= top && side < 700 { 3 } else if side * 2 <= top && side < 2000 { 2 } else { 1 };
        // Uma margem em volta: letras coladas na beirada se perdem.
        let g = grow(i, n);
        let (pad, edge) = (24usize, g.pixels[0]);
        let (w, h) = (g.size[0] + pad * 2, g.size[1] + pad * 2);
        let mut v = Vec::with_capacity(w * h * 4);
        for y in 0..h { for x in 0..w {
            let c = if x < pad || y < pad || x >= pad + g.size[0] || y >= pad + g.size[1] { edge } else { g.pixels[(y - pad) * g.size[0] + x - pad] };
            v.extend([c.b(), c.g(), c.r(), 255]);
        } }
        let d = DataWriter::new()?;
        d.WriteBytes(&v)?;
        let b = SoftwareBitmap::CreateCopyFromBuffer(&d.DetachBuffer()?, BitmapPixelFormat::Bgra8, w as i32, h as i32)?;
        let mut out: Vec<String> = Vec::new();
        for l in e.RecognizeAsync(&b)?.get()?.Lines()? { out.push(l.Text()?.to_string()); }
        Ok(Some(out.join("\r\n")))
    };
    if i.size[0] == 0 || i.size[1] == 0 { return Err(tr("Não achei texto aqui").into()); }
    match go().map_err(bad)? {
        None => Err(tr("O Windows não tem leitura de texto instalada para o seu idioma. Ela vem em Configurações > Hora e idioma > Idioma.").into()),
        Some(t) if t.trim().is_empty() => Err(tr("Não achei texto aqui").into()),
        Some(t) => Ok(t),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aumentar_mantem_as_cores() {
        let i = ColorImage { size: [2, 1], pixels: vec![Color32::from_rgb(0, 0, 0), Color32::from_rgb(200, 100, 50)] };
        let g = grow(&i, 2);
        assert_eq!((g.size, g.pixels[0], g.pixels[1], g.pixels[2]), ([4, 2], Color32::BLACK, Color32::from_rgb(100, 50, 25), Color32::from_rgb(200, 100, 50)));
        assert!(read(&ColorImage { size: [0, 0], pixels: vec![] }).is_err());
    }
}
