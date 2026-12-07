// What an agent wrote, drawn: the core reads the Markdown (`prose`, the one reader every app uses) and this lays
// its blocks out. `Blocks` draws everything as the Mac's Prose.swift does: headings, lists inside lists, tasks,
// tables, quotes, rules and code (inside a line, on a raised ground), a wide table or block of code scrolling
// sideways by itself. `Block` is the compact form a question draws, one RichTextBlock cut to a few lines; `Line`
// is the short version of a line (a chat row's, a grid tile's), in its styles, and `Plain` the same with none.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class Prose
{
    static readonly FontFamily Mono = new("Cascadia Mono, Consolas");
    /// The code in a line's words, gathered as the block is made: it is drawn on a raised ground.
    [ThreadStatic] static List<Run>? code;

    public static RichTextBlock Block(string text, double size = 14, int maxLines = 0, Windows.UI.Color? colour = null)
    {
        var block = new RichTextBlock
        {
            FontSize = size,
            TextWrapping = TextWrapping.Wrap,
            IsTextSelectionEnabled = maxLines == 0,
            MaxLines = maxLines,
            TextTrimming = maxLines > 0 ? TextTrimming.CharacterEllipsis : TextTrimming.None,
            Foreground = Palette.Brush(colour ?? Palette.Ink),
        };
        code = [];
        foreach (var b in AirbandRadioMethods.Prose(text)) Add(block.Blocks, b, 0, size);
        Rewritten.RaiseCode(block, code);
        code = null;
        return block;
    }

    static void Add(BlockCollection into, ProseBlock block, int depth, double size, string? marker = null)
    {
        var indent = new Thickness(depth * 16, 0, 0, 6);
        switch (block)
        {
            case ProseBlock.Paragraph p:
                into.Add(Para(p.Spans, indent, marker));
                break;
            case ProseBlock.Heading h:
                var heading = Para(h.Spans, new Thickness(depth * 16, 4, 0, 6), marker);
                heading.FontWeight = FontWeights.SemiBold;
                heading.FontSize = size + Math.Max(0, 4 - h.Level) * 1.5;
                into.Add(heading);
                break;
            case ProseBlock.List l:
                var n = l.Start ?? 1;
                foreach (var item in l.Items)
                {
                    var mark = item.Task is { } done ? (done ? "☑ " : "☐ ") : l.Start is null ? "• " : $"{n++}. ";
                    var first = true;
                    foreach (var inner in item.Blocks)
                    {
                        Add(into, inner, depth + 1, size, first ? mark : null);
                        first = false;
                    }
                }
                break;
            case ProseBlock.Code c:
                var code = new Paragraph { FontFamily = Mono, FontSize = size - 1, Margin = indent };
                code.Inlines.Add(new Run { Text = c.Text.TrimEnd('\n'), Foreground = Palette.Brush(Palette.Soft) });
                into.Add(code);
                break;
            case ProseBlock.Quote q:
                foreach (var inner in q.Blocks) Add(into, inner, depth + 1, size, marker);
                break;
            case ProseBlock.Table t:
                into.Add(Row(t.Head, indent, bold: true));
                foreach (var row in t.Rows) into.Add(Row(row, indent, bold: false));
                break;
            case ProseBlock.Rule:
                var rule = new Paragraph { Margin = indent };
                rule.Inlines.Add(new Run { Text = "———", Foreground = Palette.Brush(Palette.Dim) });
                into.Add(rule);
                break;
        }
    }

    static Paragraph Row(ProseCell[] cells, Thickness margin, bool bold)
    {
        var p = new Paragraph { Margin = margin };
        for (var i = 0; i < cells.Length; i++)
        {
            if (i > 0) p.Inlines.Add(new Run { Text = "   │   ", Foreground = Palette.Brush(Palette.Dim) });
            foreach (var s in cells[i].Spans) p.Inlines.Add(Span(s, bold));
        }
        return p;
    }

    static Paragraph Para(ProseSpan[] spans, Thickness margin, string? marker)
    {
        var p = new Paragraph { Margin = margin };
        if (marker != null) p.Inlines.Add(new Run { Text = marker, Foreground = Palette.Brush(Palette.Quiet) });
        foreach (var s in spans) p.Inlines.Add(Span(s, false));
        return p;
    }

    static Inline Span(ProseSpan s, bool bold)
    {
        var run = new Run { Text = s.Text };
        if (s.Strong || bold) run.FontWeight = FontWeights.SemiBold;
        if (s.Emphasis) run.FontStyle = Windows.UI.Text.FontStyle.Italic;
        if (s.Strike) run.TextDecorations = Windows.UI.Text.TextDecorations.Strikethrough;
        if (s.Code) { run.FontFamily = Mono; code?.Add(run); }
        // a link of every kind opens, as on the Mac (OpenLinks.cs)
        if (OpenLinks.Make(s.Link) is { } a)
        {
            a.Inlines.Add(run);
            return a;
        }
        return run;
    }
}

