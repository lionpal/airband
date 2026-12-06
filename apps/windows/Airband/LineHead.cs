// The head of a line, as the Mac's LineHead (Marks.swift) draws it, from the typed parts the core gives each line
// (ChatMessage.Writer and Reader): each agent's badge, its name, its team's name after a dot, and its computer's
// picture when he has several. A line between agents names both, the writer, an arrow, and the one it was written to.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

static class LineHead
{
    /// One agent: its badge, its name, its team after a dot (smaller, grey), and its computer's picture. On a short
    /// line the team is cut first, then the name; the badge and the picture always show.
    public static FrameworkElement Who(Radio radio, ChatWho who, double size = 13, double badge = 20)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 5 };
        if (who.Badge.Length > 0) row.Children.Add(Marks.Badge(who.Badge, who.Colour, badge));
        var name = new TextBlock { FontSize = size, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 320 };
        name.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = who.Name });
        // the core leaves out a team not known, and one the agent is named just as
        if (who.Team is { } team) name.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = $" · {team}", FontWeight = FontWeights.Normal });
        row.Children.Add(name);
        // the core names its computer only when he has several
        if (who.Computer is { } id && radio.Computers.FirstOrDefault(c => c.Id == id) is { } computer)
        {
            var picture = new FontIcon { Glyph = SettingsKit.Glyph(computer.Picture), FontSize = size - 1, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center };
            ToolTipService.SetToolTip(picture, computer.Name);
            row.Children.Add(picture);
        }
        return row;
    }

    /// The arrow between the two ends of a line between agents.
    public static FontIcon Arrow(double size = 13) => new() { Glyph = "", FontSize = size * 0.8, Foreground = Palette.Brush(Palette.Dim), VerticalAlignment = VerticalAlignment.Center };

    /// The whole head: the writer, and for a line between agents an arrow and the one it was written to.
    public static FrameworkElement Of(Radio radio, ChatMessage m)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        row.Children.Add(Who(radio, m.Writer));
        if (m.Reader is { } reader)
        {
            row.Children.Add(Arrow());
            row.Children.Add(Who(radio, reader));
        }
        return row;
    }

    /// The head as a screen reader says it, in the core's words.
    public static string Spoken(Radio radio, ChatMessage m) =>
        AirbandRadioMethods.HeadSpoken(m.Writer, ComputerName(radio, m.Writer), m.Reader, m.Reader is { } r ? ComputerName(radio, r) : null);

    public static string Spoken(Radio radio, ChatWho who) => AirbandRadioMethods.WhoSpoken(who, ComputerName(radio, who));

    static string? ComputerName(Radio radio, ChatWho who) => who.Computer is { } id ? radio.Computers.FirstOrDefault(c => c.Id == id)?.Name : null;

    /// What the head draws, said as text, for a line drawn again only when it changed.
    public static string Shape(ChatMessage m) => $"{m.Writer}|{m.Reader}";
}
