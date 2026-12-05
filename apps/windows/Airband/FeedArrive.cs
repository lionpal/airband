// Lines coming into the chat, as FeedView.swift brings them on the phone and the Mac: his own line comes up from
// the box he sent it from, and anything else fades in where it lands, rising a little. Only a line new to the chat
// comes in so: one drawn again because what it shows changed stays where it is, and a chat he moves to opens still.
// With animations off in Windows' settings nothing moves.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media.Animation;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    /// The lines, what he sent and what he said that are in this chat already: only others come in.
    readonly HashSet<string> arrived = [];
    static readonly Windows.UI.ViewManagement.UISettings Motion = new();

    /// Called once, from the constructor: the list's own comings and goings are not drawn, or a line drawn again
    /// would come in again each time.
    void HookArrive() => list.ItemContainerTransitions = new TransitionCollection();

    /// After the lines are in the list: each new to this chat comes in. A chat just opened comes as it is.
    void Arrive(DeskView view, bool switched)
    {
        if (switched) arrived.Clear();
        var still = switched || !Motion.AnimationsEnabled;
        foreach (var m in view.Feed)
            if (arrived.Add(m.Id) && !still && drawn.TryGetValue(m.Id, out var line))
                // his own, just sent, comes up from the box; anything else rises a little
                ComeIn(line.line, m.His && m.Sending ? 70 : 8);
        foreach (var o in view.Sending)
            if (arrived.Add("out:" + o.Id) && !still && unsent.TryGetValue(o.Id, out var line)) ComeIn(line.line, 0);
        foreach (var t in view.Takes)
            if (arrived.Add("take:" + t.Id) && !still && drawn.TryGetValue("take:" + t.Id, out var line)) ComeIn(line.line, 0);
    }

    /// Windows' own entrance for one line, risen from `by` below; faded in only with none. Once it has played it is
    /// taken off, so the line does not come in again when the list lays it out afresh as he scrolls.
    static void ComeIn(FrameworkElement line, double by)
    {
        line.Transitions = new TransitionCollection { by > 0 ? (Transition)new EntranceThemeTransition { FromHorizontalOffset = 0, FromVerticalOffset = by, IsStaggeringEnabled = false } : new ContentThemeTransition { HorizontalOffset = 0, VerticalOffset = 0 } };
        void Played(object sender, RoutedEventArgs e)
        {
            line.Loaded -= Played;
            var timer = line.DispatcherQueue.CreateTimer();
            timer.Interval = TimeSpan.FromSeconds(1);
            timer.IsRepeating = false;
            timer.Tick += (_, _) => line.Transitions = null;
            timer.Start();
        }
        line.Loaded += Played;
    }
}
