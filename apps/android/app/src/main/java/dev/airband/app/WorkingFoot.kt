package dev.airband.app

// Who is at work, at the foot of the chat, where a chat shows who is typing: their badges, a word, and three dots
// going (WorkingFoot.swift). What one of them is doing now comes up over its badge, typed out, one at a time.

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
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
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.PI
import kotlin.math.sin
import uniffi.airband_radio.DeskWorker
import uniffi.airband_radio.workingWords

/// The room the line takes, whether anyone is at work or not, so the chat above it never moves: the bubble's room,
/// the badges' line under it, and the room between and above them.
val WorkingFootHeight = 58.dp
/// How far along each badge sits from the one before (they overlap), and how many are drawn.
private val step = 16.dp
private const val most = 5

/// Who is at work; what the one whose turn it is is doing comes up over its own badge, typed out (the Ticker). A
/// tap slides up the live panel.
@Composable
fun WorkingFoot(workers: List<DeskWorker>, ticker: Ticker? = null, modifier: Modifier = Modifier, onTap: (() -> Unit)? = null) {
    Box(modifier.height(WorkingFootHeight), contentAlignment = Alignment.TopStart) {
        if (workers.isEmpty()) return@Box
        Column(
            Modifier.then(if (onTap != null) Modifier.clickable(onClick = onTap) else Modifier).padding(start = 6.dp, top = 2.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            // its room is kept whether it is there or not, so the badges under it never move
            Box(Modifier.height(26.dp), contentAlignment = Alignment.BottomStart) {
                val at = ticker?.who?.let { who -> workers.take(most).indexOfFirst { it.id == who } } ?: -1
                androidx.compose.animation.AnimatedVisibility(at >= 0, enter = androidx.compose.animation.fadeIn(), exit = androidx.compose.animation.fadeOut()) {
                    DoingBubble(ticker?.shown ?: "", Modifier.offset(x = step * maxOf(0, at)))
                }
            }
            Row(Modifier.height(24.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                BadgePile(workers, most = most, step = step)
                Text(workingWords(workers.map { it.callsign }, workers.fold(0u) { a, w -> a + w.subagents }), color = Palette.quiet, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                Dots()
            }
        }
    }
}

/// Three dots that rise and fade in turn. The beat is read only in each dot's layer, so it moves them without
/// composing anything again.
@Composable
private fun Dots() {
    val beat = rememberInfiniteTransition(label = "dots").animateFloat(0f, 1f, infiniteRepeatable(tween(1200, easing = LinearEasing)), label = "beat")
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        repeat(3) { i ->
            Box(Modifier.size(5.dp).graphicsLayer {
                val phase = ((sin(beat.value * 2 * PI - i * 2 * PI / 3) + 1) / 2).toFloat()
                translationY = -2.dp.toPx() * phase
                alpha = 0.35f + 0.65f * phase
            }.background(Palette.signal, CircleShape))
        }
    }
}
