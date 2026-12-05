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
        window.Activate();
        Opened(AppInstance.GetCurrent().GetActivatedEventArgs());
        // a second copy, opened while this one runs, hands over what it was opened with
        AppInstance.GetCurrent().Activated += (_, e) => window.DispatcherQueue.TryEnqueue(() => Opened(e));
    }

    /// What the app was opened with: a notification he clicked opens its agent's chat; anything else brings the
    /// window forward.
    void Opened(AppActivationArguments e)
    {
        if (e.Kind == ExtendedActivationKind.AppNotification && e.Data is AppNotificationActivatedEventArgs n) Notices.Clicked(n);
        window?.Forward();
    }
}
