// The pieces Settings and the first run are built of, in the look of Windows' own Settings: a heading over a
// group of rows, each row a card with what it is on the left and its control on the right.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class SettingsKit
{
    public static Brush Card => (Brush)Application.Current.Resources["CardBackgroundFillColorDefaultBrush"];
    public static Brush Stroke => (Brush)Application.Current.Resources["CardStrokeColorDefaultBrush"];
    public static Brush Red => (Brush)Application.Current.Resources["SystemFillColorCriticalBrush"];
    public static Brush Quiet => (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"];

    public static TextBlock Heading(string text) =>
        new() { Text = text, Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"], Margin = new Thickness(1, 18, 0, 4) };

    public static TextBlock Headline(string text, double size = 26) =>
        new() { Text = text, FontSize = size, FontWeight = FontWeights.Bold, TextWrapping = TextWrapping.Wrap, CharacterSpacing = -20 };

    public static TextBlock Note(string text, double size = 13) =>
        new() { Text = text, FontSize = size, Foreground = Quiet, TextWrapping = TextWrapping.Wrap };

    public static TextBlock Wrong(string text) =>
        new() { Text = text, FontSize = 13, Foreground = Red, TextWrapping = TextWrapping.Wrap };

    /// One row: a glyph, what it is and a line under it, and its control on the right.
    public static Border Row(string title, string? line = null, FrameworkElement? control = null, string? glyph = null)
    {
        var grid = new Grid { ColumnSpacing = 14, MinHeight = 44 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        if (glyph != null) grid.Children.Add(new FontIcon { Glyph = glyph, FontSize = 18, VerticalAlignment = VerticalAlignment.Center });
        var words = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Spacing = 2 };
        words.Children.Add(new TextBlock { Text = title, TextWrapping = TextWrapping.Wrap });
        if (!string.IsNullOrEmpty(line)) words.Children.Add(Note(line, 12));
        Grid.SetColumn(words, 1);
        grid.Children.Add(words);
        if (control != null)
        {
            control.VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(control, 2);
            grid.Children.Add(control);
        }
        return Box(grid);
    }

    /// A row that opens a page: the whole card is the button, with what is chosen now and a chevron.
    public static Button Link(string title, string now, Action open, string? glyph = null)
    {
        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        right.Children.Add(new TextBlock { Text = now, Foreground = Quiet, MaxWidth = 260, TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center });
        right.Children.Add(new FontIcon { Glyph = "\uE76C", FontSize = 12 });
        var row = Row(title, null, right, glyph);
        row.Background = null;
        row.BorderThickness = new Thickness(0);
        var button = new Button { Content = row, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch, Padding = new Thickness(0), CornerRadius = new CornerRadius(6), Background = Card, BorderBrush = Stroke };
        AutomationProperties.SetName(button, title);
        button.Click += (_, _) => open();
        return button;
    }

    public static Border Box(UIElement inside, double padding = 14) =>
        new() { Child = inside, Background = Card, BorderBrush = Stroke, BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(6), Padding = new Thickness(padding, 10, padding, 10) };

    public static ToggleSwitch Switch(string name, bool on, Action<bool> set)
    {
        var toggle = new ToggleSwitch { IsOn = on, OnContent = null, OffContent = null, MinWidth = 0 };
        AutomationProperties.SetName(toggle, name);
        toggle.Toggled += (_, _) => { if (toggle.IsOn != on) set(toggle.IsOn); };
        return toggle;
    }

    /// The glyph each picture of a computer is drawn with, from Windows' own icons.
    public static string Glyph(ComputerPicture picture) => picture switch
    {
        ComputerPicture.Laptop => "\uE7F8",
        ComputerPicture.Mini => "\uEDA2",
        ComputerPicture.Studio => "\uE964",
        ComputerPicture.Imac => "\uEC4E",
        ComputerPicture.Pro => "\uE7F5",
        ComputerPicture.Plain => "\uE7F4",
        ComputerPicture.Pc => "\uE839",
        ComputerPicture.Server => "\uE968",
        ComputerPicture.Chip => "\uEEA1",
        ComputerPicture.Tower => "\uE977",
        ComputerPicture.Game => "\uE7FC",
        ComputerPicture.Star => "\uE734",
        ComputerPicture.Bolt => "\uE945",
        ComputerPicture.Heart => "\uEB51",
        ComputerPicture.Smiley => "\uE76E",
        ComputerPicture.Robot => "\uE99A",
        ComputerPicture.Cloud => "\uE753",
        ComputerPicture.Sun => "\uE706",
        ComputerPicture.Moon => "\uE708",
        ComputerPicture.Music => "\uEC4F",
        ComputerPicture.Headphones => "\uE7F6",
        // the rest have no glyph in Windows' icons: a plain computer
        _ => "\uE7F4",
    };

    /// A text to the person who makes airband, as the core says it: Windows opens its own way of sending a text
    /// (Phone Link), with the message filled in, or it is copied (Contact.cs).
    public static HyperlinkButton? Contact(ContactNote? note)
    {
        if (note == null) return null;
        var link = new HyperlinkButton { Content = note.Label, Padding = new Thickness(2, 4, 2, 4) };
        link.Click += (_, _) => Airband.Contact.Open(note, link);
        return link;
    }

    /// Under Support: a text to the person who makes airband (Contact.cs), and WhatsApp where the core gives a link
    /// for it, side by side and as wide as each other. The link opens WhatsApp where it is installed, else its page.
    public static Grid Support(ContactWays ways)
    {
        var row = new Grid { ColumnSpacing = 12 };
        var text = new Button { Content = ways.Text.Label, HorizontalAlignment = HorizontalAlignment.Stretch };
        text.Click += (_, _) => Airband.Contact.Open(ways.Text, text);
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.Children.Add(text);
        if (ways.Whatsapp is { } whatsapp && Uri.TryCreate(whatsapp.Url, UriKind.Absolute, out var url))
        {
            var chat = new Button { Content = whatsapp.Label, HorizontalAlignment = HorizontalAlignment.Stretch };
            chat.Click += async (_, _) => await Windows.System.Launcher.LaunchUriAsync(url);
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            Grid.SetColumn(chat, 1);
            row.Children.Add(chat);
        }
        return row;
    }

    /// Show a dialog, unless another is up (a window has one at a time): then it is as if he closed it.
    public static async Task<ContentDialogResult> Ask(ContentDialog dialog)
    {
        try { return await dialog.ShowAsync(); }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or InvalidOperationException) { return ContentDialogResult.None; }
    }

    /// How many times the clipboard has changed since Windows started: what the core knows a clipboard by.
    public static long ClipboardChange() => GetClipboardSequenceNumber();
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern uint GetClipboardSequenceNumber();

    /// Put something on the clipboard. Flushed, so it stays there once the app is closed.
    public static void Copy(string text)
    {
        var data = new Windows.ApplicationModel.DataTransfer.DataPackage();
        data.SetText(text);
        Windows.ApplicationModel.DataTransfer.Clipboard.SetContent(data);
        // another program holding the clipboard a moment: what was put there is there while the app runs
        try { Windows.ApplicationModel.DataTransfer.Clipboard.Flush(); }
        catch (System.Runtime.InteropServices.COMException) { }
    }
}
