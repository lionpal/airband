// The chat at most as wide as it reads well, as the Mac's FeedView.swift has it: in a wide window its lines, cards,
// who is at work and the box he types in stay 680 wide, in the middle, and the list still scrolls from the window's
// edge.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Airband;

sealed partial class FeedPanel
{
    /// How wide the chat's lines and its foot are at most.
    const double Widest = 680;

    void HookWidth(FrameworkElement composer)
    {
        // a stretched element held to a width is put in the middle of the room it has
        list.ItemContainerStyle.Setters.Add(new Setter(FrameworkElement.MaxWidthProperty, Widest));
        composer.MaxWidth = Widest + 32;
        foot.MaxWidth = Widest;
    }
}
