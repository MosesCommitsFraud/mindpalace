# Installer smoke test with a TEST identity (own GUID, AppUserModelID and shortcut name, temp install dir),
# so it never touches a real Mindpalace installation:
#   1. fake Electron 0.1.x layout in the temp dir (resources\app.asar, *.pak, locales\ ...),
#   2. silent install with --updated /S /D=<dir> (no --force-run: nothing is started),
#   3. checks: Electron files gone, Mindpalace.exe + uninstaller present, registry keys written,
#   4. silent uninstall, checks: files, keys and shortcuts gone.
# Needs installer\out\stage from build.ps1 (run it first, -SkipCargo is fine).
$ErrorActionPreference = "Stop"
$out = Join-Path $PSScriptRoot "out"
$stage = Join-Path $out "stage"
if (-not (Test-Path (Join-Path $stage "Mindpalace.exe"))) { throw "Erst installer\build.ps1 ausführen." }
$guid = "00000000-mind-test-0000-000000000000"
$name = "Mindpalace Installer Test"
$makensis = Get-ChildItem (Join-Path $env:LOCALAPPDATA "electron-builder\Cache\nsis") -Recurse -Filter makensis.exe | Where-Object { $_.DirectoryName -notmatch '\\Bin$' } | Select-Object -First 1 -ExpandProperty FullName
if (-not $makensis) { $makensis = (Get-Command makensis).Source }
$plugins = Get-ChildItem (Join-Path $env:LOCALAPPDATA "electron-builder\Cache\nsis") -Recurse -Filter WinShell.dll | Where-Object { $_.DirectoryName -match 'x86-unicode$' } | Select-Object -First 1 -ExpandProperty DirectoryName
if (-not $plugins) { $plugins = Join-Path $out "nsis-resources\plugins\x86-unicode" }
$setup = Join-Path $out "Mindpalace-Setup-test.exe"
$prev = $ErrorActionPreference; $ErrorActionPreference = "Continue"
& $makensis /V2 "/DVERSION=9.9.9-test" "/DVERSION_QUAD=9.9.9.0" "/DSTAGE_DIR=$stage" "/DOUT_FILE=$setup" "/DPLUGIN_DIR=$plugins" "/DICON=$(Join-Path (Split-Path $PSScriptRoot) 'build\icon.ico')" "/DAPP_GUID=$guid" "/DAPP_ID=app.mindpalace.installertest" "/DSHORTCUT_NAME=$name" (Join-Path $PSScriptRoot "mindpalace.nsi") 2>&1 | ForEach-Object { "$_" }
$ErrorActionPreference = $prev
if ($LASTEXITCODE -ne 0) { throw "makensis fehlgeschlagen" }

$dir = Join-Path $env:TEMP "mindpalace-installer-test"
if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
New-Item -ItemType Directory -Force (Join-Path $dir "resources"), (Join-Path $dir "locales") | Out-Null
Set-Content (Join-Path $dir "resources\app.asar") "fake"
Set-Content (Join-Path $dir "locales\de.pak") "fake"
Set-Content (Join-Path $dir "chrome_100_percent.pak") "fake"
Set-Content (Join-Path $dir "ffmpeg.dll") "fake"
Set-Content (Join-Path $dir "icudtl.dat") "fake"
Set-Content (Join-Path $dir "LICENSE.electron.txt") "fake"
Set-Content (Join-Path $dir "Mindpalace.exe") "fake electron"

$fail = @()
function Check($ok, $what) { if ($ok) { Write-Host "ok   $what" } else { Write-Host "FAIL $what"; $script:fail += $what } }

$p = Start-Process $setup -ArgumentList "--updated", "/S", "/D=$dir" -Wait -PassThru
Check ($p.ExitCode -eq 0) "Installer Exit-Code 0 ($($p.ExitCode))"
Check (-not (Test-Path (Join-Path $dir "resources"))) "Electron resources entfernt"
Check (-not (Test-Path (Join-Path $dir "locales"))) "Electron locales entfernt"
Check (-not (Test-Path (Join-Path $dir "chrome_100_percent.pak"))) "Electron .pak entfernt"
Check ((Get-Item (Join-Path $dir "Mindpalace.exe")).Length -gt 1MB) "Neue Mindpalace.exe installiert"
Check (Test-Path (Join-Path $dir "Uninstall Mindpalace.exe")) "Uninstaller vorhanden"
$u = Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$guid" -ErrorAction SilentlyContinue
Check ($u -and $u.DisplayVersion -eq "9.9.9-test" -and $u.QuietUninstallString -like "*Uninstall Mindpalace.exe*") "Uninstall-Schlüssel geschrieben"
$k = Get-ItemProperty "HKCU:\Software\$guid" -ErrorAction SilentlyContinue
Check ($k -and $k.InstallLocation -eq $dir -and $k.ShortcutName -eq $name) "Install-Schlüssel geschrieben"
$startLink = Join-Path ([Environment]::GetFolderPath("Programs")) "$name.lnk"
Check (Test-Path $startLink) "Startmenü-Verknüpfung angelegt"
$deskLink = Join-Path ([Environment]::GetFolderPath("Desktop")) "$name.lnk"
Check (-not (Test-Path $deskLink)) "Keine Desktop-Verknüpfung bei --updated"

# update over our own install: must simply overwrite
$p = Start-Process $setup -ArgumentList "--updated", "/S", "/D=$dir" -Wait -PassThru
Check ($p.ExitCode -eq 0) "Zweite Installation (Update) Exit-Code 0"

$p = Start-Process (Join-Path $dir "Uninstall Mindpalace.exe") -ArgumentList "/S", "_?=$dir" -Wait -PassThru
Check ($p.ExitCode -eq 0) "Uninstaller Exit-Code 0 ($($p.ExitCode))"
Check (-not (Test-Path (Join-Path $dir "Mindpalace.exe"))) "Mindpalace.exe entfernt"
Check (-not (Test-Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$guid")) "Uninstall-Schlüssel entfernt"
Check (-not (Test-Path "HKCU:\Software\$guid")) "Install-Schlüssel entfernt"
Check (-not (Test-Path $startLink)) "Startmenü-Verknüpfung entfernt"
Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
Remove-Item $setup -ErrorAction SilentlyContinue
if ($fail.Count) { throw "$($fail.Count) Prüfungen fehlgeschlagen" }
Write-Host "Alle Prüfungen bestanden."
