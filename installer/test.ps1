# Installs, starts, updates and removes Groschen the way it happens on a computer. Only for a computer that is thrown
# away afterwards: it uses the real places. Expects the two installers from `build.ps1 -Older` in -Folder.
param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference = "Stop"
$old = Join-Path $Folder "Groschen-Setup-0.0.1.exe"
$new = Get-ChildItem $Folder -Filter "Groschen-Setup-*.exe" | Where-Object Name -ne "Groschen-Setup-0.0.1.exe" | Select-Object -First 1
$version = $new.BaseName -replace '^Groschen-Setup-', ''
$dir = Join-Path $env:LOCALAPPDATA "Programs\Groschen"
$exe = Join-Path $dir "Groschen.exe"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Groschen"
$start = Join-Path ([Environment]::GetFolderPath("Programs")) "Groschen.lnk"
$desktop = Join-Path ([Environment]::GetFolderPath("Desktop")) "Groschen.lnk"
# also for the app the installer starts
$env:GROSCHEN_DEMO = "person"

$script:bad = 0
function Check([string]$What, $Good) {
    if ($Good) { Write-Host "ok    $What" } else { Write-Host "FEHLT $What"; $script:bad++ }
}
function Setup([string]$File, [string[]]$More) {
    $p = Start-Process $File -ArgumentList (@("/S") + $More) -PassThru
    if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "$File wird nicht fertig" }
    $p.ExitCode
}
function Running { Get-Process Groschen -ErrorAction SilentlyContinue | Where-Object Path -eq $exe }
function Wait-Window {
    for ($i = 0; $i -lt 150; $i++) {
        $p = Running | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
        if ($p) { return $p }
        Start-Sleep -Milliseconds 200
    }
}

Write-Host "Installieren"
Check "endet ohne Fehler" ((Setup $old @()) -eq 0)
Check "Programm ist da" (Test-Path $exe)
Check "startet im Stillen nichts" (-not (Running))
Check "Startmenü" (Test-Path $start)
Check "Desktop" (Test-Path $desktop)
Check "Version in den Einstellungen von Windows" ((Get-ItemProperty $entry).DisplayVersion -eq "0.0.1")
Check "Links mit groschen:" ((Get-ItemProperty "HKCU:\Software\Classes\groschen\shell\open\command").'(default)' -eq "`"$exe`" `"%1`"")

Write-Host "Starten"
Start-Process $exe
$app = Wait-Window
Check "Fenster geht auf" $app
Check "Titel" ($app.MainWindowTitle -eq "Groschen")

Write-Host "Aktualisieren, während die App nicht endet"
Check "gibt auf" ((Setup $new.FullName @("--updated")) -eq 2)
Check "App läuft weiter" (Running)
Check "alte Version bleibt" ((Get-ItemProperty $entry).DisplayVersion -eq "0.0.1")

Write-Host "Aktualisieren wie aus der App"
Remove-Item $desktop
$setup = Start-Process $new.FullName -ArgumentList "/S", "--updated", "--force-run" -PassThru
Start-Sleep 2
$app.CloseMainWindow() | Out-Null
Check "App endet" ($app.WaitForExit(10000))
Check "Installer endet" ($setup.WaitForExit(120000))
Check "ohne Fehler" ($setup.ExitCode -eq 0)
Check "neue Version" ((Get-ItemProperty $entry).DisplayVersion -eq $version)
$app = Wait-Window
Check "App ist wieder da" $app
Check "gelöschte Verknüpfung bleibt weg" (-not (Test-Path $desktop))

Write-Host "Entfernen"
$app.CloseMainWindow() | Out-Null
$app.WaitForExit(10000) | Out-Null
$data = Join-Path $env:LOCALAPPDATA "Groschen"
New-Item -ItemType Directory -Force $data | Out-Null
Set-Content (Join-Path $data "app.json") "{}"
# without _? it copies itself first and returns at once
$p = Start-Process (Join-Path $dir "Deinstallieren.exe") -ArgumentList "/S", "_?=$dir" -Wait -PassThru
Check "endet ohne Fehler" ($p.ExitCode -eq 0)
Check "Programm ist weg" (-not (Test-Path $exe))
Check "Verknüpfungen sind weg" (-not (Test-Path $start))
Check "Einträge sind weg" (-not (Test-Path $entry) -and -not (Test-Path "HKCU:\Software\Classes\groschen") -and -not (Test-Path "HKCU:\Software\Groschen"))
Check "Belege bleiben" (Test-Path (Join-Path $data "app.json"))
if ($script:bad) { throw "$($script:bad) Prüfungen nicht bestanden" }
