<#
Compila o app e o mod para publicar, sem os caminhos deste PC (e o nome da conta do Windows) dentro dos programas.
Uso: .\publicar\compilar.ps1   Os programas ficam em target\release (ou em CARGO_TARGET_DIR).
#>
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$rustup = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $HOME '.rustup' }
# Em um arquivo, e nao em RUSTFLAGS: a variavel desligaria o crt-static de .cargo\config.toml.
$flags = foreach ($par in @(@($HOME, 'pc'), @($rustup, 'rustup'), @($cargo, 'cargo'), @($raiz, 'glass-total'))) { "'--remap-path-prefix=$($par[0])=$($par[1])'" }
$extra = Join-Path ([IO.Path]::GetTempPath()) "glass-total-publicar-$PID.toml"
[IO.File]::WriteAllText($extra, "[target.x86_64-pc-windows-msvc]`nrustflags = [$($flags -join ', ')]`n", (New-Object Text.UTF8Encoding $false))
Push-Location $raiz
try {
  cargo build --release --locked --config $extra --features solo --bin glass-total-app
  if ($LASTEXITCODE) { throw 'O app nao compilou.' }
  cargo build --release --locked --config $extra --bin glass-total
  if ($LASTEXITCODE) { throw 'O mod nao compilou.' }
} finally { Pop-Location; Remove-Item $extra }
