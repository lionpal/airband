// The bar under a picture shown full size, as the Mac's Pictures.swift has it (ViewerReplyBar): with several
// pictures, dots for which is shown; the microphone in the middle and the keyboard to its right. Each puts the
// picture (with his lines, when he drew on it) in the tray, as if he had picked it himself, closes the viewer, and
// opens the microphone or puts him in the box. Nothing is sent until he sends. An agent's picture: his words answer
// its line, as a reply to it does. One of his own: they go where his pick says.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class Viewer
{
    readonly StackPanel dots = new() { Orientation = Orientation.Horizontal, Spacing = 7, HorizontalAlignment = HorizontalAlignment.Center };
    readonly Button micButton = new() { Width = 76, Height = 76, CornerRadius = new CornerRadius(38), Padding = new Thickness(0), BorderThickness = new Thickness(0) };
    readonly FontIcon micGlyph = new() { Glyph = "", FontSize = 28 };

    FrameworkElement ReplyBar()
    {
        var bar = new StackPanel { Spacing = 10, Padding = new Thickness(0, 12, 0, 14), Background = Palette.Brush(Palette.Ground), BorderBrush = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(0, 1, 0, 0) };
        AutomationProperties.SetAccessibilityView(dots, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        dots.Visibility = m.Pictures.Length > 1 ? Visibility.Visible : Visibility.Collapsed;
        bar.Children.Add(dots);
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 22, HorizontalAlignment = HorizontalAlignment.Center };
        // as wide as the keyboard, so the microphone is in the middle
        row.Children.Add(new Border { Width = 56, Height = 56 });
        micButton.Content = micGlyph;
        AutomationProperties.SetAutomationId(micButton, "viewer-mic");
        var talk = m.His ? AirbandRadioMethods.LabelWords(ButtonWords.Talk) : AirbandRadioMethods.PictureTalk(m.From, false, "").Label;
        AutomationProperties.SetName(micButton, talk);
        ToolTipService.SetToolTip(micButton, talk);
        micButton.Click += (_, _) => Reply(talk: true);
        row.Children.Add(micButton);
        var type = AirbandRadioMethods.KeyboardLabel();
        var keys = new Button { Width = 56, Height = 56, CornerRadius = new CornerRadius(28), Padding = new Thickness(0), BorderThickness = new Thickness(0), Background = Palette.Brush(Palette.Raised), VerticalAlignment = VerticalAlignment.Center, Content = new FontIcon { Glyph = "", FontSize = 20, Foreground = Palette.Brush(Palette.Ink) } };
        AutomationProperties.SetAutomationId(keys, "viewer-type");
        AutomationProperties.SetName(keys, type);
        ToolTipService.SetToolTip(keys, $"{type} (Ctrl+T)");
        keys.Click += (_, _) => Reply(talk: false);
        Key(Windows.System.VirtualKey.T, () => Reply(talk: false), Windows.System.VirtualKeyModifiers.Control);
        row.Children.Add(keys);
        bar.Children.Add(row);
        radio.Changed += DrawMic;
        Unloaded += (_, _) => radio.Changed -= DrawMic;
        DrawMic();
        return bar;
    }

    /// The listening model he chose is getting ready and nothing else can hear him: the microphone opens nothing,
    /// and looks it.
    void DrawMic()
    {
        var waiting = radio.View is { } v && !v.MicOpens && v.Mic == MicState.Shut;
        micButton.IsEnabled = !waiting;
        micButton.Background = Palette.Brush(waiting ? Palette.Raised : Palette.Ink);
        micGlyph.Foreground = Palette.Brush(waiting ? Palette.Soft : Palette.Ground);
    }

    /// Which picture is shown: the dots, and in words for a screen reader ("2 of 4").
    void DrawPlace()
    {
        var i = Math.Max(0, Array.FindIndex(m.Pictures, p => p.Id == at));
        var place = AirbandRadioMethods.PicturePlace((uint)(i + 1), (uint)m.Pictures.Length);
        AutomationProperties.SetName(page, place);
        if (m.Pictures.Length < 2) return;
        dots.Children.Clear();
        for (var n = 0; n < m.Pictures.Length; n++)
            dots.Children.Add(new Ellipse { Width = 7, Height = 7, Fill = Palette.Brush(Palette.Ink, n == i ? 0.9 : 0.3) });
    }

    /// The microphone or the keyboard: the picture in the tray (`drawn`, with his lines, when he drew on it), the
    /// viewer closed, and the microphone open or the box his. A video is not put in the tray: only his words start.
    public void Reply(bool talk, byte[]? drawn = null)
    {
        if (InkScreen.ToTray is { } toTray)
        {
            if (drawn != null) toTray(() => Task.FromResult<byte[]?>(drawn), m.Id);
            else if (Drawable is { } path) toTray(() => Read(path), m.Id);
        }
        var re = m.His ? null : m.Id;
        close();
        if (talk)
        {
            radio.Talk(re);
            return;
        }
        if (re != null) radio.Pick(re);
        // once the viewer has gone, so the box is not under it
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => Answers.TypeWanted?.Invoke());
    }

    static async Task<byte[]?> Read(string path)
    {
        try { return await File.ReadAllBytesAsync(path); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }
}
