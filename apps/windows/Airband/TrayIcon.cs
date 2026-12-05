// The window closed is the app put away, as on the Mac: it goes on, so agents that start waiting on him still bring
// a notification, and its icon in the notification area brings the window back (the Mac's Dock does this there).
// Quit, in that icon's menu, ends it. The icon is the system's own (Shell_NotifyIcon), on the window's own handle.
using System.Runtime.InteropServices;
using Microsoft.UI.Windowing;

namespace Airband;

sealed class TrayIcon : IDisposable
{
    const int CallbackMessage = 0x8000 + 1; // WM_APP + 1
    const int WM_LBUTTONUP = 0x0202, WM_RBUTTONUP = 0x0205, WM_CONTEXTMENU = 0x007B, WM_COMMAND = 0x0111;
    const int NIM_ADD = 0, NIM_MODIFY = 1, NIM_DELETE = 2, NIM_SETVERSION = 4;
    const int NIF_MESSAGE = 1, NIF_ICON = 2, NIF_TIP = 4, NIF_SHOWTIP = 0x80;
    const int ShowItem = 1, QuitItem = 2;

    readonly IntPtr window;
    readonly Action show;
    readonly Action quit;
    readonly SubclassProc proc;
    readonly IntPtr icon;
    bool added;

    public TrayIcon(IntPtr window, string iconPath, Action show, Action quit)
    {
        this.window = window;
        this.show = show;
        this.quit = quit;
        icon = LoadImage(IntPtr.Zero, iconPath, 1 /* IMAGE_ICON */, GetSystemMetrics(49), GetSystemMetrics(50), 0x10 /* LR_LOADFROMFILE */);
        // kept in a field: the system calls it for as long as the window lives, and a collected delegate would crash it
        proc = Receive;
        SetWindowSubclass(window, proc, 1, IntPtr.Zero);
        Add("airband");
    }

    /// What its tooltip says: how many agents wait on him, as the core counts them.
    public void Say(string tip)
    {
        var data = Data(NIF_TIP | NIF_SHOWTIP, tip);
        Shell_NotifyIcon(NIM_MODIFY, ref data);
    }

    void Add(string tip)
    {
        var data = Data(NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP, tip);
        added = Shell_NotifyIcon(NIM_ADD, ref data);
        data.uVersion = 4; // NOTIFYICON_VERSION_4: the menu key and a click say where they were
        Shell_NotifyIcon(NIM_SETVERSION, ref data);
    }

    NotifyIconData Data(int flags, string tip) => new()
    {
        cbSize = Marshal.SizeOf<NotifyIconData>(),
        hWnd = window,
        uID = 1,
        uFlags = flags,
        uCallbackMessage = CallbackMessage,
        hIcon = icon,
        szTip = tip.Length > 127 ? tip[..127] : tip,
    };

    IntPtr Receive(IntPtr hwnd, int message, IntPtr wParam, IntPtr lParam, IntPtr id, IntPtr data)
    {
        if (message == CallbackMessage)
        {
            // with version 4 the event is the low word of lParam
            switch ((int)(lParam.ToInt64() & 0xFFFF))
            {
                case WM_LBUTTONUP:
                    show();
                    return IntPtr.Zero;
                case WM_RBUTTONUP:
                case WM_CONTEXTMENU:
                    Menu();
                    return IntPtr.Zero;
            }
        }
        return DefSubclassProc(hwnd, message, wParam, lParam);
    }

    void Menu()
    {
        var menu = CreatePopupMenu();
        AppendMenu(menu, 0, ShowItem, "Show airband");
        AppendMenu(menu, 0x800 /* MF_SEPARATOR */, 0, null);
        AppendMenu(menu, 0, QuitItem, "Quit airband");
        GetCursorPos(out var at);
        // the window must be in front for the menu to close when he clicks elsewhere (the system's own rule)
        SetForegroundWindow(window);
        var picked = TrackPopupMenuEx(menu, 0x100 /* TPM_RETURNCMD */ | 0x80 /* TPM_NONOTIFY */, at.X, at.Y, window, IntPtr.Zero);
        DestroyMenu(menu);
        if (picked == ShowItem) show();
        else if (picked == QuitItem) quit();
    }

    public void Dispose()
    {
        if (added)
        {
            var data = Data(0, "");
            Shell_NotifyIcon(NIM_DELETE, ref data);
            added = false;
        }
        RemoveWindowSubclass(window, proc, 1);
        if (icon != IntPtr.Zero) DestroyIcon(icon);
    }

    delegate IntPtr SubclassProc(IntPtr hwnd, int message, IntPtr wParam, IntPtr lParam, IntPtr id, IntPtr data);

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct NotifyIconData
    {
        public int cbSize;
        public IntPtr hWnd;
        public int uID;
        public int uFlags;
        public int uCallbackMessage;
        public IntPtr hIcon;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string szTip;
        public int dwState;
        public int dwStateMask;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string szInfo;
        public int uVersion;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string szInfoTitle;
        public int dwInfoFlags;
        public Guid guidItem;
        public IntPtr hBalloonIcon;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Point { public int X, Y; }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern bool Shell_NotifyIcon(int message, ref NotifyIconData data);
    [DllImport("comctl32.dll")] static extern bool SetWindowSubclass(IntPtr hwnd, SubclassProc proc, nint id, IntPtr data);
    [DllImport("comctl32.dll")] static extern bool RemoveWindowSubclass(IntPtr hwnd, SubclassProc proc, nint id);
    [DllImport("comctl32.dll")] static extern IntPtr DefSubclassProc(IntPtr hwnd, int message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr LoadImage(IntPtr instance, string name, int type, int cx, int cy, int flags);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] static extern bool DestroyIcon(IntPtr icon);
    [DllImport("user32.dll")] static extern IntPtr CreatePopupMenu();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool AppendMenu(IntPtr menu, int flags, int id, string? text);
    [DllImport("user32.dll")] static extern int TrackPopupMenuEx(IntPtr menu, int flags, int x, int y, IntPtr hwnd, IntPtr tpm);
    [DllImport("user32.dll")] static extern bool DestroyMenu(IntPtr menu);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
}
