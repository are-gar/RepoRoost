// Test helper for the Windows app (loaded by tools/win-test.ps1 with Add-Type).
//
// It never simulates mouse or keyboard input and never captures the screen: if another window is in
// front, such input and captures hit that window instead. It posts window messages to RepoRoost's
// own windows and captures them with PrintWindow, which works even when they are covered.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public static class Shot
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    delegate bool EnumProc(IntPtr h, IntPtr lp);

    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr value);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr lp);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr lp);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder sb, int n);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, StringBuilder l);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);

    const uint WM_GETTEXT = 0x000D, WM_GETTEXTLENGTH = 0x000E;
    const uint PW_RENDERFULLCONTENT = 2;

    /// Call once before measuring or capturing, so sizes are real pixels (the app is DPI-aware).
    public static void DpiAware() { SetProcessDpiAwarenessContext(new IntPtr(-4)); }

    static string ClassOf(IntPtr h) { var sb = new StringBuilder(256); GetClassName(h, sb, 256); return sb.ToString(); }

    /// Visible top-level windows of process `pid` with class `cls` ("" = any).
    public static IntPtr[] Windows(int pid, string cls)
    {
        var found = new List<IntPtr>();
        EnumWindows((h, lp) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid && IsWindowVisible(h) && (cls == "" || ClassOf(h) == cls)) found.Add(h);
            return true;
        }, IntPtr.Zero);
        return found.ToArray();
    }

    /// The main window (class GRT_MainWindow) of `pid`, or IntPtr.Zero.
    public static IntPtr MainWindow(int pid) { var w = Windows(pid, "GRT_MainWindow"); return w.Length > 0 ? w[0] : IntPtr.Zero; }

    /// The text of control `id` of window `h` (the status line is 112).
    public static string Text(IntPtr h, int id)
    {
        IntPtr c = id == 0 ? h : GetDlgItem(h, id);
        if (c == IntPtr.Zero) return "";
        int n = (int)SendMessage(c, WM_GETTEXTLENGTH, IntPtr.Zero, IntPtr.Zero);
        var sb = new StringBuilder(n + 2);
        SendMessage(c, WM_GETTEXT, new IntPtr(n + 1), sb);
        return sb.ToString();
    }

    /// Texts of every child control of `h` (for reading a dialog or message box).
    public static string[] ChildTexts(IntPtr h)
    {
        var list = new List<string>();
        EnumChildWindows(h, (c, lp) => { string t = Text(c, 0); if (t.Length > 0) list.Add(ClassOf(c) + ": " + t); return true; }, IntPtr.Zero);
        return list.ToArray();
    }

    public static void Post(IntPtr h, uint msg, long w, long l) { PostMessage(h, msg, new IntPtr(w), new IntPtr(l)); }

    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageW")] static extern IntPtr SendText(IntPtr h, uint msg, IntPtr w, string l);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }

    /// Set the text of control `id` of window `h` (WM_SETTEXT is marshalled between processes).
    public static void SetText(IntPtr h, int id, string text) { SendText(id == 0 ? h : GetDlgItem(h, id), 0x000C, IntPtr.Zero, text); }

    /// A child control's window handle.
    public static IntPtr Child(IntPtr h, int id) { return GetDlgItem(h, id); }

    /// Client point of window `h` in screen coordinates (for WM_CONTEXTMENU).
    public static long ScreenPoint(IntPtr h, int x, int y)
    {
        var p = new POINT { X = x, Y = y };
        ClientToScreen(h, ref p);
        uint lo = (uint)(p.X & 0xFFFF), hi = (uint)(p.Y & 0xFFFF); return (long)((hi << 16) | lo);
    }

    static Bitmap Grab(IntPtr h, out RECT r)
    {
        GetWindowRect(h, out r);
        int w = Math.Max(1, r.Right - r.Left), ht = Math.Max(1, r.Bottom - r.Top);
        var bmp = new Bitmap(w, ht, PixelFormat.Format24bppRgb); // PrintWindow leaves alpha at 0
        using (var g = Graphics.FromImage(bmp))
        {
            IntPtr hdc = g.GetHdc();
            PrintWindow(h, hdc, PW_RENDERFULLCONTENT);
            g.ReleaseHdc(hdc);
        }
        return bmp;
    }

    /// Capture window `main` of `pid` with its open popup menus (#32768) and dialogs pasted on top,
    /// scaled by `scale` (1/1.6 turns a 160% display into README size). Wait about 2.5 s after
    /// opening a menu, or it comes out blank.
    public static void Capture(IntPtr main, int pid, string path, double scale)
    {
        RECT mr;
        using (var bmp = Grab(main, out mr))
        using (var g = Graphics.FromImage(bmp))
        {
            var extra = new List<IntPtr>();
            extra.AddRange(Windows(pid, "GRT_Dialog"));
            extra.AddRange(Windows(pid, "#32770")); // message boxes
            extra.AddRange(Windows(pid, "#32768")); // menus, last = on top
            foreach (IntPtr h in extra)
            {
                RECT r; GetWindowRect(h, out r);
                if (r.Right - r.Left <= 0 || r.Bottom - r.Top <= 0 || r.Left < -10000) continue; // closed menus
                using (var part = Grab(h, out r)) g.DrawImage(part, r.Left - mr.Left, r.Top - mr.Top);
            }
            int w = Math.Max(1, (int)(bmp.Width * scale)), ht = Math.Max(1, (int)(bmp.Height * scale));
            using (var outBmp = new Bitmap(w, ht))
            using (var g2 = Graphics.FromImage(outBmp))
            {
                g2.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;
                g2.DrawImage(bmp, 0, 0, w, ht);
                outBmp.Save(path, ImageFormat.Png);
            }
        }
    }
}