/// Everything an agent wrote, laid out as the Mac lays it out (Prose.swift): one element per block, each piece of
/// text selectable.
static class ProseView
{
    static readonly FontFamily Mono = new("Cascadia Mono, Consolas");
    /// Light blue: something to open and read.
    static readonly Windows.UI.Color Link = Windows.UI.Color.FromArgb(255, 92, 204, 242);

    /// The words as they stand, in one piece: the short version of a line.
    public static TextBlock Plain(string text, double size, Windows.UI.Color colour, int maxLines = 0) => new()
    {
        Text = text,
        FontSize = size,
        LineHeight = size * 1.4,
        TextWrapping = TextWrapping.Wrap,
        MaxLines = maxLines,
        TextTrimming = maxLines > 0 ? TextTrimming.CharacterEllipsis : TextTrimming.None,
        IsTextSelectionEnabled = true,
        Foreground = Palette.Brush(colour),
    };

    /// The short version of a line, as the Mac draws it: code, bold, italic, struck out and links in their styles,
    /// its line breaks kept, and nothing made a block (the core's `prose_line`). Cut to `maxLines` with an ellipsis.
    public static RichTextBlock Line(string text, double size, Windows.UI.Color colour, int maxLines = 0, bool select = true)
    {
        var block = new RichTextBlock
        {
            FontSize = size,
            LineHeight = size * 1.4,
            TextWrapping = TextWrapping.Wrap,
            MaxLines = maxLines,
            TextTrimming = maxLines > 0 ? TextTrimming.CharacterEllipsis : TextTrimming.None,
            IsTextSelectionEnabled = select,
            Foreground = Palette.Brush(colour),
        };
        var p = new Paragraph();
        var code = Into(p.Inlines, AirbandRadioMethods.ProseLine(text), size);
        block.Blocks.Add(p);
        Rewritten.RaiseCode(block, code);
        return block;
    }

    public static FrameworkElement Blocks(string text, double size = 15, Windows.UI.Color? colour = null) =>
        Of(AirbandRadioMethods.Prose(text), size, colour ?? Palette.Soft, 0, 12);

    static StackPanel Of(IEnumerable<ProseBlock> blocks, double size, Windows.UI.Color colour, int depth, double gap)
    {
        var panel = new StackPanel { Spacing = gap };
        foreach (var b in blocks) panel.Children.Add(One(b, size, colour, depth));
        return panel;
    }

