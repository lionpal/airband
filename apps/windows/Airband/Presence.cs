// The app outside its window, the Windows way, for what the phone has outside its app: opening at sign-in so his
// agents reach him with the window closed (a phone is woken; a computer's app must be running), the Talk task in
// the menu of its taskbar button (the phone's Talk shortcut), and the keys for Talk heard in every app. Each is a
// choice he makes on this computer, kept where Windows keeps it, or beside the app's other files.
using Microsoft.Win32;
using System.Runtime.InteropServices;
using uniffi.airband_radio;

namespace Airband;

static partial class Presence
{
    /// The keys for Talk, as FeedVoice.cs has them in the window.
    public const string TalkKeysWritten = "Ctrl+Shift+Space";
    public static readonly DeskPresenceWords Words = AirbandRadioMethods.PresenceWords(TalkKeysWritten);

    /// What the app is started with at sign-in: the window stays put away, the icon and notifications go on.
    const string BackgroundArg = "--background";
    /// It was started at sign-in.
    public static bool Background { get; } = Environment.GetCommandLineArgs().Skip(1).Any(a => a.Equals(BackgroundArg, StringComparison.OrdinalIgnoreCase)) || StartedByTask;

    /// Where Windows starts programs at sign-in, for him alone. A copy run in development keeps its choice in a key
    /// of its own that starts nothing: it never opens at his sign-in.
    static readonly string RunKey = Dev ? @"Software\airband-dev\Run" : @"Software\Microsoft\Windows\CurrentVersion\Run";
    static bool Dev => Environment.GetEnvironmentVariable("AIRBAND_WINDOWS_DIR") is { Length: > 0 };
    const string RunName = "airband";
    /// Kept once it has been turned on the first time: on by default, off once he turns it off.
    static readonly string asked = Path.Combine(Radio.Folder, "sign-in-set");

    static string? Command => Environment.ProcessPath is { } exe ? $"\"{exe}\" {BackgroundArg}" : null;

    /// It opens at sign-in.
    public static bool AtSignIn
    {
        get
        {
            if (Packaged.Is) return TaskOn;
            try
            {
                using var run = Registry.CurrentUser.OpenSubKey(RunKey);
                return run?.GetValue(RunName) is string;
            }
            catch (Exception e) when (e is UnauthorizedAccessException or System.Security.SecurityException or IOException) { return false; }
        }
        set
        {
            try
            {
                if (Packaged.Is) TaskOn = value;
                else
                {
                    using var run = Registry.CurrentUser.CreateSubKey(RunKey);
                    if (value && Command is { } command) run.SetValue(RunName, command);
                    else run.DeleteValue(RunName, false);
                }
                File.WriteAllText(asked, "");
            }
            // a locked-down computer may not let it: the switch shows what is so
            catch (Exception e) when (e is UnauthorizedAccessException or System.Security.SecurityException or IOException) { Log.Line($"sign-in: {e.GetType().Name}"); }
        }
    }

    /// Once each launch: on the first, it is turned on; after, it is pointed at this copy if it is on, so a copy
    /// moved or updated still opens.
    public static void KeepAtSignIn()
    {
        if (!File.Exists(asked)) { AtSignIn = true; return; }
        // the package's task opens the package wherever Windows put it: nothing to point again
        if (Packaged.Is) return;
        try
        {
            using var run = Registry.CurrentUser.OpenSubKey(RunKey, true);
            if (run?.GetValue(RunName) is string now && Command is { } command && now != command) run.SetValue(RunName, command);
        }
        catch (Exception e) when (e is UnauthorizedAccessException or System.Security.SecurityException or IOException) { Log.Line($"sign-in: {e.GetType().Name}"); }
    }

    // The keys for Talk heard in every app: off until he turns it on, kept beside the app's other files.

