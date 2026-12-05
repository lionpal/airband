// Writing to the person who makes airband, as the Mac's Mac/Contact.swift does: a new text message opens with who
// and what it starts with, as the core says them (`ContactNote`), in whatever app Windows sends texts with (Phone
// Link). Settings and the lists he picks from end with the row. Where nothing on this PC sends texts, Windows would
// only offer to find an app in the Store: the number and message are copied instead, and he is told so beside the
// link, as the phone's own Messages fallback (Contact.swift) never leaves him without a way to write.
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
        button.Click += (_, _) => Open(note, button);
        return button;
    }

    /// A new text message to him, with the core's opening words, in the app that sends texts here; with none, what
    /// it would say is copied and the note under `from` says so.
    public static async void Open(ContactNote note, FrameworkElement from)
    {
        var address = "sms:" + Uri.EscapeDataString(note.To) + (note.Body.Length > 0 ? "?body=" + Uri.EscapeDataString(note.Body) : "");
        if (!Uri.TryCreate(address, UriKind.Absolute, out var uri)) return;
        var handled = await Windows.System.Launcher.QueryUriSupportAsync(uri, Windows.System.LaunchQuerySupportType.Uri);
        if (handled == Windows.System.LaunchQuerySupportStatus.Available && await Windows.System.Launcher.LaunchUriAsync(uri)) return;
        var by = AirbandRadioMethods.ContactByHand(note, DeviceKind.Pc);
        var copied = new Windows.ApplicationModel.DataTransfer.DataPackage();
        copied.SetText(by.Copied);
        Windows.ApplicationModel.DataTransfer.Clipboard.SetContent(copied);
        var bar = new InfoBar { Title = by.Title, Message = by.Line, Severity = InfoBarSeverity.Informational, IsOpen = true, IsClosable = false, MaxWidth = 360 };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(bar, by.Title);
        var shown = new Flyout { Content = bar, Placement = Microsoft.UI.Xaml.Controls.Primitives.FlyoutPlacementMode.Bottom };
        shown.ShowAt(from);
    }
}
