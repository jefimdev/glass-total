//! Grava o icone no exe: monta o arquivo de recursos (.res) direto, sem ferramenta de fora.
#[path = "src/icone.rs"]
mod icone;
use std::{env, fs, path::PathBuf};

fn entry(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for v in [0xFFFF, kind, 0xFFFF, id] { out.extend(v.to_le_bytes()); }
    out.extend([0u8; 4]);
    out.extend(0x1030u16.to_le_bytes());
    out.extend([0u8; 10]);
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}
/// Um tamanho do icone, em BGRA de baixo para cima, mais a mascara vazia que o formato pede.
fn image(n: u32) -> Vec<u8> {
    let (rgba, mask) = (icone::draw(n), n.div_ceil(32) * 4 * n);
    let mut v = Vec::new();
    for x in [40, n, n * 2, 1 | 32 << 16, 0, n * n * 4 + mask, 0, 0, 0, 0] { v.extend(x.to_le_bytes()); }
    for row in rgba.chunks((n * 4) as usize).rev() { for p in row.chunks(4) { v.extend([p[2], p[1], p[0], p[3]]); } }
    v.resize(v.len() + mask as usize, 0);
    v
}
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
<supportedOS Id="{4a2f28e3-53b9-4441-ba9c-d69d4a4a6e38}"/><supportedOS Id="{1f676c76-80e1-4239-95bb-83d0f6d0da78}"/><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
</application></compatibility>
</assembly>"#;
/// Os efeitos ja vao compilados no exe: compilar a cada abertura custava perto de 0,1 s por processo, e bem mais em um PC lento.
const SHADERS: [(&str, &str, &str); 8] = [("camada", "vs", "vs_4_0"), ("camada", "ps", "ps_4_0"), ("fundo", "vs", "vs_4_0"), ("fundo", "ps", "ps_4_0"), ("clipe", "ps", "ps_4_0"), ("palco", "ps_nome", "ps_4_0"), ("palco", "ps_capa", "ps_4_0"), ("palco", "ps_cola", "ps_4_0")];
/// O compilador que vem com o Windows, chamado direto.
fn shader(src: &str, entry: &str, target: &str) -> Result<Vec<u8>, String> {
    use std::ffi::{c_char, c_void, CString};
    type Any = *mut c_void;
    type Compile = unsafe extern "system" fn(*const u8, usize, *const c_char, Any, Any, *const c_char, *const c_char, u32, u32, *mut Any, *mut Any) -> i32;
    extern "system" { fn LoadLibraryA(n: *const c_char) -> Any; fn GetProcAddress(m: Any, n: *const c_char) -> Any; }
    // ID3DBlob: Release, GetBufferPointer e GetBufferSize sao a 3a, a 4a e a 5a funcao.
    unsafe fn take(b: Any) -> Vec<u8> {
        if b.is_null() { return Vec::new(); }
        let t = *(b as *const *const usize);
        let (free, at, len): (unsafe extern "system" fn(Any) -> u32, unsafe extern "system" fn(Any) -> *const u8, unsafe extern "system" fn(Any) -> usize) = (std::mem::transmute(*t.add(2)), std::mem::transmute(*t.add(3)), std::mem::transmute(*t.add(4)));
        let v = std::slice::from_raw_parts(at(b), len(b)).to_vec();
        free(b);
        v
    }
    unsafe {
        let m = LoadLibraryA(c"d3dcompiler_47.dll".as_ptr());
        let f = if m.is_null() { m } else { GetProcAddress(m, c"D3DCompile".as_ptr()) };
        if f.is_null() { return Err("d3dcompiler_47.dll ausente".into()); }
        let f: Compile = std::mem::transmute(f);
        let (e, t, no) = (CString::new(entry).unwrap(), CString::new(target).unwrap(), std::ptr::null_mut());
        let (mut code, mut log) = (no, no);
        let r = f(src.as_ptr(), src.len(), std::ptr::null(), no, no, e.as_ptr(), t.as_ptr(), 0, 0, &mut code, &mut log);
        let (code, log) = (take(code), take(log));
        if r < 0 { Err(String::from_utf8_lossy(&log).into_owned()) } else { Ok(code) }
    }
}
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for (file, entry, target) in SHADERS {
        let f = format!("src/{file}.hlsl");
        println!("cargo:rerun-if-changed={f}");
        let code = shader(&fs::read_to_string(&f).unwrap(), entry, target).unwrap_or_else(|e| panic!("{f}, {entry}: {e}"));
        fs::write(out.join(format!("{file}-{entry}.cso")), code).unwrap();
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icone.rs");
    const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut res = Vec::new();
    entry(&mut res, 0, 0, &[]);
    res[24..32].fill(0); // o primeiro registro e so a marca de 32 bits
    res[20..24].fill(0);
    let mut group: Vec<u8> = [0u16, 1, SIZES.len() as u16].iter().flat_map(|v| v.to_le_bytes()).collect();
    for (i, n) in SIZES.into_iter().enumerate() {
        let d = image(n);
        entry(&mut res, 3, i as u16 + 1, &d);
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]); // 256 vira 0, como o formato manda
        group.extend((d.len() as u32).to_le_bytes());
        group.extend((i as u16 + 1).to_le_bytes());
    }
    entry(&mut res, 14, 1, &group);
    // Sem dizer que conhece o Windows 8 em diante, o Windows recusa a janela do fundo vivo na area de trabalho do Explorer (filha e em camadas).
    // O mod tambem precisa: o WinRust pode deixar a area de trabalho com o Explorer.
    entry(&mut res, 24, 1, MANIFEST.as_bytes());
    let f = out.join("icone.res");
    fs::write(&f, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", f.display());
}
