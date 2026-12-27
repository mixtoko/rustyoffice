// What windows.ps1 needs of Win32: the windows of a program, the keyboard and the mouse as the
// system sends them (SendInput), and the screen.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public class Win {
    public IntPtr Handle; public uint Pid; public string Title; public string Class;
    public int Left, Top, Right, Bottom, Width, Height, Dpi;
}
public static class Native {
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] struct MONITORINFO { public int Size; public RECT Whole, Free; public int Flags; }
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int X, Y; public uint Data, Flags, Time; public IntPtr Extra; }
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort Vk, Scan; public uint Flags, Time; public IntPtr Extra; }
    [StructLayout(LayoutKind.Explicit)] struct Either { [FieldOffset(0)] public MOUSEINPUT Mouse; [FieldOffset(0)] public KEYBDINPUT Key; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint Type; public Either U; }
    // The public part of a DEVMODE for screens.
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct DEVMODE {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Device;
        public ushort Spec, Driver, Size, Extra; public uint Fields;
        public int X, Y; public uint Orientation, FixedOutput;
        public short Color, Duplex, YResolution, TTOption, Collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form;
        public ushort LogPixels; public uint Bits, Width, Height, Flags, Frequency, a, b, c, d, e, f, g, h;
    }
    delegate bool Each(IntPtr w, IntPtr p);
    [DllImport("user32")] static extern bool EnumWindows(Each f, IntPtr p);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr w, StringBuilder s, int n);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr w, StringBuilder s, int n);
    [DllImport("user32")] static extern bool GetClientRect(IntPtr w, out RECT r);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr w, out RECT r);
    [DllImport("user32")] static extern bool ClientToScreen(IntPtr w, ref POINT p);
    [DllImport("user32")] static extern int GetDpiForWindow(IntPtr w);
    [DllImport("user32")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32")] public static extern bool ShowWindow(IntPtr w, int how);
    [DllImport("user32")] public static extern bool IsIconic(IntPtr w);
    [DllImport("user32")] public static extern bool IsZoomed(IntPtr w);
    [DllImport("user32")] public static extern bool IsHungAppWindow(IntPtr w);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32")] static extern IntPtr SendMessageTimeoutW(IntPtr w, uint m, IntPtr wp, IntPtr lp, uint flags, uint ms, out IntPtr r);
    [DllImport("user32")] static extern bool PostMessageW(IntPtr w, uint m, IntPtr wp, IntPtr lp);
    [DllImport("user32")] static extern uint SendInput(uint n, INPUT[] v, int size);
    [DllImport("user32", SetLastError = true)] public static extern bool OpenClipboard(IntPtr w);
    [DllImport("user32")] public static extern bool CloseClipboard();
    [DllImport("user32")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32")] static extern bool IsWindow(IntPtr w);
    [DllImport("user32")] static extern IntPtr GetLastActivePopup(IntPtr w);
    [DllImport("user32")] static extern bool ShowWindowAsync(IntPtr w, int how);
    [DllImport("user32")] static extern int GetWindowLongW(IntPtr w, int which);
    [DllImport("user32")] static extern IntPtr GetAncestor(IntPtr w, uint which);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr LoadKeyboardLayoutW(string id, uint flags);
    [DllImport("user32")] static extern IntPtr GetKeyboardLayout(uint thread);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern short VkKeyScanExW(char c, IntPtr layout);
    [DllImport("user32")] static extern uint MapVirtualKeyExW(uint vk, uint kind, IntPtr layout);
    [DllImport("user32")] static extern IntPtr MonitorFromWindow(IntPtr w, uint or);
    [DllImport("user32")] static extern bool GetMonitorInfoW(IntPtr m, ref MONITORINFO i);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref DEVMODE m, uint flags);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string device, int which, ref DEVMODE m);
    [DllImport("user32")] static extern bool SystemParametersInfoW(uint what, int n, IntPtr p, uint flags);

    // Everything in real pixels. By thread: PowerShell can change of thread between commands.
    static void Aware() { SetThreadDpiAwarenessContext((IntPtr)(-4)); }

    public static Win[] Windows(uint[] pids) {
        Aware();
        var v = new List<Win>();
        EnumWindows((w, _) => {
            uint pid; GetWindowThreadProcessId(w, out pid);
            if (!IsWindowVisible(w) || pids.Length > 0 && Array.IndexOf(pids, pid) < 0) return true;
            var t = new StringBuilder(512); GetWindowTextW(w, t, 512);
            var c = new StringBuilder(256); GetClassNameW(w, c, 256);
            RECT r, i; GetWindowRect(w, out r); GetClientRect(w, out i);
            v.Add(new Win { Handle = w, Pid = pid, Title = t.ToString(), Class = c.ToString(), Left = r.L, Top = r.T, Right = r.R, Bottom = r.B, Width = i.R, Height = i.B, Dpi = GetDpiForWindow(w) });
            return true;
        }, IntPtr.Zero);
        return v.ToArray();
    }
    // Left, top, right and bottom of what the taskbar leaves free.
    public static int[] Free(IntPtr w) {
        Aware();
        var i = new MONITORINFO { Size = Marshal.SizeOf(typeof(MONITORINFO)) };
        GetMonitorInfoW(MonitorFromWindow(w, 2), ref i);
        return new[] { i.Free.L, i.Free.T, i.Free.R, i.Free.B };
    }
    public static int[] ClientOnScreen(IntPtr w) {
        Aware();
        RECT r; var p = new POINT(); GetClientRect(w, out r); ClientToScreen(w, ref p);
        return new[] { p.X, p.Y, r.R, r.B };
    }
    public static void Place(IntPtr w, int x, int y, int cx, int cy) { Aware(); SetWindowPos(w, IntPtr.Zero, x, y, cx, cy, 0x4); }
    // WM_GETICON: 0 small, 1 large.
    public static bool HasIcon(IntPtr w, int which) { IntPtr r; SendMessageTimeoutW(w, 0x7F, (IntPtr)which, IntPtr.Zero, 2, 5000, out r); return r != IntPtr.Zero; }
    // The session ends: every window of the program is asked and then told, also those that are not seen.
    // Without `really`, another program did not let it. Whether all of them agreed.
    public static bool EndSession(uint pid, bool really) {
        var all = new List<IntPtr>(); IntPtr r; bool agreed = true;
        EnumWindows((w, p) => { uint of; GetWindowThreadProcessId(w, out of); if (of == pid) all.Add(w); return true; }, IntPtr.Zero);
        foreach (var w in all) if (SendMessageTimeoutW(w, 0x11, IntPtr.Zero, IntPtr.Zero, 2, 5000, out r) != IntPtr.Zero) agreed &= r != IntPtr.Zero;
        foreach (var w in all) SendMessageTimeoutW(w, 0x16, (IntPtr)(really ? 1 : 0), IntPtr.Zero, 2, 30000, out r);
        return agreed;
    }
    // It answers its messages.
    public static bool Answers(IntPtr w) { IntPtr r; return SendMessageTimeoutW(w, 0, IntPtr.Zero, IntPtr.Zero, 2, 5000, out r) != IntPtr.Zero; }

    // The programs that may be typed in. The machine opens windows of its own over ours, with
    // questions that a key would answer.
    public static string[] Ours = new string[0];
    // The one of them that was last in front, or that has to be.
    public static IntPtr Last;
    static string Name(IntPtr w) {
        uint pid; GetWindowThreadProcessId(w, out pid);
        try { return System.Diagnostics.Process.GetProcessById((int)pid).ProcessName; }
        // It has just closed.
        catch (ArgumentException) { return ""; } catch (InvalidOperationException) { return ""; }
    }
    static string Class(IntPtr w) { var c = new StringBuilder(256); GetClassNameW(w, c, 256); return c.ToString(); }
    static bool IsOurs(IntPtr w) { string n = Name(w); return Array.Exists(Ours, x => string.Equals(x, n, StringComparison.OrdinalIgnoreCase)); }
    // Nobody: the desktop, the taskbar or nothing at all.
    static bool Nobody(IntPtr w) { return w == IntPtr.Zero || Array.IndexOf(new[] { "Progman", "WorkerW", "Shell_TrayWnd" }, Class(w)) >= 0; }
    // It has a button to minimise it. The Start menu and the like do not.
    public static bool Minimises(IntPtr w) { return (GetWindowLongW(w, -16) & 0x20000) != 0; }
    public static bool OursInFront() { return IsOurs(GetForegroundWindow()); }
    public static string Front() {
        IntPtr w = GetForegroundWindow();
        var t = new StringBuilder(256); GetWindowTextW(w, t, 256);
        return Nobody(w) ? "nobody" : Name(w) + " (" + t + ")";
    }

    // Who has been in front since Watch(), in order: a look every 10 ms.
    public class Turn { public IntPtr Handle; public string Name; public bool Ours, Nobody; }
    static List<Turn> turns; static Thread watcher; static volatile bool watching;
    public static void Watch() {
        Seen();
        turns = new List<Turn>(); watching = true;
        watcher = new Thread(() => {
            IntPtr last = IntPtr.Zero;
            while (watching) {
                IntPtr w = GetForegroundWindow();
                if (w != last && w != IntPtr.Zero) turns.Add(new Turn { Handle = w, Name = Front(), Ours = IsOurs(w), Nobody = Nobody(w) });
                last = w;
                Thread.Sleep(10);
            }
        }) { IsBackground = true };
        watcher.Start();
    }
    public static Turn[] Seen() {
        if (watcher == null) return new Turn[0];
        watching = false; watcher.Join(); watcher = null;
        return turns.ToArray();
    }

    // Ours has to be in front to be typed in. What the machine puts over it is minimised, a few
    // times at most, and told. If nobody took its place, that is a fault of ours, and not hidden.
    public static void Guard() {
        const int tries = 5;
        for (int n = 0; ; n++) {
            for (int i = 0; i < (n == 0 ? 60 : 20); i++) {
                if (OursInFront()) { Last = GetForegroundWindow(); return; }
                // Another program: no need to wait for it to go.
                if (n == 0 && i >= 6 && !Nobody(GetForegroundWindow())) break;
                Thread.Sleep(50);
            }
            IntPtr w = GetForegroundWindow();
            if (n == 0 && Nobody(w)) throw new Exception("nobody is in front, and our window should be");
            if (n == tries) throw new Exception("TAKEN: nothing is typed, in front there is still " + Front());
            Console.WriteLine("  moved aside (" + (n + 1) + " of " + tries + "): " + Front());
            if (!Nobody(w) && Minimises(w)) { ShowWindowAsync(w, 6); Thread.Sleep(400); }
            if (OursInFront() || !IsWindow(Last)) continue;
            // Its dialog, if it has one.
            IntPtr ours = GetLastActivePopup(Last);
            SetForegroundWindow(ours); Thread.Sleep(200);
            // Not over the Start menu: that goes with a click elsewhere.
            if (!OursInFront()) ClickTitle(ours);
        }
    }
    static void Send(params INPUT[] v) {
        uint n = SendInput((uint)v.Length, v, Marshal.SizeOf(typeof(INPUT)));
        if (n != v.Length) throw new Exception("SendInput: " + n + " of " + v.Length + ", error " + Marshal.GetLastWin32Error());
        Thread.Sleep(15);
    }
    static INPUT Key(ushort vk, bool up, IntPtr layout) {
        uint scan = MapVirtualKeyExW(vk, 4, layout);
        // Arrows, Insert, Delete, Home, End, pages, the Windows key, the right Alt and Control.
        bool extended = scan > 0xFF || vk >= 0x21 && vk <= 0x28 || vk == 0x2D || vk == 0x2E || vk == 0x5B || vk == 0xA5 || vk == 0xA3;
        var i = new INPUT { Type = 1 };
        i.U.Key = new KEYBDINPUT { Vk = vk, Scan = (ushort)(scan & 0xFF), Flags = (extended ? 1u : 0) | (up ? 2u : 0) };
        return i;
    }
    // Presses them in order and lets them go backwards.
    public static void Chord(ushort[] vks) {
        Guard();
        IntPtr l = Layout();
        foreach (var k in vks) Send(Key(k, false, l));
        for (int i = vks.Length - 1; i >= 0; i--) Send(Key(vks[i], true, l));
    }
    // One, held down: what it does comes before it is let go of. A keyboard repeats it, SendInput
    // does not: it is pressed again, which Windows tells as a repetition. Only while ours is in front.
    public static void Hold(ushort vk, int ms) {
        Guard();
        IntPtr l = Layout();
        Send(Key(vk, false, l));
        try {
            for (int t = 250; t < ms; t += 30) { Thread.Sleep(t == 250 ? 250 : 15); if (!OursInFront()) break; Send(Key(vk, false, l)); }
        } finally { Send(Key(vk, true, l)); }
    }
    static IntPtr Layout() { uint pid; return GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), out pid)); }
    // Each character with the keys it has in the layout of the window in front.
    public static void Type(string s) {
        IntPtr l = Layout();
        foreach (char c in s) {
            short k = VkKeyScanExW(c, l);
            if (k == -1) throw new Exception("no key for '" + c + "' in this layout");
            var v = new List<ushort>();
            int mods = k >> 8;
            // Control and Alt together are the right Alt.
            if ((mods & 6) == 6) v.Add(0xA5); else { if ((mods & 2) != 0) v.Add(0x11); if ((mods & 4) != 0) v.Add(0x12); }
            if ((mods & 1) != 0) v.Add(0x10);
            v.Add((ushort)(k & 0xFF));
            Chord(v.ToArray());
        }
    }
    // As the emoji panel and voice typing do: characters without a key.
    public static void Unicode(string s) {
        foreach (char c in s) foreach (uint up in new uint[] { 0, 2 }) {
            if (up == 0) Guard();
            var i = new INPUT { Type = 1 };
            i.U.Key = new KEYBDINPUT { Scan = c, Flags = 4 | up };
            Send(i);
        }
    }
    // With the left button held, in steps, as a hand does.
    public static void Drag(int x0, int y0, int x1, int y1) {
        Guard(); Aware(); SetCursorPos(x0, y0); Thread.Sleep(100);
        var i = new INPUT { Type = 0 }; i.U.Mouse = new MOUSEINPUT { Flags = 2 }; Send(i);
        for (int n = 1; n <= 20; n++) { SetCursorPos(x0 + (x1 - x0) * n / 20, y0 + (y1 - y0) * n / 20); Thread.Sleep(20); }
        i.U.Mouse = new MOUSEINPUT { Flags = 4 }; Send(i);
    }
    // Clicks on the title of a window that is not in front, only if nothing covers it there.
    public static bool ClickTitle(IntPtr w) {
        Aware();
        var p = new POINT(); ClientToScreen(w, ref p);
        p.X += 60; p.Y -= 12;
        if (GetAncestor(WindowFromPoint(p), 2) != w) return false;
        ClickAt(p.X, p.Y);
        return true;
    }
    public static void Click(int x, int y) { Guard(); Aware(); ClickAt(x, y); }
    static void ClickAt(int x, int y) {
        SetCursorPos(x, y); Thread.Sleep(60);
        foreach (uint f in new uint[] { 2, 4 }) { var i = new INPUT { Type = 0 }; i.U.Mouse = new MOUSEINPUT { Flags = f }; Send(i); }
    }
    // Changes the keyboard layout of a window, as the button of the taskbar does.
    public static void UseLayout(IntPtr w, string id) { PostMessageW(w, 0x50, IntPtr.Zero, LoadKeyboardLayoutW(id, 1)); }

    public static string Screen(int w, int h) {
        var m = new DEVMODE(); m.Size = (ushort)Marshal.SizeOf(typeof(DEVMODE));
        EnumDisplaySettingsW(null, -1, ref m);
        if (w > 0) { m.Width = (uint)w; m.Height = (uint)h; m.Fields = 0x80000 | 0x100000; int r = ChangeDisplaySettingsW(ref m, 0); if (r != 0) return "refused (" + r + ")"; }
        EnumDisplaySettingsW(null, -1, ref m);
        return m.Width + "x" + m.Height;
    }
    // Scale of the screen, in steps from the recommended one, as the Settings app sets it.
    public static bool Scale(int steps) { return SystemParametersInfoW(0x9F, steps, IntPtr.Zero, 1); }
}
