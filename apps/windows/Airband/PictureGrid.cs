// The pictures a computer can have, in one grid, as the Mac's PicturePicker.swift has them: the computers, then the
// fun ones straight after, as the core lists them, with no headings; the one it has ringed. A click picks one.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using uniffi.airband_radio;

namespace Airband;

static class PictureGrid
{
    const int PerRow = 6;
    const double Cell = 44, Gap = 6;

    public static Flyout For(ComputerPicture chosen, Action<ComputerPicture> pick)
    {
        var grid = new VariableSizedWrapGrid { Orientation = Orientation.Horizontal, MaximumRowsOrColumns = PerRow, ItemWidth = Cell + Gap, ItemHeight = Cell + Gap };
        var flyout = new Flyout { Content = new ScrollViewer { Content = grid, MaxHeight = 470, Padding = new Thickness(0, 0, 4, 0) }, Placement = FlyoutPlacementMode.Bottom };
        foreach (var p in AirbandRadioMethods.ComputerPictures())
        {
            var picked = p.Picture == chosen;
            var cell = new Button
            {
                Width = Cell, Height = Cell, Padding = new Thickness(0), CornerRadius = new CornerRadius(Cell / 2),
                Background = Palette.Clear,
                BorderBrush = picked ? (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["AccentFillColorDefaultBrush"] : Palette.Clear,
                BorderThickness = new Thickness(picked ? 2 : 0),
                Content = new FontIcon { Glyph = SettingsKit.Glyph(p.Picture), FontSize = 20 },
            };
            AutomationProperties.SetName(cell, p.Name);
            if (picked) AutomationProperties.SetItemStatus(cell, "chosen");
            ToolTipService.SetToolTip(cell, p.Name);
            var picture = p.Picture;
            cell.Click += (_, _) => { flyout.Hide(); pick(picture); };
            grid.Children.Add(cell);
        }
        return flyout;
    }
}
