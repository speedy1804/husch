# Baut die Exe ohne Pfade des eigenen Rechners darin (Rust merkt sie sich sonst fuer Fehlermeldungen).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$flags = @("--remap-path-prefix=$HOME=~", "--remap-path-prefix=$root=husch") | ForEach-Object { "'$_'" }
Push-Location $root
try { cargo build --release --config "target.x86_64-pc-windows-msvc.rustflags=[$($flags -join ',')]" }
finally { Pop-Location }
exit $LASTEXITCODE
