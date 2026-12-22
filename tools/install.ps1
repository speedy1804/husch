# Kopiert die gebaute Exe in den festen Programmordner im Benutzerkonto und startet sie.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Husch'
$to = Join-Path $dir 'husch.exe'
Get-Process husch -ErrorAction Ignore | Where-Object Path -eq $to | ForEach-Object { $_.CloseMainWindow() | Out-Null; $_ | Stop-Process -Force -ErrorAction Ignore; $_.WaitForExit(3000) | Out-Null }
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item $Exe $to -Force
Start-Process $to -ArgumentList "--hidden"
