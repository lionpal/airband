// Drawing on a picture, as the Mac's Markup.swift: the picture over the whole window, to zoom into and move around,
// with a pen. The pen draws in pink to start with; the colour button beside it changes that, and Undo (Ctrl+Z) takes
// back the last line. Done appears once he has drawn: the core draws his lines onto the picture (ink_onto), and the
// picture with them goes in the tray, in place of the one he drew on there, or as a new one for a picture in the chat.
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
using uniffi.airband_radio;
using Windows.System;
using Windows.UI;

namespace Airband;

sealed partial class InkScreen : Grid
{
    static readonly InkWords Words = AirbandRadioMethods.InkWords();
    static readonly InkColour[] Colours = [.. AirbandRadioMethods.InkColours()];

    /// A picture from the chat for the tray, as if he had picked it: how to read it (with his lines, when he drew),
    /// and the message it came from, whose computer it goes to (the chat's FeedPanel sets it).
    public static Action<Func<Task<byte[]?>>, string?>? ToTray;

    readonly Radio radio;
    readonly string path;
    readonly Action<byte[]> done;
    Action close = () => { };
    readonly List<InkLine> lines = [];
    /// The line under his pointer now, as it is drawn: its points so far, and its width.
    List<InkPoint>? line;
    double lineWidth;
    Polyline? drawing;
    InkColour colour = Colours[0];
    bool pen;
    bool finishing;
    (int width, int height) pixels;

