// What he sent that is still on its way or was not delivered, at the foot of the chat, as `Unsent` in
// Messages.swift draws it on the Mac. Once it has been trying a while it says how the last try went; one not
// delivered says why, in the core's line, and stays: to try again, copy or delete, to pick who it is for, and to
// take over the agent it did not reach when the core says that can be done. And what holding one of his sent
// messages offers: copying it, and sending it to someone else.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    readonly Dictionary<string, (string shape, FrameworkElement line)> unsent = [];

    /// His messages on their way, each drawn again only when what it shows changed.
    List<FrameworkElement> Unsent(DeskView view)
    {
        var lines = new List<FrameworkElement>();
        foreach (var o in view.Sending)
        {
            var shape = string.Join("\u0001", o.Shown, o.Stage, o.NotDelivered, o.TakeOver, o.Pick, o.Trying, o.TryingSince, o.Recording,
                string.Join(",", o.Pictures.Select(p => p.OnPhone)), string.Join(",", o.Files.Select(f => f.Name + f.Sent)),
                o.TakeOver is { } t ? radio.Member(t)?.agent.Callsign : null);
            if (!unsent.TryGetValue(o.Id, out var was) || was.shape != shape) unsent[o.Id] = was = (shape, Outgoing(o));
            lines.Add(was.line);
        }
        foreach (var gone in unsent.Keys.Where(k => view.Sending.All(o => o.Id != k)).ToList()) unsent.Remove(gone);
        return lines;
    }

    FrameworkElement Outgoing(DeskOutgoing o)
    {
        var column = new StackPanel { HorizontalAlignment = HorizontalAlignment.Right, MaxWidth = 560, Margin = new Thickness(80, 6, 4, 6), Spacing = 5 };
        // what he sent with it, as this computer has it
        if (o.Pictures.Length > 0)
        {
            var pictures = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, HorizontalAlignment = HorizontalAlignment.Right, Opacity = o.NotDelivered == null ? 1 : 0.6 };
            foreach (var p in o.Pictures)
            {
                var frame = new Border { Width = 64, Height = 64, CornerRadius = new CornerRadius(10), Background = Palette.Brush(Palette.Raised) };
                if (p.OnPhone is { } path && File.Exists(path)) frame.Child = new Image { Source = new BitmapImage(new Uri(path)), Stretch = Microsoft.UI.Xaml.Media.Stretch.UniformToFill };
                pictures.Children.Add(frame);
            }
            column.Children.Add(pictures);
        }
        foreach (var f in o.Files)
        {
            var chip = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, Padding = new Thickness(10, 6, 12, 6), Background = Palette.Brush(Palette.Field), CornerRadius = new CornerRadius(10), HorizontalAlignment = HorizontalAlignment.Right };
            chip.Children.Add(new FontIcon { Glyph = "", FontSize = 14 });
            chip.Children.Add(new TextBlock { Text = f.Name, FontSize = 13, VerticalAlignment = VerticalAlignment.Center });
            chip.Children.Add(new TextBlock { Text = f.Sent is { } sent and < 1 ? $"{sent:P0}" : Prepare.Size(f.Bytes), FontSize = 12, Opacity = 0.6, VerticalAlignment = VerticalAlignment.Center });
            column.Children.Add(chip);
        }
        // cut to five lines, from the start: a click opens it, another closes it
        var words = new TextBlock { Text = o.Shown, TextWrapping = TextWrapping.Wrap, FontSize = 14, MaxLines = 5, TextTrimming = TextTrimming.CharacterEllipsis };
        var bubble = new Border
        {
            Child = words,
            Background = Palette.Brush(Palette.Raised),
            Opacity = o.NotDelivered == null ? 0.75 : 0.6,
            CornerRadius = new CornerRadius(16),
            Padding = new Thickness(14, 9, 14, 9),
            HorizontalAlignment = HorizontalAlignment.Right,
        };
        bubble.Tapped += (_, _) => words.MaxLines = words.MaxLines == 0 ? 5 : 0;
        if (o.Shown.Length > 0 || (o.Pictures.Length == 0 && o.Files.Length == 0)) column.Children.Add(bubble);

        if (o.NotDelivered is { } why)
        {
            column.Children.Add(Small(why, Palette.Ask));
            var acts = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 18, HorizontalAlignment = HorizontalAlignment.Right };
            acts.Children.Add(Act(Said.Delete, Palette.Quiet, () => radio.DiscardUnsent(o)));
            acts.Children.Add(Act(Said.Copy, Palette.Quiet, () => Radio.Copy(o.Text)));
            acts.Children.Add(o.Pick ? Act(Said.PickAgent, Palette.Ink, () => radio.PickFor(o)) : Act(Said.TryAgain, Palette.Ink, () => radio.SendAgain(o)));
            column.Children.Add(acts);
            if (o.TakeOver is { } id && radio.Member(id)?.agent is { } agent)
            {
                column.Children.Add(Act(Said.TakeOverAndSend, Palette.Ink, async () =>
                {
                    if (await Confirm(Said.TakeOverAndSendMeans, agent.Callsign, Said.TakeOverAndSend)) radio.TakeOverAndSend(o);
                }));
            }
        }
        else if (o.Stage == Stage.Left)
        {
            column.Children.Add(Small(Said.WaitingForComputer, Palette.Quiet));
        }
        else if (o.Trying is { } trying)
        {
            column.Children.Add(Small(AirbandRadioMethods.TryingLine(o.TryingSince is { } since ? Marks.Time(since) : null, trying), Palette.Quiet));
        }
        AutomationName(column, $"{(o.NotDelivered == null ? Said.OnItsWayLabel : Said.NotDeliveredLabel)}: {o.Shown}");
        return column;
    }

    static TextBlock Small(string text, Windows.UI.Color colour) => new() { Text = text, FontSize = 12, Foreground = Palette.Brush(colour), TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Right, HorizontalAlignment = HorizontalAlignment.Right };

    static HyperlinkButton Act(string text, Windows.UI.Color colour, Action act)
    {
        var button = new HyperlinkButton { Content = text, FontSize = 13, FontWeight = FontWeights.SemiBold, Padding = new Thickness(0), Foreground = Palette.Brush(colour), HorizontalAlignment = HorizontalAlignment.Right };
        button.Click += (_, _) => act();
        return button;
    }
}

/// What holding (right-clicking) one of his sent messages offers, as on the Mac: copy it, or send the same words
/// to someone else.
static class Mine
{
    public static MenuFlyout Menu(Radio radio, ChatMessage m)
    {
        var menu = new MenuFlyout();
        var copy = new MenuFlyoutItem { Text = Radio.Composing.Copy, Icon = new FontIcon { Glyph = "" } };
        // the whole of a long one, when it has been fetched
        copy.Click += (_, _) => Radio.Copy(radio.View?.Whole.TryGetValue(m.Id, out var w) == true && w is DeskWhole.Here here ? here.Text : m.Text);
        menu.Items.Add(copy);
        var others = new MenuFlyoutSubItem { Text = Radio.Composing.SendToSomeoneElse, Icon = new FontIcon { Glyph = "" } };
        menu.Items.Add(others);
        // the agents as they are when it opens
        menu.Opening += (_, _) =>
        {
            others.Items.Clear();
            foreach (var room in radio.View?.Rooms ?? [])
                foreach (var agent in room.Members)
                {
                    var item = new MenuFlyoutItem { Text = agent.Callsign };
                    var to = agent.Id;
                    item.Click += (_, _) => radio.Resend(m, to);
                    others.Items.Add(item);
                }
            others.IsEnabled = others.Items.Count > 0;
        };
        return menu;
    }
}
