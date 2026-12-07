// Files between his agents: under a line between two agents, who sent what to whom, each file by name and size,
// and of a secret transfer only how many, marked; and on the card that asks him to let one secret transfer go to
// another agent, each file with its size and fingerprint, then who sends them, where they go and why, with when
// the card is over. Allow and Deny are the request's own buttons (Answers.cs). The records and their words are
// the core's (desk/peer_files.rs); nothing here decides anything.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class PeerFiles
{
    const string Lock = "";

    /// The files a line between agents carried, when it carried any.
    static DeskTransfer? TransferOf(Radio radio, ChatMessage m) => DevSamples.Transfer(m.Id) ?? (m.Peer != null ? radio.Desk.Transfer(m.Id) : null);

    /// What a card for a secret transfer names, when this line is one.
    static DeskSecretSend? SecretOf(Radio radio, ChatMessage m) => DevSamples.SecretSend(m.Id) ?? (m.Permission ? radio.Desk.SecretSend(m.Id) : null);

    /// Under a line between agents: who sent what to whom.
    public static void AddTransfer(Radio radio, ChatMessage m, Panel column)
    {
        if (TransferOf(radio, m) is { } t) column.Children.Add(Transfer(t));
    }

    /// On a request for leave that is a card for a secret transfer: what it names.
    public static void AddSecret(Radio radio, ChatMessage m, Panel column)
    {
        if (SecretOf(radio, m) is { } s) column.Children.Add(Secret(s));
    }

    static FrameworkElement Transfer(DeskTransfer t)
    {
        var stack = new StackPanel { Spacing = 6, Margin = new Thickness(0, 2, 0, 0) };
        var head = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        head.Children.Add(new FontIcon { Glyph = t.Answer ? "" : "", FontSize = 12, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center });
        head.Children.Add(new TextBlock { Text = t.Line, FontSize = 13, Foreground = Palette.Brush(Palette.Soft, 0.8), TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center });
        stack.Children.Add(head);
        // a secret transfer: how many, marked, and nothing of any file
        if (t.Secret)
        {
            stack.Children.Add(Mark(t.Mark));
        }
        else
        {
            var files = new StackPanel { Spacing = 6 };
            foreach (var f in t.Files) files.Children.Add(Chip(f));
            stack.Children.Add(files);
        }
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(stack, t.Line);
        return stack;
    }

    /// The mark of a secret transfer: a lock and the word, in the colour of what waits on him.
    static FrameworkElement Mark(string mark)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        row.Children.Add(new FontIcon { Glyph = Lock, FontSize = 12, Foreground = Palette.Brush(Palette.Ask), VerticalAlignment = VerticalAlignment.Center });
        row.Children.Add(new TextBlock { Text = mark, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ask), VerticalAlignment = VerticalAlignment.Center });
        return new Border { Child = row, Background = Palette.Brush(Palette.Ask, 0.14), CornerRadius = new CornerRadius(8), Padding = new Thickness(8, 3, 9, 4), HorizontalAlignment = HorizontalAlignment.Left };
    }

    /// One file as a chip: what kind it is, its name and size.
    static FrameworkElement Chip(DeskTransferFile f)
    {
        var row = new Grid { ColumnSpacing = 10, Padding = new Thickness(12, 7, 12, 7), MinHeight = 48, MaxWidth = 320, HorizontalAlignment = HorizontalAlignment.Left, CornerRadius = new CornerRadius(14),
            Background = Palette.Brush(Palette.Raised), BorderBrush = Palette.Brush(Microsoft.UI.Colors.White, 0.08), BorderThickness = new Thickness(1) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(22) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var glyph = f.Kind switch { FileKind.Picture => "", FileKind.Video => "", _ => "" };
        row.Children.Add(new FontIcon { Glyph = glyph, FontSize = 17, Foreground = Palette.Brush(Palette.Soft), VerticalAlignment = VerticalAlignment.Center });
        var words = new StackPanel { Spacing = 1, VerticalAlignment = VerticalAlignment.Center };
        words.Children.Add(new TextBlock { Text = f.Name, FontSize = 14, FontWeight = FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis, Foreground = Palette.Brush(Palette.Ink) });
        words.Children.Add(new TextBlock { Text = f.Size, FontSize = 12, Foreground = Palette.Brush(Palette.Ink, 0.6) });
        Grid.SetColumn(words, 1);
        row.Children.Add(words);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(row, f.Spoken);
        return row;
    }

    static FrameworkElement Secret(DeskSecretSend s)
    {
        var stack = new StackPanel { Spacing = 10 };
        var title = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        title.Children.Add(new FontIcon { Glyph = Lock, FontSize = 15, Foreground = Palette.Brush(Palette.Ask), VerticalAlignment = VerticalAlignment.Center });
        title.Children.Add(new TextBlock { Text = s.Title, FontSize = 15, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ask), VerticalAlignment = VerticalAlignment.Center });
        stack.Children.Add(title);
        // each file: only this card names them, so he knows what he allows
        var files = new StackPanel { Spacing = 6 };
        foreach (var f in s.Files)
        {
            var file = new Grid { ColumnSpacing = 10, Padding = new Thickness(10, 6, 10, 6), CornerRadius = new CornerRadius(10), Background = Palette.Brush(Palette.Raised) };
            file.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            file.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var named = new StackPanel { Spacing = 1 };
            named.Children.Add(new TextBlock { Text = f.Name, FontSize = 14, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ink), TextTrimming = TextTrimming.CharacterEllipsis, IsTextSelectionEnabled = true });
            named.Children.Add(new TextBlock { Text = f.Size, FontSize = 12, Foreground = Palette.Brush(Palette.Ink, 0.6) });
            // read character by character, so set in a typeface that keeps them apart
            var print = new TextBlock { Text = f.Fingerprint, FontSize = 12, FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas"), Foreground = Palette.Brush(Palette.Soft), VerticalAlignment = VerticalAlignment.Center, IsTextSelectionEnabled = true };
            Grid.SetColumn(print, 1);
            file.Children.Add(named);
            file.Children.Add(print);
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(file, f.Spoken);
            files.Children.Add(file);
        }
        stack.Children.Add(files);
        var rows = new Grid { ColumnSpacing = 14, RowSpacing = 6 };
        rows.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        rows.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        for (var i = 0; i < s.Rows.Length; i++)
        {
            rows.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            var label = new TextBlock { Text = s.Rows[i].Label, FontSize = 13, Foreground = Palette.Brush(Palette.Quiet) };
            var value = new TextBlock { Text = s.Rows[i].Value, FontSize = 14, Foreground = Palette.Brush(Palette.Ink), TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };
            Grid.SetRow(label, i);
            Grid.SetRow(value, i);
            Grid.SetColumn(value, 1);
            rows.Children.Add(label);
            rows.Children.Add(value);
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(value, $"{s.Rows[i].Label}: {s.Rows[i].Value}");
        }
        stack.Children.Add(rows);
        var over = DateTimeOffset.FromUnixTimeMilliseconds((long)s.Expires).ToLocalTime().ToString("t");
        stack.Children.Add(new TextBlock { Text = $"{s.Note} {s.OverAt} {over}.", FontSize = 13, Foreground = Palette.Brush(Palette.Soft, 0.85), TextWrapping = TextWrapping.Wrap });
        var card = new Border { Child = stack, Padding = new Thickness(14, 12, 14, 12), CornerRadius = new CornerRadius(16), Background = Palette.Brush(Palette.Ask, 0.06), BorderBrush = Palette.Brush(Palette.Ask, 0.35), BorderThickness = new Thickness(1) };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(card, s.Title);
        return card;
    }
}
