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
    if ($Good) { Write-Host "ok    $What" } else { Write-Host "FAIL  $What"; $script:bad++ }
}
function Setup([string]$File, [string[]]$More) {
    $p = Start-Process $File -ArgumentList (@("/S") + $More) -PassThru
    if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "$File does not finish" }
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

Write-Host "Install"
Check "exits without an error" ((Setup $old @()) -eq 0)
Check "program is there" (Test-Path $exe)
Check "starts nothing when silent" (-not (Running))
Check "Start menu" (Test-Path $start)
Check "Desktop" (Test-Path $desktop)
Check "version in the Windows settings" ((Get-ItemProperty $entry).DisplayVersion -eq "0.0.1")
Check "links with groschen:" ((Get-ItemProperty "HKCU:\Software\Classes\groschen\shell\open\command").'(default)' -eq "`"$exe`" `"%1`"")

Write-Host "Start"
Start-Process $exe
$app = Wait-Window
Check "window opens" $app
Check "title" ($app.MainWindowTitle -eq "Groschen")

Write-Host "Update while the app does not exit"
Check "gives up" ((Setup $new.FullName @("--updated")) -eq 2)
Check "app keeps running" (Running)
Check "old version stays" ((Get-ItemProperty $entry).DisplayVersion -eq "0.0.1")

Write-Host "Update as from the app"
Remove-Item $desktop
$setup = Start-Process $new.FullName -ArgumentList "/S", "--updated", "--force-run" -PassThru
Start-Sleep 2
$app.CloseMainWindow() | Out-Null
Check "app exits" ($app.WaitForExit(10000))
Check "installer exits" ($setup.WaitForExit(120000))
Check "without an error" ($setup.ExitCode -eq 0)
Check "new version" ((Get-ItemProperty $entry).DisplayVersion -eq $version)
$app = Wait-Window
Check "app is back" $app
Check "deleted shortcut stays gone" (-not (Test-Path $desktop))

Write-Host "Uninstall"
$app.CloseMainWindow() | Out-Null
$app.WaitForExit(10000) | Out-Null
$data = Join-Path $env:LOCALAPPDATA "Groschen"
New-Item -ItemType Directory -Force $data | Out-Null
Set-Content (Join-Path $data "app.json") "{}"
# without _? it copies itself first and returns at once
$p = Start-Process (Join-Path $dir "Deinstallieren.exe") -ArgumentList "/S", "_?=$dir" -Wait -PassThru
Check "exits without an error" ($p.ExitCode -eq 0)
Check "program is gone" (-not (Test-Path $exe))
Check "shortcuts are gone" (-not (Test-Path $start))
Check "entries are gone" (-not (Test-Path $entry) -and -not (Test-Path "HKCU:\Software\Classes\groschen") -and -not (Test-Path "HKCU:\Software\Groschen"))
Check "receipts stay" (Test-Path (Join-Path $data "app.json"))
if ($script:bad) { throw "$($script:bad) checks failed" }
