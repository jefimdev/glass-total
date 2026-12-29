//! O som que sai do PC vira movimento: um pulso dos graves e oito faixas. Nada e gravado nem sai daqui; so roda quando algo usa.
use std::{sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}, time::{Duration, Instant}};
use windows::{core::{implement, Error, Interface, Result, HRESULT, PROPVARIANT}, Win32::{Media::Audio::*, System::Com::*}};

static WANT: AtomicBool = AtomicBool::new(false);
static RUNS: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
static TICK: AtomicU32 = AtomicU32::new(0);
static DEMO: AtomicBool = AtomicBool::new(false);
static BANDS: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];
const HZ: [f32; 8] = [60.0, 120.0, 250.0, 500.0, 1000.0, 2200.0, 5000.0, 10000.0];

/// No painel nao ha escuta: a previa usa um movimento de exemplo.
pub fn demo() { DEMO.store(true, Relaxed); }
/// As faixas, do grave ao agudo, de 0 a 1.
pub fn bands() -> [f32; 8] {
    if DEMO.load(Relaxed) { let t = crate::dados::ticks(); return std::array::from_fn(|i| 0.5 + 0.4 * (t * (2.0 + i as f32 * 0.7) + i as f32).sin()); }
    std::array::from_fn(|i| f32::from_bits(BANDS[i].load(Relaxed)))
}
/// A batida, de 0 a 1.
pub fn beat() -> f32 { let b = bands(); b[0].max(b[1]) }
pub fn want(on: bool) {
    WANT.store(on, Relaxed);
    if on && !RUNS.swap(true, Relaxed) {
        std::thread::spawn(|| {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            while WANT.load(Relaxed) { let _ = unsafe { listen() }; quiet(); std::thread::sleep(Duration::from_millis(300)); }
            quiet();
            RUNS.store(false, Relaxed);
        });
    }
}
fn quiet() { for b in &BANDS { b.store(0, Relaxed); } }

