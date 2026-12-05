// The small marks that say who and how at a glance, as on the Mac: an agent's badge (its two characters on its
// team's colour) and the dot for what it is doing.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml.Shapes;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class Marks
{
    public static Border Badge(string text, byte? colour, double size = 22) => new()
    {
        Width = size,
        Height = size,
        CornerRadius = new CornerRadius(size * 0.3),
        Background = Palette.Brush(Palette.Team(colour)),
        VerticalAlignment = VerticalAlignment.Center,
        Child = new TextBlock
        {
            Text = text,
            FontSize = size * 0.5,
            FontWeight = FontWeights.Bold,
            Foreground = Palette.Brush(Palette.Ground),
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        },
    };

    /// Amber waiting on him, green at work with a ring going out, grey stopped, a hollow ring idle.
    public static FrameworkElement Dot(AgentState state, bool working = false)
    {
        var colour = state switch
        {
            AgentState.Asking => Palette.Ask,
            AgentState.Working => Palette.Signal,
            AgentState.Stalled => Palette.Quiet,
            _ => Palette.Dim,
        };
        var dot = new Ellipse
        {
            Width = 8,
            Height = 8,
            Fill = state == AgentState.Idle ? Palette.Clear : Palette.Brush(colour),
            Stroke = state == AgentState.Idle ? Palette.Brush(Palette.Dim) : null,
            StrokeThickness = 1.5,
        };
        var holder = new Grid { Width = 20, Height = 20, VerticalAlignment = VerticalAlignment.Center };
        if (state == AgentState.Working || working)
        {
            var ring = new Ellipse { Width = 8, Height = 8, Stroke = Palette.Brush(Palette.Signal, 0.6), StrokeThickness = 2, RenderTransformOrigin = new Windows.Foundation.Point(0.5, 0.5), RenderTransform = new ScaleTransform() };
            holder.Children.Add(ring);
            Pulse(ring);
        }
        holder.Children.Add(dot);
        holder.SetValue(Microsoft.UI.Xaml.Automation.AutomationProperties.NameProperty, AirbandRadioMethods.SpokenState(state));
        return holder;
    }

    static void Pulse(Ellipse ring)
    {
        var story = new Storyboard { RepeatBehavior = RepeatBehavior.Forever };
        var time = new Duration(TimeSpan.FromSeconds(1.6));
        foreach (var (property, to) in new[] { ("ScaleX", 2.4), ("ScaleY", 2.4) })
        {
            var grow = new DoubleAnimation { From = 1, To = to, Duration = time, EasingFunction = new ExponentialEase { EasingMode = EasingMode.EaseOut } };
            Storyboard.SetTarget(grow, ring.RenderTransform);
            Storyboard.SetTargetProperty(grow, property);
            story.Children.Add(grow);
        }
        var fade = new DoubleAnimation { From = 1, To = 0, Duration = time };
        Storyboard.SetTarget(fade, ring);
        Storyboard.SetTargetProperty(fade, "Opacity");
        story.Children.Add(fade);
        ring.Loaded += (_, _) => story.Begin();
        ring.Unloaded += (_, _) => story.Stop();
    }

    public static string Time(ulong ms)
    {
        var at = DateTimeOffset.FromUnixTimeMilliseconds((long)ms).ToLocalTime();
        return at.Date == DateTime.Today ? at.ToString("t") : at.ToString("MMM d, t");
    }
}
