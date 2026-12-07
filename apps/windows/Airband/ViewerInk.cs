// The pen in the picture viewer, as the Mac's Pictures.swift has it: any picture (not a video) the app has a file
// of, an agent's or his own, can be drawn on. With the pen on, that picture alone is shown to draw on (Ink.cs); Done
// puts the picture with his lines in the tray, for his next message, and the viewer closes. Its microphone and
// keyboard start his message about it, as the viewer's do.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

sealed partial class Viewer
{
    Button? inkButton;

    /// In the bar above the picture, on the left: the pen.
    FrameworkElement InkArea()
    {
        var words = AirbandRadioMethods.InkWords();
        inkButton = Round("", words.Draw, Ink);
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
        InkScreen.Open(radio, path, XamlRoot, drawing: true, drawn => { toTray(() => Task.FromResult<byte[]?>(drawn), m.Id); close(); },
            reply: (talk, drawn) => Reply(talk, drawn));
    }
}
