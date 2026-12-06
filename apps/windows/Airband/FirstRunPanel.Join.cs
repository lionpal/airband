// The first run's ways to be set up from his phone (docs/pairing-from-phone.md): on the first screen, under
// Continue, "I already use airband on my phone" skips the setup and fills the screen with the code for his phone to
// scan; on the last screen the same code sits beside Paste link. Either way the core's `JoinView` is drawn here, in
// the first run's own place, and once his computers have paired this PC the first run finishes as after a link.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FirstRunPanel
{
    readonly Button already = new() { HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 44, CornerRadius = new CornerRadius(14), FontSize = 15 };
    /// He chose to be set up from his phone: the code fills the screen in place of the steps.
    bool joining;
    /// The code drawn here, while there is one.
    JoinPanel? join;
    /// The card the code sits in beside Paste link.
    Border? joinBox;
    /// The code beside Paste link was scanned.
    bool met;

    void SetUpJoin(StackPanel foot)
    {
        already.Content = Radio.Joining.Already;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(already, Radio.Joining.Already);
        already.Click += (_, _) => StartJoining();
        // under Continue, as the second way on
        foot.Children.Insert(foot.Children.IndexOf(go) + 1, already);
    }

    void StartJoining()
    {
        joining = true;
        page.Children.Clear();
        join = new JoinPanel(radio);
        join.Closed += StopJoining;
        page.Children.Add(join);
        join.Draw(radio.Desk.JoinShow(Role.Joiner));
        Ways();
    }

    /// He cancelled, or it ended without pairing: back to the screen he was on.
    void StopJoining()
    {
        joining = false;
        join = null;
        drawnAt = null;
        radio.Refresh();
        Draw();
    }

    /// The code for his phone, beside Paste link on the last screen.
    void JoinBeside()
    {
        join = new JoinPanel(radio, 180, 20);
        join.Closed += () => { join = null; drawnAt = null; Draw(); };
        met = false;
        joinBox = new Border { Child = join, Padding = new Thickness(16), CornerRadius = new CornerRadius(16), Background = Palette.Brush(Palette.Card), BorderBrush = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(1) };
        page.Children.Add(joinBox);
        Beside(radio.Desk.JoinShow(Role.Joiner));
    }

    /// The screen he leaves had the code on it: it is let go.
    void LeaveJoin()
    {
        if (join == null || joining) return;
        join = null;
        radio.Desk.JoinCancel();
    }

    /// Draw the adding here, when the first run has it: whether it does.
    public bool DrawJoin(JoinView? v)
    {
        if (!Open || join == null) return false;
        if (v == null)
        {
            if (joining) StopJoining();
            return true;
        }
        if (joining) join.Draw(v);
        else Beside(v);
        return true;
    }

    /// The code beside Paste link is the second way, not the screen's: where it cannot be shown at all (the relay
    /// cannot be reached, or has no meetings yet) the card goes quietly, and Paste link is the way.
    void Beside(JoinView v)
    {
        if (join == null || joinBox == null) return;
        // his phone scanned it: what comes of it is shown, a failure too
        met |= v.Stage is not (JoinStage.Showing or JoinStage.Failed);
        joinBox.Visibility = v.Stage == JoinStage.Failed && !met ? Visibility.Collapsed : Visibility.Visible;
        join.Draw(v);
    }

    /// The first screen offers the way from his phone; while the code fills the screen, nothing else is offered.
    void Ways()
    {
        var first = radio.Settings?.FirstRun is { At: 0 };
        already.Visibility = first && !joining ? Visibility.Visible : Visibility.Collapsed;
        if (!joining) return;
        steps.Visibility = Visibility.Collapsed;
        go.Visibility = back.Visibility = paste.Visibility = demo.Visibility = Visibility.Collapsed;
    }
}
