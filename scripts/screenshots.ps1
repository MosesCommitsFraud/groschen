# Starts the app with made-up receipts in different views and takes a picture of each window.
param([string]$App, [string]$Out = "bilder")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null

Add-Type -ReferencedAssemblies System.Drawing @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class Shot {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int what, out Rect r, int size);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    // 2 = also what the graphics card has drawn
    public static string Take(IntPtr h, string file) {
        SetProcessDPIAware();
        Rect r; GetWindowRect(h, out r);
        using (var b = new Bitmap(r.R - r.L, r.B - r.T)) {
            using (var g = Graphics.FromImage(b)) {
                var dc = g.GetHdc();
                bool ok = PrintWindow(h, dc, 2);
                g.ReleaseHdc(dc);
                if (!ok) throw new Exception("PrintWindow");
            }
            // without the invisible frame for resizing
            Rect v; DwmGetWindowAttribute(h, 9, out v, 16);
            using (var c = b.Clone(new Rectangle(v.L - r.L, v.T - r.T, v.R - v.L, v.B - v.T), b.PixelFormat)) c.Save(file, ImageFormat.Png);
            // a window that has drawn nothing is one single colour
            var first = b.GetPixel(b.Width / 2, 5);
            bool empty = true;
            for (int y = 10; y < b.Height && empty; y += 7)
                for (int x = 10; x < b.Width && empty; x += 7)
                    if (b.GetPixel(x, y) != first) empty = false;
            return b.Width + "x" + b.Height + (empty ? " empty" : "");
        }
    }
}
"@

$views = @(
    @("person-hell", "person", "light", "1440x900", "question"),
    @("person-dunkel", "person", "dark", "1440x900", "doubt"),
    @("admin-hell", "admin", "light", "1440x900", "foreign"),
    @("admin-dunkel", "admin", "dark", "1440x900", "question"),
    @("admin-liste", "admin", "light", "1440x900", "list"),
    @("neuer-beleg", "admin", "dark", "1440x900", "add"),
    @("nach-reise", "admin", "dark", "1200x800", "trip-list"),
    @("filter", "admin", "light", "1440x900", "filter"),
    @("mittel", "person", "light", "1000x760", "question"),
    @("laptop", "admin", "light", "1280x800", "question"),
    @("klein", "admin", "dark", "820x700", "doubt"),
    @("schmal-liste", "person", "light", "480x760", "list"),
    @("schmal-beleg", "person", "dark", "480x760", "doubt"),
    @("reise-hell", "admin", "light", "1440x900", "trip"),
    @("reise-dunkel", "person", "dark", "1200x800", "trip"),
    @("ablegen", "person", "light", "1440x900", "drop"),
    @("diktat", "person", "dark", "1200x800", "compose"),
    @("e-rechnung", "person", "light", "1440x900", "invoice"),
    @("ausfuellen", "person", "light", "1440x900", "fill"),
    @("auswahl", "admin", "light", "1440x900", "several"),
    @("zusammenstellen", "admin", "dark", "1440x900", "export"),
    @("personen", "admin", "light", "1200x800", "people"),
    @("listen", "admin", "dark", "1200x800", "lists"),
    @("einstellungen", "admin", "light", "1200x800", "settings"),
    @("leer", "person", "light", "1100x760", "empty"),
    @("verbinden", "person", "light", "1100x760", "connect"),
    @("warten", "person", "dark", "1100x760", "waiting")
)

$bad = 0
foreach ($v in $views) {
    $env:GROSCHEN_DEMO = $v[1]; $env:GROSCHEN_THEME = $v[2]; $env:GROSCHEN_SIZE = $v[3]; $env:GROSCHEN_VIEW = $v[4]
    $log = Join-Path $Out "$($v[0]).log"
    $p = Start-Process -FilePath $App -PassThru -RedirectStandardError $log
    for ($i = 0; $i -lt 150; $i++) {
        Start-Sleep -Milliseconds 200
        $p.Refresh()
        if ($p.HasExited -or $p.MainWindowHandle -ne 0) { break }
    }
    if ($p.HasExited -or $p.MainWindowHandle -eq 0) {
        Write-Host "$($v[0]): no window"; Get-Content $log | Write-Host; $bad++
        if (-not $p.HasExited) { $p.Kill() }
        continue
    }
    Start-Sleep -Milliseconds 2500
    $size = [Shot]::Take($p.MainWindowHandle, (Join-Path (Resolve-Path $Out) "$($v[0]).png"))
    Write-Host "$($v[0]): $size"
    if ($size -match "empty") { $bad++; Get-Content $log | Write-Host }
    $p.Kill(); $p.WaitForExit()
    if ((Get-Item $log).Length -eq 0) { Remove-Item $log }
}
if ($bad) { throw "$bad views without a picture" }
