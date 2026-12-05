// What a click on the app's icon in the notification area opens: the phone's tile (Live/Tile.swift and its widget),
// as Windows' own flyouts there are, a small window over the corner of the screen that goes when he clicks
// elsewhere. It shows what the tile shows, as the core keeps it (`SharedFolder.tile`): each agent waiting on him
// with its question and the way to answer it aloud, then the news, then who is at work. Below them, Talk, and the
// way into the window.
using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using uniffi.airband_radio;

namespace Airband;

sealed class TileFlyout
{
    /// As wide as Windows' own flyouts in that corner, in the screen's units before its scale.
    const int Width = 360;
    readonly Radio radio;
    readonly Action open;
    Window? shown;

    /// `open` brings the app's window forward.
    public TileFlyout(Radio radio, Action open)
    {
        this.radio = radio;
        this.open = open;
    }

    static DeskPresenceWords Said => Presence.Words;

    /// Open it over the corner of the screen nearest the icon, or bring it back to the front. `quiet`: shown
    /// without being made the active window (development only, for a picture of it).
    public void Show(bool quiet = false)
    {
        if (shown is { } up) { up.Activate(); return; }
        var window = new Window { Title = "airband", SystemBackdrop = new DesktopAcrylicBackdrop() };
        var app = window.AppWindow;
        app.IsShownInSwitchers = false;
        if (app.Presenter is OverlappedPresenter presenter)
        {
            presenter.IsResizable = false;
            presenter.IsMaximizable = false;
            presenter.IsMinimizable = false;
            presenter.IsAlwaysOnTop = !quiet;
            presenter.SetBorderAndTitleBar(true, false);
        }
        window.Content = Body(window);
        // it goes once he is elsewhere, as a flyout does
        window.Activated += (_, e) => { if (e.WindowActivationState == WindowActivationState.Deactivated && !quiet) window.Close(); };
        window.Closed += (_, _) => { if (shown == window) shown = null; radio.Changed -= Redraw; };
        void Redraw() { if (shown == window) { window.Content = Body(window); Place(window); } }
        radio.Changed += Redraw;
        shown = window;
        Place(window);
        if (!quiet) { window.Activate(); return; }
        // development only: at the back of his windows, where a picture can still be taken of it
        app.Show(false);
        SetWindowPos(WinRT.Interop.WindowNative.GetWindowHandle(window), new IntPtr(1) /* HWND_BOTTOM */, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 /* NOSIZE NOMOVE NOACTIVATE */);
    }

    public void Close() => shown?.Close();

    /// Sized to what it shows, above the taskbar at the right of the screen the pointer is on.
    static void Place(Window window)
    {
        var app = window.AppWindow;
        var area = DisplayArea.GetFromPoint(Cursor(), DisplayAreaFallback.Primary).WorkArea;
        var scale = (window.Content?.XamlRoot?.RasterizationScale) ?? Scale(area);
        var width = (int)(Width * scale);
        // what it shows, laid out at its width with nothing to stretch it
        var list = (FrameworkElement)((Panel)window.Content!).Children[0];
        list.Measure(new Windows.Foundation.Size(Width, double.PositiveInfinity));
        var height = Math.Min((int)Math.Ceiling(list.DesiredSize.Height * scale) + 2, area.Height - (int)(24 * scale));
        var margin = (int)(12 * scale);
        app.MoveAndResize(new Windows.Graphics.RectInt32(area.X + area.Width - width - margin, area.Y + area.Height - height - margin, width, height));
    }

