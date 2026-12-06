package dev.airband.app

// Who is at work, at the foot of the chat, where a chat shows who is typing: their badges, a word, and three dots
// going (WorkingFoot.swift).

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.PI
import kotlin.math.sin
import uniffi.airband_radio.DeskWorker
import uniffi.airband_radio.workingWords

/// The room the line takes, whether anyone is at work or not, so the chat above it never moves.
val WorkingFootHeight = 58.dp

@Composable
fun WorkingFoot(workers: List<DeskWorker>, modifier: Modifier = Modifier) {
    Box(modifier.height(WorkingFootHeight), contentAlignment = Alignment.BottomStart) {
        if (workers.isEmpty()) return@Box
        Row(Modifier.padding(start = 6.dp).height(24.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BadgePile(workers)
            Text(workingWords(workers.map { it.callsign }, workers.fold(0u) { a, w -> a + w.subagents }), color = Palette.quiet, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1)
            Dots()
        }
    }
}

/// Three dots that rise and fade in turn.
@Composable
private fun Dots() {
    val t = rememberInfiniteTransition(label = "dots").animateFloat(0f, 1f, infiniteRepeatable(tween(1200, easing = LinearEasing)), label = "beat").value
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        repeat(3) { i ->
            val phase = ((sin(t * 2 * PI - i * 2 * PI / 3) + 1) / 2).toFloat()
            Box(Modifier.size(5.dp).offset(y = (-2 * phase).dp).alpha(0.35f + 0.65f * phase).background(Palette.signal, CircleShape))
        }
    }
}
