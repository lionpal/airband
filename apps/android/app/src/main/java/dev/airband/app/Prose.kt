package dev.airband.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.material.icons.filled.CheckBox
import androidx.compose.material.icons.filled.CheckBoxOutlineBlank
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp

/// What an agent wrote, with its inline styles: `code`, **bold** and *italic*, as the iPhone reads them
/// (Markdown's inline syntax, the lines kept as they are). Code is set a little smaller than the words around it:
/// a monospaced letter is wider than a plain one.
@androidx.compose.runtime.Composable
fun prose(text: String, size: TextUnit, codeColour: Color? = null): AnnotatedString =
    androidx.compose.runtime.remember(text, size, codeColour) { inlineProse(text, size, codeColour) }

private fun inlineProse(text: String, size: TextUnit, codeColour: Color?): AnnotatedString = buildAnnotatedString {
    var i = 0
    fun run(close: String, style: SpanStyle): Boolean {
        val open = close.length
        val end = text.indexOf(close, i + open)
        if (end <= i + open) return false
        pushStyle(style)
        append(text, i + open, end)
        pop()
        i = end + open
        return true
    }
    while (i < text.length) {
        val handled = when {
            text.startsWith("`", i) -> run("`", SpanStyle(fontFamily = FontFamily.Monospace, fontSize = (size.value - 3).sp, color = codeColour ?: Color.Unspecified))
            text.startsWith("**", i) -> run("**", SpanStyle(fontWeight = FontWeight.Bold))
            text.startsWith("*", i) && i + 1 < text.length && !text[i + 1].isWhitespace() -> run("*", SpanStyle(fontStyle = FontStyle.Italic))
            else -> false
        }
        if (!handled) { append(text[i]); i++ }
    }
}

/// What an agent wrote, drawn as it was meant (Prose.swift): headings, lists inside lists, tasks, tables, quotes,
/// rules and code, with bold, links and inline code in the words. The core reads the marks (`prose`, its one
/// Markdown reader) and hands back blocks; nothing here looks at a mark. A wide table or block of code scrolls
/// sideways by itself, and the page never does.
@androidx.compose.runtime.Composable
fun Prose(text: String, size: TextUnit = 17.sp, colour: Color = Palette.soft, modifier: androidx.compose.ui.Modifier = androidx.compose.ui.Modifier) {
    // reading a long message takes a moment and a view is drawn many times: each text is read once
    val blocks = androidx.compose.runtime.remember(text) { proseRead(text) }
    androidx.compose.foundation.layout.Column(modifier) { ProseBlocks(blocks, size, colour, 0, 12) }
}

private val proseKept = object : LinkedHashMap<String, List<uniffi.airband_core.ProseBlock>>(64, 0.75f, true) {
    override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, List<uniffi.airband_core.ProseBlock>>?) = size > 200
}
private fun proseRead(text: String) = synchronized(proseKept) { proseKept.getOrPut(text) { uniffi.airband_radio.prose(text) } }

@androidx.compose.runtime.Composable
private fun ProseBlocks(blocks: List<uniffi.airband_core.ProseBlock>, size: TextUnit, colour: Color, depth: Int, gap: Int) {
    androidx.compose.foundation.layout.Column(verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(gap.dp)) {
        blocks.forEach { ProseBlockView(it, size, colour, depth) }
    }
}

