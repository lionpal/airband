// A device being added from one he already has (docs/pairing-from-phone.md): the code to scan, the check code to
// compare, the question, and each computer as it is added, all as the core's `JoinView` says. Drawn in the first
// run, and in a dialog everywhere else. His yes where the view asks for the owner's check goes through Windows Hello
// first (Radio.Join.cs).
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using uniffi.airband_radio;

namespace Airband;

sealed partial class JoinPanel : StackPanel
{
    readonly Radio radio;
    readonly TextBlock title;
    readonly TextBlock body = new() { FontSize = 16, Foreground = Palette.Brush(Palette.Soft), TextWrapping = TextWrapping.Wrap };
    readonly Border qr = new() { Background = new SolidColorBrush(Microsoft.UI.Colors.White), CornerRadius = new CornerRadius(16), HorizontalAlignment = HorizontalAlignment.Left };
    readonly TextBlock code = new() { FontSize = 44, FontWeight = FontWeights.SemiBold, FontFamily = new FontFamily("Cascadia Mono, Consolas"), Foreground = Palette.Brush(Palette.Signal), IsTextSelectionEnabled = true };
    readonly StackPanel computers = new() { Spacing = 6 };
    readonly Button copy = new() { MinHeight = 40 };
    readonly Button yes = new() { HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 52, CornerRadius = new CornerRadius(14), FontSize = 17, FontWeight = FontWeights.SemiBold };
    readonly HyperlinkButton no = new();
    readonly ProgressRing working = new() { IsActive = true, Width = 28, Height = 28, HorizontalAlignment = HorizontalAlignment.Left };
    /// The size the QR is drawn at, in pixels.
    readonly double side;
    string? drawnQr;
    JoinView? now;

    /// He closed it, or it ended and he said Done.
    public event Action? Closed;

    /// `centred`: the whole screen's, as the first run shows it, every line and the code on one centre line.
    public JoinPanel(Radio radio, double side = 300, double headline = 30, bool centred = false)
    {
        this.radio = radio;
        this.side = side;
        Spacing = 16;
        title = SettingsKit.Headline("", headline);
        if (centred)
        {
            title.TextAlignment = body.TextAlignment = TextAlignment.Center;
            foreach (var e in new FrameworkElement[] { qr, code, working, computers, copy, no }) e.HorizontalAlignment = HorizontalAlignment.Center;
        }
        Children.Add(title);
        Children.Add(body);
        Children.Add(qr);
        Children.Add(code);
        Children.Add(working);
        Children.Add(computers);
        Children.Add(copy);
        var foot = new StackPanel { Spacing = 10 };
        foot.Children.Add(yes);
        foot.Children.Add(no);
        Children.Add(foot);
        yes.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
        yes.Click += async (_, _) => { if (now is { } v) await radio.JoinYes(v); };
        no.Click += (_, _) =>
        {
            radio.JoinCancel();
            Closed?.Invoke();
        };
        copy.Click += (_, _) =>
        {
            if (now?.Link is not { } link) return;
            SettingsKit.Copy(link);
            copy.Content = Radio.Joining.Copied;
        };
    }

    public void Draw(JoinView v)
    {
        now = v;
        title.Text = v.Title;
        body.Text = v.Body;
        body.Visibility = Shown(v.Body);
        AutomationProperties.SetName(this, v.Title);
        if (v.Qr is { } q)
        {
            // drawn again only for a new code: the same code is the same picture
            var key = $"{q.Size}:{string.Concat(q.Dots.Select(d => d ? '1' : '0'))}";
            if (drawnQr != key)
            {
                drawnQr = key;
                qr.Child = Picture(q, side);
            }
            AutomationProperties.SetName(qr, v.Title);
        }
        qr.Visibility = v.Qr is null ? Visibility.Collapsed : Visibility.Visible;
        code.Text = v.Code ?? "";
        code.Visibility = Shown(v.Code);
        AutomationProperties.SetName(code, v.Code ?? "");
        working.Visibility = v.Stage is JoinStage.Working or JoinStage.Checking ? Visibility.Visible : Visibility.Collapsed;
        computers.Children.Clear();
        foreach (var c in v.Computers)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
            row.Children.Add(new FontIcon { Glyph = c.Added ? "" : "", FontSize = 16, Foreground = Palette.Brush(c.Added ? Palette.Signal : Palette.Quiet) });
            var words = new StackPanel();
            words.Children.Add(new TextBlock { Text = c.Name, FontSize = 15, FontWeight = FontWeights.SemiBold });
            words.Children.Add(SettingsKit.Note(c.State, 13));
            row.Children.Add(words);
            AutomationProperties.SetName(row, $"{c.Name}, {c.State}");
            computers.Children.Add(row);
        }
        computers.Visibility = v.Computers.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        copy.Visibility = v.Link is null ? Visibility.Collapsed : Visibility.Visible;
        if (v.Copy is { } copyWords && copy.Content as string != Radio.Joining.Copied) copy.Content = copyWords;
        yes.Content = v.Yes ?? "";
        yes.Visibility = Shown(v.Yes);
        AutomationProperties.SetName(yes, v.Yes ?? "");
        no.Content = v.No;
        AutomationProperties.SetName(no, v.No);
    }

    static Visibility Shown(string? text) => string.IsNullOrEmpty(text) ? Visibility.Collapsed : Visibility.Visible;

    /// The QR as dark squares on white, with the quiet margin every camera needs around it.
    static FrameworkElement Picture(JoinQr q, double side)
    {
        const int margin = 3;
        var cells = (int)q.Size + margin * 2;
        var group = new GeometryGroup { FillRule = FillRule.Nonzero };
        for (var y = 0; y < q.Size; y++)
            for (var x = 0; x < q.Size; x++)
                if (q.Dots[y * (int)q.Size + x])
                    group.Children.Add(new RectangleGeometry { Rect = new Windows.Foundation.Rect(x + margin, y + margin, 1.02, 1.02) });
        var path = new Microsoft.UI.Xaml.Shapes.Path { Data = group, Fill = new SolidColorBrush(Microsoft.UI.Colors.Black) };
        var canvas = new Canvas { Width = cells, Height = cells };
        canvas.Children.Add(path);
        return new Viewbox { Child = canvas, Width = side, Height = side, Stretch = Stretch.Uniform };
    }
}
