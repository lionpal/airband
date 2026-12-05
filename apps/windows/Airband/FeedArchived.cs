// The chat of an agent he put away, as the Mac's ArchivedFoot (AgentMenu.swift): its lines stay to read, and where
// the box he types in would be is the way to bring it back. Nothing can be typed to it until it is back.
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

    /// In the composer's row, in its place while the agent is put away. Called once.
    void HookArchived(Grid composer)
    {
        composerRow = composer;
        var said = Radio.AgentWording.Unarchive;
        unarchive.Content = Row(new FontIcon { Glyph = "", FontSize = 15 }, new TextBlock { Text = said, FontSize = 16, FontWeight = FontWeights.SemiBold });
        AutomationName(unarchive, said);
        unarchive.Click += (_, _) => { if (radio.View?.AgentMenu is { Archived: true } menu) radio.Archive(menu.Agent, false); };
        SetRow(unarchive, 2);
        Children.Add(unarchive);
    }

    void DrawArchived(DeskView view)
    {
        var away = view.AgentMenu is { Archived: true };
        composerRow.Visibility = away ? Visibility.Collapsed : Visibility.Visible;
        unarchive.Visibility = away ? Visibility.Visible : Visibility.Collapsed;
    }
}
