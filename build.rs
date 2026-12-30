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
fn main() {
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
    // So o app: sem dizer que conhece o Windows 8 em diante, o Windows recusa a janela do fundo vivo (filha e em camadas).
    if env::var_os("CARGO_FEATURE_SOLO").is_some() { entry(&mut res, 24, 1, MANIFEST.as_bytes()); }
    let f = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icone.res");
    fs::write(&f, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", f.display());
}
