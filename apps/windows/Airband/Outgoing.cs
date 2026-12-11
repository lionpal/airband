// What he sent that is still on its way or was not delivered, at the foot of the chat, as `Unsent` in
// Messages.swift draws it on the Mac. Once it has been trying a while it says how the last try went; one not
// delivered says why, in the core's line, and stays: to play it again when he said it aloud, to try again, copy or
// delete, to pick who it is for, and to take over the agent it did not reach when the core says that can be done.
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
                o.TakeOver is { } t ? radio.Member(t)?.agent.Callsign : null, radio.PlayingTake == o.Id);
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
            // read as one thing, "3 pictures", as on the Mac
            var pictures = new ReadAsOne { Orientation = Orientation.Horizontal, Spacing = 6, HorizontalAlignment = HorizontalAlignment.Right, Opacity = o.NotDelivered == null ? 1 : 0.6 };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(pictures, AirbandRadioMethods.PicturesWords((uint)o.Pictures.Length));
            foreach (var p in o.Pictures)
            {
                var frame = new Border { Width = 64, Height = 64, CornerRadius = new CornerRadius(12), Background = Palette.Brush(Palette.Raised) };
                // read at the size it is drawn (three pixels to each of its points at the most), never the whole photo
                if (p.OnPhone is { } path && File.Exists(path)) frame.Child = new Image { Source = new BitmapImage { DecodePixelWidth = 192, DecodePixelType = DecodePixelType.Logical, UriSource = new Uri(path) }, Stretch = Microsoft.UI.Xaml.Media.Stretch.UniformToFill };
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
        // his own words, drawn as his sent lines are but faint until they have gone: fainter still when they did not.
        // Cut to five lines, from the start: a click opens it, another closes it
        var words = new TextBlock { Text = o.Shown, TextWrapping = TextWrapping.Wrap, FontSize = 16, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Ground), MaxLines = 5, TextTrimming = TextTrimming.CharacterEllipsis };
        var bubble = new Border
        {
            Child = words,
            Background = Palette.Brush(Palette.Ink, o.NotDelivered == null ? 0.45 : 0.3),
            CornerRadius = new CornerRadius(18),
            Padding = new Thickness(14, 9, 14, 9),
            HorizontalAlignment = HorizontalAlignment.Right,
        };
        bubble.Tapped += (_, _) => words.MaxLines = words.MaxLines == 0 ? 5 : 0;
        // copied however far it has got: still on its way, gone, or not delivered
        if (o.Text.Length > 0)
        {
            var copy = new MenuFlyoutItem { Text = Said.Copy, Icon = new FontIcon { Glyph = "\uE8C8" } };
            copy.Click += (_, _) => Radio.Copy(o.Text);
            var menu = new MenuFlyout();
            menu.Items.Add(copy);
            bubble.ContextFlyout = menu;
        }
        if (o.Shown.Length > 0 || (o.Pictures.Length == 0 && o.Files.Length == 0)) column.Children.Add(bubble);

        if (o.NotDelivered is { } why)
        {
            column.Children.Add(Small(why, Palette.Ask));
            var acts = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 18, HorizontalAlignment = HorizontalAlignment.Right };
            // what he said aloud: its recording, to hear again (FeedTakes.cs)
            if (o.Recording) acts.Children.Add(PlayRecording(o.Id));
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
            // tried a while and still not there: he can let it go (the core lets go of one being tried this long)
            column.Children.Add(Act(Said.Delete, Palette.Quiet, () => radio.DiscardUnsent(o)));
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
