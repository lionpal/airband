// What comes with a line beside its words, as the Mac's Pictures.swift and AttachTray.swift draw it: a row of
// pictures (a video shows its first frame, to play), opened full size over the window; the files an agent sent,
// fetched and opened with the app Windows opens them with; the files he sent; and the web addresses, each a card
// of what it is or a small button by its site. The core fetches and keeps every file; this only shows them.
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.System;

namespace Airband;

static class Pictures
{
    /// Each picture fetched so far, by id: the file the core keeps it in, so a line drawn again shows it at once.
    static readonly Dictionary<string, string> files = [];

    /// The pictures of one line in a row, `height` tall; a click opens one full size. `still`: the few that line
    /// up with something else, no wider than their row.
    public static FrameworkElement Strip(Radio radio, ChatMessage m, double height, bool still = false)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        foreach (var p in still ? m.Pictures.Take(3) : m.Pictures)
        {
            var ratio = p.Height > 0 ? (double)p.Width / p.Height : 1;
            // a screenshot is shown whole; only a very tall or very wide picture is cropped in the row
            var width = Math.Min(Math.Max(height * ratio, height * 0.4), height * 2.4);
            if (still) width = Math.Min(width, 96);
            var frame = new Grid { Width = width, Height = height, CornerRadius = new CornerRadius(14), Background = Palette.Brush(Palette.Raised) };
            frame.Children.Add(new FontIcon { Glyph = "", FontSize = 20, Foreground = Palette.Brush(Palette.Quiet) });
            var image = new Image { Stretch = Stretch.UniformToFill };
            frame.Children.Add(image);
            Show(radio, m, p, image, (int)(width * 2));
            if (p.Seconds is { } seconds)
                frame.Children.Add(new Border
                {
                    Background = Palette.Brush(Microsoft.UI.Colors.Black, 0.5), CornerRadius = new CornerRadius(8), Padding = new Thickness(5, 2, 5, 2), Margin = new Thickness(5),
                    HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Bottom,
                    Child = new TextBlock { Text = TimeSpan.FromSeconds(seconds).ToString(@"m\:ss"), FontSize = 11, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Microsoft.UI.Colors.White) },
                });
            if (p.Video != null && p.Sent == null)
                frame.Children.Add(new Border
                {
                    Width = 36, Height = 36, CornerRadius = new CornerRadius(18), Background = Palette.Brush(Microsoft.UI.Colors.Black, 0.45),
                    HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center,
                    Child = new FontIcon { Glyph = "", FontSize = 15, Foreground = Palette.Brush(Microsoft.UI.Colors.White) },
                });
            if (p.Sent is { } sent)
                frame.Children.Add(new ProgressRing { IsIndeterminate = false, Value = sent * 100, Width = 26, Height = 26, Foreground = Palette.Brush(Microsoft.UI.Colors.White) });
            var button = new Button { Content = frame, Padding = new Thickness(0), BorderThickness = new Thickness(0), Background = Palette.Clear, CornerRadius = new CornerRadius(14) };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, p.Video == null ? Radio.Feed.Picture : Radio.Feed.Video);
            var id = p.Id;
            button.Click += (_, _) => Viewer.Open(radio, m, id, button.XamlRoot);
            row.Children.Add(button);
        }
        if (still) return row;
        return new ScrollViewer { Content = row, HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollMode = ScrollMode.Auto, VerticalScrollMode = ScrollMode.Disabled, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled };
    }

    /// The file a picture is in, once the app has it: his own, or one fetched from his computer. Nothing before.
    public static string? FileOf(ChatPicture p) => p.OnPhone ?? (files.TryGetValue(p.Id, out var had) && File.Exists(had) ? had : null);

    /// One picture into an image, decoded no larger than `side` pixels across: his own from the phone's copy, an
    /// agent's fetched from his computer. `full`, for the viewer: his computer's copy of one of his own is fetched
    /// too, and the sharper of the two shown (a line sent before his own kept the photo whole had only its small
    /// picture here).
    public static async void Show(Radio radio, ChatMessage m, ChatPicture p, Image image, int side, bool full = false)
    {
        var path = p.OnPhone ?? (files.TryGetValue(p.Id, out var had) ? had : await radio.Picture(m.Id, p.Id));
        if (full && p.OnPhone is { } here)
        {
            var fetched = files.TryGetValue(p.Id, out var kept) ? kept : await radio.Picture(m.Id, p.Id);
            if (fetched != null && File.Exists(fetched))
            {
                files[p.Id] = fetched;
                if (await LongSide(fetched) > await LongSide(here)) path = fetched;
            }
        }
        if (path is null || !File.Exists(path)) return;
        if (p.OnPhone is null) files[p.Id] = path;
        // WinUI BitmapImage natively animates GIFs when DecodePixelWidth is omitted.
        image.Source = IsGif(path)
            ? new BitmapImage(new Uri(path)) { AutoPlay = true }
            : new BitmapImage(new Uri(path)) { DecodePixelWidth = side, DecodePixelType = DecodePixelType.Logical };
    }

    static bool IsGif(string path)
    {
        try
        {
            using var s = File.OpenRead(path);
            Span<byte> head = stackalloc byte[4];
            return s.Read(head) == 4 && head[0] == (byte)'G' && head[1] == (byte)'I' && head[2] == (byte)'F' && head[3] == (byte)'8';
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
    }

    /// A picture's longer side in pixels, from its file's header: nothing when it cannot be read.
    static async Task<uint> LongSide(string path)
    {
        try
        {
            var file = await Windows.Storage.StorageFile.GetFileFromPathAsync(path);
            using var stream = await file.OpenReadAsync();
            var decoder = await Windows.Graphics.Imaging.BitmapDecoder.CreateAsync(stream);
            return Math.Max(decoder.OrientedPixelWidth, decoder.OrientedPixelHeight);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or COMException or ArgumentException) { return 0; }
    }

    /// The long side a picture is decoded at full screen: as large as it was sent, up to this.
    public const int FullSide = 4096;

    // The files that come with a line

    /// The files an agent sent, each a chip by its name and size: a click fetches it from his computer, with a ring
    /// while it comes, then opens it with the app Windows opens such files with. Once fetched it opens at once.
    public static FrameworkElement AgentFiles(Radio radio, ChatMessage m, DeskView view)
    {
        var column = new StackPanel { Spacing = 6 };
        foreach (var f in m.Files)
        {
            DeskVideo? fetching = f.Id is { } id && view.Files.TryGetValue(id, out var state) ? state : null;
            var chip = Chip(f.Name, Size(f.Bytes), fetching is DeskVideo.Loading l ? l.Got : null, (fetching as DeskVideo.Failed)?.Why);
            var button = new Button { Content = chip, Padding = new Thickness(0), BorderThickness = new Thickness(0), Background = Palette.Clear, CornerRadius = new CornerRadius(14), IsEnabled = f.Id != null };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, $"{Radio.Feed.File}, {f.Name}, {Size(f.Bytes)}");
            var file = f;
            button.Click += (_, _) => OpenFile(radio, m, file);
            column.Children.Add(button);
        }
        return column;
    }

    /// The files he sent with a line, as chips: a ring while one is on its way.
    public static FrameworkElement SentFiles(IEnumerable<ChatFile> sent)
    {
        var column = new StackPanel { Spacing = 6, HorizontalAlignment = HorizontalAlignment.Right };
        foreach (var f in sent)
        {
            var chip = Chip(f.Name, Size(f.Bytes), f.Sent, null);
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(chip, $"{Radio.Feed.File}, {f.Name}, {Size(f.Bytes)}");
            column.Children.Add(chip);
        }
        return column;
    }

    static FrameworkElement Chip(string name, string size, double? going, string? why)
    {
        var row = new Grid { ColumnSpacing = 10, Padding = new Thickness(12, 8, 16, 8), MinHeight = 56, MaxWidth = 260, HorizontalAlignment = HorizontalAlignment.Left, Background = Palette.Brush(Palette.Raised), CornerRadius = new CornerRadius(14), BorderBrush = Palette.Brush(Microsoft.UI.Colors.White, 0.08), BorderThickness = new Thickness(1) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(26) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var mark = new Grid { VerticalAlignment = VerticalAlignment.Center };
        mark.Children.Add(new FontIcon { Glyph = "", FontSize = 20, Foreground = Palette.Brush(Palette.Soft), Opacity = going is null ? 1 : 0.35 });
        if (going is { } got) mark.Children.Add(new ProgressRing { IsIndeterminate = false, Value = Math.Max(4, got * 100), Width = 22, Height = 22, Foreground = Palette.Brush(Palette.Ink) });
        row.Children.Add(mark);
        var words = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        words.Children.Add(new TextBlock { Text = name, FontSize = 15, FontWeight = FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis, Foreground = Palette.Brush(Palette.Ink) });
        words.Children.Add(new TextBlock { Text = size, FontSize = 13, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Ink, 0.6) });
        if (why != null) words.Children.Add(new TextBlock { Text = why, FontSize = 13, Foreground = Palette.Brush(Palette.Ask), TextWrapping = TextWrapping.Wrap, MaxLines = 2 });
        Grid.SetColumn(words, 1);
        row.Children.Add(words);
        return row;
    }

    /// The file he clicked, while it is fetched: opened once the core has it here.
    static readonly HashSet<string> opening = [];

    static void OpenFile(Radio radio, ChatMessage m, ChatFile f)
    {
        if (f.Id is not { } id) return;
        if (radio.View?.Files.TryGetValue(id, out var state) == true && state is DeskVideo.Here here)
        {
            Launch(here.Path);
            return;
        }
        opening.Add(id);
        radio.OpenFile(m, f);
    }

    /// After the view changed: a file he clicked that has come is opened.
    public static void Follow(DeskView view)
    {
        foreach (var id in opening.ToList())
        {
            if (!view.Files.TryGetValue(id, out var state)) continue;
            if (state is DeskVideo.Here here) Launch(here.Path);
            if (state is not DeskVideo.Loading) opening.Remove(id);
        }
    }

    static async void Launch(string path)
    {
        try { await Launcher.LaunchFileAsync(await Windows.Storage.StorageFile.GetFileFromPathAsync(path)); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or COMException) { Log.Line($"open file: {e.Message}"); }
    }

    [DllImport("shlwapi.dll", CharSet = CharSet.Unicode)]
    static extern int StrFormatByteSizeEx(ulong size, int flags, StringBuilder into, uint room);

    /// A size as Windows says one ("2.4 MB"), as the Mac has the system say it.
    public static string Size(ulong bytes)
    {
        var into = new StringBuilder(32);
        // rounded to the digit shown
        return StrFormatByteSizeEx(bytes, 1, into, (uint)into.Capacity) == 0 ? into.ToString() : $"{bytes} bytes";
    }

    // The web addresses that go with a line

    /// One the maker's tool said what it is (a pull request, a published page): a card with what it is called and
    /// what kind of thing it is. Any other: a small button by its site. Every kind drawn alike, from the core.
    public static FrameworkElement Links(ChatMessage m)
    {
        var column = new StackPanel { Spacing = 8 };
        var plain = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        foreach (var link in m.Links)
        {
            if (link.Kind.Length == 0 && link.Title.Length == 0)
            {
                var words = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
                words.Children.Add(new TextBlock { Text = link.Host.Length == 0 ? "Link" : link.Host, FontSize = 15, FontWeight = FontWeights.SemiBold });
                words.Children.Add(new FontIcon { Glyph = "", FontSize = 12 });
                var pill = new Button { Content = words, Padding = new Thickness(14, 0, 14, 0), MinHeight = 44, CornerRadius = new CornerRadius(22), Background = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(0), Foreground = Palette.Brush(Palette.Ink) };
                Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(pill, "Open " + (link.Host.Length == 0 ? "the link" : link.Host));
                pill.Click += (_, _) => Open(link);
                plain.Children.Add(pill);
                continue;
            }
            var title = link.Title.Length == 0 ? link.Host : link.Title;
            var card = new Grid { ColumnSpacing = 11, MinHeight = 44 };
            card.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            card.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            card.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var glyph = AirbandRadioMethods.LinkGlyph(link.Symbol);
            if (glyph.Length > 0)
                card.Children.Add(new Border { Width = 32, Height = 32, CornerRadius = new CornerRadius(9), Background = Palette.Brush(Palette.Field), VerticalAlignment = VerticalAlignment.Center, Child = new FontIcon { Glyph = glyph, FontSize = 15, Foreground = Palette.Brush(Palette.Soft) } });
            var text = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
            text.Children.Add(new TextBlock { Text = title, FontSize = 15, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ink), TextTrimming = TextTrimming.CharacterEllipsis });
            if (link.Kind.Length > 0) text.Children.Add(new TextBlock { Text = link.Kind, FontSize = 13, Foreground = Palette.Brush(Palette.Quiet), TextTrimming = TextTrimming.CharacterEllipsis });
            Grid.SetColumn(text, 1);
            card.Children.Add(text);
            var arrow = new FontIcon { Glyph = "", FontSize = 12, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center };
            Grid.SetColumn(arrow, 2);
            card.Children.Add(arrow);
            var button = new Button { Content = card, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch, MaxWidth = 460, Padding = new Thickness(12, 9, 12, 9), CornerRadius = new CornerRadius(14), Background = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(0) };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, "Open " + string.Join(", ", new[] { title, link.Kind }.Where(s => s.Length > 0)));
            ToolTipService.SetToolTip(button, link.Address);
            button.Click += (_, _) => Open(link);
            column.Children.Add(button);
        }
        if (plain.Children.Count > 0) column.Children.Add(new ScrollViewer { Content = plain, HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollMode = ScrollMode.Auto, VerticalScrollMode = ScrollMode.Disabled });
        return column;
    }

    /// The address, handed to the app that owns such addresses, or the browser (OpenLinks.cs).
    static void Open(ChatLink link) => OpenLinks.Open(link.Address);
}

