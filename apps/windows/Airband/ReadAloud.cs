// Reading a line of the chat aloud, as the car's "Read aloud" does (desk/car.rs): any line an agent said, from its
// right-click menu; a question waiting on him also from buttons under its answers, with "Answer aloud", which reads
// it and then opens the microphone for his answer (Desk.AnswerAloud).
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class ReadAloud
{
    static string ReadWords => AirbandRadioMethods.LabelWords(ButtonWords.ReadAloud);

    /// The ways to have `m` read: its menu, and under a question its buttons.
    public static void Offer(Radio radio, ChatMessage m, FrameworkElement card, Panel column)
    {
        var read = new MenuFlyoutItem { Icon = new FontIcon { Glyph = "" } };
        read.Click += (_, _) => Toggle(radio, m.Id);
        var menu = new MenuFlyout();
        menu.Items.Add(read);
        menu.Opening += (_, _) => read.Text = radio.Reading == m.Id ? Radio.VoiceWording.StopReading : ReadWords;
        if (m.Open && m.Agent is { Length: > 0 } agent)
        {
            var answer = new MenuFlyoutItem { Text = Radio.VoiceWording.AnswerAloud, Icon = new FontIcon { Glyph = "" } };
            answer.Click += (_, _) => radio.AnswerAloud(agent);
            menu.Items.Add(answer);
        }
        card.ContextFlyout = menu;
        if (!m.Open) return;

        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        var readButton = Small("", ReadWords);
        readButton.Click += (_, _) => Toggle(radio, m.Id);
        row.Children.Add(readButton);
        if (m.Agent is { Length: > 0 } who)
        {
            var answerButton = Small("", Radio.VoiceWording.AnswerAloud);
            answerButton.Click += (_, _) => radio.AnswerAloud(who);
            row.Children.Add(answerButton);
        }
        column.Children.Add(row);
        // while it is being read, the button leaves off
        void Draw()
        {
            var reading = radio.Reading == m.Id;
            Set(readButton, reading ? "" : "", reading ? Radio.VoiceWording.StopReading : ReadWords);
        }
        readButton.Loaded += (_, _) => { radio.VoiceChanged += Draw; Draw(); };
        readButton.Unloaded += (_, _) => radio.VoiceChanged -= Draw;
    }

    static void Toggle(Radio radio, string message)
    {
        if (radio.Reading == message) radio.StopReading();
        else radio.ReadAloud(message);
    }

    static Button Small(string glyph, string words)
    {
        var b = new Button { Padding = new Thickness(10, 4, 12, 5), CornerRadius = new CornerRadius(14), FontSize = 13, Background = Palette.Clear };
        Set(b, glyph, words);
        return b;
    }

    static void Set(Button b, string glyph, string words)
    {
        var inside = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        inside.Children.Add(new FontIcon { Glyph = glyph, FontSize = 13 });
        inside.Children.Add(new TextBlock { Text = words });
        b.Content = inside;
        AutomationProperties.SetName(b, words);
    }
}