@androidx.compose.runtime.Composable
private fun ProseBlockView(block: uniffi.airband_core.ProseBlock, size: TextUnit, colour: Color, depth: Int) {
    when (block) {
        is uniffi.airband_core.ProseBlock.Paragraph -> ProseText(words(block.spans, size), colour, size, lineHeight = (size.value * 1.32f).sp)
        is uniffi.airband_core.ProseBlock.Heading -> ProseText(
            words(block.spans, if (block.level.toInt() <= 2) (size.value + 3).sp else size, FontWeight.Bold), Palette.ink, size,
            modifier = androidx.compose.ui.Modifier.padding(top = if (block.level.toInt() <= 2) 0.dp else 4.dp),
        )
        is uniffi.airband_core.ProseBlock.List -> androidx.compose.foundation.layout.Column(verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) {
            val last = block.start?.let { it + (block.items.size - 1).toULong() }
            block.items.forEachIndexed { i, item ->
                androidx.compose.foundation.layout.Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(10.dp)) {
                    // what stands before an item: its number, a tick box, or a dot (a ring once inside another list)
                    val task = item.task
                    val number = block.start?.let { it + i.toULong() }
                    when {
                        task != null -> androidx.compose.material3.Icon(
                            if (task) androidx.compose.material.icons.Icons.Filled.CheckBox else androidx.compose.material.icons.Icons.Filled.CheckBoxOutlineBlank,
                            if (task) "Done" else "Not done", tint = if (task) Palette.signal else Palette.quiet,
                            modifier = androidx.compose.ui.Modifier.padding(top = 2.dp).size((size.value + 2).dp),
                        )
                        number != null -> androidx.compose.material3.Text(
                            "$number.", color = Palette.quiet, fontSize = size, textAlign = androidx.compose.ui.text.style.TextAlign.End,
                            // as wide as the widest number in this list, so the words line up
                            modifier = androidx.compose.ui.Modifier.widthIn(min = ("${last ?: number}.".length * size.value * 0.6f).dp),
                        )
                        else -> androidx.compose.material3.Text(if (depth == 0) "•" else "◦", color = Palette.quiet, fontSize = size)
                    }
                    androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.weight(1f)) { ProseBlocks(item.blocks, size, colour, depth + 1, 6) }
                }
            }
        }
        is uniffi.airband_core.ProseBlock.Code -> androidx.compose.foundation.layout.Box(
            androidx.compose.ui.Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(Palette.card)
                .border(1.dp, Palette.raised.copy(alpha = 0.6f), RoundedCornerShape(10.dp)).horizontalScroll(androidx.compose.foundation.rememberScrollState()),
        ) {
            androidx.compose.material3.Text(block.text.trimEnd('\n'), color = colour, fontFamily = FontFamily.Monospace, fontSize = (size.value - 3.5f).sp, lineHeight = (size.value + 2).sp, softWrap = false, modifier = androidx.compose.ui.Modifier.padding(10.dp))
        }
        is uniffi.airband_core.ProseBlock.Quote -> androidx.compose.foundation.layout.Row(androidx.compose.ui.Modifier.height(androidx.compose.foundation.layout.IntrinsicSize.Min), horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(12.dp)) {
            androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.width(3.dp).fillMaxHeight().clip(RoundedCornerShape(1.5.dp)).background(Palette.dim))
            ProseBlocks(block.blocks, size, Palette.quiet, depth, 8)
        }
        is uniffi.airband_core.ProseBlock.Table -> ProseTable(block, size, colour)
        is uniffi.airband_core.ProseBlock.Rule -> androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.fillMaxWidth().height(1.dp).background(Palette.raised))
    }
}

/// Words that may hold links: a tap on a link opens it.
@androidx.compose.runtime.Composable
private fun ProseText(text: AnnotatedString, colour: Color, size: TextUnit, lineHeight: TextUnit = TextUnit.Unspecified, modifier: androidx.compose.ui.Modifier = androidx.compose.ui.Modifier) {
    androidx.compose.material3.Text(text, color = colour, fontSize = size, lineHeight = lineHeight, modifier = modifier.fillMaxWidth())
}

