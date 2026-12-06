// The app's start. One copy runs: a second (a click on a notification, the program opened again) hands what it
// was opened with to the first and ends, as the Mac has one window on one desk.
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace Airband;

public static class Program
{
    [STAThread]
    static int Main(string[] args)
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        var main = AppInstance.FindOrRegisterForKey("dev.airband.windows " + Radio.Folder.ToLowerInvariant());
        if (!main.IsCurrent)
        {
            var opened = AppInstance.GetCurrent().GetActivatedEventArgs();
            // off this thread: redirecting waits on the other copy, which must not wait on this one's UI
            Task.Run(() => main.RedirectActivationToAsync(opened).AsTask()).Wait();
            return 0;
        }
        Application.Start(p =>
        {
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
            _ = new App();
        });
        return 0;
    }
}
