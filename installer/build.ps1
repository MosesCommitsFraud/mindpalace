# Builds the Windows installer for the Rust app and the update feed file next to it:
#   installer\out\Mindpalace-Setup-<version>.exe
#   installer\out\latest.yml   (electron-builder format: version, files[url, sha512, size], path, sha512, releaseDate)
#
# Usage (PowerShell, repo root):
#   .\installer\build.ps1                  # version from Cargo.toml
#   .\installer\build.ps1 -Version 0.2.0   # sets the workspace version in Cargo.toml first
#   .\installer\build.ps1 -SkipCargo       # reuse target\release\mindpalace.exe
#
# Needs NSIS 3 (makensis). Found via $env:NSIS_HOME, PATH, the default install dir or electron-builder's cache;
# otherwise install it with `winget install NSIS.NSIS` (or `choco install nsis`). The plugins INetC and WinShell
# come from electron-builder's nsis-resources (cache or a download from electron-builder-binaries).
param(
  [string]$Version = "",
  [switch]$SkipCargo
)
$ErrorActionPreference = "Stop"
# native tools write progress to stderr; Windows PowerShell 5.1 would turn that into terminating errors
function Invoke-Native([scriptblock]$Block) {
  $prev = $ErrorActionPreference
  $ErrorActionPreference = "Continue"
  try { & $Block 2>&1 | ForEach-Object { "$_" } } finally { $ErrorActionPreference = $prev }
}
$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $PSScriptRoot "out"
New-Item -ItemType Directory -Force $out | Out-Null

# ---- version -------------------------------------------------------------------------------------------------
$cargoToml = Join-Path $root "Cargo.toml"
if ($Version) {
  if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') { throw "'$Version' ist keine Version wie 1.2.3 oder 1.2.3-beta.1." }
  $text = Get-Content $cargoToml -Raw
  $text = [regex]::Replace($text, '(?m)(\[workspace\.package\][^\[]*?\nversion\s*=\s*")[^"]*(")', "`${1}$Version`${2}")
  [IO.File]::WriteAllText($cargoToml, $text)
} else {
  $m = [regex]::Match((Get-Content $cargoToml -Raw), '(?ms)\[workspace\.package\].*?\nversion\s*=\s*"([^"]+)"')
  $Version = $m.Groups[1].Value
}
$core = ($Version -split '-')[0]
$quad = "$core.0"
Write-Host "Version $Version"

# ---- app -----------------------------------------------------------------------------------------------------
if (-not $SkipCargo) {
  Push-Location $root
  Invoke-Native { cargo build --release -p mindpalace }
  if ($LASTEXITCODE -ne 0) { throw "cargo build fehlgeschlagen" }
  Pop-Location
}
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target" }
$release = Join-Path $targetDir "release"
$stage = Join-Path $out "stage"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item (Join-Path $release "mindpalace.exe") (Join-Path $stage "Mindpalace.exe")
# native libraries next to the exe (e.g. transcribe.cpp / ggml), if the build produced any
Get-ChildItem $release -Filter *.dll -File -ErrorAction SilentlyContinue | ForEach-Object { Copy-Item $_.FullName $stage }

& (Join-Path $PSScriptRoot "helpers.ps1") -Destination (Join-Path $stage "mindpalace-tools")