    static readonly string anywhere = Path.Combine(Radio.Folder, "talk-anywhere");
    public static bool TalkAnywhere
    {
        get => File.Exists(anywhere);
        set
        {
            try { if (value) File.WriteAllText(anywhere, ""); else File.Delete(anywhere); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
            TalkAnywhereChanged?.Invoke();
        }
    }
    public static event Action? TalkAnywhereChanged;

    /// The Talk task in the menu of the app's taskbar button (its jump list): it opens the app with the core's
    /// address for talking, which a running copy is handed (Opened.cs).
    public static void TalkTask()
    {
        if (Packaged.Is) { PackageTalkTask(); return; }
        if (Environment.ProcessPath is not { } exe) return;
        try
        {
            var list = (ICustomDestinationList)new DestinationList();
            var objectArray = typeof(IObjectArray).GUID;
            list.BeginList(out _, ref objectArray, out _);
            var tasks = (IObjectCollection)new EnumerableObjectCollection();
            var link = (IShellLinkW)new ShellLink();
            link.SetPath(exe);
            link.SetArguments(AirbandRadioMethods.TalkAddress());
            link.SetDescription(Words.TalkTaskNote);
            link.SetIconLocation(exe, 0);
            var store = (IPropertyStore)link;
            var title = new PropVariant(Words.TalkTask);
            var key = new PropertyKey(new Guid("F29F85E0-4FF9-1068-AB91-08002B27B3D9"), 2); // PKEY_Title
            store.SetValue(ref key, ref title);
            store.Commit();
            title.Clear();
            tasks.AddObject(link);
            list.AddUserTasks((IObjectArray)tasks);
            list.CommitList();
        }
        // the shell may not give one (a locked-down computer): the app goes on without it
        catch (Exception e) when (e is COMException or InvalidCastException) { Log.Line($"jump list: {e.Message}"); }
    }

    [ComImport, Guid("77f10cf0-3db5-4966-b520-b7c54fd35ed6")] class DestinationList { }
    [ComImport, Guid("2d3468c1-36a7-43b6-ac24-d3f02fd9607a")] class EnumerableObjectCollection { }
    [ComImport, Guid("00021401-0000-0000-C000-000000000046")] class ShellLink { }

    [ComImport, Guid("6332debf-87b5-4670-90c0-5e57b408a49e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ICustomDestinationList
    {
        void SetAppID([MarshalAs(UnmanagedType.LPWStr)] string id);
        void BeginList(out uint slots, ref Guid riid, [MarshalAs(UnmanagedType.Interface)] out object removed);
        void AppendCategory([MarshalAs(UnmanagedType.LPWStr)] string category, IObjectArray items);
        void AppendKnownCategory(int category);
        void AddUserTasks(IObjectArray tasks);
        void CommitList();
        void GetRemovedDestinations(ref Guid riid, [MarshalAs(UnmanagedType.Interface)] out object removed);
        void DeleteList([MarshalAs(UnmanagedType.LPWStr)] string? id);
        void AbortList();
    }

    [ComImport, Guid("92CA9DCD-5622-4bba-A805-5E9F541BD8C9"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IObjectArray
    {
        void GetCount(out uint count);
        void GetAt(uint index, ref Guid riid, [MarshalAs(UnmanagedType.Interface)] out object item);
    }

    [ComImport, Guid("5632b1a4-e38a-400a-928a-d4cd63230295"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IObjectCollection
    {
        void GetCount(out uint count);
        void GetAt(uint index, ref Guid riid, [MarshalAs(UnmanagedType.Interface)] out object item);
        void AddObject([MarshalAs(UnmanagedType.Interface)] object item);
        void AddFromArray(IObjectArray items);
        void RemoveObjectAt(uint index);
        void Clear();
    }

    [ComImport, Guid("000214F9-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellLinkW
    {
        void GetPath(IntPtr file, int size, IntPtr data, uint flags);
        void GetIDList(out IntPtr list);
        void SetIDList(IntPtr list);
        void GetDescription(IntPtr name, int size);
        void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string name);
        void GetWorkingDirectory(IntPtr dir, int size);
        void SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string dir);
        void GetArguments(IntPtr args, int size);
        void SetArguments([MarshalAs(UnmanagedType.LPWStr)] string args);
        void GetHotkey(out short key);
        void SetHotkey(short key);
        void GetShowCmd(out int show);
        void SetShowCmd(int show);
        void GetIconLocation(IntPtr path, int size, out int index);
        void SetIconLocation([MarshalAs(UnmanagedType.LPWStr)] string path, int index);
        void SetRelativePath([MarshalAs(UnmanagedType.LPWStr)] string path, uint reserved);
        void Resolve(IntPtr hwnd, uint flags);
        void SetPath([MarshalAs(UnmanagedType.LPWStr)] string file);
    }

    [ComImport, Guid("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPropertyStore
    {
        void GetCount(out uint count);
        void GetAt(uint index, out PropertyKey key);
        void GetValue(ref PropertyKey key, out PropVariant value);
        void SetValue(ref PropertyKey key, ref PropVariant value);
        void Commit();
    }

    [StructLayout(LayoutKind.Sequential, Pack = 4)]
    struct PropertyKey(Guid format, int id)
    {
        public Guid Format = format;
        public int Id = id;
    }

    /// A text value for a property (VT_LPWSTR), freed with `Clear`.
    [StructLayout(LayoutKind.Explicit)]
    struct PropVariant
    {
        [FieldOffset(0)] ushort type;
        [FieldOffset(8)] IntPtr text;
        // as large as Windows' own, whatever it holds
        [FieldOffset(16)] IntPtr rest;
        public PropVariant(string value)
        {
            type = 31; // VT_LPWSTR
            text = Marshal.StringToCoTaskMemUni(value);
            rest = IntPtr.Zero;
        }
        public void Clear()
        {
            if (text != IntPtr.Zero) Marshal.FreeCoTaskMem(text);
            text = IntPtr.Zero;
        }
    }
}

sealed partial class Radio
{
    /// The folder the core keeps what is shown outside the window in (the tile, the icon's count), as the phone's
    /// app shares one with its widgets: here, beside the app's own files.
    public SharedFolder? Outside { get; private set; }

    /// Have the core keep them, so the view says the icon's count (`view.badge`) and the tile says what it shows.
    public void KeepOutside()
    {
        if (Outside != null) return;
        var dir = Path.Combine(Folder, "shared");
        Directory.CreateDirectory(dir);
        Outside = new SharedFolder(dir);
        Desk.UseShared(Outside);
    }

    /// The window is in front of him.
    public bool InFront => front;
}