/// A line's pictures full size over the window: the arrows (and the arrow keys) go between them, a double-click
/// zooms, a click beside the picture or Escape closes it. A video plays here, from the file the core has fetched,
/// with Windows' own player controls, and waits at its start once it ends. Its buttons are in bars of their own,
/// never over the picture (a screenshot has buttons of its own): above, the pen and Close; below, the microphone
/// and the keyboard, which start his message about it (ViewerReply.cs).
sealed partial class Viewer : Grid
{
    readonly Radio radio;
    readonly ChatMessage m;
    string at;
    readonly Grid page = new();
    Action close = () => { };
    MediaPlayerElement? player;
    string? playing;

    Viewer(Radio radio, ChatMessage m, string start)
    {
        this.radio = radio;
        this.m = m;
        at = start;
        Background = Palette.Brush(Microsoft.UI.Colors.Black);
        IsTabStop = true;
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        // the pictures, between the bars and inside them only
        var pages = new Grid { Background = Palette.Brush(Microsoft.UI.Colors.Black) };
        SetRow(pages, 1);
        pages.Children.Add(page);
        Children.Add(pages);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(page, "viewer");
        // a click on the black around the picture closes it
        pages.Tapped += (_, e) => { if (ReferenceEquals(e.OriginalSource, pages) || e.OriginalSource is Grid { Tag: "around" }) close(); };

        // above: the pen, for a picture he wants to draw on (ViewerInk.cs), and Close; under the window's own
        // buttons, which sit over its top edge
        var top = new Grid { Background = Palette.Brush(Palette.Ground), BorderBrush = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(0, 0, 0, 1), Padding = new Thickness(14, 40, 14, 6) };
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.Children.Add(InkArea());
        var shut = Round("\uE711", Radio.Feed.Close, () => close());
        Grid.SetColumn(shut, 2);
        top.Children.Add(shut);
        Children.Add(top);
        if (m.Pictures.Length > 1)
        {
            var back = Round("\uE76B", Radio.Feed.Previous, () => Step(-1));
            back.HorizontalAlignment = HorizontalAlignment.Left;
            back.Margin = new Thickness(18, 0, 0, 0);
            var next = Round("\uE76C", Radio.Feed.Next, () => Step(1));
            next.HorizontalAlignment = HorizontalAlignment.Right;
            next.Margin = new Thickness(0, 0, 18, 0);
            pages.Children.Add(back);
            pages.Children.Add(next);
            Key(VirtualKey.Left, () => Step(-1));
            Key(VirtualKey.Right, () => Step(1));
        }
        // below: the microphone and the keyboard, which start his message about it (ViewerReply.cs)
        var bottom = ReplyBar();
        SetRow(bottom, 2);
        Children.Add(bottom);
        radio.Changed += Changed;
        Unloaded += (_, _) => { radio.Changed -= Changed; Stop(); };
        Draw();
    }

