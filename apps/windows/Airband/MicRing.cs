// Around the microphone while the listening model he chose is getting ready, as the Mac's MicRing
// (FeedView+Bar.swift), from the core's facts only: what is done, filled; the step under way that has nothing to
// measure it by (a wait, or the engine at work on one of its steps), shown over its span as under way, pulsing,
// never as filling. Windows' ProgressRing draws one fill and nothing else, so it is drawn here.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml.Shapes;
using uniffi.airband_radio;
using Windows.Foundation;

namespace Airband;

sealed class MicRing : Grid
{
    readonly double side, width;
    readonly Microsoft.UI.Xaml.Shapes.Path underWay = new() { Opacity = 0.15 };
    readonly Microsoft.UI.Xaml.Shapes.Path done = new() { StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round };
    readonly Storyboard pulse = new();
    (double done, double ends) shown = (-1, -1);

    /// `width` is how thick it is: thin around the small microphone beside the box he types in.
    public MicRing(double side, double width)
    {
        this.side = side;
        this.width = width;
        Width = Height = side;
        IsHitTestVisible = false;
        Visibility = Visibility.Collapsed;
        Children.Add(new Ellipse { Stroke = Palette.Brush(Palette.Raised), StrokeThickness = width });
        foreach (var p in new[] { underWay, done })
        {
            p.Stroke = Palette.Brush(Palette.Signal);
            p.StrokeThickness = width;
            Children.Add(p);
        }
        // under way: a slow breath, in and out, for as long as the step lasts
        var breathe = new DoubleAnimation { From = 0.15, To = 0.5, Duration = TimeSpan.FromSeconds(1), AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever, EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut } };
        Storyboard.SetTarget(breathe, underWay);
        Storyboard.SetTargetProperty(breathe, "Opacity");
        pulse.Children.Add(breathe);
        Unloaded += (_, _) => pulse.Stop();
        Loaded += (_, _) => { if (Visibility == Visibility.Visible && underWay.Visibility == Visibility.Visible) pulse.Begin(); };
    }

    /// As the core says, or gone once it is ready (nothing).
    public void Show(Readying? readying)
    {
        if (readying is not { } r)
        {
            Visibility = Visibility.Collapsed;
            pulse.Stop();
            shown = (-1, -1);
            return;
        }
        Visibility = Visibility.Visible;
        var now = (Math.Clamp(r.Done, 0, 1), Math.Clamp(r.StepEnds, 0, 1));
        if (now == shown) return;
        shown = now;
        done.Data = Arc(0, now.Item1);
        var pulsing = now.Item2 > now.Item1;
        underWay.Data = pulsing ? Arc(now.Item1, now.Item2) : null;
        underWay.Visibility = pulsing ? Visibility.Visible : Visibility.Collapsed;
        if (pulsing) pulse.Begin(); else pulse.Stop();
    }

    /// The ring from `from` to `to` of the way round, from the top, clockwise. Nothing when it is no length.
    Geometry? Arc(double from, double to)
    {
        if (to - from <= 0.001) return null;
        // a whole turn cannot be one arc: just short of it looks the same
        to = Math.Min(to, from + 0.9999);
        var r = (side - width) / 2;
        var c = side / 2;
        Point At(double f) => new(c + r * Math.Sin(f * 2 * Math.PI), c - r * Math.Cos(f * 2 * Math.PI));
        var figure = new PathFigure { StartPoint = At(from), IsClosed = false, IsFilled = false };
        figure.Segments.Add(new ArcSegment { Point = At(to), Size = new Size(r, r), SweepDirection = SweepDirection.Clockwise, IsLargeArc = to - from > 0.5 });
        var g = new PathGeometry();
        g.Figures.Add(figure);
        return g;
    }
}
