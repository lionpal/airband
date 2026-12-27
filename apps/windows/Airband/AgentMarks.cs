// The small marks beside an agent in the list, as Marks.swift on the Mac: the coding tool it is (that tool's own
// mark), the computer it is on when he has several (a picture by the computer's shape), its pin, and the ring that
// says how far along its task list is, which opens the list.
using System.Text.RegularExpressions;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using uniffi.airband_core;
using uniffi.airband_radio;
using Path = Microsoft.UI.Xaml.Shapes.Path;
using TaskStatus = uniffi.airband_radio.TaskStatus;

namespace Airband;

static partial class AgentMarks
{
    /// Each tool's mark, by its id, as the outline its drawing is: read once from the Mac's drawing of it.
    static readonly Dictionary<string, string?> outlines = [];

    [GeneratedRegex("\\sd=\"([^\"]+)\"")]
    private static partial Regex Outline();

    /// The outline of a coding tool's mark, or nothing for a tool there is no drawing of.
    static string? ToolOutline(string tool)
    {
        if (outlines.TryGetValue(tool, out var known)) return known;
        string? d = null;
        try
        {
            var file = System.IO.Path.Combine(AppContext.BaseDirectory, "Tools", $"harness-{tool}.imageset", "mark.svg");
            if (File.Exists(file) && Outline().Match(File.ReadAllText(file)) is { Success: true } m) d = m.Groups[1].Value;
        }
        catch (IOException) { }
        outlines[tool] = d;
        return d;
    }

    /// A coding tool's mark, in the colour given; a terminal for a tool there is no drawing of.
    public static FrameworkElement Tool(string tool, double size, Windows.UI.Color colour)
    {
        if (ToolOutline(tool) is { } d)
        {
            try
            {
                var geometry = (Geometry)Microsoft.UI.Xaml.Markup.XamlBindingHelper.ConvertValue(typeof(Geometry), d);
                // the drawings are on a 24-point square
                var path = new Path { Data = geometry, Fill = Palette.Brush(colour), Stretch = Stretch.Uniform, Width = size, Height = size };
                return new Viewbox { Width = size, Height = size, Child = path, VerticalAlignment = VerticalAlignment.Center };
            }
            catch (Exception e) when (e is ArgumentException or System.Runtime.InteropServices.COMException) { }
        }
        return new FontIcon { Glyph = "\uE756", FontSize = size * 0.9, Foreground = Palette.Brush(colour), VerticalAlignment = VerticalAlignment.Center };
    }

    /// The picture a computer is drawn with, as a symbol of the system's font.
    public static string Glyph(ComputerPicture picture) => picture switch
    {
        ComputerPicture.Laptop => "\uE7F8",
        ComputerPicture.Imac or ComputerPicture.Plain => "\uE7F4",
        ComputerPicture.Chip => "\uE950",
        ComputerPicture.Game => "\uE7FC",
        ComputerPicture.Star => "\uE734",
        ComputerPicture.Bolt => "\uE945",
        ComputerPicture.Heart => "\uEB51",
        ComputerPicture.Smiley => "\uE76E",
        ComputerPicture.Robot => "\uE99A",
        ComputerPicture.Cloud => "\uE753",
        ComputerPicture.Sun => "\uE706",
        ComputerPicture.Moon => "\uE708",
        ComputerPicture.Music => "\uEC4F",
        ComputerPicture.Headphones => "\uE7F6",
        // a box of a computer: a mini, a studio, a tower
        ComputerPicture.Mini or ComputerPicture.Studio or ComputerPicture.Pro or ComputerPicture.Pc or ComputerPicture.Server or ComputerPicture.Tower => "\uE977",
        // fun ones with no glyph in Windows' icons: a plain computer
        _ => "\uE7F4",
    };

