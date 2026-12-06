// The window's side of adding a device: while one is being added and the first run is not showing it, it is drawn
// in a dialog over the window, opened as it starts (a code shown from Settings, an invitation pasted anywhere) and
// closed when it ends.
using Microsoft.UI.Xaml.Controls;

namespace Airband;

public sealed partial class MainWindow
{
    ContentDialog? joinDialog;
    JoinPanel? joinPanel;

    void SetUpJoin()
    {
        Radio.Window = WinRT.Interop.WindowNative.GetWindowHandle(this);
        radio.JoinChanged += DrawJoin;
    }

    void DrawJoin()
    {
        var v = radio.Join;
        // the first run draws it in its own place
        if (firstRun.Open && firstRun.DrawJoin(v)) return;
        if (v == null)
        {
            joinDialog?.Hide();
            return;
        }
        if (joinDialog == null)
        {
            if (Root.XamlRoot is null) return;
            joinPanel = new JoinPanel(radio, 260, 24) { MinWidth = 380 };
            joinPanel.Closed += () => joinDialog?.Hide();
            joinDialog = new ContentDialog { XamlRoot = Root.XamlRoot, Content = new ScrollViewer { Content = joinPanel } };
            var showing = joinDialog;
            showing.Closed += (_, _) =>
            {
                // closed by Escape too: what was going on is cancelled, as Cancel does
                if (radio.Join != null) radio.JoinCancel();
                if (joinDialog == showing) (joinDialog, joinPanel) = (null, null);
            };
            joinPanel.Draw(v);
            ShowJoin(showing);
            return;
        }
        joinPanel?.Draw(v);
    }

    /// A window shows one dialog at a time: one still closing (the one he pasted the invitation into) is waited for,
    /// and this is shown a moment later.
    async void ShowJoin(ContentDialog dialog)
    {
        try { await dialog.ShowAsync(); }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or InvalidOperationException)
        {
            if (joinDialog != dialog) return;
            (joinDialog, joinPanel) = (null, null);
            var again = DispatcherQueue.CreateTimer();
            again.Interval = TimeSpan.FromMilliseconds(400);
            again.IsRepeating = false;
            again.Tick += (_, _) => DrawJoin();
            again.Start();
        }
    }
}