/// Um filtro que deixa passar so uma faixa.
#[derive(Clone, Copy)]
struct Band { b: f32, a1: f32, a2: f32, x: [f32; 2], y: [f32; 2] }
impl Band {
    fn new(hz: f32, rate: f32) -> Band {
        let w = std::f32::consts::TAU * hz / rate;
        let al = w.sin() / 2.0;
        let a0 = 1.0 + al;
        Band { b: al / a0, a1: -2.0 * w.cos() / a0, a2: (1.0 - al) / a0, x: [0.0; 2], y: [0.0; 2] }
    }
    fn step(&mut self, v: f32) -> f32 {
        let y = self.b * (v - self.x[1]) - self.a1 * self.y[0] - self.a2 * self.y[1];
        (self.x, self.y) = ([v, self.x[0]], [if y.is_finite() { y } else { 0.0 }, self.y[0]]);
        y
    }
}
struct Meter { bands: [Band; 8], sum: [f32; 8], n: usize, top: [f32; 8], out: [f32; 8] }
impl Meter {
    fn new(rate: f32) -> Meter { Meter { bands: HZ.map(|h| Band::new(h.min(rate * 0.45), rate)), sum: [0.0; 8], n: 0, top: [0.02; 8], out: [0.0; 8] } }
    fn feed(&mut self, v: f32) { for (b, s) in self.bands.iter_mut().zip(&mut self.sum) { let y = b.step(v); *s += y * y; } self.n += 1; }
    /// Fecha um trecho: sobe na hora, desce aos poucos. O maximo recente vale 1: em algumas placas o som chega aqui ja abaixado pelo volume do Windows.
    fn close(&mut self) -> [f32; 8] {
        for i in 0..8 {
            let v = if self.n > 0 { (self.sum[i] / self.n as f32).sqrt() } else { 0.0 };
            self.top[i] = (self.top[i] * 0.9985).max(v).max(0.00005);
            let now = (v / self.top[i]).powf(1.4);
            self.out[i] = now.max(self.out[i] * 0.84);
            if self.out[i] < 0.01 { self.out[i] = 0.0; }
        }
        (self.sum, self.n) = ([0.0; 8], 0);
        self.out
    }
}
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(std::sync::mpsc::Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl { fn ActivateCompleted(&self, _: Option<&IActivateAudioInterfaceAsyncOperation>) -> Result<()> { let _ = self.0.send(()); Ok(()) } }
/// A soma do que os programas tocam, antes do aparelho: vale tambem com mesas virtuais, que devolvem silencio na escuta comum.
pub unsafe fn programs(f: &WAVEFORMATEX) -> Result<IAudioClient> {
    let mut a = AUDIOCLIENT_ACTIVATION_PARAMS { ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, ..Default::default() };
    a.Anonymous.ProcessLoopbackParams = AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: std::process::id(), ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE };
    // Um PROPVARIANT do tipo VT_BLOB (65), que aponta para `a`. Nao e solto: nao e dono do que aponta.
    #[repr(C)]
    struct Blob { vt: u16, pad: [u16; 3], size: u32, data: *const AUDIOCLIENT_ACTIVATION_PARAMS }
    let blob = Blob { vt: 65, pad: [0; 3], size: size_of_val(&a) as u32, data: &a };
    let (tx, rx) = std::sync::mpsc::channel();
    let done: IActivateAudioInterfaceCompletionHandler = Ready(tx).into();
    let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&blob as *const Blob as *const PROPVARIANT), &done)?;
    rx.recv_timeout(Duration::from_secs(3)).map_err(|_| Error::from(windows::Win32::Foundation::E_FAIL))?;
    let (mut hr, mut got) = (HRESULT(0), None);
    op.GetActivateResult(&mut hr, &mut got)?;
    hr.ok()?;
    let c: IAudioClient = got.ok_or(Error::from(windows::Win32::Foundation::E_FAIL))?.cast()?;
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, f, None)?;
    Ok(c)
}
/// A escuta comum, no aparelho em uso.
pub unsafe fn device(f: &WAVEFORMATEX) -> Result<IAudioClient> {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let c: IAudioClient = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, 2_000_000, 0, f, None)?;
    Ok(c)
}
unsafe fn listen() -> Result<()> {
    let (rate, ch) = (48000.0, 2usize);
    let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 384_000, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
    let (c, whole) = match programs(&f) { Ok(c) => (c, true), Err(_) => (device(&f)?, false) };
    let cap: IAudioCaptureClient = c.GetService()?;
    c.Start()?;
    let (mut m, look) = (Meter::new(rate), Instant::now());
    while WANT.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(16));
        while cap.GetNextPacketSize()? > 0 {
            let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
            #[cfg(test)]
            TICK.fetch_add(1, Relaxed);
            cap.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !p.is_null() {
                for s in std::slice::from_raw_parts(p as *const f32, n as usize * ch).chunks_exact(ch) { m.feed(s.iter().take(2).sum::<f32>() / ch.min(2) as f32); }
            }
            cap.ReleaseBuffer(n)?;
        }
        for (a, v) in BANDS.iter().zip(m.close()) { a.store(v.to_bits(), Relaxed); }
        // A escuta comum fica presa ao aparelho: recomeca de tempos em tempos, para o caso de ele ter mudado.
        if !whole && look.elapsed() > Duration::from_secs(20) { break; }
    }
    let _ = c.Stop();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Com algo tocando: cargo test ao_vivo -- --ignored --nocapture
    #[test]
    #[ignore]
    fn ao_vivo() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        WANT.store(true, Relaxed);
        std::thread::spawn(|| for _ in 0..12 { std::thread::sleep(Duration::from_millis(250)); println!("{:.2?}", bands()); if TICK.load(Relaxed) > 0 { print!("{} ", TICK.load(Relaxed)); } });
        std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(4)); WANT.store(false, Relaxed); });
        println!("{:?}", unsafe { listen() });
    }
    #[test]
    fn cada_som_na_sua_faixa() {
        for (i, hz) in HZ.into_iter().enumerate() {
            let mut m = Meter::new(48000.0);
            for n in 0..9600 { m.feed((n as f32 * hz * std::f32::consts::TAU / 48000.0).sin() * 0.5); }
            let e = m.sum;
            assert_eq!((0..8).max_by(|a, b| e[*a].total_cmp(&e[*b])), Some(i), "{hz} Hz: {e:?}");
        }
        let mut m = Meter::new(48000.0);
        for n in 0..2400 { m.feed((n as f32 * 60.0 * std::f32::consts::TAU / 48000.0).sin() * 0.3); }
        assert!(m.close()[0] > 0.9);
        for _ in 0..40 { m.close(); }
        assert_eq!(m.close(), [0.0; 8], "no silencio, para");
    }
}