    static FrameworkElement One(ProseBlock block, double size, Windows.UI.Color colour, int depth)
    {
        switch (block)
        {
            case ProseBlock.Paragraph p:
                return Words(p.Spans, size, colour);
            case ProseBlock.Heading h:
                {
                    var heading = Words(h.Spans, h.Level <= 2 ? size + 3 : size, Palette.Ink, FontWeights.Bold);
                    if (h.Level > 2) heading.Margin = new Thickness(0, 4, 0, 0);
                    Microsoft.UI.Xaml.Automation.AutomationProperties.SetHeadingLevel(heading, (Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel)Math.Min(9, (int)h.Level));
                    return heading;
                }
            case ProseBlock.List l:
                {
                    var list = new StackPanel { Spacing = 6 };
                    var last = l.Start is { } first ? $"{first + (ulong)l.Items.Length - 1}." : "";
                    for (var i = 0; i < l.Items.Length; i++)
                    {
                        var item = l.Items[i];
                        var row = new Grid { ColumnSpacing = 10 };
                        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                        row.Children.Add(Mark(item, l.Start is { } s ? s + (ulong)i : null, last, size, depth));
                        var inner = Of(item.Blocks, size, colour, depth + 1, 6);
                        Grid.SetColumn(inner, 1);
                        row.Children.Add(inner);
                        list.Children.Add(row);
                    }
                    return list;
                }
            case ProseBlock.Code c:
                {
                    var code = new TextBlock { Text = c.Text.TrimEnd('\n'), FontFamily = Mono, FontSize = size - 3.5, Foreground = Palette.Brush(colour), IsTextSelectionEnabled = true, LineHeight = (size - 3.5) * 1.35 };
                    return new Border
                    {
                        Background = Palette.Brush(Palette.Card),
                        BorderBrush = Palette.Brush(Palette.Raised, 0.6),
                        BorderThickness = new Thickness(1),
                        CornerRadius = new CornerRadius(10),
                        HorizontalAlignment = HorizontalAlignment.Stretch,
                        Child = new ScrollViewer { Content = code, Padding = new Thickness(10), HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollMode = ScrollMode.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, VerticalScrollMode = ScrollMode.Disabled },
                    };
                }
            case ProseBlock.Quote q:
                {
                    var row = new Grid { ColumnSpacing = 12 };
                    row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(3) });
                    row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                    row.Children.Add(new Border { Background = Palette.Brush(Palette.Dim), CornerRadius = new CornerRadius(1.5) });
                    var inner = Of(q.Blocks, size, Palette.Quiet, depth, 8);
                    Grid.SetColumn(inner, 1);
                    row.Children.Add(inner);
                    return row;
                }
            case ProseBlock.Table t:
                return Table(t, size, colour);
            default:
                return new Border { Height = 1, Background = Palette.Brush(Palette.Raised), HorizontalAlignment = HorizontalAlignment.Stretch };
        }
    }

    /// What stands before a list item: a tick box, its number (as wide as the widest in the list), or a dot (a ring
    /// once inside another list).
    static FrameworkElement Mark(ProseItem item, ulong? number, string last, double size, int depth)
    {
        if (item.Task is { } done)
        {
            var box = new FontIcon { Glyph = done ? "" : "", FontSize = size, Foreground = Palette.Brush(done ? Palette.Signal : Palette.Quiet), VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 3, 0, 0) };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(box, done ? "Done" : "Not done");
            return box;
        }
        if (number is { } n)
            return new TextBlock { Text = $"{n}.", FontSize = size, Foreground = Palette.Brush(Palette.Quiet), TextAlignment = TextAlignment.Right, MinWidth = last.Length * size * 0.56 };
        return new TextBlock { Text = depth == 0 ? "•" : "◦", FontSize = size, Foreground = Palette.Brush(Palette.Quiet) };
    }

    /// A table as wide as what is in it, scrolling sideways when wider than the chat.
    static FrameworkElement Table(ProseBlock.Table t, double size, Windows.UI.Color colour)
    {
        var small = size - 2;
        var grid = new Grid();
        var columns = Math.Max(t.Head.Length, t.Rows.Select(r => r.Length).DefaultIfEmpty(0).Max());
        for (var c = 0; c < columns; c++) grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var row = 0;
        HorizontalAlignment Side(int c) => (c < t.Sides.Length ? t.Sides[c] : ProseSide.Left) switch
        {
            ProseSide.Middle => HorizontalAlignment.Center,
            ProseSide.Right => HorizontalAlignment.Right,
            _ => HorizontalAlignment.Left,
        };
        void Cells(ProseCell[] cells, bool head)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            if (head)
            {
                var ground = new Border { Background = Palette.Brush(Palette.Card) };
                Grid.SetRow(ground, row);
                Grid.SetColumnSpan(ground, Math.Max(1, columns));
                grid.Children.Add(ground);
            }
            for (var c = 0; c < cells.Length; c++)
            {
                var words = Words(cells[c].Spans, small, head ? Palette.Ink : colour, head ? FontWeights.SemiBold : FontWeights.Normal);
                words.TextWrapping = TextWrapping.NoWrap;
                words.Margin = new Thickness(12, 8, 12, 8);
                words.HorizontalAlignment = Side(c);
                Grid.SetRow(words, row);
                Grid.SetColumn(words, c);
                grid.Children.Add(words);
            }
            row++;
        }
        if (t.Head.Length > 0) Cells(t.Head, true);
        foreach (var r in t.Rows)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1) });
            var line = new Border { Background = Palette.Brush(Palette.Raised) };
            Grid.SetRow(line, row++);
            Grid.SetColumnSpan(line, Math.Max(1, columns));
            grid.Children.Add(line);
            Cells(r, false);
        }
        var frame = new Border { Child = grid, CornerRadius = new CornerRadius(10), BorderBrush = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(1), HorizontalAlignment = HorizontalAlignment.Left };
        return new ScrollViewer { Content = frame, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollMode = ScrollMode.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, VerticalScrollMode = ScrollMode.Disabled };
    }

    /// Words in their styles, as one piece of text that wraps and can be selected. A link opens.
    static RichTextBlock Words(ProseSpan[] spans, double size, Windows.UI.Color colour, Windows.UI.Text.FontWeight? weight = null)
    {
        var block = new RichTextBlock { FontSize = size, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true, Foreground = Palette.Brush(colour), LineHeight = size * 1.42 };
        if (weight is { } w) block.FontWeight = w;
        var p = new Paragraph();
        var code = Into(p.Inlines, spans, size);
        block.Blocks.Add(p);
        // on a raised ground (Rewritten.cs)
        Rewritten.RaiseCode(block, code);
        return block;
    }

    /// Words in their styles added to `into`; what of them is code, for a ground to be raised under it.
    static List<Run> Into(InlineCollection into, IEnumerable<ProseSpan> spans, double size)
    {
        var code = new List<Run>();
        foreach (var s in spans)
        {
            var run = new Run { Text = s.Text };
            if (s.Code) { run.FontFamily = Mono; run.FontSize = size - 1.5; code.Add(run); }
            if (s.Strong) { run.FontWeight = FontWeights.SemiBold; run.Foreground = Palette.Brush(Palette.Ink); }
            if (s.Emphasis) run.FontStyle = Windows.UI.Text.FontStyle.Italic;
            if (s.Strike) run.TextDecorations = Windows.UI.Text.TextDecorations.Strikethrough;
            if (OpenLinks.Make(s.Link) is { } a)
            {
                a.Foreground = Palette.Brush(Link);
                a.UnderlineStyle = UnderlineStyle.Single;
                a.Inlines.Add(run);
                into.Add(a);
            }
            else into.Add(run);
        }
        return code;
    }
}
