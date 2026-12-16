// The window's title bar, as the top of the Mac's window (FeedView+Top.swift): the logo opens the agents menu, and becomes a
// house while he talks straight to his computer on the same network; the sign by it, while some of his computers
// cannot be reached and another can, opens a flyout that says which and tries again. Windows drags the window by
// its title bar, so those two are marked as the parts of it that take clicks. And the window's keys that go with
// them: Escape closes Settings, as it closes the Mac's sheet; Ctrl+V on the pairing screen pastes the link. A team
// or agent clicked again in the list goes back to everyone, as a second tap does on the Mac (AgentsMenu.swift).
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.System;

namespace Airband;

public sealed partial class MainWindow
{
    static readonly string HomeWords = AirbandRadioMethods.HomeNetworkWords();
    bool? nearWas;
    /// The item he picked in the list this moment, before the click on it is told: a click on an item he had
    /// already picked is a second one.
    string? justSelected;

    void TitleKeys()
    {
        // the window is dragged by everything in the title bar but the logo and the sign: those take clicks
        TitleItems.SizeChanged += (_, _) => Passthrough();
        Root.Loaded += (_, _) =>
        {
            Passthrough();
            Root.XamlRoot.Changed += (_, _) => Passthrough();
        };
        ToolTipService.SetToolTip(LogoButton, Nav.IsPaneOpen ? "Hide the list" : "Show the list");
        ToolTipService.SetToolTip(PaneToggle, Nav.IsPaneOpen ? "Hide the list" : "Show the list");
        AutomationProperties.SetName(PaneToggle, "Show or hide the list");
        HomeMarkHost.Child = HomeMark();

        var escape = new KeyboardAccelerator { Key = VirtualKey.Escape };
        escape.Invoked += (_, e) =>
        {
            if (!SettingsOn) return;
            e.Handled = true;
            CloseSettings();
        };
        Root.KeyboardAccelerators.Add(escape);
        // in a box Ctrl+V pastes into the box; this is only for the pairing screen, which has none
        var paste = new KeyboardAccelerator { Key = VirtualKey.V, Modifiers = VirtualKeyModifiers.Control };
        paste.Invoked += async (_, e) =>
        {
            if (radio.View?.Paired != false || SettingsOn || firstRun.Open || radio.View.Connecting) return;
            e.Handled = true;
            await pairing.PasteAndPair();
        };
        Root.KeyboardAccelerators.Add(paste);
    }

    /// Development only: AIRBAND_DEV_TITLE=near,away draws the house and the sign the demo never has, for a
    /// picture of them.
    static readonly string devTitle = Environment.GetEnvironmentVariable("AIRBAND_DEV_TITLE") ?? "";

    void DrawTitle(DeskView view)
    {
        var near = view.Near || devTitle.Contains("near");
        if (nearWas != near)
        {
            nearWas = near;
            LogoMark.Visibility = near ? Visibility.Collapsed : Visibility.Visible;
            HomeMarkHost.Visibility = near ? Visibility.Visible : Visibility.Collapsed;
            AutomationProperties.SetName(LogoButton, near ? $"airband, {HomeWords}. Show or hide the list." : "airband. Show or hide the list.");
        }
        var some = view.Paired && (view.Unreachable is DeskUnreachable.SomeAway || devTitle.Contains("away"));
        AwaySign.Visibility = some ? Visibility.Visible : Visibility.Collapsed;
        AutomationProperties.SetName(AwaySign, some ? view.CannotReach : "");
        ToolTipService.SetToolTip(AwaySign, some ? view.CannotReach : null);
        AwayWords.Text = view.CannotReach;
        AutomationProperties.SetName(AwayTryAgain, $"{view.CannotReach} {Radio.Feed.TryAgain}.");
        // once every computer answers again, or none does and the banner says so, what the sign opened goes too
        if (!some) AwayFlyout.Hide();
    }

    void LogoClicked(object sender, RoutedEventArgs e)
    {
        if (radio.View?.Paired == false) OpenSettings();
        else PaneToggleClicked(sender, e);
    }

    void AwayTryAgainClicked(object sender, RoutedEventArgs e)
    {
        radio.Reconnect();
        AwayFlyout.Hide();
    }

