// Two things of how a line's words look, as the Mac's Prose.swift has them: code in a line of words stands on a
// raised ground, and a line whose words were written again (its summary in place of what came first) cross-fades,
// the old words out as the new come in, the whole block at once. Anything else that changes a line is drawn at once,
// as before; with animations turned off in Windows, the new words are simply there.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media.Animation;

namespace Airband;

static class Rewritten
{
    /// What each line's words were when it was last drawn, by its id.
    static readonly Dictionary<string, string> said = [];
    static readonly Windows.UI.ViewManagement.UISettings system = new();

    /// The words of line `id`, `now`, for the text `key`. When the line said other words when it was last drawn, the
    /// old (`was`, made from them) fade out over the new. An empty key never animates: it is not the line's own words.
    public static FrameworkElement Words(string id, string key, FrameworkElement now, Func<string, FrameworkElement> was)
    {
        said.TryGetValue(id, out var before);
        if (key.Length > 0) said[id] = key;
        if (string.IsNullOrEmpty(before) || key.Length == 0 || before == key || !system.AnimationsEnabled) return now;
        var old = was(before);
        old.IsHitTestVisible = false;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAccessibilityView(old, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        var both = new Grid();
        both.Children.Add(old);
        both.Children.Add(now);
        now.Opacity = 0;
        var story = new Storyboard();
        foreach (var (what, from, to) in new[] { (old, 1.0, 0.0), (now, 0.0, 1.0) })
        {
            var fade = new DoubleAnimation { From = from, To = to, Duration = new Duration(TimeSpan.FromSeconds(0.22)), EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut } };
            Storyboard.SetTarget(fade, what);
            Storyboard.SetTargetProperty(fade, "Opacity");
            story.Children.Add(fade);
        }
        story.Completed += (_, _) => { now.Opacity = 1; both.Children.Remove(old); };
        both.Loaded += (_, _) => story.Begin();
        return both;
    }

    /// Code inside a line of words, on a raised ground, as the Mac draws it. A run of text has no ground of its own,
    /// so the block lights the code's ranges, which keeps the words one piece to select and copy.
    public static void RaiseCode(RichTextBlock block, IEnumerable<Run> code)
    {
        var raised = code.ToHashSet();
        if (raised.Count == 0) return;
        var mark = new TextHighlighter { Background = Palette.Brush(Palette.Raised, 0.7) };
        // the ranges count the block's characters as its text has them: each paragraph ends in one more
        var at = 0;
        void Walk(InlineCollection inlines)
        {
            foreach (var inline in inlines)
            {
                switch (inline)
                {
                    case Run run:
                        if (raised.Contains(run) && run.Text.Length > 0) mark.Ranges.Add(new TextRange { StartIndex = at, Length = run.Text.Length });
                        at += run.Text.Length;
                        break;
                    case Span span:
                        Walk(span.Inlines);
                        break;
                    case LineBreak:
                        at += 1;
                        break;
                }
            }
        }
        foreach (var b in block.Blocks)
        {
            if (b is Paragraph p) Walk(p.Inlines);
            at += 1;
        }
        if (mark.Ranges.Count > 0) block.TextHighlighters.Add(mark);
    }
}
