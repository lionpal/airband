// The chat of an agent he put away, as the Mac's ArchivedFoot (AgentMenu.swift): its lines stay to read, and where
// the box he types in would be is the way to bring it back. Nothing can be typed to it until it is back. The chat of
// one he hid is the same with Show, as the phone's HiddenFoot: he follows it again.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    Grid composerRow = null!;
    readonly Button unarchive = new()
    {
        HorizontalAlignment = HorizontalAlignment.Center,
        MinHeight = 48,
        Padding = new Thickness(22, 0, 22, 0),
        Margin = new Thickness(0, 12, 0, 12),
        CornerRadius = new CornerRadius(15),
        Background = Palette.Brush(Palette.Ink),
        Foreground = Palette.Brush(Palette.Ground),
        BorderThickness = new Thickness(0),
        Visibility = Visibility.Collapsed,
    };

    /// The same for one he hid.
    readonly Button show = new()
    {
        HorizontalAlignment = HorizontalAlignment.Center,
        MinHeight = 48,
        Padding = new Thickness(22, 0, 22, 0),
        Margin = new Thickness(0, 12, 0, 12),
        CornerRadius = new CornerRadius(15),
        Background = Palette.Brush(Palette.Ink),
        Foreground = Palette.Brush(Palette.Ground),
        BorderThickness = new Thickness(0),
        Visibility = Visibility.Collapsed,
    };

    /// In the composer's row, in its place while the agent is put away or hidden. Called once.
    void HookArchived(Grid composer)
    {
        composerRow = composer;
        var said = Radio.AgentWording.Unarchive;
        unarchive.Content = Row(new FontIcon { Glyph = "", FontSize = 15 }, new TextBlock { Text = said, FontSize = 16, FontWeight = FontWeights.SemiBold });
        AutomationName(unarchive, said);
        unarchive.Click += (_, _) => { if (radio.View?.AgentMenu is { Archived: true } menu) radio.Archive(menu.Agent, false); };
        SetRow(unarchive, 2);
        Children.Add(unarchive);
        var follow = Radio.AgentWording.Show;
        show.Content = Row(new FontIcon { Glyph = "", FontSize = 15 }, new TextBlock { Text = follow, FontSize = 16, FontWeight = FontWeights.SemiBold });
        AutomationName(show, follow);
        show.Click += (_, _) => { if (radio.View?.AgentMenu is { Hidden: true } menu) radio.Hide(menu.Agent, false); };
        SetRow(show, 2);
        Children.Add(show);
    }

    void DrawArchived(DeskView view)
    {
        var hidden = view.AgentMenu is { Hidden: true };
        var away = !hidden && view.AgentMenu is { Archived: true };
        composerRow.Visibility = away || hidden ? Visibility.Collapsed : Visibility.Visible;
        unarchive.Visibility = away ? Visibility.Visible : Visibility.Collapsed;
        show.Visibility = hidden ? Visibility.Visible : Visibility.Collapsed;
    }
}
