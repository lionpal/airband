// The talk button over a picture or video, as on the Mac (Pictures.swift): he looks at it and says what he thinks,
// and it goes to the agent that sent it. Above the button, who it goes to, then what he is saying as he says it;
// open, the button sends what he said. It is there on every line's pictures, his own too: what he says then goes
// where the core sends an answer to that line.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class Viewer
{
    readonly TextBlock talkLine = new() { FontSize = 14, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Microsoft.UI.Colors.White, 0.7), TextWrapping = TextWrapping.Wrap, MaxLines = 2, TextTrimming = TextTrimming.CharacterEllipsis, TextAlignment = TextAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center, MaxWidth = 520, Margin = new Thickness(24, 0, 24, 0) };
    readonly FontIcon talkGlyph = new() { FontSize = 28, Foreground = Palette.Brush(Palette.Ground) };
    readonly Button talkButton = new() { Width = 76, Height = 76, CornerRadius = new CornerRadius(38), Padding = new Thickness(0), BorderThickness = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Center };

    FrameworkElement TalkArea()
    {
        var area = new StackPanel { Spacing = 8, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(0, 0, 0, 26) };
        AutomationProperties.SetAccessibilityView(talkLine, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        area.Children.Add(talkLine);
        talkButton.Content = talkGlyph;
        AutomationProperties.SetAutomationId(talkButton, "viewer-talk");
        // about this line: what he says answers it
        talkButton.Click += (_, _) => radio.Talk(m.Id);
        area.Children.Add(talkButton);
        radio.VoiceChanged += DrawTalk;
        radio.Changed += DrawTalk;
        Unloaded += (_, _) => { radio.VoiceChanged -= DrawTalk; radio.Changed -= DrawTalk; };
        DrawTalk();
        return area;
    }

    void DrawTalk()
    {
        var listening = radio.View?.Mic is MicState.Open or MicState.Reply;
        var heard = radio.Heard;
        // the end of a long sentence stays in view
        var talk = AirbandRadioMethods.PictureTalk(m.From, listening, heard.Length > 160 ? "…" + heard[^160..] : heard);
        talkLine.Text = talk.Line;
        talkGlyph.Glyph = listening ? "" : "";
        talkButton.Background = Palette.Brush(listening ? Palette.Signal : Palette.Ink);
        AutomationProperties.SetName(talkButton, talk.Label);
        ToolTipService.SetToolTip(talkButton, talk.Label);
    }
}
