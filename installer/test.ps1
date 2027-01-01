# Installs, starts, updates and removes Groschen the way it happens on a computer. Only for a computer that is thrown
# away afterwards: it uses the real places. Expects the two installers from `build.ps1 -Older` in -Folder.
# The new installer is also started the way a person does it, with its window, and a picture of each state of that
# window goes to -Pictures.
param([Parameter(Mandatory)][string]$Folder, [string]$Pictures = (Join-Path $PSScriptRoot "out\bilder"))
$ErrorActionPreference = "Stop"
. (Join-Path (Split-Path -Parent $PSScriptRoot) "scripts\shot.ps1")
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Keyboard {
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint message, UIntPtr w, UIntPtr l);
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint how);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    // like the messages of a real key: with its scan code, and the two highest bits for letting go
    public static void Post(IntPtr h, int key) {
        uint scan = MapVirtualKey((uint)key, 0) << 16;
        PostMessage(h, 0x0100, (UIntPtr)(uint)key, (UIntPtr)(1 | scan));
        PostMessage(h, 0x0101, (UIntPtr)(uint)key, (UIntPtr)(1 | scan | 0xC0000000));
    }
    public static void Tap(IntPtr h, int key) {
        if (GetForegroundWindow() != h) {
            // Windows lets a program bring a window to the front once Alt has been pressed
            keybd_event(0x12, 0, 0, UIntPtr.Zero);
            keybd_event(0x12, 0, 2, UIntPtr.Zero);
            SetForegroundWindow(h);
            System.Threading.Thread.Sleep(500);
        }
        keybd_event((byte)key, 0, 0, UIntPtr.Zero);
        keybd_event((byte)key, 0, 2, UIntPtr.Zero);
    }
}
"@
$old = Join-Path $Folder "Groschen-Setup-0.0.1.exe"
$new = Get-ChildItem $Folder -Filter "Groschen-Setup-*.exe" | Where-Object Name -ne "Groschen-Setup-0.0.1.exe" | Select-Object -First 1
$version = $new.BaseName -replace '^Groschen-Setup-', ''
$dir = Join-Path $env:LOCALAPPDATA "Programs\Groschen"
$exe = Join-Path $dir "Groschen.exe"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Groschen"
$start = Join-Path ([Environment]::GetFolderPath("Programs")) "Groschen.lnk"
$desktop = Join-Path ([Environment]::GetFolderPath("Desktop")) "Groschen.lnk"
New-Item -ItemType Directory -Force $Pictures | Out-Null
# .NET saves relative to another folder than the one PowerShell is in
$Pictures = (Resolve-Path $Pictures).Path
# also for the app the installer starts
$env:GROSCHEN_DEMO = "person"

$script:bad = 0
$script:step = ""
# whatever breaks in between says where
trap { if ($script:step) { Write-Host "Abgebrochen in '$script:step': $_" }; break }
function Step([string]$Name) { $script:step = $Name; Write-Host $Name }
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
function Installed { (Get-ItemProperty $entry -ErrorAction SilentlyContinue).DisplayVersion }
function Link { (Get-ItemProperty "HKCU:\Software\Classes\groschen\shell\open\command" -ErrorAction SilentlyContinue).'(default)' }

# The setup window is the app itself, which the installer started by hand runs from a temporary folder.
function Wait-Setup {
    for ($i = 0; $i -lt 300; $i++) {
        $p = Get-Process Groschen -ErrorAction SilentlyContinue | Where-Object { $_.Path -ne $exe -and $_.MainWindowTitle -eq "Groschen Setup" } | Select-Object -First 1
        # with a handle of our own, its exit code can still be read once it has ended
        if ($p) { $null = $p.Handle; return $p }
        Start-Sleep -Milliseconds 200
    }
}
# The installer that the window has started in silence, beside the one started here.
function Children { Get-Process $new.BaseName -ErrorAction SilentlyContinue | Where-Object Id -ne $hand.Id }
function Wait-For([int]$Seconds, [scriptblock]$Is) {
    for ($n = 0; $n -lt $Seconds * 5; $n++) {
        if (& $Is) { return $true }
        Start-Sleep -Milliseconds 200
    }
    $false
}
# First as a message to the window, which works behind other windows too, then as a real key.
function Press($Handle, [int]$Key, [scriptblock]$Then) {
    [Keyboard]::Post($Handle, $Key)
    if (Wait-For 5 $Then) { return $true }
    Write-Host "      die Taste kam nicht an, noch einmal mit dem Fenster vorn"
    [Keyboard]::Tap($Handle, $Key)
    Wait-For 10 $Then
}
function Picture([string]$Name, $Handle) {
    try {
        $size = [Shot]::Take($Handle, (Join-Path $Pictures "$Name.png"))
        Write-Host "      $Name.png $size"
        $size -notmatch "empty"
    } catch {
        Write-Host "      $Name.png fehlt: $_"
        $false
    }
}
function Stop-Setup {
    @(Get-Process $new.BaseName -ErrorAction SilentlyContinue) + @(Get-Process Groschen -ErrorAction SilentlyContinue | Where-Object Path -ne $exe) | ForEach-Object {
        try { $_.Kill(); $_.WaitForExit() } catch { }
    }
}
# Back to a computer without Groschen, whatever the steps before have left.
function Clean {
    Stop-Setup
    foreach ($p in @(Running)) {
        $p.CloseMainWindow() | Out-Null
        if (-not $p.WaitForExit(10000)) { $p.Kill(); $p.WaitForExit() }
    }
    $remove = Join-Path $dir "Deinstallieren.exe"
    # without _? it copies itself first and returns at once
    if (Test-Path $remove) { Start-Process $remove -ArgumentList "/S", "_?=$dir" -Wait }
    # started like this, it cannot delete itself
    Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
}