/// A table as wide as what is in it, each column as wide as its widest cell. One wider than the screen scrolls
/// sideways.
@androidx.compose.runtime.Composable
private fun ProseTable(table: uniffi.airband_core.ProseBlock.Table, size: TextUnit, colour: Color) {
    val small = (size.value - 2).sp
    val columns = maxOf(table.head.size, table.rows.maxOfOrNull { it.size } ?: 0)
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    val density = androidx.compose.ui.platform.LocalDensity.current
    // each column as wide as its widest cell, measured once
    val widths = androidx.compose.runtime.remember(table) {
        (0 until columns).map { c ->
            val cells = listOfNotNull(table.head.getOrNull(c)?.let { words(it.spans, small, FontWeight.SemiBold) }) + table.rows.mapNotNull { r -> r.getOrNull(c)?.let { words(it.spans, small) } }
            val px = cells.maxOfOrNull { measurer.measure(it, androidx.compose.ui.text.TextStyle(fontSize = small, fontFamily = Inter)).size.width } ?: 0
            with(density) { px.toDp() } + 25.dp
        }
    }
    fun side(c: Int) = when (table.sides.getOrNull(c)) {
        uniffi.airband_core.ProseSide.RIGHT -> androidx.compose.ui.text.style.TextAlign.End
        uniffi.airband_core.ProseSide.MIDDLE -> androidx.compose.ui.text.style.TextAlign.Center
        else -> androidx.compose.ui.text.style.TextAlign.Start
    }
    @androidx.compose.runtime.Composable
    fun row(cells: List<uniffi.airband_core.ProseCell>, head: Boolean) = androidx.compose.foundation.layout.Row(if (head) androidx.compose.ui.Modifier.background(Palette.card) else androidx.compose.ui.Modifier) {
        (0 until columns).forEach { c ->
            androidx.compose.material3.Text(
                words(cells.getOrNull(c)?.spans.orEmpty(), small, if (head) FontWeight.SemiBold else FontWeight.Normal),
                color = if (head) Palette.ink else colour, fontSize = small, softWrap = false, textAlign = side(c),
                modifier = androidx.compose.ui.Modifier.width(widths[c]).padding(horizontal = 12.dp, vertical = 8.dp),
            )
        }
    }
    androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.fillMaxWidth().horizontalScroll(androidx.compose.foundation.rememberScrollState())) {
        androidx.compose.foundation.layout.Column(androidx.compose.ui.Modifier.clip(RoundedCornerShape(10.dp)).border(1.dp, Palette.raised, RoundedCornerShape(10.dp)).width(androidx.compose.foundation.layout.IntrinsicSize.Max)) {
            if (table.head.isNotEmpty()) row(table.head, true)
            table.rows.forEach { r ->
                androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.fillMaxWidth().height(1.dp).background(Palette.raised))
                row(r, false)
            }
        }
    }
}

/// Words in their styles, as one piece of text that wraps. A link is underlined and opens when tapped.
private fun words(spans: List<uniffi.airband_core.ProseSpan>, size: TextUnit, weight: FontWeight = FontWeight.Normal): AnnotatedString = buildAnnotatedString {
    for (span in spans) {
        var style = SpanStyle(fontSize = size, fontWeight = if (span.strong && weight == FontWeight.Normal) FontWeight.SemiBold else weight)
        if (span.code) style = style.merge(SpanStyle(fontFamily = FontFamily.Monospace, fontSize = (size.value - 1.5f).sp, background = Palette.raised.copy(alpha = 0.7f)))
        if (span.emphasis) style = style.merge(SpanStyle(fontStyle = FontStyle.Italic))
        if (span.strong) style = style.merge(SpanStyle(color = Palette.ink))
        if (span.strike) style = style.merge(SpanStyle(textDecoration = androidx.compose.ui.text.style.TextDecoration.LineThrough))
        val link = span.link
        if (link != null) {
            pushLink(androidx.compose.ui.text.LinkAnnotation.Url(link, androidx.compose.ui.text.TextLinkStyles(SpanStyle(color = Palette.read, textDecoration = androidx.compose.ui.text.style.TextDecoration.Underline))))
            withStyle(style) { append(span.text) }
            pop()
        } else withStyle(style) { append(span.text) }
    }
}
