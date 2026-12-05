// What an agent wrote, drawn: the core reads the Markdown (`prose`, the one reader every app uses) and this lays
// its blocks out in a RichTextBlock, the system's text that can be selected and copied.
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
        foreach (var b in AirbandRadioMethods.Prose(text)) Add(block.Blocks, b, 0, size);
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
        if (s.Code) run.FontFamily = Mono;
        if (s.Link is { } link && Uri.TryCreate(link, UriKind.Absolute, out var uri) && (uri.Scheme == "https" || uri.Scheme == "http"))
        {
            var a = new Hyperlink { NavigateUri = uri };
            a.Inlines.Add(run);
            return a;
        }
        return run;
    }
}
