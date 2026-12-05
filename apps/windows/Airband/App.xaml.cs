// The app: the core opened once, the window, and what the app is opened with (a notification clicked, the program
// started again while it runs, an airband:// address).
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;
using Microsoft.Windows.AppNotifications;

namespace Airband;

public partial class App : Application
{
    MainWindow? window;

    public App()
    {
        InitializeComponent();
        UnhandledException += (_, e) => Log.Line($"unhandled: {e.Exception}");
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        Notices.Start();
        // development only: a copy being driven while he uses the computer leaves airband:// links to his own app
        if (Environment.GetEnvironmentVariable("AIRBAND_DEV_BEHIND") is not { Length: > 0 }) Scheme.Register();
        window = new MainWindow(Radio.Shared);
        Notices.Forward = () => window.Forward();
        // opened at sign-in: put away from the start, in the notification area (Presence.cs)
        if (Presence.Background) window.StartHidden();
        // development only: a copy being driven while he uses the computer opens behind his windows and never takes
        // his keyboard (apps\windows\tools\ui.ps1 -Start sets this)
        if (Environment.GetEnvironmentVariable("AIRBAND_DEV_BEHIND") is { Length: > 0 }) window.Behind();
        else if (!Presence.Background) window.Activate();
        Opened(AppInstance.GetCurrent().GetActivatedEventArgs(), true);
        // a second copy, opened while this one runs, hands over what it was opened with
        AppInstance.GetCurrent().Activated += (_, e) => window.DispatcherQueue.TryEnqueue(() => Opened(e, false));
    }

    /// What the app was opened with: a notification he clicked opens on its message; an airband:// address does
    /// what it asks (Opened.cs); anything else brings the window forward.
    void Opened(AppActivationArguments e, bool first)
    {
        // an answer given on a notification's button is sent where it was given: the window stays where it is
        if (e.Kind == ExtendedActivationKind.AppNotification && e.Data is AppNotificationActivatedEventArgs n && !Notices.Clicked(n)) return;
        // started at sign-in, it stays put away
        if (!(first && Presence.Background)) window?.Forward();
        if (Scheme.Address(e, first) is { } address) Radio.Shared.Open(address);
    }
}
