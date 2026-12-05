// The back of what sits over the chat, as Theme.swift's `frosted` draws it on the Mac and the phone: the chat shows
// through it, blurred, with enough of the dark laid over the blur that what is on top still reads. Windows' own
// in-app acrylic; with transparency effects off, or the window out of focus, Windows draws it as the plain colour.
using Microsoft.UI.Xaml.Media;

namespace Airband;

static class Frost
{
    /// `strength` is how much of the dark is laid over the blur: words need more than a button.
    public static Brush Brush(double strength = 0.5) => new AcrylicBrush
    {
        TintColor = Palette.Field,
        TintOpacity = strength,
        FallbackColor = Palette.Raised,
    };
}
