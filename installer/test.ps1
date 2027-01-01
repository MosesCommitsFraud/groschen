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
trap { if ($script:step) { Write-Host "Broke off in '$script:step': $_" }; break }
function Step([string]$Name) { $script:step = $Name; Write-Host $Name }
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
    Write-Host "      the key did not arrive, once more with the window in front"
    [Keyboard]::Tap($Handle, $Key)
    Wait-For 10 $Then
}
function Picture([string]$Name, $Handle) {
    try {
        $size = [Shot]::Take($Handle, (Join-Path $Pictures "$Name.png"))
        Write-Host "      $Name.png $size"
        $size -notmatch "empty"
    } catch {
        Write-Host "      $Name.png is missing: $_"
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

Step "Install by hand, with the window"
$hand = Start-Process $new.FullName -PassThru
$null = $hand.Handle
$ui = Wait-Setup
Check "window opens" $ui
if ($ui) {
    $window = $ui.MainWindowHandle
    Start-Sleep 2
    Check "picture: ready" (Picture "installer-1-ready" $window)
    Check "Enter installs" (Press $window 0x0D { (Children) -or (Test-Path $exe) })
    Start-Sleep 1
    Picture "installer-2-installing" $window | Out-Null
    Check "installation finishes" (Wait-For 120 { (Installed) -eq $version -and -not (Children) })
    # the coins are still falling when the files are there, and then line up
    Start-Sleep 8
    Check "window stays open" (-not $ui.HasExited)
    Check "picture: done" (Picture "installer-3-done" $window)
    Check "starts nothing by itself" (-not (Running))
    Check "Enter opens the app" (Press $window 0x0D { $ui.HasExited -or (Running) })
    $app = Wait-Window
    Check "app runs from the installed folder, with a window" $app
    Check "window exits without an error" ($ui.WaitForExit(15000) -and $ui.ExitCode -eq 0)
    Check "installer exits without an error" ($hand.WaitForExit(15000) -and $hand.ExitCode -eq 0)
    Check "Start menu" (Test-Path $start)
    Check "Desktop" (Test-Path $desktop)
    Check "version in the Windows settings" ((Installed) -eq $version)
    Check "installed folder is noted" ((Get-ItemProperty "HKCU:\Software\Groschen" -ErrorAction SilentlyContinue).InstallLocation -eq $dir)
    Check "links with groschen:" ((Link) -eq "`"$exe`" `"%1`"")
} else {
    # then the plain page of the installer is at work, and removing is only clean once it is through
    Wait-For 90 { (Installed) -eq $version } | Out-Null
}
Clean
Check "removed again" (-not (Test-Path $dir) -and -not (Test-Path $entry) -and -not (Test-Path $start) -and -not (Test-Path $desktop))

Step "Install"
Check "exits without an error" ((Setup $old @()) -eq 0)
Check "program is there" (Test-Path $exe)
Check "starts nothing when silent" (-not (Running))
Check "Start menu" (Test-Path $start)
Check "Desktop" (Test-Path $desktop)
Check "version in the Windows settings" ((Installed) -eq "0.0.1")
Check "links with groschen:" ((Link) -eq "`"$exe`" `"%1`"")

Step "By hand over the old version, and cancel"
$hand = Start-Process $new.FullName -PassThru
$null = $hand.Handle
$ui = Wait-Setup
Check "window opens" $ui
if ($ui) {
    $window = $ui.MainWindowHandle
    Start-Sleep 2
    Check "picture: update" (Picture "installer-4-update" $window)
    Check "Escape closes the window" (Press $window 0x1B { $ui.HasExited })
    Check "installer exits without an error" ($hand.WaitForExit(15000) -and $hand.ExitCode -eq 0)
}
# what is still there would be in the way of the update below
Stop-Setup
Check "starts nothing" (-not (Running))
Check "old version stays" ((Installed) -eq "0.0.1")

Step "Install while another installation is at work"
$mutex = New-Object System.Threading.Mutex($true, "groschen-setup")
Check "gives up" ((Setup $new.FullName @("--updated")) -eq 3)
$mutex.Dispose()
Check "old version stays" ((Installed) -eq "0.0.1")

Step "Start"
Start-Process $exe
$app = Wait-Window
Check "window opens" $app
Check "title" ($app.MainWindowTitle -eq "Groschen")

Step "Update while the app does not exit"
Check "gives up" ((Setup $new.FullName @("--updated")) -eq 2)
Check "app keeps running" (Running)
Check "old version stays" ((Installed) -eq "0.0.1")

Step "Update as from the app"
Remove-Item $desktop
$setup = Start-Process $new.FullName -ArgumentList "/S", "--updated", "--force-run" -PassThru
Start-Sleep 2
$app.CloseMainWindow() | Out-Null
Check "app exits" ($app.WaitForExit(10000))
Check "installer exits" ($setup.WaitForExit(120000))
Check "without an error" ($setup.ExitCode -eq 0)
Check "new version" ((Installed) -eq $version)
$app = Wait-Window
Check "app is back" $app
Check "deleted shortcut stays gone" (-not (Test-Path $desktop))

Step "Uninstall"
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
$script:step = ""
if ($script:bad) { throw "$($script:bad) checks failed" }
