// The answers under a question, as the core gives them (`answer_buttons`) and the Mac's Answers.swift lays them out:
// a request for leave as Allow large and green with Deny small at its side; a question that takes several answers as
// marks to set, then Send; any other as its answers (the one the agent recommends in green), then the way to answer
// in his own words and the small YO/LO that hands the decision back. When an answer from here would not count
// (`answer_apart`), why, and the answers again, each of which takes the agent over first, then his own words as ever.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class Answers
{
    /// He asked to type an answer: the box he types in takes the keys (FeedPanel).
    public static Action? TypeWanted;
    /// He asked to answer aloud, about this line: set by what opens the microphone. With nothing set the
    /// microphone's button is not drawn.
    public static Action<ChatMessage>? VoiceWanted;

    /// The answers he has marked so far of a question that takes several, by its id: kept while the line is drawn
    /// again.
    static readonly Dictionary<string, SortedSet<uint>> marked = [];

    /// The grid's small row: each answer one click away, Allow and the recommended one in green.
    public static FrameworkElement Row(Radio radio, ChatMessage m, bool small)
    {
        var row = new WrapRow { Spacing = 6, Margin = new Thickness(0, 4, 0, 2) };
        foreach (var b in AirbandRadioMethods.AnswerButtons(m.Permission, m.Options, m.Recommended))
        {
            // the small "your call" that hands the decision back stays in the chat; the grid's boxes are too small
            if (small && b.Tapped is Tapped.YourCall) continue;
            var button = new Button { Content = b.Words, FontSize = small ? 12 : 14, Padding = small ? new Thickness(10, 3, 10, 4) : new Thickness(14, 6, 14, 7), CornerRadius = new CornerRadius(small ? 13 : 16) };
            if (b.Tapped is Tapped.Allow || b.Recommended) button.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, b.Recommended ? b.Words + ", recommended" : b.Heard);
            var tapped = b.Tapped;
            button.Click += (_, _) => radio.Tap(m, tapped);
            row.Children.Add(button);
        }
        return row;
    }

    /// The chat's answers under an open question. `after` runs once he has answered here (the page of what was
    /// behind it closes).
    public static FrameworkElement Full(Radio radio, ChatMessage m, DeskView view, Action? after = null)
    {
        after ??= () => { };
        var row = AirbandRadioMethods.AnswerButtons(m.Permission, m.Options, m.Recommended);
        var buttons = row.Where(b => b.Tapped is not Tapped.YourCall).ToList();
        var handBack = row.FirstOrDefault(b => b.Tapped is Tapped.YourCall);
        // an answer from here would not count: why, and the answers that take the agent over first
        if (m.AnswerApart && m.Agent is { } id && view.Rooms.SelectMany(r => r.Members).FirstOrDefault(a => a.Id == id) is { } agent)
            return Apart(radio, m, agent, row, after);
        if (m.Permission && row.FirstOrDefault(b => b.Tapped is Tapped.Allow) is { } allow && row.FirstOrDefault(b => b.Tapped is Tapped.Deny) is { } deny)
            return Leave(radio, m, allow, deny, after);
        if (m.Multiple && buttons.Count > 0) return Several(radio, m, buttons, handBack, after);

        // three answers, or a long one, do not fit side by side: each then gets a row of its own
        var stacked = buttons.Count > 2 || buttons.Any(b => b.Words.Length > 16);
        var panel = new StackPanel { Spacing = 10 };
        var last = new Grid { ColumnSpacing = 10 };
        var inLast = stacked ? buttons.TakeLast(1).ToList() : buttons;
        if (stacked) foreach (var b in buttons.SkipLast(1)) panel.Children.Add(Choice(radio, m, b, after));
        foreach (var b in inLast) Column(last, Choice(radio, m, b, after), star: true);
        // permission to do something on his computer is a yes or a no: the core never offers it back to the agent
        if (handBack != null)
        {
            foreach (var r in Respond(radio, m, wide: buttons.Count == 0, after)) Column(last, r, star: buttons.Count == 0 && r is Button { Tag: "wide" });
            Column(last, YourCall(radio, m, handBack, after), star: false);
        }
        panel.Children.Add(last);
        return panel;
    }

    static void Column(Grid grid, FrameworkElement child, bool star)
    {
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = star ? new GridLength(1, GridUnitType.Star) : GridLength.Auto });
        Grid.SetColumn(child, grid.ColumnDefinitions.Count - 1);
        grid.Children.Add(child);
    }

    static Button Big(object content, Windows.UI.Color ground, Windows.UI.Color ink, double height = 46)
    {
        var b = new Button
        {
            Content = content,
            MinHeight = height,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Center,
            Padding = new Thickness(12, 6, 12, 6),
            CornerRadius = new CornerRadius(16),
            Background = Palette.Brush(ground),
            Foreground = Palette.Brush(ink),
            BorderThickness = new Thickness(0),
        };
        // the pointer over it keeps its colour: the system's hover would turn a green answer grey
        b.Resources["ButtonBackgroundPointerOver"] = Palette.Brush(ground, 0.85);
        b.Resources["ButtonForegroundPointerOver"] = Palette.Brush(ink);
        b.Resources["ButtonBackgroundPressed"] = Palette.Brush(ground, 0.7);
        b.Resources["ButtonForegroundPressed"] = Palette.Brush(ink);
        return b;
    }

    static TextBlock Label(string words, double size = 15, Windows.UI.Text.FontWeight? weight = null) =>
        new() { Text = words, FontSize = size, FontWeight = weight ?? FontWeights.SemiBold, TextWrapping = TextWrapping.Wrap, MaxLines = 2, TextAlignment = TextAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };

    /// One answer: green only for the one the agent itself recommended; with no recommendation, none is marked.
    static Button Choice(Radio radio, ChatMessage m, AnswerButton b, Action after)
    {
        var button = Big(Label(b.Words), b.Recommended ? Palette.Signal : Palette.Raised, b.Recommended ? Palette.Ground : Palette.Ink);
        // beside the microphone, the keyboard and "your call" an answer has little room: its words get all of it
        button.Padding = new Thickness(6, 6, 6, 6);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, b.Recommended ? b.Words + ", recommended" : b.Heard);
        var tapped = b.Tapped;
        button.Click += (_, _) => { radio.Tap(m, tapped); after(); };
        return button;
    }

    /// The one that hands the decision back to the agent, small and square at the end.
    static Button YourCall(Radio radio, ChatMessage m, AnswerButton b, Action after)
    {
        var words = new TextBlock { Text = b.Stacked ?? b.Words, FontSize = 13, FontWeight = FontWeights.ExtraBold, CharacterSpacing = 100, LineHeight = 13, TextAlignment = TextAlignment.Center };
        var button = Big(words, Palette.Raised, Palette.Ink);
        button.Width = 46;
        button.Padding = new Thickness(0);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, b.Heard);
        ToolTipService.SetToolTip(button, b.Heard);
        var tapped = b.Tapped;
        button.Click += (_, _) => { radio.Tap(m, tapped); after(); };
        return button;
    }

    /// Answer in his own words: aloud, when something here can open the microphone, and typed. Each picks this
    /// question, so what he says or types next is its answer. With no answers to click, it is the main button and
    /// says so.
    static IEnumerable<FrameworkElement> Respond(Radio radio, ChatMessage m, bool wide, Action after)
    {
        var words = Radio.Feed;
        if (VoiceWanted is { } voice)
        {
            var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            content.Children.Add(new FontIcon { Glyph = "", FontSize = 15 });
            if (wide) content.Children.Add(new TextBlock { Text = words.Respond, FontSize = 15, FontWeight = FontWeights.SemiBold });
            var mic = Big(content, wide ? Palette.Ink : Palette.Raised, wide ? Palette.Ground : Palette.Ink);
            if (wide) mic.Tag = "wide"; else { mic.Width = 46; mic.Padding = new Thickness(0); }
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(mic, words.AnswerByVoice);
            ToolTipService.SetToolTip(mic, words.AnswerByVoice);
            mic.Click += (_, _) => { radio.Pick(m.Id); after(); voice(m); };
            yield return mic;
            wide = false;
        }
        var typed = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        typed.Children.Add(new FontIcon { Glyph = "", FontSize = 16 });
        if (wide) typed.Children.Add(new TextBlock { Text = words.Respond, FontSize = 15, FontWeight = FontWeights.SemiBold });
        var keys = Big(typed, wide ? Palette.Ink : Palette.Raised, wide ? Palette.Ground : Palette.Ink);
        if (wide) keys.Tag = "wide"; else { keys.Width = 46; keys.Padding = new Thickness(0); }
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(keys, words.TypeAnswer);
        ToolTipService.SetToolTip(keys, words.TypeAnswer);
        keys.Click += (_, _) => { radio.Pick(m.Id); after(); TypeWanted?.Invoke(); };
        yield return keys;
    }

    /// A request for leave: Allow large and green, Deny small at the side. Deny is the rare answer, and a wide one
    /// was clicked by mistake; it keeps a full-size place to click.
    static FrameworkElement Leave(Radio radio, ChatMessage m, AnswerButton allow, AnswerButton deny, Action after)
    {
        var row = new Grid { ColumnSpacing = 10 };
        var yes = Big(Label(allow.Words, 16, FontWeights.Bold), Palette.Signal, Palette.Ground, 50);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(yes, allow.Heard);
        yes.Click += (_, _) => { radio.Tap(m, allow.Tapped); after(); };
        Column(row, yes, star: true);
        var no = Big(Label(deny.Words, 13), Palette.Raised, Palette.Soft, 50);
        no.MinWidth = 50;
        no.HorizontalAlignment = HorizontalAlignment.Left;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(no, deny.Heard);
        no.Click += (_, _) => { radio.Tap(m, deny.Tapped); after(); };
        Column(row, no, star: false);
        return row;
    }

    /// A question that takes several answers: each click marks one or takes its mark off, and Send sends all he
    /// marked at once. His own words, and handing it back, still answer it.
    static FrameworkElement Several(Radio radio, ChatMessage m, List<AnswerButton> buttons, AnswerButton? handBack, Action after)
    {
        if (!marked.TryGetValue(m.Id, out var on)) marked[m.Id] = on = [];
        var panel = new StackPanel { Spacing = 10 };
        var send = Big(new TextBlock { Text = Radio.Feed.Send, FontSize = 16, FontWeight = FontWeights.Bold }, Palette.Raised, Palette.Quiet);
        void Look()
        {
            var any = on.Count > 0;
            send.IsEnabled = any;
            send.Background = Palette.Brush(any ? Palette.Signal : Palette.Raised);
            send.Foreground = Palette.Brush(any ? Palette.Ground : Palette.Quiet);
        }
        // the answers are the question's options in order: the nth is the option at place n
        for (var i = 0; i < buttons.Count; i++)
        {
            var index = (uint)i;
            var b = buttons[i];
            var circle = new FontIcon { FontSize = 18, VerticalAlignment = VerticalAlignment.Center };
            var content = new Grid { ColumnSpacing = 10 };
            content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            content.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            content.Children.Add(circle);
            var words = Label(b.Words);
            words.TextAlignment = TextAlignment.Left;
            words.VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(words, 1);
            content.Children.Add(words);
            var toggle = Big(content, Palette.Raised, Palette.Ink);
            toggle.HorizontalContentAlignment = HorizontalAlignment.Stretch;
            toggle.Padding = new Thickness(14, 6, 14, 6);
            void Mark()
            {
                var set = on.Contains(index);
                circle.Glyph = set ? "" : "";
                circle.Foreground = Palette.Brush(set ? Palette.Signal : Palette.Quiet);
                Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(toggle, (b.Recommended ? b.Words + ", recommended" : b.Words) + (set ? ", marked" : ""));
            }
            Mark();
            toggle.Click += (_, _) =>
            {
                if (!on.Remove(index)) on.Add(index);
                Mark();
                Look();
            };
            panel.Children.Add(toggle);
        }
        Look();
        send.Click += (_, _) =>
        {
            radio.PickSeveral(m, on.ToArray());
            on.Clear();
            after();
        };
        var last = new Grid { ColumnSpacing = 10 };
        Column(last, send, star: true);
        if (handBack != null)
        {
            foreach (var r in Respond(radio, m, wide: false, after)) Column(last, r, star: false);
            Column(last, YourCall(radio, m, handBack, after), star: false);
        }
        panel.Children.Add(last);
        return panel;
    }

    /// In place of the answers: why one from here will not do, and the answers to click, each of which takes the
    /// agent over first and then gives it. While it is being taken over, that is what it says.
    static FrameworkElement Apart(Radio radio, ChatMessage m, DeskMember agent, AnswerButton[] row, Action after)
    {
        var words = Radio.Feed;
        var panel = new StackPanel { Spacing = 10 };
        var line = agent.TakingOver switch
        {
            DeskTakeOver.Taking => words.TakingOver,
            DeskTakeOver.Failed f => f.Why,
            _ => words.AnswerApart,
        };
        panel.Children.Add(new TextBlock { Text = line, FontSize = 14, Foreground = Palette.Brush(Palette.Soft), TextWrapping = TextWrapping.Wrap });
        // his own words, under every question: they go to the agent as any message does
        var own = new Grid { ColumnSpacing = 10 };
        foreach (var r in Respond(radio, m, wide: true, after)) Column(own, r, star: r is Button { Tag: "wide" });
        if (agent.TakingOver is DeskTakeOver.Taking) { panel.Children.Add(own); return panel; }
        foreach (var b in row)
        {
            var button = Big(Label(b.Words), Palette.Raised, Palette.Ink);
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, b.Heard);
            var tapped = b.Tapped;
            button.Click += async (_, _) =>
            {
                if (!await Overlay.Ask(button.XamlRoot, AirbandRadioMethods.TakeOverTitle(agent.Callsign), words.TakeOverAnswerLine, words.TakeOverAndAnswer)) return;
                radio.TakeOverAndAnswer(m, tapped);
                after();
            };
            panel.Children.Add(button);
        }
        panel.Children.Add(own);
        return panel;
    }
}
