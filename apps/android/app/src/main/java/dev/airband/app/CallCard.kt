package dev.airband.app

// A call an agent asks leave to make, drawn as the call itself and never as its input in JSON (CallCard.swift): what
// the line says (what it wants, and the question or how it ended), then the call in a panel of its own.
// - A message to another agent: its writer, an arrow and the agent it is written to, then the words.
// - Files sent to him: each by its name, then the caption.
// - Another of airband's own tools: its sentence, and the words it carries.
// - Any other tool: its title over its arguments, folded past a few with the way to see them all.
// Every word on it is the core's (`ChatCall`); open or answered, the same card.

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.ChatCall
import uniffi.airband_radio.ChatMessage

/// `size`, `weight` and `colour` are those of what the line says: an open question stands out, one answered sits
/// back. `saidInset` keeps room at its right for the buttons in an open card's corner.
@Composable
fun CallCard(m: ChatMessage, call: ChatCall, size: TextUnit = 16.sp, weight: FontWeight = FontWeight.Normal, colour: Color = Palette.soft, saidInset: Dp = 0.dp) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(prose(call.said, size), color = colour, fontSize = size, fontWeight = weight, lineHeight = (size.value + 5).sp, modifier = Modifier.fillMaxWidth().padding(end = saidInset))
        Column(
            Modifier.fillMaxWidth().background(Palette.raised.copy(alpha = 0.6f), RoundedCornerShape(14.dp)).padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            val reader = call.reader
            when {
                reader != null -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Who(m.writer, 13.sp, FontWeight.SemiBold, Palette.quiet, 18.dp)
                    Icon(Icons.AutoMirrored.Filled.ArrowForward, "to", tint = Palette.dim, modifier = Modifier.size(12.dp))
                    Who(reader, 13.sp, FontWeight.SemiBold, Palette.quiet, 18.dp)
                }
                call.files.isNotEmpty() -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    call.files.forEach { name ->
                        Row(
                            Modifier.heightIn(min = 34.dp).background(Palette.field, RoundedCornerShape(10.dp)).padding(horizontal = 10.dp),
                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Icon(Icons.Filled.Description, null, tint = Palette.soft, modifier = Modifier.size(15.dp))
                            Text(name, color = Palette.soft, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                        }
                    }
                }
                call.sentence != null -> Text(prose(call.sentence!!, 15.sp), color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.Medium)
                else -> Text(call.title, color = Palette.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            call.text?.takeIf { it.isNotEmpty() }?.let { Text(prose(it, 15.sp), color = Palette.ink, fontSize = 15.sp, lineHeight = 20.sp) }
            if (call.rows.isNotEmpty()) CallRows(call)
        }
    }
}

/// A tool's arguments, each its key over its value, past `folded` a tap away.
@Composable
private fun CallRows(call: ChatCall) {
    var all by remember { mutableStateOf(false) }
    val folded = call.folded.toInt()
    val shown = if (all) call.rows.size else minOf(call.rows.size, folded)
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        call.rows.take(shown).forEach { row ->
            Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
                Text(row.key, color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                Text(if (row.cut) row.value + "…" else row.value, color = Palette.ink, fontSize = 14.sp, maxLines = if (row.cut) 1 else 3, overflow = TextOverflow.Ellipsis)
            }
        }
        if (call.rows.size > folded) ShowAll(all) { all = !all }
    }
}

/// "Show all" or "Show less", with its chevron: under something drawn cut.
@Composable
fun ShowAll(all: Boolean, toggle: () -> Unit) {
    Row(Modifier.heightIn(min = 32.dp).clickable(onClick = toggle), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Icon(if (all) Icons.Filled.KeyboardArrowUp else Icons.Filled.KeyboardArrowDown, null, tint = Palette.soft, modifier = Modifier.size(16.dp))
        Text(if (all) "Show less" else "Show all", color = Palette.soft, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
    }
}
