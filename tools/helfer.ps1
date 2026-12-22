<#
Installiert den kleinen Helfer, mit dem Husch auch Fenster von Programmen mit
Adminrechten zentrieren kann. Braucht einmalig Adminrechte.

Was sich aendert:
  1. C:\Program Files\Husch\husch-fenster.exe kommt dazu.
  2. Ein selbst erstelltes Zertifikat kommt zu den vertrauenswuerdigen
     Stammzertifikaten dieses PCs. Es gilt nur zum Unterschreiben von Programmen.
     Sein geheimer Schluessel wird nach dem Unterschreiben sofort geloescht.
Mit -Entfernen verschwindet beides wieder.
-Still wartet am Ende nicht auf Enter, so ruft das Setup es auf.
-Probe uebt ohne Adminrechte: eigener Ordner, eigener Zertifikatsspeicher, kein Vertrauen.
#>
param([string]$Exe, [string]$Sha256, [switch]$Entfernen, [switch]$Still, [string]$Probe)
$ErrorActionPreference = 'Stop'
$name = 'CN=Husch Fenster-Helfer (nur dieser PC)'
$ort = if ($Probe) { 'CurrentUser' } else { 'LocalMachine' }
$dir = if ($Probe) { $Probe } else { Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'Husch' }
$ziel = Join-Path $dir 'husch-fenster.exe'

function Remove-Trust {
    # Windows legt beim Erstellen von selbst eine Kopie (ohne Schluessel) unter "CA" ab.
    $orte = if ($Probe) { 'CA' } else { 'CA', 'Root' }
    $orte | ForEach-Object { Get-ChildItem "Cert:\$ort\$_" } | Where-Object { $_.Subject -eq $name -and $_.Issuer -eq $name } | Remove-Item
}

function Install-Helper {
    if (-not $Sha256) { $Sha256 = (Get-FileHash $Exe -Algorithm SHA256).Hash }
    if ((Get-FileHash $Exe -Algorithm SHA256).Hash -ne $Sha256) { throw 'Die Datei ist nicht die erwartete.' }
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item $Exe $ziel -Force
    # Noch einmal pruefen: ab hier liegt sie im geschuetzten Ordner.
    if ((Get-FileHash $ziel -Algorithm SHA256).Hash -ne $Sha256) { throw 'Die Kopie stimmt nicht.' }
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $name -CertStoreLocation "Cert:\$ort\My" `
        -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 -KeyExportPolicy NonExportable `
        -NotAfter (Get-Date).AddYears(20) -TextExtension '2.5.29.19={critical}{text}ca=false'
    $key = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($cert)
    # Windows legt jeden Schluessel als Datei ab. Daran laesst sich das Loeschen pruefen.
    $datei = $key.Key.UniqueName
    $crypto = Join-Path ([Environment]::GetFolderPath($(if ($Probe) { 'ApplicationData' } else { 'CommonApplicationData' }))) 'Microsoft\Crypto'
    $da = { [bool](Get-ChildItem $crypto -Recurse -Force -Filter $datei -ErrorAction Ignore) }
    $gefunden = & $da
    $key.Dispose()
    try { Set-AuthenticodeSignature $ziel -Certificate $cert -HashAlgorithm SHA256 | Out-Null }
    finally { Remove-Item "Cert:\$ort\My\$($cert.Thumbprint)" -DeleteKey }
    if (-not $gefunden -or (& $da)) { throw 'Das Loeschen des geheimen Schluessels liess sich nicht bestaetigen.' }
    'Geheimer Schluessel geloescht.'
    Remove-Trust
    if ($Probe) { "Unterschrift: $((Get-AuthenticodeSignature $ziel).SignerCertificate.Subject)"; return }
    $root = [Security.Cryptography.X509Certificates.X509Store]::new('Root', 'LocalMachine')
    $root.Open('ReadWrite')
    # Nur der oeffentliche Teil
    try { $root.Add([Security.Cryptography.X509Certificates.X509Certificate2]::new($cert.RawData)) } finally { $root.Close() }
    $s = Get-AuthenticodeSignature $ziel
    if ($s.Status -ne 'Valid') { throw "Unterschrift ungueltig: $($s.Status)" }
    "Installiert: $ziel"
    "Zertifikat: $($cert.Thumbprint)"
}

function Uninstall-Helper {
    if (Test-Path $ziel) { Remove-Item $ziel }
    if ((Test-Path $dir) -and -not (Get-ChildItem $dir -Force)) { Remove-Item $dir }
    Remove-Trust
    'Entfernt.'
}

try {
    if ($Entfernen) { Uninstall-Helper } else { Install-Helper }
} catch {
    "FEHLER: $_"
    if (-not $Entfernen) { 'Alles wird zurueckgenommen.'; Uninstall-Helper }
    $fehler = $true
}
if (-not $Probe -and -not $Still) { Read-Host 'Fertig. Enter schliesst dieses Fenster' | Out-Null }
exit [int][bool]$fehler
