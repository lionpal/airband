// What opens over the whole window, as a full-screen cover or a sheet does on the Mac: a picture or video full
// size, and pages (what was behind a question, a conversation between agents) in the system's dialog.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Windows.System;

namespace Airband;

static class Overlay
{
    /// `content` over everything in the window, as large as the window, until `close` is called (Escape calls it).
    /// The window's own thread.
    public static Action Cover(XamlRoot root, FrameworkElement content, Action? closed = null)
    {
        var popup = new Popup { XamlRoot = root, IsLightDismissEnabled = false };
        var host = new Grid { Width = root.Size.Width, Height = root.Size.Height };
        host.Children.Add(content);
        popup.Child = host;
        void Size(XamlRoot r, XamlRootChangedEventArgs _) { host.Width = r.Size.Width; host.Height = r.Size.Height; }
        root.Changed += Size;
        var done = false;
        void Close()
        {
            if (done) return;
            done = true;
            root.Changed -= Size;
            popup.IsOpen = false;
            closed?.Invoke();
        }
        var escape = new Microsoft.UI.Xaml.Input.KeyboardAccelerator { Key = VirtualKey.Escape };
        escape.Invoked += (_, e) => { Close(); e.Handled = true; };
        host.KeyboardAccelerators.Add(escape);
        popup.IsOpen = true;
        // the keys (Escape, the arrows) go to it, not to the chat under it
        host.Loaded += (_, _) => content.Focus(FocusState.Programmatic);
        return Close;
    }

    /// Only one system dialog is up at a time: another asked for meanwhile waits for none, and is not shown.
    static bool open;

    /// A page in the system's dialog, as wide as the chat reads well. `closed` once it goes, however it went.
    public static async Task<ContentDialogResult?> Sheet(XamlRoot root, ContentDialog dialog, Action? closed = null)
    {
        if (open)
        {
            closed?.Invoke();
            return null;
        }
        open = true;
        dialog.XamlRoot = root;
        dialog.Resources["ContentDialogMaxWidth"] = 760.0;
        dialog.Resources["ContentDialogMaxHeight"] = Math.Max(400, root.Size.Height - 80);
        try { return await dialog.ShowAsync(); }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or InvalidOperationException)
        {
            // another dialog of the window's own (asking before a stop) was up
            return null;
        }
        finally
        {
            open = false;
            closed?.Invoke();
        }
    }

    /// Ask before something is done, in the system's dialog: whether he said yes.
    public static async Task<bool> Ask(XamlRoot root, string title, string line, string yes)
    {
        var dialog = new ContentDialog { Title = title, Content = new TextBlock { Text = line, TextWrapping = TextWrapping.Wrap }, PrimaryButtonText = yes, CloseButtonText = Radio.Feed.Cancel, DefaultButton = ContentDialogButton.Close };
        return await Sheet(root, dialog) == ContentDialogResult.Primary;
    }
}
