// The window closed is the app put away, as on the Mac (TrayIcon.cs): hidden, still running, back from its icon.
using Microsoft.UI.Xaml;
using uniffi.airband_radio;

namespace Airband;

public sealed partial class MainWindow
{
    TrayIcon? tray;
    bool quitting;

    void KeepRunning()
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        tray = new TrayIcon(handle, Path.Combine(AppContext.BaseDirectory, "Assets", "airband.ico"), Forward, Quit);
        AppWindow.Closing += (_, e) =>
        {
            if (quitting) return;
            e.Cancel = true;
            AppWindow.Hide();
            radio.SetFront(false);
        };
    }

    /// The icon's tooltip says how many wait on him.
    void DrawTray(DeskView view)
    {
        var waiting = AirbandRadioMethods.WaitingWords((uint)view.Rooms.SelectMany(r => r.Members).Count(m => m.State == AgentState.Asking));
        tray?.Say(waiting.Length == 0 ? "airband" : "airband \u00b7 " + waiting);
    }

    void Quit()
    {
        quitting = true;
        tray?.Dispose();
        tray = null;
        Application.Current.Exit();
    }
}
