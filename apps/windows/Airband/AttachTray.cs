// The tray of what he attached, above the box, as AttachTray.swift draws it on the Mac: each with its picture (a
// file by its name and size), a ring that fills as it reaches his computer, and a cross to take it off again. A
// click on one that did not go says why, on one whose copy failed tries again, and on a video opens it to trim.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    /// What attaching says beyond the box's own words, from the core.
    static readonly AttachWords AttachSaid = AirbandRadioMethods.AttachWords();

    /// Something he attached is still on its way to his computer, and none of it failed: what is sent waits for it.
    bool Waiting(DeskView view) => tray.Items.Count > 0 && !tray.Ready(view) && tray.Items.All(i => !i.Failed && Upload(view, i)?.State != UploadState.Failed);

    /// What the tray shows, said as text: drawn again only when this changes.
    string TrayShape(DeskView view) => string.Join("\u0001", tray.Items.Select(i =>
    {
        var u = Upload(view, i);
        return $"{i.Key}|{i.Thumb}|{i.File}|{i.Why}|{i.Video}|{i.Source != null}|{u?.State}|{Math.Round((u?.Part ?? -1) * 20)}|{u?.Why}";
    }));

    static DeskUpload? Upload(DeskView view, TrayItem item) => item.Attachment is { } id ? view.Uploads.FirstOrDefault(u => u.Id == id) : null;

    FrameworkElement TrayRow(DeskView view)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12, Padding = new Thickness(0, 10, 12, 4) };
        foreach (var item in tray.Items) row.Children.Add(TrayEntry(item, Upload(view, item)));
        var strip = new ScrollViewer { Content = row, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, HorizontalScrollMode = ScrollMode.Enabled, VerticalScrollMode = ScrollMode.Disabled };
        if (!Waiting(view)) return strip;
        // why Send is greyed while it is: said quietly under the tray, as well as on Send
        var column = new StackPanel { Spacing = 2 };
        column.Children.Add(strip);
        column.Children.Add(new TextBlock { Text = AttachSaid.StillOnItsWay, FontSize = 12, Foreground = Palette.Brush(Palette.Quiet), TextTrimming = TextTrimming.CharacterEllipsis });
        return column;
    }

    FrameworkElement TrayEntry(TrayItem item, DeskUpload? upload)
    {
        var ready = upload?.State == UploadState.Ready;
        var failed = item.Failed || upload?.State == UploadState.Failed;
        FrameworkElement face;
        string name;
        if (item.File is { } file)
        {
            // a file sent as it is: a document mark, its name and its size
            var mark = new Grid { Width = 30 };
            mark.Children.Add(new FontIcon { Glyph = "", FontSize = 22, Foreground = Palette.Brush(Palette.Soft), Opacity = ready ? 1 : 0.35 });
            mark.Children.Add(Progress(item, upload, 24));
            var label = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
            label.Children.Add(new TextBlock { Text = file.name, FontSize = 14, FontWeight = FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 150 });
            label.Children.Add(new TextBlock { Text = item.Retries ? Said.TryAgain : Prepare.Size(file.bytes), FontSize = 12, Opacity = 0.6 });
            var inside = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
            inside.Children.Add(mark);
            inside.Children.Add(label);
            face = new Border { Child = inside, Height = 68, MaxWidth = 220, Padding = new Thickness(12, 0, 18, 0), CornerRadius = new CornerRadius(14), Background = Palette.Brush(Palette.Raised) };
            name = $"{Said.File}, {file.name}, {Prepare.Size(file.bytes)}";
        }
        else
        {
            // a photo or a video: its picture, dimmed with the ring over it until it has arrived
            var grid = new Grid { Width = 68, Height = 68 };
            grid.Children.Add(new Border { Background = Palette.Brush(Palette.Raised) });
            if (item.Thumb is { } thumb && File.Exists(thumb))
                grid.Children.Add(new Image { Source = new BitmapImage(new Uri(thumb)), Stretch = Microsoft.UI.Xaml.Media.Stretch.UniformToFill });
            if (!ready)
            {
                grid.Children.Add(new Border { Background = Palette.Brush(Microsoft.UI.Colors.Black, 0.45) });
                grid.Children.Add(Progress(item, upload, 30));
            }
            if (item.Video && ready) grid.Children.Add(new FontIcon { Glyph = "", FontSize = 16, Foreground = Palette.Brush(Microsoft.UI.Colors.White) });
            face = new Border { Child = grid, CornerRadius = new CornerRadius(14) };
            name = item.Video ? Said.Video : Said.Photo;
        }

        // one not copied is tried again; one that did not go says why; a video opens to be watched and trimmed
        var entry = new Button { Content = face, Padding = new Thickness(0), BorderThickness = new Thickness(0), Background = Palette.Clear, CornerRadius = new CornerRadius(14) };
        entry.Click += (_, _) =>
        {
            if (item.Retries) { tray.GetAgain(item); return; }
            if ((item.Why ?? upload?.Why) is { } why) radio.Show(why);
            if (item.Source != null) Trim(item);
            // a photo: full size, to see and draw on (Ink.cs)
            else if (Tray.Drawable(item) is { } photo) InkScreen.Open(radio, photo, entry.XamlRoot, drawing: false, drawn => tray.MarkUp(item, drawn));
        };
        var state = item.Retries ? item.Why ?? "" : failed ? Said.DidNotSend : ready ? Said.Ready : Said.OnItsWay;
        AutomationName(entry, $"{name}, {state}");
        if (item.Retries) ToolTipService.SetToolTip(entry, Said.TryAgain);
        else if ((item.Why ?? upload?.Why) is { } said) ToolTipService.SetToolTip(entry, said);
        else if (item.Source != null) ToolTipService.SetToolTip(entry, Said.WatchAndTrim);
        else if (Tray.Drawable(item) != null) ToolTipService.SetToolTip(entry, AirbandRadioMethods.InkWords().Opens);

        var remove = new Button
        {
            Content = new FontIcon { Glyph = "", FontSize = 9 },
            Width = 22, Height = 22, Padding = new Thickness(0), CornerRadius = new CornerRadius(11),
            Background = Palette.Brush(Palette.Raised), BorderBrush = Palette.Brush(Palette.Ground), BorderThickness = new Thickness(2),
            HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, -9, -9, 0),
        };
        AutomationName(remove, $"{Said.Remove} {name}");
        ToolTipService.SetToolTip(remove, Said.Remove);
        remove.Click += (_, _) => tray.Detach(item);
        var holder = new Grid();
        holder.Children.Add(entry);
        holder.Children.Add(remove);
        return holder;
    }

    /// How far one thing has got: a ring that fills as it reaches his computer, a spinner while it is made ready,
    /// a warning when it did not go, a way to try again when its copy failed. Nothing once it is there.
    static FrameworkElement Progress(TrayItem item, DeskUpload? upload, double side)
    {
        if (upload?.State == UploadState.Ready) return new Grid();
        if (item.Retries) return new FontIcon { Glyph = "", FontSize = side * 0.6, Foreground = Palette.Brush(Palette.Ink) };
        if (item.Failed || upload?.State == UploadState.Failed) return new FontIcon { Glyph = "", FontSize = side * 0.6, Foreground = Palette.Brush(Palette.Ask) };
        if (upload?.Part is { } part) return new ProgressRing { IsIndeterminate = false, Minimum = 0, Maximum = 1, Value = Math.Max(0.04, part), Width = side, Height = side, Foreground = Palette.Brush(Microsoft.UI.Colors.White) };
        return new ProgressRing { IsActive = true, Width = side * 0.8, Height = side * 0.8, Foreground = Palette.Brush(Microsoft.UI.Colors.White) };
    }
}
