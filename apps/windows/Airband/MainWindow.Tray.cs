// The window closed is the app put away, as on the Mac (TrayIcon.cs): hidden, still running, back from its icon.
// Outside the window the app says what the phone says outside its app: the number of agents waiting on him on its
// taskbar button and a dot on its icon (the phone's icon badge, `view.badge`), a banner for each agent waiting on
// him while he is on a call (`view.banners`), the tile from its icon (TileFlyout.cs), and Talk from its icon's
// menu, its taskbar button's menu, and, if he wants, the keys for Talk in any app (Presence.cs).
using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using uniffi.airband_radio;

namespace Airband;

public sealed partial class MainWindow
{
    TrayIcon? tray;
    TileFlyout? tile;
    bool quitting;
    /// The count on the taskbar button and the icon as last drawn: nothing before the core first said one.
    uint? counted;

    void KeepRunning()
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        tile = new TileFlyout(radio, Forward);
        tray = new TrayIcon(handle, Path.Combine(AppContext.BaseDirectory, "Assets", "airband.ico"), () => tile.Show(), TrayMenu);
        AppWindow.Closing += (_, e) =>
        {
            if (quitting) return;
            e.Cancel = true;
            AppWindow.Hide();
            radio.SetFront(false);
            Notices.Banners(radio.View?.Banners ?? [], false);
        };
        // the count and the banners follow him in and out: a taskbar button shown again has lost its number, and
        // a banner is for when the window is not in front of him
        Activated += (_, _) => DispatcherQueue.TryEnqueue(() =>
        {
            if (counted is { } n) { counted = null; CountWaiting(n); }
            Notices.Banners(radio.View?.Banners ?? [], radio.InFront);
        });
        // the icon's number and the tile are kept by the core, as the phone's are
        radio.KeepOutside();
        Presence.KeepAtSignIn();
        Presence.TalkTask();
        tray.TalkKeys = TalkFromAnywhere;
        HearTalkKeys();
        Presence.TalkAnywhereChanged += HearTalkKeys;
        // development only: the tile open at launch without taking his keyboard, for a picture of it
        if (Environment.GetEnvironmentVariable("AIRBAND_DEV_TILE") is { Length: > 0 }) DispatcherQueue.TryEnqueue(() => tile.Show(true));
    }

    /// Started at sign-in: the window stays put away, and he is not looking at it.
    public void StartHidden() => radio.SetFront(false);

    /// The icon's menu: the window, Talk, the speaker, and Quit.
    IReadOnlyList<(string?, Action?)> TrayMenu()
    {
        var said = Presence.Words;
        var paired = radio.View?.Paired == true;
        var calling = radio.View?.Calling == true;
        var items = new List<(string?, Action?)> { (said.Show, Forward) };
        if (paired)
        {
            items.Add((said.Talk, () => radio.Open(AirbandRadioMethods.TalkAddress())));
            items.Add((calling ? Radio.VoiceWording.SpeakerTurnOff : Radio.VoiceWording.SpeakerTurnOn, () => radio.SetCalling(!calling)));
        }
        items.Add((null, null));
        items.Add((said.Quit, Quit));
        return items;
    }

    /// The keys for Talk, pressed in another app: as in the window, it opens the microphone, and again sends.
    void TalkFromAnywhere()
    {
        if (radio.View is not { Paired: true } view) return;
        var listening = view.Mic is MicState.Open or MicState.Reply;
        if (view.MicOpens || listening) radio.Talk();
    }

    void HearTalkKeys()
    {
        if (tray?.HearTalkKeys(Presence.TalkAnywhere) == false) Tell(Presence.Words.KeysTaken);
    }

    /// The icon's tooltip, its dot, and the taskbar button's number say how many wait on him, as the core counts
    /// them over all his computers; and the banners on a call.
    void DrawTray(DeskView view)
    {
        // development only: a copy driven at the back of his windows counts as put away whenever it draws (driving
        // it makes it the active window), so what it would tell him outside the window can be seen in its log
        if (Environment.GetEnvironmentVariable("AIRBAND_DEV_AWAY") is { Length: > 0 }) radio.SetFront(false);
        if (view.Badge is { } n) CountWaiting(n);
        Notices.Banners(view.Banners, radio.InFront);
    }

    void CountWaiting(uint n)
    {
        if (counted == n) return;
        counted = n;
        tray?.Say(AirbandRadioMethods.TrayWords(n));
        tray?.Waiting(n > 0);
        Taskbar.Count(WinRT.Interop.WindowNative.GetWindowHandle(this), n);
        Log.Line($"waiting on him: {n}");
    }

    void Quit()
    {
        quitting = true;
        tile?.Close();
        tray?.Dispose();
        tray = null;
        Application.Current.Exit();
    }
}

/// The number on the app's taskbar button (ITaskbarList3's overlay).
static class Taskbar
{
    static ITaskbarList3? list;

    public static void Count(IntPtr window, uint n)
    {
        try
        {
            if (list == null)
            {
                list = (ITaskbarList3)new TaskbarList();
                list.HrInit();
            }
            if (n == 0) { list.SetOverlayIcon(window, IntPtr.Zero, null); return; }
            var icon = NoticePictures.Count(n);
            list.SetOverlayIcon(window, icon, AirbandRadioMethods.WaitingWords(n));
            DestroyIcon(icon);
        }
        // a shell with no taskbar (some remote sessions): there is nothing to number
        catch (Exception e) when (e is COMException or InvalidCastException or ExternalException) { Log.Line($"taskbar: {e.Message}"); }
    }

    [ComImport, Guid("56FDF344-FD6D-11d0-958A-006097C9A090")] class TaskbarList { }

    [ComImport, Guid("ea1afb91-9e28-4b86-90e9-9e9f8a5eefaf"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ITaskbarList3
    {
        void HrInit();
        void AddTab(IntPtr hwnd);
        void DeleteTab(IntPtr hwnd);
        void ActivateTab(IntPtr hwnd);
        void SetActiveAlt(IntPtr hwnd);
        void MarkFullscreenWindow(IntPtr hwnd, [MarshalAs(UnmanagedType.Bool)] bool full);
        void SetProgressValue(IntPtr hwnd, ulong done, ulong total);
        void SetProgressState(IntPtr hwnd, int state);
        void RegisterTab(IntPtr tab, IntPtr hwnd);
        void UnregisterTab(IntPtr tab);
        void SetTabOrder(IntPtr tab, IntPtr before);
        void SetTabActive(IntPtr tab, IntPtr hwnd, uint reserved);
        void ThumbBarAddButtons(IntPtr hwnd, uint count, IntPtr buttons);
        void ThumbBarUpdateButtons(IntPtr hwnd, uint count, IntPtr buttons);
        void ThumbBarSetImageList(IntPtr hwnd, IntPtr images);
        void SetOverlayIcon(IntPtr hwnd, IntPtr icon, [MarshalAs(UnmanagedType.LPWStr)] string? description);
        void SetThumbnailTooltip(IntPtr hwnd, [MarshalAs(UnmanagedType.LPWStr)] string tip);
        void SetThumbnailClip(IntPtr hwnd, IntPtr clip);
    }

    [DllImport("user32.dll")] static extern bool DestroyIcon(IntPtr icon);
}