    public static void Open(Radio radio, ChatMessage m, string start, XamlRoot root)
    {
        var viewer = new Viewer(radio, m, start);
        viewer.close = Overlay.Cover(root, viewer, () => viewer.Stop());
    }

    void Key(VirtualKey key, Action act, VirtualKeyModifiers with = VirtualKeyModifiers.None)
    {
        var k = new Microsoft.UI.Xaml.Input.KeyboardAccelerator { Key = key, Modifiers = with };
        k.Invoked += (_, e) => { act(); e.Handled = true; };
        KeyboardAccelerators.Add(k);
    }

    static Button Round(string glyph, string name, Action act)
    {
        var b = new Button { Content = new FontIcon { Glyph = glyph, FontSize = 15, Foreground = Palette.Brush(Microsoft.UI.Colors.White) }, Width = 44, Height = 44, CornerRadius = new CornerRadius(22), Padding = new Thickness(0), Background = Palette.Brush(Microsoft.UI.Colors.White, 0.18), BorderThickness = new Thickness(0) };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(b, name);
        ToolTipService.SetToolTip(b, name);
        b.Click += (_, _) => act();
        return b;
    }

    /// The picture `by` along from the one shown, round from the last to the first.
    void Step(int by)
    {
        var i = Array.FindIndex(m.Pictures, p => p.Id == at);
        if (i < 0) return;
        at = m.Pictures[(i + by + m.Pictures.Length) % m.Pictures.Length].Id;
        Draw();
    }