Step "Von Hand installieren, mit dem Fenster"
$hand = Start-Process $new.FullName -PassThru
$null = $hand.Handle
$ui = Wait-Setup
Check "Fenster geht auf" $ui
if ($ui) {
    $window = $ui.MainWindowHandle
    Start-Sleep 2
    Check "Bild: bereit" (Picture "installer-1-bereit" $window)
    Check "Enter installiert" (Press $window 0x0D { (Children) -or (Test-Path $exe) })
    Start-Sleep 1
    Picture "installer-2-laeuft" $window | Out-Null
    Check "Installation wird fertig" (Wait-For 120 { (Installed) -eq $version -and -not (Children) })
    Start-Sleep 2
    Check "Fenster bleibt offen" (-not $ui.HasExited)
    Check "Bild: fertig" (Picture "installer-3-fertig" $window)
    Check "startet von sich aus nichts" (-not (Running))
    Check "Enter öffnet die App" (Press $window 0x0D { $ui.HasExited -or (Running) })
    $app = Wait-Window
    Check "App läuft aus dem Ordner der Installation, mit Fenster" $app
    Check "Fenster endet ohne Fehler" ($ui.WaitForExit(15000) -and $ui.ExitCode -eq 0)
    Check "Installer endet ohne Fehler" ($hand.WaitForExit(15000) -and $hand.ExitCode -eq 0)
    Check "Startmenü" (Test-Path $start)
    Check "Desktop" (Test-Path $desktop)
    Check "Version in den Einstellungen von Windows" ((Installed) -eq $version)
    Check "Ordner der Installation ist vermerkt" ((Get-ItemProperty "HKCU:\Software\Groschen" -ErrorAction SilentlyContinue).InstallLocation -eq $dir)
    Check "Links mit groschen:" ((Link) -eq "`"$exe`" `"%1`"")
} else {
    # then the plain page of the installer is at work, and removing is only clean once it is through
    Wait-For 90 { (Installed) -eq $version } | Out-Null
}
Clean
Check "wieder entfernt" (-not (Test-Path $dir) -and -not (Test-Path $entry) -and -not (Test-Path $start) -and -not (Test-Path $desktop))

Step "Installieren"
Check "endet ohne Fehler" ((Setup $old @()) -eq 0)
Check "Programm ist da" (Test-Path $exe)
Check "startet im Stillen nichts" (-not (Running))
Check "Startmenü" (Test-Path $start)
Check "Desktop" (Test-Path $desktop)
Check "Version in den Einstellungen von Windows" ((Installed) -eq "0.0.1")
Check "Links mit groschen:" ((Link) -eq "`"$exe`" `"%1`"")

Step "Von Hand über die alte Version, und abbrechen"
$hand = Start-Process $new.FullName -PassThru
$null = $hand.Handle
$ui = Wait-Setup
Check "Fenster geht auf" $ui
if ($ui) {
    $window = $ui.MainWindowHandle
    Start-Sleep 2
    Check "Bild: aktualisieren" (Picture "installer-4-aktualisieren" $window)
    Check "eine zweite Installation daneben gibt auf" ((Setup $new.FullName @("--updated")) -eq 3)
    Check "Escape schließt das Fenster" (Press $window 0x1B { $ui.HasExited })
    Check "Installer endet ohne Fehler" ($hand.WaitForExit(15000) -and $hand.ExitCode -eq 0)
}
# what is still there would be in the way of the update below
Stop-Setup
Check "startet nichts" (-not (Running))
Check "alte Version bleibt" ((Installed) -eq "0.0.1")

Step "Starten"
Start-Process $exe
$app = Wait-Window
Check "Fenster geht auf" $app
Check "Titel" ($app.MainWindowTitle -eq "Groschen")

Step "Aktualisieren, während die App nicht endet"
Check "gibt auf" ((Setup $new.FullName @("--updated")) -eq 2)
Check "App läuft weiter" (Running)
Check "alte Version bleibt" ((Installed) -eq "0.0.1")

Step "Aktualisieren wie aus der App"
Remove-Item $desktop
$setup = Start-Process $new.FullName -ArgumentList "/S", "--updated", "--force-run" -PassThru
Start-Sleep 2
$app.CloseMainWindow() | Out-Null
Check "App endet" ($app.WaitForExit(10000))
Check "Installer endet" ($setup.WaitForExit(120000))
Check "ohne Fehler" ($setup.ExitCode -eq 0)
Check "neue Version" ((Installed) -eq $version)
$app = Wait-Window
Check "App ist wieder da" $app
Check "gelöschte Verknüpfung bleibt weg" (-not (Test-Path $desktop))

Step "Entfernen"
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
$script:step = ""
if ($script:bad) { throw "$($script:bad) Prüfungen nicht bestanden" }
