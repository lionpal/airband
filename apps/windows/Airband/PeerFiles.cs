// Files between his agents: under a line between two agents, who sent what to whom, each file by name and size
// and a secret one marked; and on the card that asks him to let one secret file go to another agent, what it
// names, in rows: the file, who sends it, where it goes, why, and its fingerprint, with when the card is over.
// Allow and Deny are the request's own buttons (Answers.cs). The records and their words are the core's
// (desk/peer_files.rs); nothing here decides anything.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class PeerFiles
{
    /// The files a line between agents carried, when it carried any.
    static DeskTransfer? TransferOf(Radio radio, ChatMessage m) => DevSamples.Transfer(m.Id) ?? (m.Peer != null ? radio.Desk.Transfer(m.Id) : null);

    /// What a card for a secret file names, when this line is one.
    static DeskSecretSend? SecretOf(Radio radio, ChatMessage m) => DevSamples.SecretSend(m.Id) ?? (m.Permission ? radio.Desk.SecretSend(m.Id) : null);

    /// Under a line between agents: who sent what to whom.
    public static void AddTransfer(Radio radio, ChatMessage m, Panel column)
    {
        if (TransferOf(radio, m) is { } t) column.Children.Add(Transfer(t));
    }

    /// On a request for leave that is a card for a secret file: what it names.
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
        var files = new StackPanel { Spacing = 6 };
        foreach (var f in t.Files) files.Children.Add(Chip(f));
        stack.Children.Add(files);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(stack, t.Line);
        return stack;
    }

    /// One file as a chip: what kind it is, its name and size, and a secret one's mark in the colour of what waits
    /// on him.
    static FrameworkElement Chip(DeskTransferFile f)
    {
        var row = new Grid { ColumnSpacing = 10, Padding = new Thickness(12, 7, 12, 7), MinHeight = 48, MaxWidth = 320, HorizontalAlignment = HorizontalAlignment.Left, CornerRadius = new CornerRadius(14),
            Background = Palette.Brush(Palette.Raised),
            BorderBrush = f.Secret ? Palette.Brush(Palette.Ask, 0.55) : Palette.Brush(Microsoft.UI.Colors.White, 0.08), BorderThickness = new Thickness(1) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(22) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var glyph = f.Secret ? "" : f.Kind switch { FileKind.Picture => "", FileKind.Video => "", _ => "" };
        row.Children.Add(new FontIcon { Glyph = glyph, FontSize = 17, Foreground = Palette.Brush(f.Secret ? Palette.Ask : Palette.Soft), VerticalAlignment = VerticalAlignment.Center });
        var words = new StackPanel { Spacing = 1, VerticalAlignment = VerticalAlignment.Center };
        words.Children.Add(new TextBlock { Text = f.Name, FontSize = 14, FontWeight = FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis, Foreground = Palette.Brush(Palette.Ink) });
        words.Children.Add(new TextBlock { Text = f.Size, FontSize = 12, Foreground = Palette.Brush(Palette.Ink, 0.6) });
        Grid.SetColumn(words, 1);
        row.Children.Add(words);
        if (f.Mark.Length > 0)
        {
            var mark = new Border { Background = Palette.Brush(Palette.Ask, 0.18), CornerRadius = new CornerRadius(8), Padding = new Thickness(8, 2, 8, 3), VerticalAlignment = VerticalAlignment.Center,
                Child = new TextBlock { Text = f.Mark, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ask) } };
            Grid.SetColumn(mark, 2);
            row.Children.Add(mark);
        }
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(row, f.Spoken);
        return row;
    }

    static FrameworkElement Secret(DeskSecretSend s)
    {
        var stack = new StackPanel { Spacing = 10 };
        var title = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        title.Children.Add(new FontIcon { Glyph = "", FontSize = 15, Foreground = Palette.Brush(Palette.Ask), VerticalAlignment = VerticalAlignment.Center });
        title.Children.Add(new TextBlock { Text = s.Title, FontSize = 15, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ask), VerticalAlignment = VerticalAlignment.Center });
        stack.Children.Add(title);
        var rows = new Grid { ColumnSpacing = 14, RowSpacing = 6 };
        rows.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        rows.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        for (var i = 0; i < s.Rows.Length; i++)
        {
            rows.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            var label = new TextBlock { Text = s.Rows[i].Label, FontSize = 13, Foreground = Palette.Brush(Palette.Quiet) };
            var value = new TextBlock { Text = s.Rows[i].Value, FontSize = 14, Foreground = Palette.Brush(Palette.Ink), TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };
            // the fingerprint is read character by character, so it is set in a typeface that keeps them apart
            if (i == s.Rows.Length - 1) value.FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas");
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
