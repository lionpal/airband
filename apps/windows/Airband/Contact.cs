// Writing to the person who makes airband, as the Mac's Mac/Contact.swift does: a new text message opens with who
// and what it starts with, as the core says them (`ContactNote`), in whatever app Windows sends texts with (Phone
// Link). Settings and the lists he picks from end with the row.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

static class Contact
{
    /// The row for the core's note, or nothing when this build names no one. `plain`: a row of a Settings list,
    /// not a link under a list of cards.
    public static FrameworkElement? Row(ContactNote? note, bool plain = false)
    {
        if (note is null) return null;
        var button = new HyperlinkButton { Content = note.Label, Padding = new Thickness(plain ? 0 : 2, 0, 0, 0), MinHeight = 36 };
        if (!plain)
        {
            button.FontSize = 15;
            button.FontWeight = FontWeights.SemiBold;
            button.Foreground = Palette.Brush(Palette.Quiet);
        }
        button.Click += (_, _) => Open(note);
        return button;
    }

    /// A new text message to him, with the core's opening words.
    public static async void Open(ContactNote note)
    {
        var address = "sms:" + Uri.EscapeDataString(note.To) + (note.Body.Length > 0 ? "?body=" + Uri.EscapeDataString(note.Body) : "");
        if (Uri.TryCreate(address, UriKind.Absolute, out var uri)) await Windows.System.Launcher.LaunchUriAsync(uri);
    }
}
