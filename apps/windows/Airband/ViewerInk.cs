// The pen in the picture viewer, as the Mac's Pictures.swift has it: a picture (not a video) the app has a file of
// can be drawn on. With the pen on, that picture alone is shown to draw on (Ink.cs); Done puts the picture with his
// lines in the tray, for his next message, and the viewer closes.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

sealed partial class Viewer
{
    Button? inkButton;

    /// Top left: the pen.
    FrameworkElement InkArea()
    {
        var words = AirbandRadioMethods.InkWords();
        inkButton = Round("", words.Draw, Ink);
        inkButton.HorizontalAlignment = HorizontalAlignment.Left;
        inkButton.VerticalAlignment = VerticalAlignment.Top;
        inkButton.Margin = new Thickness(14, 56, 0, 0);
        inkButton.Visibility = Visibility.Collapsed;
        return inkButton;
    }

    /// The file of the picture shown, when it is a picture the app has: his own, or one fetched from his computer.
    string? Drawable => Shown is { Video: null } p ? Pictures.FileOf(p) : null;

    void DrawInk()
    {
        if (inkButton != null) inkButton.Visibility = Drawable != null && InkScreen.ToTray != null ? Visibility.Visible : Visibility.Collapsed;
    }

    void Ink()
    {
        if (Drawable is not { } path || InkScreen.ToTray is not { } toTray) return;
        InkScreen.Open(radio, path, XamlRoot, drawing: true, drawn => { toTray(drawn); close(); });
    }
}
