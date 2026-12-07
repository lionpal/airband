// The chat: what he is looking at (everyone, a team, one agent), oldest first and the newest at the foot, who is at
// work under it, and the box he types in. Each line is drawn again only when what it shows changed, so the list
// keeps its place as messages come.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.System;

namespace Airband;

sealed partial class FeedPanel : Grid
{
    readonly Radio radio;
    readonly ListView list = new() { SelectionMode = ListViewSelectionMode.None, IsItemClickEnabled = false, Padding = new Thickness(12, 0, 12, 8) };
    readonly Dictionary<string, (string shape, FrameworkElement line)> drawn = [];
    readonly TextBlock empty = new() { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, Opacity = 0.6, TextWrapping = TextWrapping.Wrap, MaxWidth = 360, TextAlignment = TextAlignment.Center };
    readonly TextBlock working = new() { FontSize = 12, Opacity = 0.75, Margin = new Thickness(28, 2, 16, 4), TextTrimming = TextTrimming.CharacterEllipsis };
    readonly TextBlock line = new() { FontSize = 12, Opacity = 0.75, VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
    readonly Button letGo = new() { Content = new FontIcon { Glyph = "", FontSize = 10 }, Padding = new Thickness(6), Background = Palette.Clear, BorderThickness = new Thickness(0) };
    readonly TextBox box = new() { AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, MaxHeight = 160, MinHeight = 40, VerticalContentAlignment = VerticalAlignment.Center };
    readonly Button send = new() { Width = 40, Height = 40, Padding = new Thickness(0), VerticalAlignment = VerticalAlignment.Bottom };
    string? lastLooked;

    public FeedPanel(Radio radio)
    {
        this.radio = radio;
        RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        // what he is reading stays where it is as lines come and go above and below it (FeedPlace.cs holds the end)
        var panel = new ItemsPanelTemplate();
        list.ItemsPanel = (ItemsPanelTemplate)Microsoft.UI.Xaml.Markup.XamlReader.Load(
            "<ItemsPanelTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'><ItemsStackPanel ItemsUpdatingScrollMode='KeepLastItemInView' VerticalAlignment='Bottom'/></ItemsPanelTemplate>");
        list.ItemContainerStyle = Plain();
        Children.Add(list);
        Children.Add(empty);
        SetRow(working, 1);
        Children.Add(working);

        // the box he types in and all around it (Composer.cs)
        var composer = Composer();
        // talking, listening and reading aloud (FeedVoice.cs)
        HookVoice(composer);
        SetRow(composer, 2);
        Children.Add(composer);
        // in the chat of an agent he put away, the way to bring it back in its place (FeedArchived.cs)
        HookArchived(composer);
        // the chat's top, foot and panels (FeedTop.cs)
        Around();
        // at most as wide as it reads well, in a wide window (FeedWidth.cs)
        HookWidth(composer);
        // where he is in each chat, and the way back to its newest line (FeedPlace.cs)
        HookPlace();
        HookTakes();
        // back with the mouse's back button and Alt+Left (FeedBack.cs)
        HookBack();
        HookArrive();
    }

    static KeyboardAccelerator Accelerator(VirtualKey key, Action act)
    {
        var a = new KeyboardAccelerator { Key = key };
        a.Invoked += (_, e) => { act(); e.Handled = true; };
        return a;
    }

    /// The list's rows with nothing of the list's own: no hover, no selection, the lines' own spacing.
    static Style Plain()
    {
        var style = new Style(typeof(ListViewItem));
        style.Setters.Add(new Setter(Control.PaddingProperty, new Thickness(0)));
        style.Setters.Add(new Setter(FrameworkElement.MinHeightProperty, 0));
        style.Setters.Add(new Setter(Control.HorizontalContentAlignmentProperty, HorizontalAlignment.Stretch));
        style.Setters.Add(new Setter(Control.IsTabStopProperty, false));
        return style;
    }

    public void Draw(DeskView view)
    {
        view = DevSamples.With(view);
        var looked = $"{view.Focus.Room}|{view.Focus.Agent}";
        var switched = looked != lastLooked;
        if (switched)
        {
            // another chat: drawn afresh, and opened where he left it (FeedPlace.cs)
            lastLooked = looked;
            list.Items.Clear();
            drawn.Clear();
        }
        Sync(Lines(view));
        // new lines come in, rising a little (FeedArrive.cs)
        Arrive(view, switched);
        DrawAround(view);
        Follow(view, switched);

        DrawComposer(view);
        DrawVoice(view);
        DrawArchived(view);
    }

    /// The list made to hold these lines in this order, moving as little as it can: a line already there stays.
    void Sync(List<FrameworkElement> fresh)
    {
        var items = list.Items;
        for (var i = 0; i < fresh.Count; i++)
        {
            if (i < items.Count && ReferenceEquals(items[i], fresh[i])) continue;
            var at = -1;
            for (var j = i + 1; j < items.Count; j++) if (ReferenceEquals(items[j], fresh[i])) { at = j; break; }
            if (at >= 0)
            {
                // lines before it are gone
                for (var k = at - 1; k >= i; k--) items.RemoveAt(k);
            }
            else if (i < items.Count && !fresh.Contains(items[i]))
            {
                items[i] = fresh[i];
            }
            else
            {
                items.Insert(i, fresh[i]);
            }
        }
        while (items.Count > fresh.Count) items.RemoveAt(items.Count - 1);
    }
}
