// What he said aloud that was not heard, or was heard and not sent, in the chat after his lines on their way, as
// the Mac's TakeBanner (Messages.swift) draws it there: one line from the core, and what he can do with it (play it,
// let it go, try again). And the play button a recording of his carries, on a take and on a spoken line of his that
// was not delivered.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    /// The recording playing when the lines were last drawn: when it changes, the play buttons are drawn again.
    string? playingWas;

    /// Called once: a recording starting or stopping changes its button, which is a line of the chat.
    void HookTakes()
    {
        radio.VoiceChanged += () =>
        {
            if (radio.PlayingTake == playingWas) return;
            playingWas = radio.PlayingTake;
            if (radio.View is { } view) Draw(view);
        };
    }

    /// Each take as a line of the chat, kept until it goes or he lets it go.
    IEnumerable<FrameworkElement> Takes(DeskView view, Func<string, string, Func<FrameworkElement>, FrameworkElement> kept) =>
        view.Takes.Select(t => kept("take:" + t.Id, string.Join("\u0001", t.Line, t.Busy, radio.PlayingTake == t.Id), () => Take(t)));

    FrameworkElement Take(DeskTake t)
    {
        var words = Radio.VoiceWording;
        var banner = new StackPanel { Spacing = 5, HorizontalAlignment = HorizontalAlignment.Right, Padding = new Thickness(14, 9, 14, 9), Margin = new Thickness(80, 6, 4, 6), Background = Palette.Brush(Palette.Ink, 0.08), CornerRadius = new CornerRadius(18) };
        banner.Children.Add(new TextBlock { Text = t.Line, FontSize = 13, Foreground = Palette.Brush(Palette.Ask), TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Right, HorizontalAlignment = HorizontalAlignment.Right });
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 18, HorizontalAlignment = HorizontalAlignment.Right };
        row.Children.Add(PlayRecording(t.Id));
        var id = t.Id;
        // he can always let one go, even while it is being heard again
        row.Children.Add(Act(words.Discard, Palette.Quiet, () => radio.DiscardTake(id)));
        if (!t.Busy) row.Children.Add(Act(words.TryAgain, Palette.Ink, () => radio.TakeAgain(id)));
        banner.Children.Add(row);
        AutomationProperties.SetName(banner, t.Line);
        return banner;
    }

    /// Play the recording of something he said; clicked again, stop.
    Button PlayRecording(string id)
    {
        var words = Radio.VoiceWording;
        var playing = radio.PlayingTake == id;
        var play = new Button { Content = new FontIcon { Glyph = playing ? "" : "", FontSize = 13, Foreground = Palette.Brush(Palette.Ink) }, Padding = new Thickness(4), MinWidth = 0, Background = Palette.Clear, BorderThickness = new Thickness(0), VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(play, playing ? words.Stop : words.Play);
        ToolTipService.SetToolTip(play, playing ? words.Stop : words.Play);
        play.Click += (_, _) => radio.PlayTake(id);
        return play;
    }
}
