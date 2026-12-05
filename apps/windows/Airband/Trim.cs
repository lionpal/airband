// Trimming a video he attached, before it is sent, as Trim.swift does on the phone and the Mac: over the whole
// window, the video to watch (a click on it plays and pauses), a strip of its frames with a handle at each end of
// what is kept and the rest dimmed, a line where it is playing, and a play button that starts at the first handle
// and stops at the second. The handles drag, and take the arrow keys (Shift for larger steps). Only the kept part is
// sent. Where the ends may go, how far an arrow moves one, and whether all of it is kept, is the core's
// (`trim_start`, `trim_end`, `trim_step`, `trim_kept`).
using Microsoft.UI.Input;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
using Windows.Media.Core;
using Windows.Media.Editing;
using Windows.Media.Playback;
using Windows.System;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    /// How many frames the strip shows along the video, and how wide each is read at.
    const int TrimFrames = 8;
    const int TrimFrameSide = 160;

    void Trim(TrayItem item)
    {
        if (item.Source is not { } source || XamlRoot is null) return;
        new TrimView(this, source, item.Kept, kept => tray.Trim(item, kept)).Open(XamlRoot);
    }

    /// The trim screen for one video: open until he uses what he kept, or cancels.
    sealed class TrimView
    {
        readonly FeedPanel feed;
        readonly string source;
        readonly Action<(double, double)?> done;
        readonly MediaPlayer player;
        double length, start, end, at;
        bool playing;

        readonly TextBlock clock = new() { FontSize = 16, FontWeight = FontWeights.SemiBold, FontFamily = new FontFamily("Cascadia Mono, Consolas"), Foreground = Palette.Brush(Palette.Soft), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        readonly Button play = new() { Width = 60, Height = 60, Padding = new Thickness(0), CornerRadius = new CornerRadius(30), Background = Palette.Brush(Palette.Ink), BorderThickness = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 0, 0, 16) };
        readonly Canvas strip = new() { Height = 72, Margin = new Thickness(28, 0, 28, 26) };
        readonly Grid frames = new() { Height = 56, CornerRadius = new CornerRadius(10), Background = Palette.Brush(Palette.Raised) };
        readonly Rectangle dimBefore = new() { Height = 56, Fill = Palette.Brush(Microsoft.UI.Colors.Black, 0.6), RadiusX = 10, RadiusY = 10 };
        readonly Rectangle dimAfter = new() { Height = 56, Fill = Palette.Brush(Microsoft.UI.Colors.Black, 0.6), RadiusX = 10, RadiusY = 10 };
        readonly Border kept = new() { Height = 56, BorderBrush = Palette.Brush(Palette.Ask), BorderThickness = new Thickness(3), CornerRadius = new CornerRadius(10), IsHitTestVisible = false };
        readonly Rectangle playhead = new() { Width = 2, Height = 64, Fill = Palette.Brush(Microsoft.UI.Colors.White), IsHitTestVisible = false, Visibility = Visibility.Collapsed };
        readonly ContentControl first, last;
        Action close = () => { };

        public TrimView(FeedPanel feed, string source, (double start, double end)? was, Action<(double, double)?> done)
        {
            this.feed = feed;
            this.source = source;
            this.done = done;
            start = was?.start ?? 0;
            end = was?.end ?? 0;
            player = new MediaPlayer { Source = MediaSource.CreateFromUri(new Uri(source)), AutoPlay = false };
            first = Handle(Said.Start, true);
            last = Handle(Said.End, false);
        }

        static string Clock(double s) => $"{(int)s / 60}:{(int)s % 60:00}";
        void Seek(double seconds) => player.PlaybackSession.Position = TimeSpan.FromSeconds(seconds);

        public void Open(XamlRoot root)
        {
            var page = new Grid { Background = Palette.Brush(Microsoft.UI.Colors.Black), RequestedTheme = ElementTheme.Dark };
            page.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            page.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            page.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            page.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

            // cancel on the left, how long what is kept runs in the middle, and Use on the right
            // under the window's own title bar and its buttons, which stay over everything
            var top = new Grid { Padding = new Thickness(16, 52, 16, 0) };
            top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var cancel = new Button { Content = new FontIcon { Glyph = "îœ‘", FontSize = 14, FontWeight = FontWeights.Bold, Foreground = Palette.Brush(Palette.Ink) }, Width = 40, Height = 40, Padding = new Thickness(0), CornerRadius = new CornerRadius(20), Background = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(0) };
            AutomationName(cancel, Said.Cancel);
            ToolTipService.SetToolTip(cancel, $"{Said.Cancel} (Esc)");
            cancel.Click += (_, _) => close();
            top.Children.Add(cancel);
            Grid.SetColumn(clock, 1);
            top.Children.Add(clock);
            var use = new Button { Content = new TextBlock { Text = Said.UseKept, FontSize = 16, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ground) }, Height = 40, Padding = new Thickness(18, 0, 18, 0), CornerRadius = new CornerRadius(20), Background = Palette.Brush(Palette.Ink), BorderThickness = new Thickness(0) };
            AutomationName(use, Said.UseKept);
            use.Click += (_, _) =>
            {
                // all of it kept is the same as never trimmed: the core says what a trim keeps
                if (length > 0) done(AirbandRadioMethods.TrimKept(start, end, length) is { } t ? (t.Start, t.End) : null);
                close();
            };
            Grid.SetColumn(use, 2);
            top.Children.Add(use);
            page.Children.Add(top);

            // the video and nothing of the system's over it; a click plays and pauses
            var surface = new MediaPlayerElement { AreTransportControlsEnabled = false, Stretch = Stretch.Uniform, Margin = new Thickness(0, 12, 0, 12) };
            surface.SetMediaPlayer(player);
            surface.Tapped += (_, _) => Toggle();
            Grid.SetRow(surface, 1);
            page.Children.Add(surface);

            play.Click += (_, _) => Toggle();
            Grid.SetRow(play, 2);
            page.Children.Add(play);
            DrawPlay();

            frames.Margin = new Thickness(0, 8, 0, 8);
            for (var i = 0; i < TrimFrames; i++) frames.ColumnDefinitions.Add(new ColumnDefinition());
            strip.Children.Add(frames);
            strip.Children.Add(dimBefore);
            strip.Children.Add(dimAfter);
            strip.Children.Add(kept);
            strip.Children.Add(playhead);
            strip.Children.Add(first);
            strip.Children.Add(last);
            Canvas.SetTop(frames, 0);
            Canvas.SetTop(dimBefore, 8);
            Canvas.SetTop(dimAfter, 8);
            Canvas.SetTop(kept, 8);
            Canvas.SetTop(playhead, 4);
            strip.SizeChanged += (_, _) => Place();
            Grid.SetRow(strip, 3);
            page.Children.Add(strip);

            // the space bar plays and pauses wherever the keys are, but on a button, whose own it is
            page.KeyDown += (_, e) =>
            {
                if (e.Key != VirtualKey.Space || e.OriginalSource is Button) return;
                e.Handled = true;
                Toggle();
            };

            // it stops at the second handle; the line follows it as it plays
            player.PlaybackSession.PositionChanged += (session, _) =>
            {
                var now = session.Position.TotalSeconds;
                feed.DispatcherQueue.TryEnqueue(() =>
                {
                    at = now;
                    if (playing && at >= end) Pause();
                    Place();
                });
            };
            player.MediaOpened += (_, _) => feed.DispatcherQueue.TryEnqueue(() =>
            {
                length = player.PlaybackSession.NaturalDuration.TotalSeconds;
                if (end <= 0 || end > length) end = length;
                Seek(start);
                Place();
                _ = Frames();
            });

            close = Overlay.Cover(root, page, () =>
            {
                player.Pause();
                player.Dispose();
            });
            page.Loaded += (_, _) => play.Focus(FocusState.Programmatic);
        }

        /// One end of what is kept: an amber bar to drag along the strip, or to move with the arrow keys.
        ContentControl Handle(string name, bool isStart)
        {
            var face = new Grid { Width = 36, Height = 72, Background = Palette.Clear };
            face.Children.Add(new Rectangle { Width = 10, Height = 64, RadiusX = 4, RadiusY = 4, Fill = Palette.Brush(Palette.Ask), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center });
            face.Children.Add(new Rectangle { Width = 2, Height = 22, RadiusX = 1, RadiusY = 1, Fill = Palette.Brush(Palette.Ground, 0.7), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center });
            var handle = new ContentControl { Content = face, IsTabStop = true, UseSystemFocusVisuals = true };
            AutomationName(handle, name);
            ToolTipService.SetToolTip(handle, name);
            void Set(double seconds)
            {
                Pause();
                if (isStart) { start = AirbandRadioMethods.TrimStart(seconds, end, length); Seek(start); }
                else { end = AirbandRadioMethods.TrimEnd(seconds, start, length); Seek(end); }
                Place();
            }
            double X(PointerRoutedEventArgs e) => e.GetCurrentPoint(strip).Position.X;
            handle.PointerPressed += (_, e) =>
            {
                if (length <= 0) return;
                handle.CapturePointer(e.Pointer);
                handle.Focus(FocusState.Pointer);
                e.Handled = true;
            };
            handle.PointerMoved += (_, e) =>
            {
                if (handle.PointerCaptures?.Any(p => p.PointerId == e.Pointer.PointerId) != true || strip.ActualWidth <= 0) return;
                Set(length * X(e) / strip.ActualWidth);
            };
            handle.PointerReleased += (_, e) => handle.ReleasePointerCapture(e.Pointer);
            handle.KeyDown += (_, e) =>
            {
                if (length <= 0 || e.Key is not (VirtualKey.Left or VirtualKey.Right)) return;
                var large = InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Shift).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
                var step = AirbandRadioMethods.TrimStep(large) * (e.Key == VirtualKey.Left ? -1 : 1);
                Set((isStart ? start : end) + step);
                e.Handled = true;
            };
            return handle;
        }

        /// Everything on the strip put where the times say, and the time kept said over it.
        void Place()
        {
            var width = strip.ActualWidth;
            double X(double seconds) => length > 0 ? width * seconds / length : 0;
            frames.Width = Math.Max(0, width);
            dimBefore.Width = Math.Max(0, X(start));
            Canvas.SetLeft(dimAfter, X(end));
            dimAfter.Width = Math.Max(0, width - X(end));
            kept.Width = Math.Max(24, X(end) - X(start));
            Canvas.SetLeft(kept, X(start));
            Canvas.SetLeft(first, X(start) - 18);
            Canvas.SetLeft(last, X(end) - 18);
            playhead.Visibility = length > 0 && (playing || at > start) ? Visibility.Visible : Visibility.Collapsed;
            Canvas.SetLeft(playhead, Math.Min(Math.Max(X(at), X(start)), X(end)) - 1);
            clock.Text = length > 0 ? Clock(end - start) : "";
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(first, Clock(start));
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(last, Clock(end));
            first.IsEnabled = last.IsEnabled = length > 0;
        }

        void Pause()
        {
            player.Pause();
            playing = false;
            DrawPlay();
        }

        /// From the first handle, every time; or stopped where it is.
        void Toggle()
        {
            if (length <= 0) return;
            if (playing) { Pause(); return; }
            Seek(start);
            player.Play();
            playing = true;
            DrawPlay();
        }

        void DrawPlay()
        {
            play.Content = new FontIcon { Glyph = playing ? "î©" : "î¨", FontSize = 22, Foreground = Palette.Brush(Palette.Ground) };
            AutomationName(play, playing ? Said.Pause : Said.Play);
            ToolTipService.SetToolTip(play, $"{(playing ? Said.Pause : Said.Play)} (Space)");
        }

        /// Small frames along it, read by Windows' own media editing, off the window's thread.
        async Task Frames()
        {
            try
            {
                var file = await Windows.Storage.StorageFile.GetFileFromPathAsync(source);
                var composition = new MediaComposition();
                composition.Clips.Add(await MediaClip.CreateFromFileAsync(file));
                var times = Enumerable.Range(0, TrimFrames).Select(i => TimeSpan.FromSeconds(length * (i + 0.5) / TrimFrames)).ToList();
                var shots = await composition.GetThumbnailsAsync(times, TrimFrameSide, 0, VideoFramePrecision.NearestFrame);
                for (var i = 0; i < shots.Count && i < TrimFrames; i++)
                {
                    var picture = new BitmapImage();
                    using (var shot = shots[i]) await picture.SetSourceAsync(shot);
                    var image = new Image { Source = picture, Stretch = Stretch.UniformToFill, Height = 56 };
                    Grid.SetColumn(image, i);
                    frames.Children.Add(image);
                }
            }
            // whatever Windows' media editing said went wrong, the strip stays plain: trimming still works
            catch (Exception e)
            {
                Log.Line($"trim frames not read: {e.GetType().Name} {e.HResult:X}");
            }
        }
    }
}
