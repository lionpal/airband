// What a question in the chat offers about its agent, as on the Mac (Answers.swift, Messages.swift): the way to
// let it go unanswered, and, when an answer from here would not count (the agent runs in a terminal of his), the
// answers to click, each of which takes the agent over first and then gives it (`takeOverAndAnswer`).
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class AgentAnswers
{
    static DeskAgentWords W => Radio.AgentWording;

    /// What of the agent a question's line shows: drawn again when it changes (a take-over under way, or failed).
    public static string Shape(ChatMessage m) =>
        m.AnswerApart && m.Agent is { } agent && Radio.Shared.Member(agent) is { } found ? AirbandRadioMethods.TakingOverLine(found.agent.TakingOver) ?? "apart" : "";

    /// In place of the answers, when an answer from here would not count: why, and the answers to click, each
    /// taking the agent over first. While it is being taken over, that is what it says. Nothing otherwise.
    public static FrameworkElement? Apart(Radio radio, ChatMessage m, bool small)
    {
        if (!m.AnswerApart || m.Agent is not { } id || radio.Member(id) is not { } found) return null;
        var agent = found.agent;
        var panel = new StackPanel { Spacing = 8, Margin = new Thickness(0, 4, 0, 2) };
        panel.Children.Add(new TextBlock { Text = AirbandRadioMethods.TakingOverLine(agent.TakingOver) ?? W.AnswerApart, FontSize = small ? 12 : 14, TextWrapping = TextWrapping.Wrap, Foreground = Palette.Brush(Palette.Soft) });
        if (agent.TakingOver is DeskTakeOver.Taking) return panel;
        var row = new WrapRow { Spacing = 6 };
        foreach (var b in AirbandRadioMethods.AnswerButtons(m.Permission, m.Options, m.Recommended))
        {
            if (small && b.Tapped is Tapped.YourCall) continue;
            var button = new Button { Content = b.Words, FontSize = small ? 12 : 14, Padding = small ? new Thickness(10, 3, 10, 4) : new Thickness(14, 6, 14, 7), CornerRadius = new CornerRadius(small ? 13 : 16) };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, b.Words);
            var tapped = b.Tapped;
            button.Click += (_, _) => new AgentActions(radio, () => button.XamlRoot).TakeOverAndAnswer(agent, m, tapped);
            row.Children.Add(button);
        }
        panel.Children.Add(row);
        return panel;
    }

    /// The small cross in the corner of a question waiting on him: let it go without answering it.
    public static Button Ignore(Radio radio, ChatMessage m)
    {
        var button = new Button
        {
            Content = new FontIcon { Glyph = "", FontSize = 11 },
            Width = 28,
            Height = 28,
            Padding = new Thickness(0),
            CornerRadius = new CornerRadius(14),
            Background = Palette.Brush(Palette.Raised),
            BorderThickness = new Thickness(0),
            Foreground = Palette.Brush(Palette.Soft),
            HorizontalAlignment = HorizontalAlignment.Right,
            VerticalAlignment = VerticalAlignment.Top,
            // in the room the card keeps at its right
            Margin = new Thickness(0, 0, -36, 0),
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, W.IgnoreQuestion);
        ToolTipService.SetToolTip(button, W.IgnoreQuestion);
        button.Click += (_, _) => radio.Dismiss(m);
        return button;
    }
}