    FrameworkElement Body(Window window)
    {
        var view = radio.Outside?.Tile();
        var list = new StackPanel { Spacing = 12, Padding = new Thickness(16), Width = Width, VerticalAlignment = VerticalAlignment.Top };
        var head = new Grid();
        head.Children.Add(new TextBlock { Text = "airband", FontWeight = FontWeights.SemiBold, FontSize = 14 });
        var waiting = AirbandRadioMethods.WaitingWords(view?.Waiting ?? 0);
        head.Children.Add(new TextBlock { Text = waiting, FontSize = 12, Foreground = Palette.Brush(Palette.Ask), HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Center });
        list.Children.Add(head);

        // what the largest tile shows, most pressing first
        var items = view?.Large ?? [];
        if (items.Length == 0) list.Children.Add(new TextBlock { Text = Said.Quiet, Foreground = Palette.Brush(Palette.Soft), FontSize = 13 });
        foreach (var item in items) list.Children.Add(Row(item, window));

        var foot = new Grid { ColumnSpacing = 8 };
        foot.ColumnDefinitions.Add(new ColumnDefinition());
        foot.ColumnDefinitions.Add(new ColumnDefinition());
        var talk = new Button { Content = Labelled("", Said.Talk), HorizontalAlignment = HorizontalAlignment.Stretch, Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
        AutomationProperties.SetName(talk, Said.Talk);
        // where the tile's tap goes, as the core says: talk, or answer the one waiting
        talk.Click += (_, _) => { window.Close(); Go(view?.Opens ?? new TileOpens.Talk()); };
        var into = new Button { Content = Said.Open, HorizontalAlignment = HorizontalAlignment.Stretch };
        AutomationProperties.SetName(into, Said.Open);
        into.Click += (_, _) => { window.Close(); open(); };
        Grid.SetColumn(into, 1);
        // before a computer is paired there is no one to talk to
        if (radio.View?.Paired == true) foot.Children.Add(talk);
        else Grid.SetColumn(into, 0);
        foot.Children.Add(into);
        list.Children.Add(foot);
        var face = new Grid { Children = { list }, RequestedTheme = ElementTheme.Dark };
        // sized again once laid out with its styles, which a part not yet shown does not have
        face.Loaded += (_, _) => Place(window);
        return face;
    }

    FrameworkElement Row(TileItem item, Window window)
    {
        var (line, work, colour, waiting) = item switch
        {
            TileItem.Waiting w => (w.Line, null, Palette.Ask, true),
            TileItem.News n => (n.Line, null, Palette.Team(n.Line.Colour), false),
            TileItem.Working k => ((TileLine?)null, k.Work, Palette.Team(k.Work.Colour), false),
            _ => (null, null, Palette.Quiet, false),
        };
        var (badge, callsign, text) = line is { } l ? (l.Badge, l.Callsign, l.Text) : (work!.Badge, work.Callsign, work.Doing ?? "");
        var row = new Grid { ColumnSpacing = 10 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition());
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var mark = Marks.Badge(badge, null, 26);
        mark.Background = Palette.Brush(colour);
        mark.VerticalAlignment = VerticalAlignment.Top;
        row.Children.Add(mark);
        var words = new StackPanel { Spacing = 2 };
        words.Children.Add(new TextBlock { Text = callsign, FontWeight = FontWeights.SemiBold, FontSize = 13, TextTrimming = TextTrimming.CharacterEllipsis });
        if (text.Length > 0)
            words.Children.Add(new TextBlock { Text = text, FontSize = 13, TextWrapping = TextWrapping.Wrap, MaxLines = waiting ? 3 : 2, TextTrimming = TextTrimming.CharacterEllipsis, Foreground = Palette.Brush(waiting ? Palette.Ink : Palette.Soft) });
        Grid.SetColumn(words, 1);
        row.Children.Add(words);
        if (item is TileItem.Waiting { Opens: { } opens })
        {
            var answer = new Button { Content = Labelled("", Said.Answer), VerticalAlignment = VerticalAlignment.Top };
            AutomationProperties.SetName(answer, $"{Said.Answer} {callsign}");
            answer.Click += (_, _) => { window.Close(); Go(opens); };
            Grid.SetColumn(answer, 2);
            row.Children.Add(answer);
        }
        AutomationProperties.SetName(row, text.Length > 0 ? $"{callsign}: {text}" : callsign);
        return row;
    }

    static StackPanel Labelled(string glyph, string words) => new()
    {
        Orientation = Orientation.Horizontal,
        Spacing = 6,
        Children = { new FontIcon { Glyph = glyph, FontSize = 14 }, new TextBlock { Text = words } },
    };

    /// Where a tap goes, as the core's address for it: the same way in as the phone's tile, a jump list task and a
    /// link from a browser (Opened.cs).
    void Go(TileOpens opens) => radio.Open(opens switch
    {
        TileOpens.Answer a => AirbandRadioMethods.AnswerAddress(a.Agent),
        _ => AirbandRadioMethods.TalkAddress(),
    });

    static Windows.Graphics.PointInt32 Cursor()
    {
        GetCursorPos(out var at);
        return new Windows.Graphics.PointInt32(at.X, at.Y);
    }

    static double Scale(Windows.Graphics.RectInt32 _) => GetDpiForSystem() / 96.0;

    [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
    struct Point { public int X, Y; }
    [System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool GetCursorPos(out Point point);
    [System.Runtime.InteropServices.DllImport("user32.dll")] static extern uint GetDpiForSystem();
    [System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
}
