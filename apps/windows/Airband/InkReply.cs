// The drawing screen opened from the picture viewer has the viewer's bar under the picture, as the Mac's
// Markup.swift has it: the microphone and the keyboard start his message about the picture, with his lines on it
// when he drew, and both screens close.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class InkScreen
{
    readonly Action<bool, byte[]?>? reply;

    void AddReplyBar()
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 22, HorizontalAlignment = HorizontalAlignment.Center };
        row.Children.Add(new Border { Width = 56, Height = 56 });
        var talk = AirbandRadioMethods.LabelWords(ButtonWords.Talk);
        var mic = new Button { Width = 76, Height = 76, CornerRadius = new CornerRadius(38), Padding = new Thickness(0), BorderThickness = new Thickness(0), Background = Palette.Brush(Palette.Ink), Content = new FontIcon { Glyph = "", FontSize = 28, Foreground = Palette.Brush(Palette.Ground) } };
        AutomationProperties.SetName(mic, talk);
        ToolTipService.SetToolTip(mic, talk);
        mic.Click += (_, _) => Reply(talk: true);
        row.Children.Add(mic);
        var type = AirbandRadioMethods.KeyboardLabel();
        var keys = new Button { Width = 56, Height = 56, CornerRadius = new CornerRadius(28), Padding = new Thickness(0), BorderThickness = new Thickness(0), Background = Palette.Brush(Palette.Raised), VerticalAlignment = VerticalAlignment.Center, Content = new FontIcon { Glyph = "", FontSize = 20, Foreground = Palette.Brush(Palette.Ink) } };
        AutomationProperties.SetName(keys, type);
        ToolTipService.SetToolTip(keys, type);
        keys.Click += (_, _) => Reply(talk: false);
        row.Children.Add(keys);
        var holder = new Grid { VerticalAlignment = VerticalAlignment.Bottom, Background = Palette.Brush(Palette.Ground), BorderBrush = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(0, 1, 0, 0), Padding = new Thickness(0, 12, 0, 14) };
        holder.Children.Add(row);
        Children.Add(holder);
        // the picture stops at the bar
        zoom.Margin = new Thickness(zoom.Margin.Left, zoom.Margin.Top, zoom.Margin.Right, 112);
    }

    /// His lines drawn onto the picture by the core when he drew, then his message about it started.
    async void Reply(bool talk)
    {
        if (reply is not { } start || finishing) return;
        finishing = true;
        byte[]? drawn = null;
        if (lines.Count > 0)
        {
            var all = lines.ToArray();
            drawn = await Task.Run(() =>
            {
                try { return AirbandRadioMethods.InkOnto(File.ReadAllBytes(path), all); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
            });
            if (drawn == null) radio.Show(Words.NotAdded);
        }
        close();
        start(talk, drawn);
    }
}