    readonly ScrollViewer zoom = new() { ZoomMode = ZoomMode.Enabled, MinZoomFactor = 1, MaxZoomFactor = 6, HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollMode = ScrollMode.Auto, VerticalScrollMode = ScrollMode.Auto, Margin = new Thickness(40, 72, 40, 40) };
    /// The picture at the size it fits, with his lines over it in the same box.
    readonly Grid surface = new() { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
    readonly Image image = new() { Stretch = Stretch.Fill };
    readonly Canvas canvas = new() { Background = Palette.Clear };
    readonly ToggleButton draw = new();
    readonly DropDownButton colourButton = new();
    readonly Ellipse colourDot = new() { Width = 20, Height = 20, StrokeThickness = 2, Stroke = Palette.Brush(Colors.White) };
    readonly Button undo = new();
    readonly Button doneButton = new();

    InkScreen(Radio radio, string path, bool drawing, Action<byte[]> done, Action<bool, byte[]?>? reply)
    {
        this.radio = radio;
        this.path = path;
        this.done = done;
        this.reply = reply;
        Background = Palette.Brush(Colors.Black);
        IsTabStop = true;
        AutomationProperties.SetAutomationId(this, "markup");

        surface.Children.Add(image);
        surface.Children.Add(canvas);
        AutomationProperties.SetName(surface, Words.Picture);
        zoom.Content = surface;
        zoom.DoubleTapped += (_, _) => { if (!pen) zoom.ChangeView(null, null, zoom.ZoomFactor > 1 ? 1 : 2.5f); };
        zoom.SizeChanged += (_, _) => Fit();
        Children.Add(zoom);
        canvas.PointerPressed += Pressed;
        canvas.PointerMoved += Moved;
        canvas.PointerReleased += Released;
        canvas.PointerCaptureLost += Released;

        // top left: the pen, and while it is on its colour and Undo
        var tools = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(14, 56, 0, 0) };
        Round(draw, "", Words.Draw);
        draw.Click += (_, _) => Pen(draw.IsChecked == true);
        tools.Children.Add(draw);
        Round(colourButton, null, Words.Colour);
        colourButton.Content = colourDot;
        colourButton.Flyout = ColourFlyout();
        tools.Children.Add(colourButton);
        Round(undo, "", Words.Undo);
        undo.Click += (_, _) => Undo();
        tools.Children.Add(undo);
        Children.Add(tools);

        // top right: Done once he has drawn, and the way out
        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 56, 14, 0) };
        doneButton.Content = Words.Done;
        doneButton.Height = 38;
        doneButton.Padding = new Thickness(18, 0, 18, 0);
        doneButton.CornerRadius = new CornerRadius(19);
        doneButton.Background = Palette.Brush(Colors.White);
        doneButton.Foreground = Palette.Brush(Colors.Black);
        doneButton.FontWeight = Microsoft.UI.Text.FontWeights.SemiBold;
        AutomationProperties.SetName(doneButton, Words.Done);
        doneButton.Click += (_, _) => Finish();
        right.Children.Add(doneButton);
        var shut = new Button();
        Round(shut, "", Words.Close);
        shut.Click += (_, _) => close();
        right.Children.Add(shut);
        Children.Add(right);

        // from the viewer: the microphone and the keyboard under the picture, as there (InkReply.cs)
        if (reply != null) AddReplyBar();

        Key(VirtualKey.Z, VirtualKeyModifiers.Control, Undo);
        Key(VirtualKey.Enter, VirtualKeyModifiers.None, () => { if (lines.Count > 0) Finish(); });
        Pen(drawing);
        Load();
    }

    /// The picture in `path` over the whole window. `drawing`: the pen is on from the start. `done` takes the
    /// picture with his lines, as JPEG. `reply`, from the viewer: the microphone (true) or the keyboard under it,
    /// with the picture and his lines when he drew.
    public static void Open(Radio radio, string path, XamlRoot root, bool drawing, Action<byte[]> done, Action? closed = null, Action<bool, byte[]?>? reply = null)
    {
        var screen = new InkScreen(radio, path, drawing, done, reply);
        screen.close = Overlay.Cover(root, screen, closed);
    }

    static void Round(ButtonBase b, string? glyph, string name)
    {
        if (glyph != null) b.Content = new FontIcon { Glyph = glyph, FontSize = 15, Foreground = Palette.Brush(Colors.White) };
        b.Width = 44;
        b.Height = 44;
        b.Padding = new Thickness(0);
        b.CornerRadius = new CornerRadius(22);
        b.Background = Palette.Brush(Colors.White, 0.18);
        b.BorderThickness = new Thickness(0);
        AutomationProperties.SetName(b, name);
        ToolTipService.SetToolTip(b, name);
    }

    void Key(VirtualKey key, VirtualKeyModifiers with, Action act)
    {
        var k = new Microsoft.UI.Xaml.Input.KeyboardAccelerator { Key = key, Modifiers = with };
        k.Invoked += (_, e) => { act(); e.Handled = true; };
        KeyboardAccelerators.Add(k);
    }

    /// The colours in a row: a click picks one.
    Flyout ColourFlyout()
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        var flyout = new Flyout { Content = row, Placement = FlyoutPlacementMode.Bottom };
        foreach (var c in Colours)
        {
            var dot = new Ellipse { Width = 28, Height = 28, Fill = Palette.Brush(Of(c)), Stroke = Palette.Brush(Colors.White), StrokeThickness = 1 };
            var pick = new Button { Content = dot, Width = 44, Height = 44, Padding = new Thickness(0), CornerRadius = new CornerRadius(22), Background = Palette.Clear, BorderThickness = new Thickness(0) };
            AutomationProperties.SetName(pick, c.Name);
            ToolTipService.SetToolTip(pick, c.Name);
            var picked = c;
            pick.Click += (_, _) => { colour = picked; flyout.Hide(); DrawTools(); };
            row.Children.Add(pick);
        }
        flyout.Opening += (_, _) =>
        {
            foreach (var (b, c) in row.Children.OfType<Button>().Zip(Colours))
                ((Ellipse)b.Content).StrokeThickness = c == colour ? 3 : 1;
        };
        return flyout;
    }

    static Color Of(InkColour c) => Color.FromArgb(255, c.Red, c.Green, c.Blue);

    void Pen(bool on)
    {
        pen = on;
        // with the pen on a drag draws; off, it moves a zoomed picture about
        zoom.ZoomMode = on ? ZoomMode.Disabled : ZoomMode.Enabled;
        zoom.HorizontalScrollMode = on ? ScrollMode.Disabled : ScrollMode.Auto;
        zoom.VerticalScrollMode = on ? ScrollMode.Disabled : ScrollMode.Auto;
        canvas.IsHitTestVisible = on;
        DrawTools();
    }

    void DrawTools()
    {
        draw.IsChecked = pen;
        ((FontIcon)draw.Content).Foreground = Palette.Brush(pen ? Colors.Black : Colors.White);
        draw.Background = Palette.Brush(Colors.White, pen ? 1 : 0.18);
        colourButton.Visibility = undo.Visibility = pen ? Visibility.Visible : Visibility.Collapsed;
        colourDot.Fill = Palette.Brush(Of(colour));
        AutomationProperties.SetItemStatus(colourButton, colour.Name);
        undo.IsEnabled = lines.Count > 0;
        undo.Opacity = lines.Count > 0 ? 1 : 0.4;
        doneButton.Visibility = lines.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        doneButton.IsEnabled = !finishing;
        AutomationProperties.SetItemStatus(surface, AirbandRadioMethods.InkLinesDrawn((uint)lines.Count));
    }

    async void Load()
    {
        try
        {
            var file = await Windows.Storage.StorageFile.GetFileFromPathAsync(path);
            using var stream = await file.OpenReadAsync();
            var bitmap = new BitmapImage();
            await bitmap.SetSourceAsync(stream);
            pixels = (bitmap.PixelWidth, bitmap.PixelHeight);
            image.Source = bitmap;
            // development only: AIRBAND_DEV_INK draws one line across, for a check of Undo and Done without a pointer
            if (Environment.GetEnvironmentVariable("AIRBAND_DEV_INK") == "1" && lines.Count == 0)
                lines.Add(new InkLine([new InkPoint(0.15, 0.2), new InkPoint(0.5, 0.5), new InkPoint(0.85, 0.3)], colour, AirbandRadioMethods.InkPenWidth() / 400));
            Fit();
            DrawTools();
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Runtime.InteropServices.COMException or ArgumentException)
        {
            radio.Show(Words.NotAdded);
            close();
        }
    }

    /// The picture, fitted whole in the room it has, and his lines drawn again at that size.
    void Fit()
    {
        var (w, h) = pixels;
        var room = (width: zoom.ActualWidth, height: zoom.ActualHeight);
        if (w <= 0 || h <= 0 || room.width <= 0 || room.height <= 0) return;
        var k = Math.Min(room.width / w, room.height / h);
        surface.Width = canvas.Width = w * k;
        surface.Height = canvas.Height = h * k;
        Redraw();
    }

    void Redraw()
    {
        canvas.Children.Clear();
        foreach (var l in lines) canvas.Children.Add(Shape(l));
    }

    /// One line at the size the picture is shown: a dot for one touch.
    FrameworkElement Shape(InkLine l)
    {
        var (w, h) = (surface.Width, surface.Height);
        var width = l.Width * Math.Max(w, h);
        var brush = Palette.Brush(Of(l.Colour));
        if (l.Points.Length == 1)
        {
            var dot = new Ellipse { Width = width, Height = width, Fill = brush };
            Canvas.SetLeft(dot, l.Points[0].X * w - width / 2);
            Canvas.SetTop(dot, l.Points[0].Y * h - width / 2);
            return dot;
        }
        var shape = new Polyline { Stroke = brush, StrokeThickness = width, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round };
        foreach (var p in l.Points) shape.Points.Add(new Windows.Foundation.Point(p.X * w, p.Y * h));
        return shape;
    }

    /// Where the pointer is, as fractions of the picture.
    InkPoint At(Microsoft.UI.Xaml.Input.PointerRoutedEventArgs e)
    {
        var p = e.GetCurrentPoint(canvas).Position;
        return new InkPoint(Math.Clamp(p.X / Math.Max(surface.Width, 1), 0, 1), Math.Clamp(p.Y / Math.Max(surface.Height, 1), 0, 1));
    }

    void Pressed(object sender, Microsoft.UI.Xaml.Input.PointerRoutedEventArgs e)
    {
        if (!pen || double.IsNaN(surface.Width)) return;
        canvas.CapturePointer(e.Pointer);
        // zoomed in, it draws as wide on the screen and so finer on the picture
        line = [At(e)];
        lineWidth = AirbandRadioMethods.InkPenWidth() / Math.Max(surface.Width, surface.Height) / zoom.ZoomFactor;
        drawing = new Polyline { Stroke = Palette.Brush(Of(colour)), StrokeThickness = lineWidth * Math.Max(surface.Width, surface.Height), StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round };
        var first = line[0];
        drawing.Points.Add(new Windows.Foundation.Point(first.X * surface.Width, first.Y * surface.Height));
        drawing.Points.Add(new Windows.Foundation.Point(first.X * surface.Width, first.Y * surface.Height));
        canvas.Children.Add(drawing);
        e.Handled = true;
    }

    void Moved(object sender, Microsoft.UI.Xaml.Input.PointerRoutedEventArgs e)
    {
        if (line == null || drawing == null) return;
        var p = At(e);
        line.Add(p);
        drawing.Points.Add(new Windows.Foundation.Point(p.X * surface.Width, p.Y * surface.Height));
        e.Handled = true;
    }

    void Released(object sender, Microsoft.UI.Xaml.Input.PointerRoutedEventArgs e)
    {
        if (line == null) return;
        lines.Add(new InkLine([.. line], colour, lineWidth));
        line = null;
        drawing = null;
        canvas.ReleasePointerCaptures();
        Redraw();
        DrawTools();
    }

    void Undo()
    {
        if (lines.Count == 0 || line != null) return;
        lines.RemoveAt(lines.Count - 1);
        Redraw();
        DrawTools();
    }

    /// His lines drawn onto the picture by the core, off the window's thread, and handed over.
    async void Finish()
    {
        if (finishing || lines.Count == 0) return;
        finishing = true;
        DrawTools();
        var drawn = lines.ToArray();
        var made = await Task.Run(() =>
        {
            try { return AirbandRadioMethods.InkOnto(File.ReadAllBytes(path), drawn); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
        });
        if (made != null) done(made); else radio.Show(Words.NotAdded);
        close();
    }
}
