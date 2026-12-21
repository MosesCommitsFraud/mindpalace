# Pinned x64 Windows tools, staged privately next to Mindpalace.exe.
param([Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$cache = Join-Path $PSScriptRoot 'out\helper-cache'
New-Item -ItemType Directory -Force $cache, $Destination | Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Get-HelperArchive([string]$Name, [string]$Url, [string]$Hash) {
    $file = Join-Path $cache "$Name.zip"
    if (!(Test-Path -LiteralPath $file) -or (Get-FileHash -LiteralPath $file).Hash -ne $Hash) {
        Write-Host "Downloading $Name"
        Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $file
        if ((Get-FileHash -LiteralPath $file).Hash -ne $Hash) { throw "SHA256 mismatch: $Name" }
    }
    return $file
}
function Copy-Helper([string]$Name, [string]$Url, [string]$Hash, [string]$Entry) {
    $file = Get-HelperArchive $Name $Url $Hash
    $archive = [IO.Compression.ZipFile]::OpenRead($file)
    try {
        [IO.Compression.ZipFileExtensions]::ExtractToFile($archive.GetEntry($Entry), (Join-Path $Destination "$Name.exe"), $true)
        [IO.Compression.ZipFileExtensions]::ExtractToFile($archive.GetEntry('LICENSE'), (Join-Path $Destination "$Name-LICENSE.txt"), $true)
    } finally { $archive.Dispose() }
}

Copy-Helper gh 'https://github.com/cli/cli/releases/download/v2.108.0/gh_2.108.0_windows_amd64.zip' 'fbf16c540c4c167fd0b55da15e52cd62ee47a36bdb54e3092583699eff301ef7' 'bin/gh.exe'
Copy-Helper glab 'https://gitlab.com/api/v4/projects/gitlab-org%2Fcli/packages/generic/glab/1.140.0/glab_1.140.0_windows_amd64.zip' 'fbe54cfde07d8552f02b424412b91325442a3d95faa719227cd7012b626d8bf1' 'bin/glab.exe'
Copy-Helper gws 'https://github.com/googleworkspace/cli/releases/download/v0.22.5/google-workspace-cli-x86_64-pc-windows-msvc.zip' '407705d695dc83d48b1c5f50d71b5aa64095bf6f17d5b439b2e9a373bbe67ec2' 'gws.exe'
$graph = Get-HelperArchive graph 'https://cdn.powershellgallery.com/packages/microsoft.graph.authentication.2.42.0.nupkg' '25b730d422c9fd41e10543ed524794a16a501ad47d300dfbb8ea861c30f3b802'
$module = Join-Path $Destination 'Microsoft.Graph.Authentication'
Expand-Archive -LiteralPath $graph -DestinationPath $module -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Graph-LICENSE.txt') -Destination $module
$assets = Join-Path (Split-Path -Parent $PSScriptRoot) 'crates\app\assets'
Copy-Item -LiteralPath (Join-Path $assets 'file-icons-LICENSE.txt') -Destination $Destination
Copy-Item -LiteralPath (Join-Path $assets 'brand\vscode-icons-LICENSE.txt') -Destination $Destination
Copy-Item -LiteralPath (Join-Path $assets 'brand\SOURCES.md') -Destination $Destination
