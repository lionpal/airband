// The talking half of the box he types in, as the Mac's FeedView+Bar: the Talk button beside Send (open, it sends
// what he said), the speaker that has what arrives read aloud, the way out while he talks, and above them what is
// being said: the voice's words lit as it says them, his own as he says them, where they will go, how far the
// listening model has got, and what he said that did not go.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Input;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.System;

namespace Airband;

sealed partial class FeedPanel
{
    static DeskVoiceWords Said => Radio.VoiceWording;
    /// The keys for Talk: Ctrl+Shift+Space. Alt+Space is Windows' window menu, and Ctrl+Space switches some
    /// keyboards' input method.
    const string TalkKeys = "Ctrl+Shift+Space";

    readonly Button micButton = new() { Width = 40, Height = 40, Padding = new Thickness(0), CornerRadius = new CornerRadius(20), VerticalAlignment = VerticalAlignment.Bottom, BorderThickness = new Thickness(0) };
    readonly FontIcon micGlyph = new() { FontSize = 16 };
    readonly ProgressRing micRing = new() { Width = 48, Height = 48, IsIndeterminate = false, Minimum = 0, Maximum = 100, IsHitTestVisible = false, Visibility = Visibility.Collapsed };
    readonly ToggleButton speakerButton = new() { Width = 40, Height = 40, Padding = new Thickness(0), CornerRadius = new CornerRadius(20), VerticalAlignment = VerticalAlignment.Bottom };
    readonly FontIcon speakerGlyph = new() { FontSize = 16 };
    readonly Button cancelButton = new() { Width = 40, Height = 40, Padding = new Thickness(0), CornerRadius = new CornerRadius(20), VerticalAlignment = VerticalAlignment.Bottom, Visibility = Visibility.Collapsed, Content = new FontIcon { Glyph = "", FontSize = 14 } };
    readonly StackPanel voiceArea = new() { Spacing = 6, HorizontalAlignment = HorizontalAlignment.Stretch };
    readonly StackPanel takes = new() { Spacing = 6 };
    readonly InfoBar micProblem = new() { Severity = InfoBarSeverity.Warning, IsClosable = true };
    readonly TextBlock micHint = new() { FontStyle = Windows.UI.Text.FontStyle.Italic, Opacity = 0.45, TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center, Visibility = Visibility.Collapsed };
    readonly TextBlock voiceLine = new() { FontSize = 13, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Soft), HorizontalAlignment = HorizontalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis, Visibility = Visibility.Collapsed };
    readonly TextBlock caption = new() { FontSize = 15, FontWeight = FontWeights.Medium, TextWrapping = TextWrapping.Wrap, MaxLines = 2, TextAlignment = TextAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center, Visibility = Visibility.Collapsed };
    readonly Run captionSaid = new();
    readonly Run captionComing = new();
    readonly TextBlock aimedAt = new() { FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Soft), HorizontalAlignment = HorizontalAlignment.Center, Visibility = Visibility.Collapsed };
    readonly HyperlinkButton heard = new() { HorizontalAlignment = HorizontalAlignment.Center, Padding = new Thickness(12, 4, 12, 4), Visibility = Visibility.Collapsed };
    readonly TextBlock heardText = new() { FontSize = 16, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Ink), TextWrapping = TextWrapping.Wrap, MaxLines = 2, TextAlignment = TextAlignment.Center };
    readonly TextBlock behind = new() { FontSize = 12, Foreground = Palette.Brush(Palette.Quiet), HorizontalAlignment = HorizontalAlignment.Center, Visibility = Visibility.Collapsed };
    readonly TextBlock joined = new() { FontSize = 13, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Soft), HorizontalAlignment = HorizontalAlignment.Center, Visibility = Visibility.Collapsed };
    readonly TeachingTip speakerTip = new() { IsLightDismissEnabled = true, PreferredPlacement = TeachingTipPlacementMode.Top };
    readonly DispatcherTimer captionTimer = new() { Interval = TimeSpan.FromMilliseconds(60) };
    string takesShape = "";
    /// The microphone's hint is up: his first words, once they come, count as a turn spoken with it.
    bool micHintUp;
    /// The speaker's hint has been shown this run, and the newest line it was last looked for at.
    bool speakerHinted;
    string? lastNewest;
    bool drawingSpeaker;

    /// Into the composer: a row above it for what is being said, and the buttons beside Send.
    void HookVoice(Grid composer)
    {
        composer.RowDefinitions.Insert(0, new RowDefinition { Height = GridLength.Auto });
        foreach (var c in composer.Children.OfType<FrameworkElement>()) SetRow(c, GetRow(c) + 1);
        composer.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        captionSaid.Foreground = Palette.Brush(Palette.Ink);
        captionComing.Foreground = Palette.Brush(Palette.Quiet);
        caption.Inlines.Add(captionSaid);
        caption.Inlines.Add(captionComing);
        AutomationProperties.SetAccessibilityView(caption, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        heard.Content = heardText;
        AutomationProperties.SetName(heard, Said.EditHeard);
        // a click on his words closes the microphone and puts them in the box, to finish by hand
        heard.Click += (_, _) =>
        {
            box.Text = radio.CancelTalk();
            box.Focus(FocusState.Programmatic);
            box.SelectionStart = box.Text.Length;
        };
        micProblem.Message = "";
        var open = new Button { Content = "Open Settings" };
        open.Click += async (_, _) =>
        {
            radio.MicProblem = null;
            DrawVoice();
            await Launcher.LaunchUriAsync(new Uri("ms-settings:privacy-microphone"));
        };
        micProblem.ActionButton = open;
        micProblem.Closed += (_, _) => { radio.MicProblem = null; };
        // many of them scroll, so the box stays in view
        var takesView = new ScrollViewer { Content = takes, MaxHeight = 220, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        foreach (var e in new UIElement[] { micProblem, takesView, joined, micHint, caption, aimedAt, heard, behind, voiceLine }) voiceArea.Children.Add(e);
        SetColumnSpan(voiceArea, 3);
        composer.Children.Add(voiceArea);

        micButton.Content = micGlyph;
        micButton.Click += (_, _) => radio.Talk();
        AutomationProperties.SetAutomationId(micButton, "mic");
        var mic = new Grid { Width = 48, Height = 48, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(-4) };
        mic.Children.Add(micRing);
        micButton.HorizontalAlignment = HorizontalAlignment.Center;
        micButton.VerticalAlignment = VerticalAlignment.Center;
        mic.Children.Add(micButton);

        speakerButton.Content = speakerGlyph;
        // turned by a click, the keyboard or a screen reader alike; not when it is only being drawn as the core says
        void Turned(bool on)
        {
            if (drawingSpeaker) return;
            speakerTip.IsOpen = false;
            radio.SetCalling(on);
            if (radio.View?.Calling == true && on) Joined();
        }
        speakerButton.Checked += (_, _) => Turned(true);
        speakerButton.Unchecked += (_, _) => Turned(false);
        cancelButton.Click += (_, _) => radio.CancelTalk();
        AutomationProperties.SetName(cancelButton, Said.Cancel);
        ToolTipService.SetToolTip(cancelButton, Said.Cancel);

        speakerTip.Target = speakerButton;
        speakerTip.Subtitle = Said.SpeakerHint;
        AutomationProperties.SetAutomationId(speakerTip, "speaker-hint");
        Children.Add(speakerTip);

        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Bottom };
        buttons.Children.Add(cancelButton);
        buttons.Children.Add(speakerButton);
        buttons.Children.Add(mic);
        SetRow(buttons, 2);
        SetColumn(buttons, 2);
        composer.Children.Add(buttons);

        captionTimer.Tick += (_, _) => DrawCaption();
        radio.VoiceChanged += DrawVoice;
        Unloaded += (_, _) => captionTimer.Stop();
    }

    /// Ctrl+Shift+Space, as the Mac's Option-Space: opens the microphone, and again sends what he said.
    public KeyboardAccelerator TalkKey()
    {
        var key = new KeyboardAccelerator { Key = VirtualKey.Space, Modifiers = VirtualKeyModifiers.Control | VirtualKeyModifiers.Shift };
        key.Invoked += (_, e) =>
        {
            e.Handled = true;
            if (radio.View is not { Paired: true } view) return;
            var listening = view.Mic is MicState.Open or MicState.Reply;
            if (view.MicOpens || listening) radio.Talk();
        };
        return key;
    }

    void Joined()
    {
        joined.Text = Said.SpeakerOn;
        joined.Visibility = Visibility.Visible;
        var timer = DispatcherQueue.CreateTimer();
        timer.Interval = TimeSpan.FromSeconds(3);
        timer.IsRepeating = false;
        timer.Tick += (_, _) => joined.Visibility = Visibility.Collapsed;
        timer.Start();
    }

    void DrawVoice() { if (radio.View is { } view) DrawVoice(view); }

    void DrawVoice(DeskView view)
    {
        var mic = view.Mic;
        var listening = mic is MicState.Open or MicState.Reply;
        // the listening model he chose is getting ready, nothing else can hear him, and the microphone is shut: it
        // stays shut until it is ready, and looks it
        var waiting = !view.MicOpens && !listening;
        var readying = view.MicReadying;
        micButton.Background = Palette.Brush(listening ? Palette.Signal : waiting ? Palette.Raised : Palette.Ink);
        micGlyph.Foreground = Palette.Brush(waiting ? Palette.Soft : Palette.Ground);
        // open, it is the send button: nothing goes until he presses it
        micGlyph.Glyph = listening ? "" : "";
        micButton.IsEnabled = !waiting;
        var talk = AirbandRadioMethods.LabelWords(ButtonWords.Talk);
        var micName = listening ? Said.SendSaid : readying is { } r ? $"{talk}. {r.Line}" : talk;
        AutomationProperties.SetName(micButton, micName);
        ToolTipService.SetToolTip(micButton, $"{micName} ({TalkKeys})");
        micRing.Visibility = readying is null ? Visibility.Collapsed : Visibility.Visible;
        if (readying is { } ring) micRing.Value = ring.Done * 100;
        // while he talks, and until his words are on their way, the way out
        cancelButton.Visibility = mic == MicState.Shut ? Visibility.Collapsed : Visibility.Visible;

        // the speaker keeps its place while he talks, dimmed: nothing is read over him
        drawingSpeaker = true;
        speakerButton.IsChecked = view.Calling;
        drawingSpeaker = false;
        speakerButton.IsEnabled = !listening;
        speakerGlyph.Glyph = view.Calling ? "" : "";
        var speakerName = view.Calling ? Said.SpeakerTurnOff : Said.SpeakerTurnOn;
        AutomationProperties.SetName(speakerButton, speakerName);
        ToolTipService.SetToolTip(speakerButton, speakerName);
        if (view.Calling) { VoiceHints.SpeakerUsed(); speakerTip.IsOpen = false; }

        micProblem.Message = radio.MicProblem ?? "";
        micProblem.IsOpen = radio.MicProblem != null;

        DrawTakes(view);
        DrawSaying(view, listening, readying);
        SpeakerHint(view, listening);
    }

    /// Above the buttons: what the voice is saying, what he is saying, or where his words go. One at a time.
    void DrawSaying(DeskView view, bool listening, Readying? readying)
    {
        var said = radio.Heard;
        var open = view.Mic == MicState.Open;
        var speaking = radio.Speaking != null && said.Length == 0 && !open;
        caption.Visibility = speaking ? Visibility.Visible : Visibility.Collapsed;
        if (speaking) { DrawCaption(); captionTimer.Start(); } else captionTimer.Stop();

        // talking before the listening model is ready, with nothing to hear him meanwhile: what he says is kept,
        // and heard once it is
        string? notReady = said.Length == 0 && open && !view.MicOpens && readying is { } r ? r.Talking : null;

        // talking to nobody in particular, before his first words: how to reach one agent, or start one
        var hint = !speaking && notReady == null && said.Length == 0 && open && view.Composer.Hint is { } h && VoiceHints.MicHintDue ? h : null;
        if (hint != null)
        {
            micHint.Text = hint.Example is { } name ? $"{Said.NameAnAgent}\n{AirbandRadioMethods.MicExample(name)}" : $"{Said.StartOne}\n{Said.StartExample}";
            micHintUp = true;
        }
        else if (micHintUp && said.Length > 0)
        {
            // his first words took its place: he has used it once more
            micHintUp = false;
            VoiceHints.SpokeWithMicHint();
        }
        else if (said.Length == 0) micHintUp = false;
        micHint.Visibility = hint != null ? Visibility.Visible : Visibility.Collapsed;

        // his own words, as he says them: the end of a long sentence stays in view
        var hearing = said.Length > 0;
        heard.Visibility = hearing ? Visibility.Visible : Visibility.Collapsed;
        heardText.Text = $"“{(said.Length > 160 ? "…" + said[^160..] : said)}”";
        aimedAt.Visibility = hearing && view.Composer.To is not null ? Visibility.Visible : Visibility.Collapsed;
        aimedAt.Text = view.Composer.To is { } to ? $"to {to}" : "";
        behind.Text = Said.CatchingUp;
        behind.Visibility = hearing && radio.Behind != null ? Visibility.Visible : Visibility.Collapsed;

        // the quiet line: the composer's own line shows who he answers; else what the radio is doing
        var line = notReady ?? (view.Composer.Line is null ? AirbandRadioMethods.VoiceLine(null, radio.VoiceStatus, readying) : null);
        voiceLine.Text = line ?? "";
        voiceLine.Visibility = line != null && !speaking && !hearing ? Visibility.Visible : Visibility.Collapsed;
        // while the voice speaks or his words show, they take the place of the line under them
        if (speaking || hearing) this.line.Visibility = Visibility.Collapsed;
    }

    void DrawCaption()
    {
        if (radio.CaptionNow() is not { } now) { captionTimer.Stop(); return; }
        captionSaid.Text = now.Said;
        captionComing.Text = now.Coming;
    }

    /// What he said aloud that was not heard, or was heard and not sent: one line from the core, and what he can
    /// do with it. Each is kept until it goes or he lets it go.
    void DrawTakes(DeskView view)
    {
        var shape = string.Join("\u0001", view.Takes.Select(t => $"{t.Id}\u0002{t.Line}\u0002{t.Busy}")) + "\u0001" + radio.PlayingTake;
        if (shape == takesShape) return;
        takesShape = shape;
        takes.Children.Clear();
        foreach (var t in view.Takes)
        {
            var banner = new StackPanel { Spacing = 4, HorizontalAlignment = HorizontalAlignment.Right, Padding = new Thickness(14, 8, 14, 8), Background = Palette.Brush(Palette.Ink, 0.08), CornerRadius = new CornerRadius(16) };
            banner.Children.Add(new TextBlock { Text = t.Line, FontSize = 13, Foreground = Palette.Brush(Palette.Ask), TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Right, HorizontalAlignment = HorizontalAlignment.Right });
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, HorizontalAlignment = HorizontalAlignment.Right };
            var playing = radio.PlayingTake == t.Id;
            var id = t.Id;
            var play = new Button { Content = new FontIcon { Glyph = playing ? "" : "", FontSize = 12 }, Padding = new Thickness(8, 4, 8, 4), Background = Palette.Clear, BorderThickness = new Thickness(0) };
            AutomationProperties.SetName(play, playing ? Said.Stop : Said.Play);
            ToolTipService.SetToolTip(play, playing ? Said.Stop : Said.Play);
            play.Click += (_, _) => radio.PlayTake(id);
            row.Children.Add(play);
            // he can always let one go, even while it is being heard again
            var discard = new HyperlinkButton { Content = Said.Discard, Foreground = Palette.Brush(Palette.Quiet), FontWeight = FontWeights.SemiBold };
            discard.Click += (_, _) => radio.DiscardTake(id);
            row.Children.Add(discard);
            if (!t.Busy)
            {
                var again = new HyperlinkButton { Content = Said.TryAgain, Foreground = Palette.Brush(Palette.Ink), FontWeight = FontWeights.SemiBold };
                again.Click += (_, _) => radio.TakeAgain(id);
                row.Children.Add(again);
            }
            banner.Children.Add(row);
            AutomationProperties.SetName(banner, t.Line);
            takes.Children.Add(banner);
        }
    }

    /// His first message this run answered: the moment to say what the speaker does, once, while he has not
    /// used it lately. The core says when.
    void SpeakerHint(DeskView view, bool listening)
    {
        var newest = view.Feed.LastOrDefault()?.Id;
        if (newest == lastNewest) return;
        lastNewest = newest;
        if (speakerHinted || view.Calling || listening || radio.Reading != null || radio.Speaking != null) return;
        if (!VoiceHints.SpeakerHintDue || !AirbandRadioMethods.SpeakerHintNow(view.Feed, VoiceHints.Since)) return;
        speakerHinted = true;
        VoiceHints.SpeakerHinted();
        speakerTip.IsOpen = true;
    }
}
