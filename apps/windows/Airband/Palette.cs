// The colours the window draws with. The ones that mean something (each team's, at work, waiting) are the core's
// (`colours()`), the same as the Mac's; the greys between are the Mac's Palette, for the same look.
using Microsoft.UI;
using Microsoft.UI.Xaml.Media;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.UI;

namespace Airband;

static class Palette
{
    static Color Of(Rgb c, byte alpha = 255) => Color.FromArgb(alpha, (byte)Math.Round(c.Red * 255), (byte)Math.Round(c.Green * 255), (byte)Math.Round(c.Blue * 255));
    static Color Grey(double r, double g, double b) => Color.FromArgb(255, (byte)Math.Round(r * 255), (byte)Math.Round(g * 255), (byte)Math.Round(b * 255));

    public static readonly Color Ground = Of(Radio.Colours.Ground);
    public static readonly Color Ink = Of(Radio.Colours.Ink);
    public static readonly Color Signal = Of(Radio.Colours.Working);
    public static readonly Color Ask = Of(Radio.Colours.Waiting);
    public static readonly Color Quiet = Of(Radio.Colours.NoTeam);
    public static readonly Color Card = Grey(0.078, 0.090, 0.086);
    public static readonly Color Raised = Grey(0.149, 0.161, 0.165);
    public static readonly Color Field = Grey(0.102, 0.106, 0.110);
    public static readonly Color Soft = Grey(0.788, 0.788, 0.773);
    public static readonly Color Dim = Grey(0.333, 0.341, 0.353);

    /// A team's colour, by its place in the core's list; grey for one not given a colour yet.
    public static Color Team(byte? place) => place is { } p ? Of(Radio.Colours.Teams[p % Radio.Colours.Teams.Length]) : Quiet;

    public static SolidColorBrush Brush(Color c) => new(c);
    public static SolidColorBrush Brush(Color c, double opacity) => new(Color.FromArgb((byte)Math.Round(opacity * 255), c.R, c.G, c.B));
    public static SolidColorBrush Clear => new(Colors.Transparent);
}
