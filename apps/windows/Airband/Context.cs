// Pages over the chat, in the system's dialog, as sheets are on the Mac: everything behind one question (Answers.swift's
// ContextView), and a conversation between agents on two of his computers (Conversation.swift). The core keeps what
// each shows current while it is open (`view.context`, `view.thread`); this draws it again as it changes.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

/// Everything behind one question: what he and the agent said just before, exactly what the agent wrote, and the
/// same answers, or his own words.
static class Context
{
    public static async void Open(Radio radio, ChatMessage m, XamlRoot root)
    {
        var before = new StackPanel { Spacing = 16 };
        var question = new Border { Padding = new Thickness(16), CornerRadius = new CornerRadius(22), Background = Palette.Brush(Palette.Card) };
        var answers = new Grid();
        var page = new StackPanel { Spacing = 16 };
        page.Children.Add(before);
        if (m.Pictures.Length > 0) page.Children.Add(Pictures.Strip(radio, m, 200));
        if (m.Files.Length > 0 && radio.View is { } now) page.Children.Add(Pictures.AgentFiles(radio, m, now));
        if (m.Links.Length > 0) page.Children.Add(Pictures.Links(m));
        page.Children.Add(question);
        // Opened at the question, with what came before it above to scroll up to: brought to the top once, when the
        // page is first laid out, and from then on held where it is on the screen as what came before arrives or the
        // page is drawn again, so it never jumps under him (Answers.swift scrolls to it once, on appearing).
        question.CanBeScrollAnchor = true;
        var scroll = new ScrollViewer { Content = page, Padding = new Thickness(0, 0, 12, 0), VerticalAnchorRatio = 0 };
        var placed = false;
        question.SizeChanged += (_, _) =>
        {
            if (placed || question.ActualHeight == 0) return;
            placed = true;
            question.StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0, AnimationDesired = false });
        };
        var body = new Grid { RowSpacing = 12, MinWidth = 520 };
        body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        body.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        body.Children.Add(scroll);
        Grid.SetRow(answers, 1);
        body.Children.Add(answers);

        var dialog = new ContentDialog { Title = Radio.FromAndComputer(m), Content = body, CloseButtonText = Radio.Feed.Close, DefaultButton = ContentDialogButton.Close };
        string shape = "";
        void Draw()
        {
            if (radio.View is not { } view) return;
            var lines = view.Context ?? [];
            var current = view.Feed.FirstOrDefault(x => x.Id == m.Id) ?? m;
            var now = string.Join("\u0001", lines.Select(l => l.Id + l.Text)) + "\u0001" + radio.Whole(current) + current.Open + current.AnswerApart;
            if (now == shape) return;
            shape = now;
            before.Children.Clear();
            foreach (var b in lines)
            {
                var said = new StackPanel { Spacing = 4 };
                said.Children.Add(new TextBlock { Text = b.From, FontSize = 13, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet) });
                said.Children.Add(ProseView.Blocks(b.Text, 15, Palette.Soft));
                before.Children.Add(said);
            }
            question.Child = ProseView.Blocks(radio.Whole(current), 15, Palette.Ink);
            answers.Children.Clear();
            // the answers, and the keyboard for one of his own: each closes this and answers in the chat
            if (current.Open) answers.Children.Add(Answers.Full(radio, current, view, () => dialog.Hide()));
        }
        void Changed() => Draw();
        radio.Changed += Changed;
        radio.LoadFull(m);
        radio.ContextOpen(m.Id);
        Draw();
        await Overlay.Sheet(root, dialog, () =>
        {
            radio.Changed -= Changed;
            radio.ContextOpen(null);
        });
    }
}

/// A conversation between agents on two of his computers, opened from one of its lines: who asked whom, each
/// message in order, and where a task with no answer stands. Shown while the core has one open; closing it lets it go.
static class Conversation
{
    static bool shown;

    /// After the view changed: the page opens when the core has a conversation open and it is not up yet.
    public static void Follow(Radio radio, DeskView view, XamlRoot? root)
    {
        if (view.Thread is null || shown || root is null) return;
        shown = true;
        Open(radio, root);
    }

    static async void Open(Radio radio, XamlRoot root)
    {
        var words = Radio.Feed;
        var body = new Grid { MinWidth = 520, MinHeight = 240 };
        var dialog = new ContentDialog { Title = words.Conversation, Content = body, CloseButtonText = words.Done, DefaultButton = ContentDialogButton.Close };
        string shape = "";
        void Draw()
        {
            if (radio.View?.Thread is not { } thread) { dialog.Hide(); return; }
            var now = thread.Id + thread.State;
            if (thread.State is DeskThreadState.Here h) now += string.Join("\u0001", h.Turns.Select(t => t.Id + t.Text + t.State));
            if (now == shape) return;
            shape = now;
            body.Children.Clear();
            switch (thread.State)
            {
                case DeskThreadState.Here here:
                    dialog.Title = AirbandRadioMethods.ThreadTitle(here.Turns);
                    var list = new StackPanel { Spacing = 18, MaxWidth = 640 };
                    foreach (var t in here.Turns)
                    {
                        var turn = new StackPanel { Spacing = 6 };
                        turn.Children.Add(new TextBlock { Text = AirbandRadioMethods.ThreadTurnHead(t), FontSize = 13, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet), TextWrapping = TextWrapping.Wrap });
                        turn.Children.Add(ProseView.Blocks(t.Text, 15, Palette.Soft));
                        if (t.State is { } state) turn.Children.Add(new TextBlock { Text = AirbandRadioMethods.PeerStateWords(state), FontSize = 13, Foreground = Palette.Brush(Palette.Dim) });
                        list.Children.Add(turn);
                    }
                    body.Children.Add(new ScrollViewer { Content = list, Padding = new Thickness(0, 0, 12, 0) });
                    break;
                case DeskThreadState.Failed failed:
                    var why = new StackPanel { Spacing = 12, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, MaxWidth = 440 };
                    why.Children.Add(new TextBlock { Text = $"{words.ConversationFailed} {failed.Why}", FontSize = 15, Foreground = Palette.Brush(Palette.Ask), TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center });
                    var again = new HyperlinkButton { Content = words.TryAgain, HorizontalAlignment = HorizontalAlignment.Center };
                    again.Click += (_, _) => radio.OpenThread(thread.Id);
                    why.Children.Add(again);
                    body.Children.Add(why);
                    break;
                default:
                    body.Children.Add(new ProgressRing { IsActive = true, Width = 32, Height = 32, Foreground = Palette.Brush(Palette.Quiet) });
                    break;
            }
        }
        void Changed() => Draw();
        radio.Changed += Changed;
        Draw();
        // closed, or not shown because another dialog was up: the conversation is let go either way, rather than
        // asked to show again and again
        await Overlay.Sheet(root, dialog, () =>
        {
            radio.Changed -= Changed;
            shown = false;
            if (radio.View?.Thread != null) radio.CloseThread();
        });
    }
}