# ---- NSIS ----------------------------------------------------------------------------------------------------
function Find-Makensis {
  $cands = @()
  if ($env:NSIS_HOME) { $cands += Join-Path $env:NSIS_HOME "makensis.exe" }
  $cmd = Get-Command makensis -ErrorAction SilentlyContinue
  if ($cmd) { $cands += $cmd.Source }
  $cands += "${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:ProgramFiles\NSIS\makensis.exe"
  $eb = Join-Path $env:LOCALAPPDATA "electron-builder\Cache\nsis"
  if (Test-Path $eb) { $cands += Get-ChildItem $eb -Recurse -Filter makensis.exe -ErrorAction SilentlyContinue | Where-Object { $_.DirectoryName -notmatch '\\Bin$' } | ForEach-Object FullName }
  foreach ($c in $cands) { if ($c -and (Test-Path $c)) { return $c } }
  throw "makensis nicht gefunden. NSIS installieren: winget install NSIS.NSIS (oder choco install nsis), oder NSIS_HOME setzen."
}
function Find-Plugins {
  $eb = Join-Path $env:LOCALAPPDATA "electron-builder\Cache\nsis"
  if (Test-Path $eb) {
    $d = Get-ChildItem $eb -Recurse -Filter WinShell.dll -ErrorAction SilentlyContinue | Where-Object { $_.DirectoryName -match 'x86-unicode$' } | Select-Object -First 1
    if ($d) { return $d.DirectoryName }
  }
  $dir = Join-Path $out "nsis-resources"
  $plugins = Join-Path $dir "plugins\x86-unicode"
  if (-not (Test-Path (Join-Path $plugins "WinShell.dll"))) {
    $archive = Join-Path $out "nsis-resources-3.4.1.7z"
    Invoke-WebRequest "https://github.com/electron-userland/electron-builder-binaries/releases/download/nsis-resources-3.4.1/nsis-resources-3.4.1.7z" -OutFile $archive
    $7z = (Get-Command 7z -ErrorAction SilentlyContinue).Source
    if (-not $7z) { $7z = "$env:ProgramFiles\7-Zip\7z.exe" }
    Invoke-Native { & $7z x $archive "-o$dir" -y } | Out-Null
  }
  return $plugins
}
# The VC++ runtime DLLs the setup window needs on a Windows without the runtime (from Visual Studio's redist folder).
function Find-Crt {
  $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
  if (-not (Test-Path $vswhere)) { return $null }
  foreach ($vs in @(& $vswhere -products * -prerelease -property installationPath)) {
    $d = Get-ChildItem (Join-Path $vs "VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT") -Directory -ErrorAction SilentlyContinue |
      Where-Object { Test-Path (Join-Path $_.FullName "vcruntime140_1.dll") } | Sort-Object FullName | Select-Object -Last 1
    if ($d) { return $d.FullName }
  }
  return $null
}
$crt = Find-Crt
$crtArg = @()
if ($crt) { $crtArg = @("/DCRT_DIR=$crt") } else { Write-Warning "VC++-Runtime-DLLs nicht gefunden: ohne installierte Runtime zeigt das Setup nur die schlichte NSIS-Seite." }
$makensis = Find-Makensis
$plugins = Find-Plugins
$icon = Join-Path $root "build\icon.ico"
$setupName = "Mindpalace-Setup-$Version.exe"
$setup = Join-Path $out $setupName
Write-Host "makensis: $makensis"
Invoke-Native { & $makensis /V2 "/DVERSION=$Version" "/DVERSION_QUAD=$quad" "/DSTAGE_DIR=$stage" "/DOUT_FILE=$setup" "/DPLUGIN_DIR=$plugins" "/DICON=$icon" @crtArg (Join-Path $PSScriptRoot "mindpalace.nsi") }
if ($LASTEXITCODE -ne 0) { throw "makensis fehlgeschlagen" }

# ---- latest.yml ----------------------------------------------------------------------------------------------
$bytes = [IO.File]::ReadAllBytes($setup)
$sha = [Convert]::ToBase64String([Security.Cryptography.SHA512]::Create().ComputeHash($bytes))
$date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ss.fffZ")
$yml = "version: $Version`nfiles:`n  - url: $setupName`n    sha512: $sha`n    size: $($bytes.Length)`npath: $setupName`nsha512: $sha`nreleaseDate: '$date'`n"
[IO.File]::WriteAllText((Join-Path $out "latest.yml"), $yml)
Write-Host "Fertig: $setup ($($bytes.Length) Bytes)"
Write-Host $yml
