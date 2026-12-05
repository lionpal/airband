// Reading a line of the chat aloud, as the car's "Read aloud" does (desk/car.rs), from the line's right-click menu:
// any line an agent said, and a question waiting on him also "Answer aloud", which reads it and then opens the
// microphone for his answer (Desk.AnswerAloud). In the chat itself, as on the Mac, a question's own microphone is
// "Respond" among its answers (Answers.cs).
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class ReadAloud
{
    static string ReadWords => AirbandRadioMethods.LabelWords(ButtonWords.ReadAloud);

    /// Into the line's menu, after what it already offers.
    public static void Offer(Radio radio, ChatMessage m, FrameworkElement card)
    {
        if (card.ContextFlyout is not MenuFlyout menu) card.ContextFlyout = menu = new MenuFlyout();
        if (menu.Items.Count > 0) menu.Items.Add(new MenuFlyoutSeparator());
        var read = new MenuFlyoutItem { Icon = new FontIcon { Glyph = "\uE767" }, Text = ReadWords };
        read.Click += (_, _) =>
        {
            if (radio.Reading == m.Id) radio.StopReading();
            else radio.ReadAloud(m.Id);
        };
        menu.Items.Add(read);
        menu.Opening += (_, _) => read.Text = radio.Reading == m.Id ? Radio.VoiceWording.StopReading : ReadWords;
        if (m.Open && m.Agent is { Length: > 0 } agent)
        {
            var answer = new MenuFlyoutItem { Text = Radio.VoiceWording.AnswerAloud, Icon = new FontIcon { Glyph = "\uE720" } };
            answer.Click += (_, _) => radio.AnswerAloud(agent);
            menu.Items.Add(answer);
        }
    }
}
