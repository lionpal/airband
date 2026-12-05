// The app: the core opened once, the window, and what the app is opened with (a notification clicked, the program
// started again while it runs).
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
        window = new MainWindow(Radio.Shared);
        Notices.Forward = () => window.Forward();
        window.Activate();
        Opened(AppInstance.GetCurrent().GetActivatedEventArgs());
        // a second copy, opened while this one runs, hands over what it was opened with
        AppInstance.GetCurrent().Activated += (_, e) => window.DispatcherQueue.TryEnqueue(() => Opened(e));
    }

    /// What the app was opened with: a notification he clicked opens on its message; anything else brings the
    /// window forward.
    void Opened(AppActivationArguments e)
    {
        // an answer given on a notification's button is sent where it was given: the window stays where it is
        if (e.Kind == ExtendedActivationKind.AppNotification && e.Data is AppNotificationActivatedEventArgs n && !Notices.Clicked(n)) return;
        window?.Forward();
    }
}
