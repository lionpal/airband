package dev.airband.app

import androidx.compose.ui.graphics.Color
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
fun prose(text: String, size: TextUnit, codeColour: Color? = null): AnnotatedString = buildAnnotatedString {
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