    ChatPicture? Shown => m.Pictures.FirstOrDefault(p => p.Id == at) ?? m.Pictures.FirstOrDefault();

    void Changed()
    {
        // only a video's fetching changes what is shown here
        if (Shown?.Video is { } video && player == null) Draw();
    }

    void Draw()
    {
        DrawInk();
        DrawPlace();
        if (Shown is not { } p) return;
        if (p.Video is { } video)
        {
            if (playing == video.Id && player != null) return;
            Stop();
            page.Children.Clear();
            page.Tag = "around";
            var state = radio.View?.Videos.TryGetValue(video.Id, out var s) == true ? s : null;
            if (state is DeskVideo.Here here)
            {
                player = new MediaPlayerElement { AreTransportControlsEnabled = true, Stretch = Stretch.Uniform, Margin = new Thickness(72, 12, 72, 12) };
                var media = new Windows.Media.Playback.MediaPlayer { Source = Windows.Media.Core.MediaSource.CreateFromUri(new Uri(here.Path)), AutoPlay = true };
                // at its end it waits at the start, to play again
                media.MediaEnded += (sender, _) => sender.PlaybackSession.Position = TimeSpan.Zero;
                player.SetMediaPlayer(media);
                player.TransportControls.IsRepeatButtonVisible = true;
                playing = video.Id;
                page.Children.Add(player);
                return;
            }
            page.Children.Add(Still(p));
            if (state is DeskVideo.Loading l)
                page.Children.Add(new ProgressRing { IsIndeterminate = false, Value = l.Got * 100, Width = 44, Height = 44, Foreground = Palette.Brush(Microsoft.UI.Colors.White) });
            else if (state is DeskVideo.Failed f)
            {
                var box = new StackPanel { Spacing = 10, Padding = new Thickness(16), Background = Palette.Brush(Microsoft.UI.Colors.Black, 0.6), CornerRadius = new CornerRadius(14), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, MaxWidth = 420 };
                box.Children.Add(new TextBlock { Text = f.Why, FontSize = 14, TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center, Foreground = Palette.Brush(Microsoft.UI.Colors.White) });
                var again = new HyperlinkButton { Content = Radio.Feed.TryAgain, HorizontalAlignment = HorizontalAlignment.Center };
                again.Click += (_, _) => radio.OpenVideo(m, video);
                box.Children.Add(again);
                page.Children.Add(box);
            }
            if (state is null) DispatcherQueue.TryEnqueue(() => radio.OpenVideo(m, video));
            return;
        }
        Stop();
        page.Children.Clear();
        page.Tag = null;
        var picture = Still(p);
        var zoom = new ScrollViewer { ZoomMode = ZoomMode.Enabled, MinZoomFactor = 1, MaxZoomFactor = 6, HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollMode = ScrollMode.Auto, VerticalScrollMode = ScrollMode.Auto, Content = picture, Margin = new Thickness(72, 12, 72, 12) };
        zoom.DoubleTapped += (_, _) => zoom.ChangeView(null, null, zoom.ZoomFactor > 1 ? 1 : 2.5f);
        page.Children.Add(zoom);
    }

    Image Still(ChatPicture p)
    {
        var image = new Image { Stretch = Stretch.Uniform, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(image, p.Video == null ? Radio.Feed.Picture : Radio.Feed.Video);
        // as sharp as it was sent: the sharper of the copies there are, up to the viewer's size
        Pictures.Show(radio, m, p, image, Pictures.FullSide, full: true);
        // its file is here once it shows: the pen can draw on it
        image.ImageOpened += (_, _) => DrawInk();
        return image;
    }

    void Stop()
    {
        var media = player?.MediaPlayer;
        media?.Pause();
        player?.SetMediaPlayer(null);
        // made here for the one video: let go with it
        media?.Dispose();
        player = null;
        playing = null;
    }
}
