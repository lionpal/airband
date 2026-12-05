// What the agents at work are doing, one at a time, as TeamTicker.swift on the Mac: picks one, types its latest
// step out quickly over the foot of the chat, holds it for a moment, takes it away, and moves on. Only what is new:
// a step an agent is still on is shown once. Nothing here is kept, and nothing moves when he has animations off.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

sealed partial class Ticker : Grid
{
    DeskWorker[] workers = [];
    /// The last step shown for each agent, by id.
    readonly Dictionary<string, string> told = [];
    int turn;
    CancellationTokenSource? running;
    readonly StackPanel line = new() { Orientation = Orientation.Horizontal, Spacing = 6 };
    readonly TextBlock shown = new() { FontSize = 12, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Soft), MaxWidth = 300, TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };
    readonly Border caret = new() { Width = 1.5, Height = 12, Background = Palette.Brush(Palette.Signal), VerticalAlignment = VerticalAlignment.Center };

    public Ticker()
    {
        HorizontalAlignment = HorizontalAlignment.Left;
        VerticalAlignment = VerticalAlignment.Bottom;
        Margin = new Thickness(28, 0, 16, 4);
        IsHitTestVisible = false;
        Visibility = Visibility.Collapsed;
        Children.Add(new Border
        {
            Padding = new Thickness(9, 5, 9, 5),
            CornerRadius = new CornerRadius(9),
            Background = new Microsoft.UI.Xaml.Media.SolidColorBrush(Windows.UI.Color.FromArgb(255, 30, 33, 34)),
            BorderBrush = new Microsoft.UI.Xaml.Media.SolidColorBrush(Windows.UI.Color.FromArgb(255, 46, 49, 51)),
            BorderThickness = new Thickness(1),
            Child = line,
        });
        // read by no screen reader: the working line under it says who is at work
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAccessibilityView(this, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        Loaded += (_, _) => { running = new CancellationTokenSource(); Run(running.Token); };
        Unloaded += (_, _) => running?.Cancel();
    }

    /// Who is at work now, as the view says.
    public void Feed(DeskWorker[] now) => workers = now;

    async void Run(CancellationToken stop)
    {
        var motion = new Windows.UI.ViewManagement.UISettings();
        try
        {
            while (!stop.IsCancellationRequested)
            {
                var busy = workers.Where(w => w.Doing != null && (!told.TryGetValue(w.Id, out var was) || was != w.Doing)).ToArray();
                if (busy.Length == 0 || !motion.AnimationsEnabled)
                {
                    await Task.Delay(700, stop);
                    continue;
                }
                var pick = busy[turn % busy.Length];
                turn++;
                var doing = pick.Doing!;
                told[pick.Id] = doing;
                line.Children.Clear();
                line.Children.Add(Marks.Badge(pick.Badge, pick.Colour, 16));
                line.Children.Add(shown);
                line.Children.Add(caret);
                shown.Text = "";
                Visibility = Visibility.Visible;
                for (var i = 1; i <= doing.Length; i++)
                {
                    shown.Text = doing[..i];
                    caret.Opacity = i / 6 % 2 == 0 ? 1 : 0;
                    await Task.Delay(18, stop);
                }
                for (var blink = 0; blink < 5; blink++)
                {
                    caret.Opacity = blink % 2 == 0 ? 0 : 1;
                    await Task.Delay(340, stop);
                }
                Visibility = Visibility.Collapsed;
                await Task.Delay(900, stop);
            }
        }
        catch (TaskCanceledException) { Visibility = Visibility.Collapsed; }
    }
}
