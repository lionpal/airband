// The bottom of the chat, as FeedView+Bar.swift draws it on the Mac: whom his words go to, who unplaced words are
// for, an agent they cannot reach, what he attached and pasted, and the box he types in with the way to attach,
// to paste and to send. The core says what each shows; this draws it and passes on what he does.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;

namespace Airband;

sealed partial class FeedPanel
{
    static ComposerWords Said => Radio.Composing;

    Tray tray = null!;
    /// The line over the box: whom his words go to, and what a click there does.
    readonly StackPanel lineRow = new() { Orientation = Orientation.Horizontal, Spacing = 4 };
    /// Above the box: who unplaced words are for, an agent they cannot reach, the tray, what he pasted.
    readonly StackPanel above = new() { Spacing = 8 };
    readonly Grid row = new() { ColumnSpacing = 8 };
    readonly Button plus = new() { Width = 40, Height = 40, Padding = new Thickness(0), CornerRadius = new CornerRadius(20), VerticalAlignment = VerticalAlignment.Bottom };
    readonly Button paste = new() { Width = 22, Height = 22, Padding = new Thickness(0), CornerRadius = new CornerRadius(11), HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, -8, -8, 0) };
    /// Beside Send: the place the Talk button goes (the voice's).
    readonly StackPanel talkSlot = new() { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Bottom };
    readonly ProgressRing going = new() { Width = 18, Height = 18, IsActive = true };
    /// What he just sent shows on the button until it has gone: on its way, there (for a moment), or not sent.
    enum BoxSend { None, Going, There, Failed }
    BoxSend boxSend;
    int sendingWas;
    /// What the core was last told the box holds, and for whom.
    (string text, string? agent)? told;
    string trayShape = "", aboveShape = "";
    /// Why Send waits, on hover over it: what he attached is still on its way, with nothing typed to send meanwhile.
    readonly Border sendHolder = new() { Background = Palette.Clear, VerticalAlignment = VerticalAlignment.Bottom };
    bool devAttached;

    /// The composer: what is above the box, the line of whom his words go to, and the row he types in.
    Grid Composer()
    {
        tray = new Tray(radio);
        tray.Changed += () => { if (radio.View is { } v) DrawAbove(v, force: true); };

        var composer = new Grid { Padding = new Thickness(16, 6, 16, 14), RowSpacing = 6 };
        composer.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        composer.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        composer.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        composer.Children.Add(above);

        var said = lineRow;
        said.Children.Add(line);
        said.Children.Add(letGo);
        letGo.Click += (_, _) => radio.Pick(null);
        ToolTipService.SetToolTip(letGo, "Let go");
        AutomationName(letGo, "Let go");
        Grid.SetRow(said, 1);
        composer.Children.Add(said);

        foreach (var width in new[] { GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto, GridLength.Auto })
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = width });
        // attach, a picture, or the commands; and, while the clipboard holds something not pasted, a small paste
        // button over its corner
        plus.Content = new FontIcon { Glyph = "", FontSize = 16 };
        AutomationName(plus, Said.Attach);
        ToolTipService.SetToolTip(plus, Said.Attach);
        var attach = AttachFlyout();
        plus.Click += (_, _) => attach.ShowAt(plus);
        paste.Content = new FontIcon { Glyph = "", FontSize = 11 };
        paste.Background = Palette.Brush(Palette.Raised);
        paste.Visibility = Visibility.Collapsed;
        AutomationName(paste, Said.Paste);
        ToolTipService.SetToolTip(paste, Said.PasteDoes);
        paste.Click += (_, _) => radio.PasteNow();
        var aside = new MenuFlyout();
        var hide = new MenuFlyoutItem { Text = Said.Hide, Icon = new FontIcon { Glyph = "" } };
        hide.Click += (_, _) => radio.PutPasteAside();
        aside.Items.Add(hide);
        paste.ContextFlyout = aside;
        var corner = new Grid { VerticalAlignment = VerticalAlignment.Bottom };
        corner.Children.Add(plus);
        corner.Children.Add(paste);
        row.Children.Add(corner);
        Grid.SetColumn(box, 1);
        row.Children.Add(box);
        Grid.SetColumn(talkSlot, 2);
        row.Children.Add(talkSlot);
        send.Content = new FontIcon { Glyph = "", FontSize = 16 };
        send.CornerRadius = new CornerRadius(20);
        send.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
        ToolTipService.SetToolTip(send, $"{Said.Send} (Enter)");
        AutomationName(send, Said.Send);
        // held in something of its own, so the reason it waits shows on hover even while it cannot be clicked
        sendHolder.Child = send;
        Grid.SetColumn(sendHolder, 3);
        row.Children.Add(sendHolder);
        Grid.SetRow(row, 2);
        composer.Children.Add(row);

        send.Click += (_, _) => SendClicked();
        // Enter sends, Shift+Enter starts a new line, as in a chat; with a list open over the box, the keys work it
        box.PreviewKeyDown += (_, e) =>
        {
            if (ListKey(e)) return;
            var shift = Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Shift).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
            if (e.Key == VirtualKey.Enter && !shift)
            {
                e.Handled = true;
                SendClicked();
            }
        };
        // Escape lets go of the message he picked
        box.KeyboardAccelerators.Add(Accelerator(VirtualKey.Escape, () => radio.Pick(null)));
        // the core reads the box: what it holds, and who it is for, decide the lists above it
        box.TextChanged += (_, _) =>
        {
            Typing();
            if (boxSend == BoxSend.There && box.Text.Trim().Length > 0) { boxSend = BoxSend.None; DrawSend(); }
            DrawSend();
        };
        // a picture or files on the clipboard are attached, not typed
        box.Paste += (_, e) => e.Handled = PastedIn();

        // files and pictures dropped anywhere on the chat are attached
        AllowDrop = true;
        DragOver += (_, e) =>
        {
            if (!e.DataView.Contains(StandardDataFormats.StorageItems) && !e.DataView.Contains(StandardDataFormats.Bitmap)) return;
            e.AcceptedOperation = DataPackageOperation.Copy;
            e.DragUIOverride.Caption = Said.DropToAttach;
        };
        Drop += async (_, e) =>
        {
            var deferral = e.GetDeferral();
            try { await Take(e.DataView); }
            finally { deferral.Complete(); }
        };

        // the clipboard, as it changes, and now
        Clipboard.ContentChanged += (_, _) => radio.Ui.TryEnqueue(radio.CheckClipboard);
        Loaded += (_, _) => radio.CheckClipboard();
        ListSetup();
        HookSendTo();
        return composer;
    }

    static void AutomationName(UIElement e, string name) => Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(e, name);

    /// What the + offers: the newest of his pictures, his photos and videos, any file, and the commands.
    Flyout AttachFlyout()
    {
        var panel = new StackPanel { Spacing = 8, Width = 340 };
        var recent = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        var strip = new ScrollViewer { Content = recent, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, HorizontalScrollMode = ScrollMode.Enabled, VerticalScrollMode = ScrollMode.Disabled };
        panel.Children.Add(strip);
        var tiles = new Grid { ColumnSpacing = 8 };
        tiles.ColumnDefinitions.Add(new ColumnDefinition());
        tiles.ColumnDefinitions.Add(new ColumnDefinition());
        var flyout = new Flyout { Content = panel, Placement = FlyoutPlacementMode.TopEdgeAlignedLeft, ShouldConstrainToRootBounds = true };
        var photos = Tile("", Said.PhotoOrVideo, () => { flyout.Hide(); Pick(photos: true); });
        var file = Tile("", Said.File, () => { flyout.Hide(); Pick(photos: false); });
        Grid.SetColumn(file, 1);
        // no kind the core makes ready: there is nothing to pick photos and videos for
        if (!Prepare.Rules.Kinds.Any()) photos.Visibility = Visibility.Collapsed;
        tiles.Children.Add(photos);
        tiles.Children.Add(file);
        panel.Children.Add(tiles);
        // what is in the box would be lost to a "/": the way in is there while the box is empty or names one
        var commands = Tile("", "", () => { flyout.Hide(); OpenCommands(); }, slash: true);
        panel.Children.Add(commands);
        flyout.Opening += (_, _) =>
        {
            ((TextBlock)((StackPanel)commands.Content).Children[1]).Text = radio.View?.Composer.CommandsTitle ?? "";
            AutomationName(commands, radio.View?.Composer.CommandsTitle ?? "");
            var text = box.Text.Trim();
            commands.Visibility = text.Length == 0 || text.StartsWith('/') ? Visibility.Visible : Visibility.Collapsed;
            Recent(recent, strip, () => flyout.Hide());
        };
        return flyout;
    }

    static Button Tile(string glyph, string name, Action act, bool slash = false)
    {
        var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
        content.Children.Add(slash
            ? new TextBlock { Text = "/", FontSize = 18, FontWeight = FontWeights.Bold, Width = 18, TextAlignment = TextAlignment.Center }
            : new FontIcon { Glyph = glyph, FontSize = 18 });
        content.Children.Add(new TextBlock { Text = name, FontSize = 14, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
        var tile = new Button { Content = content, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Left, MinHeight = 48, Padding = new Thickness(14, 8, 14, 8), CornerRadius = new CornerRadius(12) };
        AutomationName(tile, name);
        tile.Click += (_, _) => act();
        return tile;
    }

    /// The newest pictures in his Pictures folder (screenshots among them), newest first: a click attaches that
    /// one, as one picked from all of them would be.
    async void Recent(StackPanel into, ScrollViewer strip, Action done)
    {
        into.Children.Clear();
        var found = await Task.Run(() =>
        {
            var root = Environment.GetFolderPath(Environment.SpecialFolder.MyPictures);
            if (!Directory.Exists(root)) return Array.Empty<string>();
            var folders = new[] { root }.Concat(SafeDirs(root));
            return folders.SelectMany(SafeFiles).Where(f => Pictured.Contains(Path.GetExtension(f).ToLowerInvariant()))
                .Select(f => new FileInfo(f)).OrderByDescending(f => f.LastWriteTimeUtc).Take(12).Select(f => f.FullName).ToArray();
        });
        strip.Visibility = found.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        foreach (var path in found)
        {
            var image = new Image { Width = 72, Height = 72, Stretch = Microsoft.UI.Xaml.Media.Stretch.UniformToFill };
            var tile = new Button { Padding = new Thickness(0), CornerRadius = new CornerRadius(10), Content = image, Width = 72, Height = 72 };
            AutomationName(tile, Path.GetFileName(path));
            ToolTipService.SetToolTip(tile, Path.GetFileName(path));
            tile.Click += (_, _) => { done(); tray.Files([path]); };
            into.Children.Add(tile);
            try
            {
                var file = await Windows.Storage.StorageFile.GetFileFromPathAsync(path);
                using var thumb = await file.GetThumbnailAsync(Windows.Storage.FileProperties.ThumbnailMode.SingleItem, 144);
                var bitmap = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage();
                await bitmap.SetSourceAsync(thumb);
                image.Source = bitmap;
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Runtime.InteropServices.COMException) { }
        }
    }

    static readonly HashSet<string> Pictured = [".png", ".jpg", ".jpeg", ".heic", ".gif", ".bmp", ".webp", ".mp4", ".mov"];
    static IEnumerable<string> SafeDirs(string dir) { try { return Directory.GetDirectories(dir); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return []; } }
    static IEnumerable<string> SafeFiles(string dir) { try { return Directory.GetFiles(dir); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return []; } }

    /// Windows' own picker, for his photos and videos or for any file, as many at once as the core takes.
    async void Pick(bool photos)
    {
        var picker = new Windows.Storage.Pickers.FileOpenPicker();
        WinRT.Interop.InitializeWithWindow.Initialize(picker, Microsoft.UI.Win32Interop.GetWindowFromWindowId(XamlRoot.ContentIslandEnvironment.AppWindowId));
        if (photos)
        {
            picker.SuggestedStartLocation = Windows.Storage.Pickers.PickerLocationId.PicturesLibrary;
            picker.ViewMode = Windows.Storage.Pickers.PickerViewMode.Thumbnail;
            // the kinds the core says he can attach, each as the files Windows reads as that kind (Attach.swift)
            foreach (var ending in Prepare.Rules.Kinds.SelectMany(Endings).Distinct()) picker.FileTypeFilter.Add(ending);
        }
        else
        {
            picker.FileTypeFilter.Add("*");
        }
        var picked = Prepare.Rules.MostAtOnce > 1 ? await picker.PickMultipleFilesAsync() : (await picker.PickSingleFileAsync() is { } one ? [one] : []);
        if (picked.Count > 0) tray.Files(picked.Select(f => f.Path).ToList());
    }

    /// The files Windows' media and imaging read as one kind of thing the core makes ready to send.
    static string[] Endings(AttachKind kind) => kind switch
    {
        AttachKind.Photo => [".jpg", ".jpeg", ".png", ".heic", ".heif", ".gif", ".bmp", ".webp", ".tif", ".tiff"],
        AttachKind.Video => [".mp4", ".mov", ".m4v", ".wmv", ".avi", ".mkv"],
        _ => [],
    };

    /// Open the list of commands as if he had typed "/".
    void OpenCommands()
    {
        box.Text = "/";
        box.SelectionStart = 1;
        box.Focus(FocusState.Programmatic);
    }

    /// Ctrl+V into the box: a picture or files on the clipboard are attached; text is typed as ever.
    bool PastedIn()
    {
        DataPackageView held;
        try { held = Clipboard.GetContent(); }
        catch (System.Runtime.InteropServices.COMException) { return false; }
        if (held.Contains(StandardDataFormats.StorageItems) || (held.Contains(StandardDataFormats.Bitmap) && !held.Contains(StandardDataFormats.Text)))
        {
            _ = Take(held);
            return true;
        }
        return false;
    }

    /// Files or a picture, dropped or pasted: attached.
    async Task Take(DataPackageView data)
    {
        try
        {
            if (data.Contains(StandardDataFormats.StorageItems))
            {
                var items = await data.GetStorageItemsAsync();
                var files = items.OfType<Windows.Storage.StorageFile>().Select(f => f.Path).Where(p => p.Length > 0).ToList();
                if (files.Count > 0) tray.Files(files);
                return;
            }
            if (data.Contains(StandardDataFormats.Bitmap))
            {
                var picture = await data.GetBitmapAsync();
                tray.Picture(async () =>
                {
                    try
                    {
                        using var stream = await picture.OpenReadAsync();
                        var bytes = new byte[stream.Size];
                        using var reader = new Windows.Storage.Streams.DataReader(stream.GetInputStreamAt(0));
                        await reader.LoadAsync((uint)stream.Size);
                        reader.ReadBytes(bytes);
                        return bytes;
                    }
                    catch (System.Runtime.InteropServices.COMException) { return null; }
                });
            }
        }
        catch (System.Runtime.InteropServices.COMException) { }
    }

    /// Tell the core what the box holds and who it is for, when either changed.
    void Typing()
    {
        var now = (box.Text, radio.View?.Composer.Agent);
        if (told == now) return;
        told = now;
        radio.Desk.Typing(now.Text, now.Agent);
    }

    /// Something to send: words, or with none, what he pasted, or what he attached once it has all arrived.
    bool CanSend(DeskView view) => box.Text.Trim().Length > 0 || view.Composer.Pasted != null || tray.Ready(view);

    void SendClicked()
    {
        if (radio.View is not { } view) return;
        if (box.Text.Trim().Length == 0 && boxSend == BoxSend.Failed && view.Sending.LastOrDefault() is { } last)
        {
            boxSend = BoxSend.Going;
            sendingWas = view.Sending.Length;
            radio.SendAgain(last);
            DrawSend();
            return;
        }
        if (!CanSend(view)) return;
        var text = box.Text.Trim();
        box.Text = "";
        sendingWas = view.Sending.Length;
        boxSend = BoxSend.Going;
        if (radio.View is { } now) DrawComposer(now);
        // nothing could take them yet: his words go back where he typed them, before anything typed since
        radio.Send(text, back =>
        {
            if (back is { } words) box.Text = box.Text.Length == 0 ? words : words + " " + box.Text;
            if (back != null) boxSend = BoxSend.None;
            if (radio.View is { } then) DrawComposer(then);
        });
    }

    /// The composer as the view says.
    void DrawComposer(DeskView view)
    {
        line.Text = view.Composer.Line ?? "";
        line.Visibility = view.Composer.Line is null ? Visibility.Collapsed : Visibility.Visible;
        letGo.Visibility = view.Composer.Picked is null ? Visibility.Collapsed : Visibility.Visible;
        if (view.Composer.Picked != null && FocusManager.GetFocusedElement(XamlRoot) is not TextBox) box.Focus(FocusState.Programmatic);
        paste.Visibility = view.Composer.Paste ? Visibility.Visible : Visibility.Collapsed;

        tray.LetGoOfSent(view);
        // development only: files attached once the chat is first drawn (paths split by "|"), so a copy built
        // elsewhere can be checked without a picker coming up in front of him
        if (!devAttached && Environment.GetEnvironmentVariable("AIRBAND_WINDOWS_ATTACH") is { Length: > 0 } dev)
        {
            devAttached = true;
            tray.Files(dev.Split('|'));
        }
        Typing();
        // its computer has it: a tick for a moment; turned away: try again
        if (boxSend == BoxSend.Going && view.Sending.Length > sendingWas) boxSend = BoxSend.Failed;
        else if (boxSend == BoxSend.Going && view.Latest is { Sending: false })
        {
            boxSend = BoxSend.There;
            var timer = DispatcherQueue.CreateTimer();
            timer.Interval = TimeSpan.FromMilliseconds(800);
            timer.IsRepeating = false;
            timer.Tick += (_, _) => { if (boxSend == BoxSend.There) { boxSend = BoxSend.None; DrawSend(); } };
            timer.Start();
        }
        sendingWas = Math.Min(sendingWas, view.Sending.Length);
        // nothing of his is left to try again: the button is the send button again
        if (boxSend == BoxSend.Failed && view.Sending.Length == 0) boxSend = BoxSend.None;
        DrawSend();
        DrawAbove(view);
        DrawLists(view);
        // who his words go to, over the box, and what he said on its way into it (ComposerTo.cs)
        DrawSendTo(view);
        DrawKeyboard(view);
    }

    void DrawSend()
    {
        if (radio.View is not { } view) return;
        var empty = box.Text.Trim().Length == 0 && view.Composer.Pasted == null;
        var shows = empty ? boxSend : BoxSend.None;
        send.Content = shows switch
        {
            BoxSend.Going => going,
            BoxSend.There => new FontIcon { Glyph = "", FontSize = 16 },
            BoxSend.Failed => new FontIcon { Glyph = "", FontSize = 16 },
            // the plain round arrow, as the Mac's: who it goes to is the bubble over the box (ComposerTo.cs)
            _ => new FontIcon { Glyph = "", FontSize = 16 },
        };
        // who it goes to, when the core says that is settled, for a screen reader: the bubble over the box shows it
        var name = shows switch { BoxSend.Going => Said.Sending, BoxSend.Failed => Said.NotSent, _ => view.Composer.SendTo is { } to ? AirbandRadioMethods.SendToWords(to).Button : Said.Send };
        AutomationName(send, name);
        ToolTipService.SetToolTip(send, shows == BoxSend.None ? $"{Said.Send} (Enter)" : name);
        send.IsEnabled = shows == BoxSend.Failed || CanSend(view);
        // nothing typed and what he attached still on its way: Send waits for it, and says so (AttachTray.swift)
        var waits = !send.IsEnabled && Waiting(view);
        ToolTipService.SetToolTip(sendHolder, waits ? AttachSaid.StillOnItsWay : null);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetHelpText(send, waits ? AttachSaid.StillOnItsWay : "");
    }

    /// Above the box: who unplaced words are for, an agent they cannot reach, the tray and what he pasted, each
    /// drawn again only when what it shows changed.
    void DrawAbove(DeskView view, bool force = false)
    {
        var shape = string.Join("\u0001", view.Asking?.Text, string.Join(",", view.Asking?.Choices.Select(c => c.Id + c.Callsign) ?? []), view.Asking?.All, view.NoWayIn?.Line, view.NoWayIn?.TakeOver,
            view.NoWayIn is { } n ? radio.Member(n.Agent)?.agent.TakingOver?.ToString() : null, view.Composer.Pasted?.Shown, view.Composer.Pasted?.Link);
        var trayNow = TrayShape(view);
        if (!force && shape == aboveShape && trayNow == trayShape) return;
        aboveShape = shape;
        trayShape = trayNow;
        above.Children.Clear();
        if (view.Asking is { } ask) above.Children.Add(AskCard(ask));
        if (view.NoWayIn is { } shut) above.Children.Add(NoWayIn(shut));
        if (tray.Items.Count > 0) above.Children.Add(TrayRow(view));
        if (view.Composer.Pasted is { } pasted) above.Children.Add(PastedChip(pasted));
        above.Visibility = above.Children.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
    }

    /// What he pasted, by the box: its host or first line, and a cross to take it off.
    FrameworkElement PastedChip(DeskPasted pasted)
    {
        var chip = new Grid { ColumnSpacing = 8 };
        chip.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        chip.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        chip.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        chip.Children.Add(new FontIcon { Glyph = pasted.Link ? "" : "", FontSize = 14, Foreground = Palette.Brush(Palette.Soft) });
        var shown = new TextBlock { Text = pasted.Shown, FontSize = 14, FontWeight = FontWeights.Medium, TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };
        Grid.SetColumn(shown, 1);
        chip.Children.Add(shown);
        var remove = new Button { Content = new FontIcon { Glyph = "", FontSize = 10 }, Width = 24, Height = 24, Padding = new Thickness(0), CornerRadius = new CornerRadius(12), Background = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(0) };
        AutomationName(remove, Said.Remove);
        ToolTipService.SetToolTip(remove, Said.Remove);
        remove.Click += (_, _) => radio.Unpaste();
        Grid.SetColumn(remove, 2);
        chip.Children.Add(remove);
        var pill = new Border { Child = chip, MaxWidth = 420, Padding = new Thickness(14, 6, 6, 6), CornerRadius = new CornerRadius(18), Background = Palette.Brush(Palette.Field), BorderBrush = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(1), HorizontalAlignment = HorizontalAlignment.Left };
        AutomationName(pill, $"{(pasted.Link ? Said.Link : Said.PastedText)}: {pasted.Shown}");
        return pill;
    }

    /// His words could not be placed: who are they for? One click sends them; the cross lets them go.
    FrameworkElement AskCard(DeskAsk ask)
    {
        var card = new StackPanel { Spacing = 10 };
        var head = new Grid();
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var words = new StackPanel { Spacing = 3 };
        words.Children.Add(new TextBlock { Text = Said.WhoFor, FontSize = 15, FontWeight = FontWeights.SemiBold });
        words.Children.Add(new TextBlock { Text = $"“{ask.Text}”", FontSize = 13, Foreground = Palette.Brush(Palette.Quiet), MaxLines = 2, TextWrapping = TextWrapping.Wrap, TextTrimming = TextTrimming.CharacterEllipsis });
        head.Children.Add(words);
        var drop = new Button { Content = new FontIcon { Glyph = "", FontSize = 11 }, Width = 32, Height = 32, Padding = new Thickness(0), CornerRadius = new CornerRadius(16), VerticalAlignment = VerticalAlignment.Top };
        AutomationName(drop, Said.SendToNobody);
        ToolTipService.SetToolTip(drop, Said.SendToNobody);
        drop.Click += (_, _) => radio.Choose(null);
        Grid.SetColumn(drop, 1);
        head.Children.Add(drop);
        card.Children.Add(head);
        var choices = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        // read as for several he did not call on together: all of them is one click, as is any one
        if (ask.All > 1)
        {
            var all = AirbandRadioMethods.SendToAll(ask.All);
            var every = new Button { Content = new TextBlock { Text = all, FontSize = 14, FontWeight = FontWeights.SemiBold }, MinHeight = 40, Padding = new Thickness(14, 4, 14, 4), CornerRadius = new CornerRadius(20) };
            AutomationName(every, all);
            every.Click += (_, _) => radio.ChooseAll();
            choices.Children.Add(every);
        }
        foreach (var choice in ask.Choices)
        {
            var label = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 7 };
            label.Children.Add(Marks.Badge(choice.Badge, choice.Colour, 20));
            label.Children.Add(new TextBlock { Text = choice.Callsign, FontSize = 14, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
            var pick = new Button { Content = label, MinHeight = 40, Padding = new Thickness(12, 4, 14, 4), CornerRadius = new CornerRadius(20) };
            AutomationName(pick, AirbandRadioMethods.MentionLabel(choice.Callsign));
            pick.Click += (_, _) => radio.Choose(choice);
            choices.Children.Add(pick);
        }
        card.Children.Add(new ScrollViewer { Content = choices, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, HorizontalScrollMode = ScrollMode.Enabled, VerticalScrollMode = ScrollMode.Disabled });
        if (ask.Recent.Length > 0)
        {
            card.Children.Add(new TextBlock { Text = "Recent", FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet) });
            var recent = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            foreach (var choice in ask.Recent)
            {
                var label = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 7 };
                label.Children.Add(Marks.Badge(choice.Badge, choice.Colour, 20));
                label.Children.Add(new TextBlock { Text = choice.Callsign, FontSize = 14, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
                var pick = new Button { Content = label, MinHeight = 40, Padding = new Thickness(12, 4, 14, 4), CornerRadius = new CornerRadius(20) };
                AutomationName(pick, AirbandRadioMethods.MentionLabel(choice.Callsign));
                var chosen = choice;
                pick.Click += (_, _) => radio.Choose(chosen);
                recent.Children.Add(pick);
            }
            card.Children.Add(new ScrollViewer { Content = recent, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, HorizontalScrollMode = ScrollMode.Enabled, VerticalScrollMode = ScrollMode.Disabled });
        }
        return new Border { Child = card, Padding = new Thickness(14), CornerRadius = new CornerRadius(16), Background = Palette.Brush(Palette.Card), BorderBrush = Palette.Brush(Palette.Ask, 0.5), BorderThickness = new Thickness(1) };
    }

    /// Said where he types, before he does: the agent he is looking at cannot be sent messages, and the way to
    /// make it one that can. What he sends it anyway is kept in the chat as not delivered.
    FrameworkElement NoWayIn(DeskNoWayIn shut)
    {
        var grid = new Grid { ColumnSpacing = 12 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var agent = radio.Member(shut.Agent)?.agent;
        // while it is being taken over, that is what it says, and then why not if it was not
        grid.Children.Add(new TextBlock { Text = TakingOverLine(agent) ?? shut.Line, FontSize = 12, Foreground = Palette.Brush(Palette.Soft), TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center });
        if (shut.TakeOver && agent != null && agent.TakingOver is not DeskTakeOver.Taking)
        {
            var take = TakeOverButton(agent, 12);
            Grid.SetColumn(take, 1);
            grid.Children.Add(take);
        }
        return new Border { Child = grid, Padding = new Thickness(12, 7, 12, 7), CornerRadius = new CornerRadius(10), Background = Palette.Brush(Palette.Field) };
    }

    /// The line an agent's row shows while a take-over he asked for is under way, or why it failed.
    static string? TakingOverLine(DeskMember? agent) => agent?.TakingOver switch
    {
        DeskTakeOver.Taking => Said.TakingOver,
        DeskTakeOver.Failed failed => failed.Why,
        _ => null,
    };

    HyperlinkButton TakeOverButton(DeskMember agent, double size)
    {
        var take = new HyperlinkButton { Content = Said.TakeOver, FontSize = size, FontWeight = FontWeights.SemiBold, Padding = new Thickness(0), VerticalAlignment = VerticalAlignment.Center };
        take.Click += async (_, _) => { if (await Confirm(Said.TakeOverMeans, agent.Callsign, Said.TakeOver)) radio.TakeOver(agent.Id); };
        return take;
    }

    /// Asks before an agent he started in a terminal is taken over: what it means, and the two answers.
    async Task<bool> Confirm(string means, string callsign, string yes)
    {
        var ask = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = AirbandRadioMethods.TakeOverQuestion(callsign),
            Content = means,
            PrimaryButtonText = yes,
            CloseButtonText = Said.Cancel,
            DefaultButton = ContentDialogButton.Primary,
        };
        // one question at a time: another already open answers this one with no
        try { return await ask.ShowAsync() == ContentDialogResult.Primary; }
        catch (System.Runtime.InteropServices.COMException) { return false; }
    }
}