    /// Mark the logo and the sign as parts of the title bar that take clicks, in the window's own pixels.
    void Passthrough()
    {
        if (Root.XamlRoot is not { } root) return;
        var scale = root.RasterizationScale;
        var rects = new List<Windows.Graphics.RectInt32>();
        foreach (var part in new FrameworkElement[] { PaneToggle, LogoButton, AwaySign })
        {
            if (part.Visibility != Visibility.Visible || part.ActualWidth == 0) continue;
            var at = part.TransformToVisual(null).TransformBounds(new Windows.Foundation.Rect(0, 0, part.ActualWidth, part.ActualHeight));
            rects.Add(new Windows.Graphics.RectInt32((int)Math.Round(at.X * scale), (int)Math.Round(at.Y * scale), (int)Math.Round(at.Width * scale), (int)Math.Round(at.Height * scale)));
        }
        InputNonClientPointerSource.GetForWindowId(AppWindow.Id).SetRegionRects(NonClientRegionKind.Passthrough, [.. rects]);
    }

    /// The logo while he talks straight to his computer at home: its waves over a house where the plane was, drawn
    /// as the Mac draws it (Marks.swift's HomeMark), on a square of 512.
    static FrameworkElement HomeMark()
    {
        var canvas = new Canvas { Width = 512, Height = 512, Background = Palette.Brush(Palette.Ground) };
        const double cx = 256, cy = 350;
        foreach (var radius in new[] { 132.0, 214.0, 296.0 })
        {
            // an arc a quarter turn wide, opening upwards
            var r = radius * 0.88;
            var d = r * Math.Sqrt(0.5);
            var figure = new PathFigure { StartPoint = new Windows.Foundation.Point(cx - d, cy - d), IsClosed = false, IsFilled = false };
            figure.Segments.Add(new ArcSegment { Point = new Windows.Foundation.Point(cx + d, cy - d), Size = new Windows.Foundation.Size(r, r), SweepDirection = SweepDirection.Clockwise });
            var geometry = new PathGeometry();
            geometry.Figures.Add(figure);
            canvas.Children.Add(new Microsoft.UI.Xaml.Shapes.Path { Data = geometry, Stroke = Palette.Brush(Palette.Signal), StrokeThickness = 40 * 0.88, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round });
        }
        // the house: a roof and a body, where the plane sits
        const double top = 300, w = 104, h = 104;
        var house = new Polygon
        {
            Fill = Palette.Brush(Palette.Ink),
            Stroke = Palette.Brush(Palette.Ink),
            StrokeThickness = 8,
            StrokeLineJoin = PenLineJoin.Round,
        };
        foreach (var (x, y) in new[] { (cx, top), (cx + w / 2 + 10, top + h * 0.46), (cx + w / 2 - 9, top + h * 0.46), (cx + w / 2 - 9, top + h), (cx - w / 2 + 9, top + h), (cx - w / 2 + 9, top + h * 0.46), (cx - w / 2 - 10, top + h * 0.46) })
            house.Points.Add(new Windows.Foundation.Point(x, y));
        canvas.Children.Add(house);
        return new Viewbox { Child = canvas, Stretch = Stretch.Uniform };
    }

    // A second click on what he is looking at goes back to everyone.

    void NavInvoked(NavigationView sender, NavigationViewItemInvokedEventArgs e)
    {
        if (e.IsSettingsInvoked || e.InvokedItemContainer is not NavigationViewItem { Tag: string tag } item) return;
        // picked by this very click: the selection says so, not a second click
        if (justSelected == tag || !ReferenceEquals(item, Nav.SelectedItem) || SettingsOn) return;
        if (GridShown.On) { GridShown.On = false; return; }
        if (tag != "everyone") radio.Look();
    }

    /// Note the item just picked, until the click that picked it has been told (NavSelected calls this).
    void JustSelected(string tag)
    {
        justSelected = tag;
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => justSelected = null);
    }

    // the list is shown and hidden from the title bar's menu button, as NavigationView's own button is hidden
    void PaneToggleClicked(object sender, RoutedEventArgs e)
    {
        Nav.IsPaneOpen = !Nav.IsPaneOpen;
        ShowPluses(Nav.IsPaneOpen);
        ToolTipService.SetToolTip(PaneToggle, Nav.IsPaneOpen ? "Hide the list" : "Show the list");
        ToolTipService.SetToolTip(LogoButton, Nav.IsPaneOpen ? "Hide the list" : "Show the list");
    }
}
