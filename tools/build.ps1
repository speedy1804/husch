# Baut die Exe ohne Pfade des eigenen Rechners darin (Rust merkt sie sich sonst fuer Fehlermeldungen).
# Erst den Fenster-Helfer, dann Husch mit dem Helfer darin. -Test: nichts am Windows aendern (Feature dry).
param([switch]$Test)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$flags = @("--remap-path-prefix=$HOME=~", "--remap-path-prefix=$root=husch") | ForEach-Object { "'$_'" }
$common = @('build', '--release', '--config', "target.x86_64-pc-windows-msvc.rustflags=[$($flags -join ',')]")
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
Push-Location $root
try {
    Remove-Item Env:HUSCH_HELPER -ErrorAction Ignore
    cargo @common --bin husch-fenster
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    $env:HUSCH_HELPER = Join-Path $target 'helfer.bin'
    Copy-Item (Join-Path $target 'release/husch-fenster.exe') $env:HUSCH_HELPER -Force
    $extra = if ($Test) { @('--features', 'dry') } else { @() }
    cargo @common --bin husch @extra
}
finally { Remove-Item Env:HUSCH_HELPER -ErrorAction Ignore; Pop-Location }
exit $LASTEXITCODE
