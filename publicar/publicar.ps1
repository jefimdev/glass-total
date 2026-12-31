<#
Assina os programas ja testados e publica a versao no GitHub. Quem roda e o dono: ele digita a senha da chave e confirma no fim.
Os SHA-256 garantem que so sai o que foi testado. O gh cria a versao como rascunho e so a mostra depois de enviar tudo.
#>
param(
  [Parameter(Mandatory)][string]$Chave, [Parameter(Mandatory)][string]$Publica, [Parameter(Mandatory)][string]$App, [Parameter(Mandatory)][string]$Mod,
  [Parameter(Mandatory)][string]$HashApp, [Parameter(Mandatory)][string]$HashMod, [Parameter(Mandatory)][string]$Commit, [Parameter(Mandatory)][string]$Saida,
  [string]$Repo = 'jefimdev/pryssm-win', [string]$Rsign = 'rsign', [string]$Gh = 'gh', [switch]$SemSenha)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
$versao = [regex]::Match((Get-Content -Raw -Encoding UTF8 (Join-Path $raiz 'Cargo.toml')), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value
$nome = [regex]::Match((Get-Content -Raw -Encoding UTF8 (Join-Path $raiz 'src\casa.rs')), 'GLASS_TOTAL_NOME"\) \{ Some\(n\) => n, None => "([^"]+)"').Groups[1].Value
if (!$nome) { throw 'Nao achei o nome do programa em src\casa.rs.' }
$marca = "v$versao"
foreach ($par in @(@($App, $HashApp), @($Mod, $HashMod))) {
  if ((Get-FileHash $par[0] -Algorithm SHA256).Hash -ne $par[1]) { throw "$($par[0]) nao e o programa que foi testado." }
}
$ha = & $Gh release list --repo $Repo --limit 100 --json tagName --jq '.[].tagName'
if ($LASTEXITCODE) { throw 'O GitHub nao respondeu, ou o gh nao esta conectado.' }
if ($ha -contains $marca) { throw "A versao $marca ja existe em $Repo." }
$notas = Join-Path $PSScriptRoot 'notas'
$pt = [IO.File]::ReadAllText((Join-Path $notas 'pt.txt')).Trim()
$en = [IO.File]::ReadAllText((Join-Path $notas 'en.txt')).Trim()
Write-Host 'Digite a senha da chave quando ela for pedida. Sao tres vezes: uma para cada arquivo. Nada aparece enquanto voce digita.'
$mais = @{}; if ($SemSenha) { $mais.SemSenha = $true }
& (Join-Path $PSScriptRoot 'preparar.ps1') -Chave $Chave -Publica $Publica -Endereco "https://github.com/$Repo/releases/download/$marca" -App $App -Mod $Mod -Saida $Saida -Pt $pt -En $en -Rsign $Rsign @mais
Write-Host "`nVai ficar publico em https://github.com/$Repo/releases : $nome $versao (app e mod).`nDepois disso, qualquer pessoa pode baixar, e copias baixadas nao voltam."
if ((Read-Host 'Para publicar, digite PUBLICAR. Qualquer outra coisa cancela') -cne 'PUBLICAR') { Write-Host 'Cancelado. Nada foi publicado.'; exit 2 }
$arquivos = 'pryssm-win-app.exe', 'pryssm-win-mod.exe', 'atualizacao.json', 'atualizacao.json.minisig' | ForEach-Object { Join-Path $Saida $_ }
& $Gh release create $marca @arquivos --repo $Repo --target $Commit --title "$nome $versao" --notes-file (Join-Path $notas 'pagina.md') --latest
if ($LASTEXITCODE) { throw "A publicacao falhou. Veja https://github.com/$Repo/releases antes de tentar de novo." }
Write-Host "Publicado: https://github.com/$Repo/releases/tag/$marca"
