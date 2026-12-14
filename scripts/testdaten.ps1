# Creates the test data set fresh (target\testdaten) and starts the dev app with it. Your own data is not touched.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    $dir = cargo run -q -p mindpalace-core --example testdaten
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $env:MINDPALACE_USER_DATA = $dir
    cargo run -p mindpalace
} finally {
    $env:MINDPALACE_USER_DATA = $null
    Pop-Location
}
