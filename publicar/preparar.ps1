<#
Prepara uma versao para publicar: assina os dois programas e a lista de versoes, e confere tudo. Nao envia nada para a internet.

Uma vez so: criar a chave, com senha, fora do repositorio. O formato precisa ser o classico (-E); o app recusa o outro.
  rsign generate -E -p glass-total.pub -s glass-total.key
A segunda linha de glass-total.pub vai em KEY, em src/atualiza.rs. Quem tiver glass-total.key publica no lugar do dono:
guarde uma copia em lugar seguro. Sem ela, nenhuma versao nova sera aceita pelos programas ja instalados.

Uso, depois de publicar\compilar.ps1:
  .\publicar\preparar.ps1 -Chave D:\chave\glass-total.key -Publica D:\chave\glass-total.pub -Endereco https://github.com/jefimdev/pryssm-win/releases/download/v0.19.0 `
    -App target\release\glass-total-app.exe -Mod target\release\glass-total.exe -Saida pronto -Pt "O que mudou" -En "What changed"
#>
param(
  [Parameter(Mandatory)][string]$Chave, [Parameter(Mandatory)][string]$Publica, [Parameter(Mandatory)][string]$Endereco,
  [Parameter(Mandatory)][string]$App, [Parameter(Mandatory)][string]$Mod, [Parameter(Mandatory)][string]$Saida,
  [string]$Pt = '', [string]$En = '', [string]$Rsign = 'rsign', [switch]$SemSenha)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
$versao = [regex]::Match((Get-Content -Raw -Encoding UTF8 (Join-Path $raiz 'Cargo.toml')), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value
$nome = [regex]::Match((Get-Content -Raw -Encoding UTF8 (Join-Path $raiz 'src\casa.rs')), 'GLASS_TOTAL_NOME"\) \{ Some\(n\) => n, None => "([^"]+)"').Groups[1].Value
if (!$nome) { throw 'Nao achei o nome do programa em src\casa.rs.' }
if (!$versao) { throw 'Nao achei a versao em Cargo.toml.' }
if ($Endereco -notmatch '^https://[^/]+/.+') { throw 'O endereco precisa comecar com https://' }
if (Test-Path $Saida) { throw "A pasta $Saida ja existe: use uma nova." }
$null = New-Item -ItemType Directory $Saida
$Saida = (Resolve-Path $Saida).Path
$publicaTexto = (Get-Content $Publica)[1].Trim()
# O programa tem de levar a mesma chave: senao, esta seria a ultima versao que ele aceita.
$latin = [Text.Encoding]::GetEncoding(28591)
function Assina($arquivo) {
  $a = @('sign'); if ($SemSenha) { $a += '-W' }
  $a += @('-s', $Chave, '-x', "$arquivo.minisig", '-t', "$nome $versao", $arquivo)
  & $Rsign @a | Out-Host
  if ($LASTEXITCODE) { throw "Nao consegui assinar $arquivo." }
  & $Rsign verify -P $publicaTexto -x "$arquivo.minisig" $arquivo | Out-Host
  if ($LASTEXITCODE) { throw "A assinatura de $arquivo nao confere com a chave publica." }
}
$arquivos = [ordered]@{}
# O nome de dentro da lista (o que o programa procura, e nunca muda), o arquivo compilado e o nome para baixar.
foreach ($par in @(@('glass-total-app.exe', $App, 'pryssm-win-app.exe'), @('glass-total.exe', $Mod, 'pryssm-win-mod.exe'))) {
  $destino = Join-Path $Saida $par[2]
  Copy-Item $par[1] $destino
  $bytes = $latin.GetString([IO.File]::ReadAllBytes($destino))
  if (!$bytes.Contains($publicaTexto)) { throw "$($par[0]) foi compilado sem esta chave publica." }
  if (!$bytes.Contains($versao)) { throw "$($par[0]) nao parece ser a versao $versao." }
  # Os caminhos do PC em que foi compilado levariam o nome da conta do Windows para dentro de um arquivo publico.
  if ($bytes -match '(?i)[a-z]:[\\/]+Users[\\/]+(?!Public|Default)[^\\/\x00-\x1f"%<*]{2,40}[\\/]') { throw "$($par[0]) mostra uma pasta de usuario ($($Matches[0])). Compile com publicar\compilar.ps1." }
  Assina $destino
  $arquivos[$par[0]] = [ordered]@{ url = "$($Endereco.TrimEnd('/'))/$($par[2])"; size = (Get-Item $destino).Length; sig = [IO.File]::ReadAllText("$destino.minisig") }
  Remove-Item "$destino.minisig" # ja vai dentro da lista
}
$lista = Join-Path $Saida 'atualizacao.json'
$json = [ordered]@{ version = $versao; notes = [ordered]@{ pt = $Pt; en = $En }; files = $arquivos } | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText($lista, $json, (New-Object Text.UTF8Encoding $false))
Assina $lista
Write-Host "Pronto em ${Saida}: versao $versao. Envie primeiro os dois programas e, por ultimo, atualizacao.json e atualizacao.json.minisig."