    /// The tool it is, and the computer it is on when the core names one (he has several).
    public static FrameworkElement For(Radio radio, DeskMember agent)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, VerticalAlignment = VerticalAlignment.Center, IsHitTestVisible = false };
        row.Children.Add(Tool(agent.Harness, 13, Palette.Quiet));
        var said = new List<string> { agent.ToolName };
        if (agent.Station is { } station && radio.View?.Stations.FirstOrDefault(s => s.Id == station) is { } computer)
        {
            row.Children.Add(new FontIcon { Glyph = Glyph(computer.Picture), FontSize = 13, Foreground = Palette.Brush(Palette.Quiet) });
            said.Add(computer.Name);
        }
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(row, string.Join(", ", said.Where(s => s.Length > 0)));
        return row;
    }

    /// The one-click pin on an agent's row: pinned, it is at the top of the view of everyone.
    public static Button PinToggle(Radio radio, DeskMember agent)
    {
        var named = AirbandRadioMethods.AgentNamed(agent.Callsign);
        var pin = new Button
        {
            // the pin's own glyph, filled while pinned
            Content = new FontIcon { Glyph = agent.Pinned ? "\uE841" : "\uE718", FontSize = 12, Foreground = Palette.Brush(agent.Pinned ? Palette.Ink : Palette.Dim) },
            Padding = new Thickness(6, 4, 6, 4),
            Background = Palette.Clear,
            BorderThickness = new Thickness(0),
            VerticalAlignment = VerticalAlignment.Center,
        };
        var name = agent.Pinned ? named.Unpin : named.Pin;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(pin, name);
        ToolTipService.SetToolTip(pin, name);
        var id = agent.Id;
        var pinned = agent.Pinned;
        pin.Click += (_, _) => radio.Pin(id, !pinned);
        return pin;
    }

    /// How far along an agent's task list is, as a small ring filled by the share done, as a button that opens
    /// the list. Nothing when it keeps no list.
    public static Button? Tasks(AgentTask[] tasks)
    {
        if (tasks.Length == 0) return null;
        var share = AirbandRadioMethods.TasksShare(tasks);
        var ring = new Grid { Width = 16, Height = 16 };
        ring.Children.Add(new Ellipse { Stroke = Palette.Brush(Palette.Dim, 0.6), StrokeThickness = 2.5 });
        ring.Children.Add(Arc(share, 16, 2.5));
        var button = new Button { Content = ring, Padding = new Thickness(6, 4, 6, 4), Background = Palette.Clear, BorderThickness = new Thickness(0), VerticalAlignment = VerticalAlignment.Center };
        var said = AirbandRadioMethods.TasksDone(tasks);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, said);
        ToolTipService.SetToolTip(button, said);
        button.Flyout = new Flyout { Content = TaskList(tasks), Placement = FlyoutPlacementMode.RightEdgeAlignedTop };
        return button;
    }

    /// The done part of the ring: an arc from the top, clockwise.
    static FrameworkElement Arc(double share, double side, double thickness)
    {
        if (share <= 0) return new Grid();
        var r = (side - thickness) / 2;
        var c = side / 2;
        if (share >= 1) return new Ellipse { Stroke = Palette.Brush(Palette.Signal), StrokeThickness = thickness };
        var angle = share * 2 * Math.PI;
        var end = new Windows.Foundation.Point(c + r * Math.Sin(angle), c - r * Math.Cos(angle));
        var figure = new PathFigure { StartPoint = new Windows.Foundation.Point(c, c - r), IsClosed = false };
        figure.Segments.Add(new ArcSegment { Point = end, Size = new Windows.Foundation.Size(r, r), SweepDirection = SweepDirection.Clockwise, IsLargeArc = share > 0.5 });
        var geometry = new PathGeometry();
        geometry.Figures.Add(figure);
        return new Path { Data = geometry, Stroke = Palette.Brush(Palette.Signal), StrokeThickness = thickness, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round };
    }

    /// An agent's task list: each task with whether it is done, being done, or still to do.
    static FrameworkElement TaskList(AgentTask[] tasks)
    {
        var list = new StackPanel { Spacing = 12, MaxWidth = 320 };
        foreach (var task in tasks)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
            var (glyph, colour) = task.Status switch
            {
                TaskStatus.Done => ("\uEC61", Palette.Signal),
                TaskStatus.Active => ("\uE7C8", Palette.Ink),
                _ => ("\uEA3A", Palette.Dim),
            };
            row.Children.Add(new FontIcon { Glyph = glyph, FontSize = 14, Foreground = Palette.Brush(colour), VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 2, 0, 0) });
            row.Children.Add(new TextBlock { Text = task.Title, FontSize = 14, TextWrapping = TextWrapping.Wrap, MaxWidth = 280, Foreground = Palette.Brush(task.Status == TaskStatus.Done ? Palette.Quiet : Palette.Ink) });
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(row, $"{task.Title}, {AirbandRadioMethods.TaskStatusWords(task.Status)}");
            list.Children.Add(row);
        }
        return new ScrollViewer { Content = list, MaxHeight = 420 };
    }

    /// The agents he pinned, at the top of the view of everyone: each its badge with the dot for what it is doing
    /// on its corner. A click opens its chat.
    public static FrameworkElement Pinned(Radio radio, DeskPin pin)
    {
        var face = new Grid { Width = 34, Height = 34 };
        face.Children.Add(Marks.Badge(pin.Badge, pin.Colour, 30));
        // the dot on a small round of the ground, so it reads apart from the badge under it
        var dot = new Grid { Width = 14, Height = 14, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(0, 0, -3, -3) };
        dot.Children.Add(new Ellipse { Fill = Palette.Brush(Palette.Ground) });
        var state = Marks.Dot(pin.State);
        state.Margin = new Thickness(-3);
        dot.Children.Add(state);
        face.Children.Add(dot);
        var button = new Button { Content = face, Padding = new Thickness(2), Background = Palette.Clear, BorderThickness = new Thickness(0), CanDrag = true, AllowDrop = true };
        var said = $"{pin.Callsign}, {AirbandRadioMethods.SpokenState(pin.State)}" + (pin.Unread > 0 ? $", {pin.Unread} unread" : "");
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, said);
        ToolTipService.SetToolTip(button, pin.Callsign);
        var agent = pin.Agent;
        button.Click += (_, _) => { radio.Look(radio.Member(agent)?.team.Id, agent); GridShown.On = false; };
        button.DragStarting += (_, e) =>
        {
            e.Data.Properties["airband.pin"] = agent;
            e.Data.RequestedOperation = Windows.ApplicationModel.DataTransfer.DataPackageOperation.Move;
        };
        button.DragOver += (_, e) =>
        {
            if (e.DataView.Properties.TryGetValue("airband.pin", out var raw) && raw is string from && from != agent)
            {
                e.AcceptedOperation = Windows.ApplicationModel.DataTransfer.DataPackageOperation.Move;
                e.DragUIOverride.IsCaptionVisible = false;
            }
        };
        button.Drop += (_, e) =>
        {
            if (e.DataView.Properties.TryGetValue("airband.pin", out var raw) && raw is string from && from != agent)
            {
                radio.MovePin(from, agent);
            }
        };
        return button;
    }
}
