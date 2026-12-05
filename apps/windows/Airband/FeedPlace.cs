// Where he is in each chat, as the Mac's FeedView keeps it: a chat he scrolled back in opens again where he was
// (the line at the top of the screen, kept by what he is looking at), and one he left at its end opens at its end.
// At the end, the end stays in view as lines come and the chat changes size; scrolled back, what he is reading
// stays where it is, and a small "latest" button at the foot takes him to the newest again. What he sends himself,
// and what he said that did not go, take him to the end wherever he was.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    static readonly ReadingBackWords Back = AirbandRadioMethods.ReadingBackWords();

    ScrollViewer? scroller;
    /// Is the end of the chat in view, as last settled by where he scrolled to. The chat changing size under him (a
    /// line coming, a picture loading, the box growing) never decides he has left the end.
    bool atEnd = true;
    /// He is scrolling now: the end is not held while he moves away from it.
    bool scrolling;
    /// Just moved to another chat, and being put where he left it: that is not him scrolling.
    bool arriving;
    /// How tall the chat's content was, and how far down it he was, when a scroll last came to rest.
    double extentWas, offsetWas;
    /// Where he was in each chat he scrolled back in, by what he is looking at: the message at the top of the
    /// screen. A chat he left at its end has none, and opens at its end again.
    readonly Dictionary<string, string> places = [];
    /// What of his was on its way, and how many things he said did not go, when last drawn: more of either takes
    /// him to the end.
    string? sentWas;
    int outgoingWas, takesWas;
    /// The chat has lines: only then is there a newest to go to.
    bool hasLines;
    readonly Button latest = new()
    {
        HorizontalAlignment = HorizontalAlignment.Center,
        VerticalAlignment = VerticalAlignment.Bottom,
        Margin = new Thickness(0, 0, 0, 8),
        Height = 26,
        Padding = new Thickness(14, 0, 14, 0),
        CornerRadius = new CornerRadius(13),
        Background = Palette.Brush(Palette.Raised, 0.92),
        BorderThickness = new Thickness(0),
        Visibility = Visibility.Collapsed,
    };

    /// Called once, at the end of the constructor.
    void HookPlace()
    {
        var words = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 5 };
        words.Children.Add(new FontIcon { Glyph = "", FontSize = 10, FontWeight = FontWeights.Bold, Foreground = Palette.Brush(Palette.Soft) });
        words.Children.Add(new TextBlock { Text = Back.Latest, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Soft), VerticalAlignment = VerticalAlignment.Center });
        latest.Content = words;
        AutomationName(latest, Back.ToLatest);
        ToolTipService.SetToolTip(latest, Back.ToLatest);
        latest.Click += (_, _) => ToEnd(glide: true);
        Children.Add(latest);

        list.Loaded += (_, _) =>
        {
            if (scroller != null) return;
            scroller = Find<ScrollViewer>(list);
            if (scroller == null) return;
            extentWas = scroller.ExtentHeight;
            scroller.ViewChanged += (_, e) =>
            {
                if (e.IsIntermediate) { scrolling = true; return; }
                // He moved it: while scrolling, or by more than the chat grew or shrank by. The list keeping his
                // line where it was as lines above it are laid out moves it by just that much.
                var by = scroller.VerticalOffset - offsetWas;
                var grew = scroller.ExtentHeight - extentWas;
                var moved = scrolling || Math.Abs(by) > 1 && Math.Abs(by - grew) > 1;
                scrolling = false;
                offsetWas = scroller.VerticalOffset;
                extentWas = scroller.ExtentHeight;
                // the chat being emptied and put where he left it, on the way into another: not him
                if (arriving) return;
                var end = NearEnd();
                // the chat changed size under him and he did not move: where he is stays as it was
                if (!moved) { if (atEnd) Hold(); return; }
                atEnd = end;
                if (lastLooked is { } looked)
                {
                    if (end) places.Remove(looked);
                    else if (TopLine() is { } top) places[looked] = top;
                }
                DrawLatest();
            };
            // the chat or the room for it changed size: at the end, the end stays in view. Not when he has just
            // jumped away from it, which is told as the scroll comes to rest
            scroller.RegisterPropertyChangedCallback(ScrollViewer.ScrollableHeightProperty, (_, _) =>
            {
                if (atEnd && !scrolling) Hold();
            });
        };
    }

    bool NearEnd() => scroller is not { } s || s.VerticalOffset >= s.ScrollableHeight - 11;

    /// The message at the top of the screen, by its id: the highest whose foot is below the top of the chat.
    string? TopLine()
    {
        if (scroller == null) return null;
        var feed = radio.View is { } v ? DevSamples.With(v).Feed.Select(m => m.Id).ToHashSet() : [];
        string? found = null;
        var highest = double.MaxValue;
        foreach (var (key, was) in drawn)
        {
            if (!feed.Contains(key) || list.ContainerFromItem(was.line) is not FrameworkElement row || row.ActualHeight == 0) continue;
            var top = row.TransformToVisual(scroller).TransformPoint(new Windows.Foundation.Point(0, 0)).Y;
            if (top + row.ActualHeight > 1 && top < scroller.ViewportHeight && top < highest) { found = key; highest = top; }
        }
        return found;
    }

    /// After the lines are drawn: where the chat stands. `switched`: it is another chat, opened where he left it.
    void Follow(DeskView view, bool switched)
    {
        var sent = view.Latest is { Sending: true } l ? l.Message : null;
        var his = sent != null && sent != sentWas || view.Sending.Length > outgoingWas;
        var takes = view.Takes.Length > takesWas;
        sentWas = sent;
        outgoingWas = view.Sending.Length;
        takesWas = view.Takes.Length;
        hasLines = view.Feed.Length > 0;

        if (switched)
        {
            Arrive();
            return;
        }
        // what he says himself, and what he said that did not go, take him to the end, wherever he was
        if (his || takes) { ToEnd(glide: true); return; }
        // opened from a notification: that line is brought into view instead (FeedTop.cs)
        if (view.Opening != null) return;
        if (atEnd) Hold();
        DrawLatest();
    }

    /// Another chat: at its end at once, or where he left it, never glided to.
    void Arrive()
    {
        var place = lastLooked is { } looked && places.TryGetValue(looked, out var p) ? p : null;
        var line = place != null && drawn.TryGetValue(place, out var d) ? d.line : null;
        atEnd = line == null;
        if (line == null && lastLooked != null) places.Remove(lastLooked);
        arriving = true;
        DrawLatest();
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
        {
            if (line != null) list.ScrollIntoView(line, ScrollIntoViewAlignment.Leading);
            else Hold(sure: true);
        });
        var timer = DispatcherQueue.CreateTimer();
        timer.Interval = TimeSpan.FromMilliseconds(400);
        timer.IsRepeating = false;
        timer.Tick += (_, _) =>
        {
            arriving = false;
            // the end may have come later than the lines did: it is held once more. And lines above his place,
            // laid out since, may have moved it: it is put back at the top
            if (atEnd) Hold(sure: true);
            else if (line != null && TopLine() != place) list.ScrollIntoView(line, ScrollIntoViewAlignment.Leading);
        };
        timer.Start();
    }

    /// Keep the end in view, once what changed is laid out: unless he has moved since the last scroll came to rest,
    /// which that scroll's end will tell (`sure`: just arrived, where nothing he did is to be waited for).
    void Hold(bool sure = false)
    {
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
        {
            if (scroller is not { } s || !atEnd || scrolling || NearEndExactly(s)) return;
            if (sure || Math.Abs(s.VerticalOffset - offsetWas) < 1) s.ChangeView(null, s.ScrollableHeight, null, true);
        });
    }

    static bool NearEndExactly(ScrollViewer s) => s.VerticalOffset >= s.ScrollableHeight - 0.5;

    /// To the newest line, in a glide: the "latest" button, and what he sends.
    void ToEnd(bool glide)
    {
        atEnd = true;
        if (lastLooked != null) places.Remove(lastLooked);
        DrawLatest();
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
        {
            if (scroller is { } s) s.ChangeView(null, s.ScrollableHeight, null, !glide);
        });
    }

    /// Scrolled back, with lines in the chat: the way to the newest. Above the "connecting" sign when that shows.
    void DrawLatest()
    {
        latest.Visibility = !atEnd && hasLines && list.Visibility == Visibility.Visible ? Visibility.Visible : Visibility.Collapsed;
        latest.Margin = new Thickness(0, 0, 0, connecting.Visibility == Visibility.Visible ? 44 : 8);
    }

    static T? Find<T>(DependencyObject from) where T : DependencyObject
    {
        for (var i = 0; i < Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChildrenCount(from); i++)
        {
            var child = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChild(from, i);
            if (child is T found) return found;
            if (Find<T>(child) is { } deeper) return deeper;
        }
        return null;
    }
}
