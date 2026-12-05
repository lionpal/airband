// The small pictures the app shows outside its window, drawn as the window draws them: an agent's badge as a
// notification's sender (the phone's Opening.swift sets it where a contact's picture goes), the number of agents
// waiting on him on its taskbar button (the phone's icon badge), and its icon in the notification area with an
// amber dot while any does. Drawn with GDI+, which Windows has whether or not the window is up.
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Text;
using System.Runtime.InteropServices;
using uniffi.airband_radio;

namespace Airband;

static class NoticePictures
{
    static readonly string folder = Path.Combine(Radio.Folder, "pictures");

    /// An agent's badge as a picture file for a notification: its two characters on its team's colour, square, as
    /// the phone's is (Windows rounds it). Drawn once for each badge and colour. Nothing when it could not be.
    public static Uri? Badge(string text, byte? colour, Windows.UI.Color? fill = null)
    {
        var colourName = fill is { } f ? $"{f.R:x2}{f.G:x2}{f.B:x2}" : colour?.ToString() ?? "none";
        var path = Path.Combine(folder, $"badge-{string.Concat(text.Select(c => char.IsLetterOrDigit(c) ? c : '_'))}-{colourName}.png");
        try
        {
            if (!File.Exists(path))
            {
                Directory.CreateDirectory(folder);
                using var picture = new Bitmap(160, 160);
                using (var g = Graphics.FromImage(picture))
                {
                    Smooth(g);
                    g.Clear(Of(fill ?? Palette.Team(colour)));
                    Letters(g, text, new RectangleF(0, 0, 160, 160), 64, Of(Palette.Ground));
                }
                picture.Save(path, System.Drawing.Imaging.ImageFormat.Png);
            }
            return new Uri(path);
        }
        catch (Exception e) when (e is ExternalException or IOException or UnauthorizedAccessException or ArgumentException)
        {
            Log.Line($"badge picture: {e.GetType().Name}");
            return null;
        }
    }

    /// The taskbar button's number: an amber disc with the count in the core's words ("99+"). The caller destroys it.
    public static IntPtr Count(uint count)
    {
        var words = AirbandRadioMethods.UnreadCountWords(count);
        var side = 32;
        using var picture = new Bitmap(side, side);
        using (var g = Graphics.FromImage(picture))
        {
            Smooth(g);
            g.Clear(Color.Transparent);
            using var amber = new SolidBrush(Of(Palette.Ask));
            g.FillEllipse(amber, 0, 0, side - 1, side - 1);
            Letters(g, words, new RectangleF(0, 0, side, side), words.Length > 2 ? 10 : words.Length > 1 ? 14 : 18, Of(Palette.Ground));
        }
        return picture.GetHicon();
    }

    /// The icon in the notification area: the app's own, with an amber dot in its corner while any agent waits on
    /// him. The caller destroys it.
    public static IntPtr Tray(string iconPath, int side, bool waiting)
    {
        using var icon = new Icon(iconPath, side, side);
        using var picture = icon.ToBitmap();
        if (waiting)
        {
            using var g = Graphics.FromImage(picture);
            Smooth(g);
            var dot = picture.Width * 0.46f;
            var at = picture.Width - dot;
            using var ring = new SolidBrush(Of(Palette.Ground));
            g.FillEllipse(ring, at - 1, at - 1, dot + 1, dot + 1);
            using var amber = new SolidBrush(Of(Palette.Ask));
            g.FillEllipse(amber, at, at, dot - 1, dot - 1);
        }
        return picture.GetHicon();
    }

    static void Smooth(Graphics g)
    {
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
        g.PixelOffsetMode = PixelOffsetMode.HighQuality;
    }

    static void Letters(Graphics g, string text, RectangleF within, float size, Color colour)
    {
        using var font = new Font("Segoe UI", size, FontStyle.Bold, GraphicsUnit.Pixel);
        using var ink = new SolidBrush(colour);
        using var centred = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center, FormatFlags = StringFormatFlags.NoWrap };
        g.DrawString(text, font, ink, within, centred);
    }

    static Color Of(Windows.UI.Color c) => Color.FromArgb(c.A, c.R, c.G, c.B);
}
