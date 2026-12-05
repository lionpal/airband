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

        // the newest stays in view as lines come, unless he scrolled up to read
        var panel = new ItemsPanelTemplate();
        list.ItemsPanel = (ItemsPanelTemplate)Microsoft.UI.Xaml.Markup.XamlReader.Load(
            "<ItemsPanelTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'><ItemsStackPanel ItemsUpdatingScrollMode='KeepLastItemInView' VerticalAlignment='Bottom'/></ItemsPanelTemplate>");
        list.ItemContainerStyle = Plain();
        Children.Add(list);
        Children.Add(empty);
        SetRow(working, 1);
        Children.Add(working);

        var composer = new Grid { Padding = new Thickness(16, 6, 16, 14), RowSpacing = 6, ColumnSpacing = 8 };
        composer.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        composer.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        composer.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        composer.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var said = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        said.Children.Add(line);
        said.Children.Add(letGo);
        letGo.Click += (_, _) => radio.Pick(null);
        ToolTipService.SetToolTip(letGo, "Let go");
        SetColumnSpan(said, 2);
        composer.Children.Add(said);
        SetRow(box, 1);
        composer.Children.Add(box);
        send.Content = new FontIcon { Glyph = "", FontSize = 16 };
        send.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
        ToolTipService.SetToolTip(send, "Send (Enter)");
        SetRow(send, 1);
        SetColumn(send, 1);
        composer.Children.Add(send);
        SetRow(composer, 2);
        Children.Add(composer);

        send.Click += (_, _) => Send();
        // Enter sends, Shift+Enter starts a new line, as in a chat
        box.PreviewKeyDown += (_, e) =>
        {
            var shift = Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Shift).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
            if (e.Key == VirtualKey.Enter && !shift)
            {
                e.Handled = true;
                Send();
            }
        };
        // Escape lets go of the message he picked
        box.KeyboardAccelerators.Add(Accelerator(VirtualKey.Escape, () => radio.Pick(null)));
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

    void Send()
    {
        var text = box.Text.Trim();
        if (text.Length == 0) return;
        box.Text = "";
        // nothing could take them yet: his words go back where he typed them
        if (radio.Send(text) is { } back) box.Text = back;
    }

    public void Draw(DeskView view)
    {
        var looked = $"{view.Focus.Room}|{view.Focus.Agent}";
        if (looked != lastLooked)
        {
            // another chat: start again, at its foot
            lastLooked = looked;
            list.Items.Clear();
            drawn.Clear();
        }
        var picked = view.Composer.Picked;
        var latest = view.Latest;
        var fresh = new List<FrameworkElement>(view.Feed.Length);
        var keep = new HashSet<string>();
        foreach (var m in view.Feed)
        {
            view.Whole.TryGetValue(m.Id, out var whole);
            // he reads every message whole (Settings): a long one's whole text is fetched as it is shown
            if (whole == null && m.Long && ShowWhole.On) radio.Desk.OpenWhole(m.Id);
            var shape = MessageCard.Shape(m, whole, picked == m.Id, latest?.Message == m.Id ? latest : null);
            keep.Add(m.Id);
            if (!drawn.TryGetValue(m.Id, out var was) || was.shape != shape)
            {
                was = (shape, MessageCard.Build(radio, m, whole, picked == m.Id, latest?.Message == m.Id ? latest : null, view.SeveralComputers));
                drawn[m.Id] = was;
            }
            fresh.Add(was.line);
        }
        foreach (var gone in drawn.Keys.Where(k => !keep.Contains(k)).ToList()) drawn.Remove(gone);
        var newest = list.Items.LastOrDefault();
        Sync(fresh);
        // something new at the foot: all of it in view, once it is laid out
        if (fresh.Count > 0 && !ReferenceEquals(fresh[^1], newest))
            DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => list.ScrollIntoView(fresh[^1], ScrollIntoViewAlignment.Leading));

        empty.Text = Radio.Wording.NoMessages;
        empty.Visibility = view.Feed.Length == 0 ? Visibility.Visible : Visibility.Collapsed;

        var names = view.Working.Select(w => w.Callsign).ToArray();
        working.Text = names.Length == 0 ? "" : AirbandRadioMethods.WorkingWords(names, (uint)view.Working.Sum(w => w.Subagents));
        working.Visibility = names.Length == 0 ? Visibility.Collapsed : Visibility.Visible;

        box.PlaceholderText = view.Composer.Placeholder;
        line.Text = view.Composer.Line ?? "";
        line.Visibility = view.Composer.Line is null ? Visibility.Collapsed : Visibility.Visible;
        letGo.Visibility = picked is null ? Visibility.Collapsed : Visibility.Visible;
        if (picked != null && FocusManager.GetFocusedElement(XamlRoot) is not TextBox) box.Focus(FocusState.Programmatic);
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
