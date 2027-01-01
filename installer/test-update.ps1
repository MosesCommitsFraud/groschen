# What only works once a release is out: the app of the release before finds the new one on its own, loads it and is
# replaced by it. Only for a computer that is thrown away afterwards.
param([Parameter(Mandatory)][string]$Old, [Parameter(Mandatory)][string]$Version, [Parameter(Mandatory)][string]$Sha256)
$ErrorActionPreference = "Stop"
$exe = Join-Path $env:LOCALAPPDATA "Programs\Groschen\Groschen.exe"
$data = Join-Path $env:LOCALAPPDATA "Groschen"
$loaded = Join-Path $data "update\Groschen-Setup-$Version.exe"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Groschen"

function Setup([string]$File, [string[]]$More) {
    $p = Start-Process $File -ArgumentList (@("/S") + $More) -PassThru
    if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "$File wird nicht fertig" }
    if ($p.ExitCode -ne 0) { throw "$File endet mit $($p.ExitCode)" }
}
function Running { Get-Process Groschen -ErrorAction SilentlyContinue | Where-Object Path -eq $exe }
function Close-App {
    Running | ForEach-Object { $_.CloseMainWindow() | Out-Null; if (-not $_.WaitForExit(10000)) { throw "Die App endet nicht" } }
}

Setup $Old @()
$before = (Get-ItemProperty $entry).DisplayVersion
Write-Host "ok    $before ist installiert"
# GitHub may turn away the address many runners share, and the app asks only once after its start
for ($try = 1; $try -le 5 -and -not (Test-Path $loaded); $try++) {
    Start-Process $exe
    for ($i = 0; $i -lt 90 -and -not (Test-Path $loaded); $i++) {
        Start-Sleep 1
        if ($i -eq 5 -and -not (Running)) { throw "Die App läuft nicht" }
    }
    if (-not (Test-Path $loaded)) { Write-Host "Versuch $try ohne Update"; Close-App }
}
if (-not (Test-Path $loaded)) { throw "$before findet $Version nicht" }
Write-Host "ok    $before hat $Version geladen"
if ((Get-FileHash $loaded -Algorithm SHA256).Hash -ne $Sha256) { throw "Die Prüfsumme stimmt nicht" }
Write-Host "ok    Prüfsumme"
Close-App
Setup $loaded @("--updated")
if ((Get-ItemProperty $entry).DisplayVersion -ne $Version) { throw "$Version ist nicht installiert" }
Write-Host "ok    $Version ist installiert"
