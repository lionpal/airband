// The window closed is the app put away, as on the Mac: it goes on, so agents that start waiting on him still bring
// a notification, and its icon in the notification area brings him back (the Mac's Dock does this there). A click
// on it opens the little window of what is going on (the phone's tile); its menu has the window, Talk, the
// speaker, and Quit, which ends it. The icon is the system's own (Shell_NotifyIcon), on the window's own handle,
// which also hears the keys for Talk from any app (RegisterHotKey).
using System.Runtime.InteropServices;
using Microsoft.UI.Windowing;

namespace Airband;

sealed class TrayIcon : IDisposable
{
    const int CallbackMessage = 0x8000 + 1; // WM_APP + 1
    const int WM_LBUTTONUP = 0x0202, WM_RBUTTONUP = 0x0205, WM_CONTEXTMENU = 0x007B, WM_COMMAND = 0x0111, WM_HOTKEY = 0x0312;
    const int NIN_SELECT = 0x0400, NIN_KEYSELECT = 0x0401;
    const int NIM_ADD = 0, NIM_MODIFY = 1, NIM_DELETE = 2, NIM_SETVERSION = 4;
    const int NIF_MESSAGE = 1, NIF_ICON = 2, NIF_TIP = 4, NIF_SHOWTIP = 0x80;
    /// The id the keys for Talk are registered under, on the window.
    const int TalkKeysId = 1;

    readonly IntPtr window;
    readonly Action click;
    readonly Func<IReadOnlyList<(string? title, Action? act)>> items;
    readonly SubclassProc proc;
    readonly string iconPath;
    IntPtr icon;
    bool added;
    /// The keys for Talk from any app were pressed.
    public Action? TalkKeys;

    /// `click` opens what a click on it opens; `items` is its menu as it is now, a separator where the title is
    /// nothing.
    public TrayIcon(IntPtr window, string iconPath, Action click, Func<IReadOnlyList<(string? title, Action? act)>> items)
    {
        this.window = window;
        this.click = click;
        this.items = items;
        this.iconPath = iconPath;
        icon = NoticePictures.Tray(iconPath, GetSystemMetrics(49), false);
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

    /// Its picture: the app's icon, with an amber dot while any agent waits on him.
    public void Waiting(bool waiting)
    {
        var old = icon;
        icon = NoticePictures.Tray(iconPath, GetSystemMetrics(49), waiting);
        var data = Data(NIF_ICON, "");
        Shell_NotifyIcon(NIM_MODIFY, ref data);
        if (old != IntPtr.Zero) DestroyIcon(old);
    }

    /// Have the keys for Talk heard in every app, or only in the window. False when another app has them.
    public bool HearTalkKeys(bool on)
    {
        UnregisterHotKey(window, TalkKeysId);
        // Ctrl+Shift+Space, the window's own keys for Talk; held down, it is pressed once
        return !on || RegisterHotKey(window, TalkKeysId, 0x0002 | 0x0004 | 0x4000 /* CONTROL SHIFT NOREPEAT */, 0x20 /* VK_SPACE */);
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
        if (message == WM_HOTKEY && wParam.ToInt64() == TalkKeysId)
        {
            TalkKeys?.Invoke();
            return IntPtr.Zero;
        }
        if (message == CallbackMessage)
        {
            // with version 4 the event is the low word of lParam
            switch ((int)(lParam.ToInt64() & 0xFFFF))
            {
                // a click, or Enter or Space on it from the keyboard
                case WM_LBUTTONUP:
                case NIN_SELECT:
                case NIN_KEYSELECT:
                    click();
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
        var now = items();
        for (var i = 0; i < now.Count; i++)
        {
            if (now[i].title is { } title) AppendMenu(menu, 0, i + 1, title);
            else AppendMenu(menu, 0x800 /* MF_SEPARATOR */, 0, null);
        }
        GetCursorPos(out var at);
        // the window must be in front for the menu to close when he clicks elsewhere (the system's own rule)
        SetForegroundWindow(window);
        var picked = TrackPopupMenuEx(menu, 0x100 /* TPM_RETURNCMD */ | 0x80 /* TPM_NONOTIFY */, at.X, at.Y, window, IntPtr.Zero);
        DestroyMenu(menu);
        if (picked > 0 && picked <= now.Count) now[picked - 1].act?.Invoke();
    }

    public void Dispose()
    {
        if (added)
        {
            var data = Data(0, "");
            Shell_NotifyIcon(NIM_DELETE, ref data);
            added = false;
        }
        UnregisterHotKey(window, TalkKeysId);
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
    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr hwnd, int id, int modifiers, int key);
    [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr hwnd, int id);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] static extern bool DestroyIcon(IntPtr icon);
    [DllImport("user32.dll")] static extern IntPtr CreatePopupMenu();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool AppendMenu(IntPtr menu, int flags, int id, string? text);
    [DllImport("user32.dll")] static extern int TrackPopupMenuEx(IntPtr menu, int flags, int x, int y, IntPtr hwnd, IntPtr tpm);
    [DllImport("user32.dll")] static extern bool DestroyMenu(IntPtr menu);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
}
