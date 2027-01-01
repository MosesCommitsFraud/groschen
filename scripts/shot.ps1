# Takes the picture of one window, also of one that lies behind others. Dot-sourced by screenshots.ps1 and by
# installer\test.ps1: [Shot]::Take(<window handle>, <file with its full path>) gives "<width>x<height>", and
# "<width>x<height> empty" for a window that has drawn nothing.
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
