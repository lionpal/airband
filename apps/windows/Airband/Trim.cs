// Trimming a video he attached, before it is sent, as Trim.swift does on the Mac: watch it, set where what is
// kept starts and ends, and play from the start of what is kept to its end. Only the kept part is sent. Where the
// ends may go, and whether all of it is kept, is the core's (`trim_start`, `trim_end`, `trim_kept`).
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Media.Core;
using Windows.Media.Playback;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    async void Trim(TrayItem item)
    {
        if (item.Source is not { } source) return;
        var player = new MediaPlayer { Source = MediaSource.CreateFromUri(new Uri(source)), AutoPlay = false };
        var surface = new MediaPlayerElement { Height = 200, MinWidth = 400, AreTransportControlsEnabled = false };
        surface.SetMediaPlayer(player);
        var length = 0.0;
        var start = item.Kept?.start ?? 0;
        var end = item.Kept?.end ?? 0;
        var from = new Slider { Header = Said.Start, StepFrequency = 0.1, IsEnabled = false };
        var to = new Slider { Header = Said.End, StepFrequency = 0.1, IsEnabled = false };
        var kept = new TextBlock { FontSize = 15, FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas"), HorizontalAlignment = HorizontalAlignment.Center };
        var play = new Button { Content = new FontIcon { Glyph = "" }, HorizontalAlignment = HorizontalAlignment.Center, Width = 48, Height = 48, CornerRadius = new CornerRadius(24) };
        AutomationName(from, Said.Start);
        AutomationName(to, Said.End);
        AutomationName(play, Said.Play);
        static string Clock(double s) => $"{(int)s / 60}:{(int)s % 60:00}";
        void Show() => kept.Text = length > 0 ? Clock(end - start) : "";
        var setting = false;
        void Pause()
        {
            player.Pause();
            play.Content = new FontIcon { Glyph = "" };
            AutomationName(play, Said.Play);
        }
        from.ValueChanged += (_, e) =>
        {
            if (setting) return;
            Pause();
            start = AirbandRadioMethods.TrimStart(e.NewValue, end, length);
            setting = true; from.Value = start; setting = false;
            player.PlaybackSession.Position = TimeSpan.FromSeconds(start);
            Show();
        };
        to.ValueChanged += (_, e) =>
        {
            if (setting) return;
            Pause();
            end = AirbandRadioMethods.TrimEnd(e.NewValue, start, length);
            setting = true; to.Value = end; setting = false;
            player.PlaybackSession.Position = TimeSpan.FromSeconds(end);
            Show();
        };
        // from the first end, every time, and it stops at the second
        play.Click += (_, _) =>
        {
            if (player.PlaybackSession.PlaybackState == MediaPlaybackState.Playing) { Pause(); return; }
            player.PlaybackSession.Position = TimeSpan.FromSeconds(start);
            player.Play();
            play.Content = new FontIcon { Glyph = "" };
            AutomationName(play, Said.Pause);
        };
        player.PlaybackSession.PositionChanged += (session, _) =>
        {
            if (session.PlaybackState == MediaPlaybackState.Playing && session.Position.TotalSeconds >= end) DispatcherQueue.TryEnqueue(Pause);
        };
        player.MediaOpened += (_, _) => DispatcherQueue.TryEnqueue(() =>
        {
            length = player.PlaybackSession.NaturalDuration.TotalSeconds;
            if (end <= 0 || end > length) end = length;
            setting = true;
            from.Maximum = to.Maximum = length;
            from.Value = start;
            to.Value = end;
            setting = false;
            from.IsEnabled = to.IsEnabled = true;
            player.PlaybackSession.Position = TimeSpan.FromSeconds(start);
            Show();
        });

        var panel = new StackPanel { Spacing = 10 };
        panel.Children.Add(surface);
        var playing = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 14, HorizontalAlignment = HorizontalAlignment.Center };
        kept.VerticalAlignment = VerticalAlignment.Center;
        playing.Children.Add(play);
        playing.Children.Add(kept);
        panel.Children.Add(playing);
        // the two ends side by side, the start first
        var ends = new Grid { ColumnSpacing = 16 };
        ends.ColumnDefinitions.Add(new ColumnDefinition());
        ends.ColumnDefinitions.Add(new ColumnDefinition());
        ends.Children.Add(from);
        Grid.SetColumn(to, 1);
        ends.Children.Add(to);
        panel.Children.Add(ends);
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = Said.WatchAndTrim,
            Content = panel,
            PrimaryButtonText = Said.UseKept,
            CloseButtonText = Said.Cancel,
            DefaultButton = ContentDialogButton.Primary,
        };
        ContentDialogResult answer;
        try { answer = await dialog.ShowAsync(); }
        catch (System.Runtime.InteropServices.COMException) { answer = ContentDialogResult.None; }
        player.Pause();
        player.Dispose();
        if (answer != ContentDialogResult.Primary || length <= 0) return;
        // all of it kept is the same as never trimmed: the core says what a trim keeps
        var trim = AirbandRadioMethods.TrimKept(start, end, length);
        tray.Trim(item, trim is { } t ? (t.Start, t.End) : null);
    }
}
