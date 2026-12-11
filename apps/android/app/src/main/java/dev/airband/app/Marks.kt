package dev.airband.app

// The small marks that say who and what at a glance, as Marks.swift draws them: an agent's badge, a count of
// what is unread, the dot for what a team is doing, the header of a line.

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.AgentState
import uniffi.airband_radio.ChatMessage
import uniffi.airband_radio.ChatWho
import uniffi.airband_radio.DeskPin
import uniffi.airband_radio.DeskWorker

/// Who an agent is, at a glance: its two characters on its team's colour, in a square with rounded corners.
@Composable
fun Badge(text: String, colour: UByte?, size: Dp = 22.dp, agent: String? = null) {
    if (agent != null) {
        val radio = Radio.get()
        val card = radio.member(agent)?.first?.agentCard ?: radio.view?.workers?.firstOrNull { it.id == agent }?.agentCard
        if (card?.avatar != null && card.definedAs != null) {
            AgentAvatar(radio, card, colour, size)
            return
        }
    }
    Box(Modifier.size(size).background(Palette.team(colour), RoundedCornerShape(size * 0.3f)), contentAlignment = Alignment.Center) {
        Text(text, color = Palette.ground, fontSize = (size.value * 0.5f).sp, fontWeight = FontWeight.Bold, maxLines = 1, lineHeight = (size.value * 0.5f).sp)
    }
}

/// How many things have been said somewhere he is not looking: a small count. Nothing when there are none.
@Composable
fun Unread(count: UInt, modifier: Modifier = Modifier) {
    if (count == 0u) return
    Box(modifier.defaultMinSize(18.dp, 18.dp).background(Palette.ink, CircleShape).padding(horizontal = 5.dp), contentAlignment = Alignment.Center) {
        Text(if (count > 99u) "99+" else "$count", color = Palette.ground, fontSize = 11.sp, fontWeight = FontWeight.Bold, lineHeight = 11.sp)
    }
}

/// What a team or an agent is doing, as a dot: green and pulsing while working, amber when waiting on him, grey
/// and still when it has stopped without finishing, an empty ring when it has finished.
@Composable
fun StateDot(state: AgentState, working: Boolean = false) {
    val color = when (state) {
        AgentState.ASKING -> Palette.ask
        AgentState.WORKING -> Palette.signal
        AgentState.STALLED -> Palette.quiet
        AgentState.IDLE -> Palette.dim
    }
    val pulsing = state == AgentState.WORKING || working
    // the ring going out, read only while it is drawn: it moves without composing the dot again
    val pulse = if (pulsing) rememberInfiniteTransition(label = "dot").animateFloat(0f, 1f, infiniteRepeatable(tween(1600, easing = LinearEasing), RepeatMode.Restart), label = "out") else null
    Box(Modifier.size(8.dp), contentAlignment = Alignment.Center) {
        if (pulse != null) Box(Modifier.size(8.dp).drawBehind {
            val t = pulse.value
            val grown = 1f + 1.4f * t
            val width = 2.dp.toPx() * grown
            drawCircle(Palette.signal.copy(alpha = 0.6f * (1 - t)), radius = (size.minDimension / 2) * grown - width / 2, style = androidx.compose.ui.graphics.drawscope.Stroke(width))
        })
        Box(
            Modifier.size(8.dp).then(
                if (state == AgentState.IDLE) Modifier.border(1.5.dp, Palette.dim, CircleShape) else Modifier.background(color, CircleShape),
            ),
        )
    }
}

/// An agent he pinned, in the row of teams: its badge the height of the row, with its dot on the corner.
@Composable
fun PinnedAgent(pin: DeskPin) {
    Box(Modifier.padding(horizontal = 0.dp)) {
        Badge(pin.badge, pin.colour, 34.dp, pin.agent)
        Box(Modifier.align(Alignment.BottomEnd).offset(3.dp, 3.dp).background(Palette.ground, CircleShape).padding(2.5.dp)) { StateDot(pin.state) }
    }
}

/// Agents' badges, overlapping, each ringed in the colour behind it: the first `most`, then how many more.
@Composable
fun BadgePile(agents: List<DeskWorker>, most: Int = 5, step: Dp = 16.dp, size: Dp = 22.dp, ground: Color = Palette.ground) {
    val corner = RoundedCornerShape(size * 7f / 22f)
    Row(horizontalArrangement = Arrangement.spacedBy(-(size - step))) {
        agents.take(most).forEach { a ->
            Box(Modifier.background(ground, corner).border(2.dp, ground, corner)) { Badge(a.badge, a.colour, size, a.id) }
        }
        if (agents.size > most) {
            Box(Modifier.defaultMinSize(size, size).background(Palette.raised, corner).border(2.dp, ground, corner).padding(horizontal = size / 4.4f), contentAlignment = Alignment.Center) {
                Text("+${agents.size - most}", color = Palette.soft, fontSize = (size.value / 2).sp, fontWeight = FontWeight.Bold)
            }
        }
    }
}

/// The header of a line, one way everywhere: who wrote it, and for a message between agents an arrow and who it
/// was written to.
@Composable
fun LineHead(m: ChatMessage, size: TextUnit = 13.sp, weight: FontWeight = FontWeight.SemiBold, colour: Color = Palette.quiet, badge: Dp = 20.dp) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Who(m.writer, size, weight, colour, badge)
        m.reader?.let {
            Icon(Icons.AutoMirrored.Filled.ArrowForward, null, tint = Palette.dim, modifier = Modifier.size((size.value * 0.9f).dp))
            Who(it, size, weight, colour, badge)
        }
    }
}

/// One agent in a header: its badge, its name, and its team's name after a dot, smaller and grey.
@Composable
fun Who(who: ChatWho, size: TextUnit, weight: FontWeight, colour: Color, badge: Dp) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        if (who.badge.isNotEmpty()) Badge(who.badge, who.colour, badge, who.agent)
        Text(who.name, color = colour, fontSize = size, fontWeight = weight, maxLines = 1, overflow = TextOverflow.Ellipsis)
        who.team?.let { Text(" · $it", color = Palette.quiet, fontSize = size, maxLines = 1, overflow = TextOverflow.Ellipsis) }
    }
}

/// A small round button's face: one symbol on a raised circle.
@Composable
fun RoundIcon(icon: androidx.compose.ui.graphics.vector.ImageVector, side: Dp, glyph: Dp, tint: Color = Palette.ink, description: String? = null) {
    Box(Modifier.size(side).background(Palette.raised, CircleShape), contentAlignment = Alignment.Center) {
        Icon(icon, description, tint = tint, modifier = Modifier.size(glyph))
    }
}

/// A faint drawn line under a chip's words: its team's colour.
fun Modifier.underline(colour: Color): Modifier = drawBehind {
    drawRoundRect(colour, topLeft = androidx.compose.ui.geometry.Offset(0f, size.height - 2.dp.toPx()), size = androidx.compose.ui.geometry.Size(size.width, 2.dp.toPx()), cornerRadius = androidx.compose.ui.geometry.CornerRadius(1.dp.toPx()))
}

@Suppress("unused")
private val unusedStroke = Stroke(1f)

/// The plain "i" of the iPhone's `info` symbol: a dot over a stem with a foot, no circle round it.
val InfoGlyph: androidx.compose.ui.graphics.vector.ImageVector by lazy {
    androidx.compose.ui.graphics.vector.ImageVector.Builder("info", 24.dp, 24.dp, 24f, 24f).apply {
        addPath(androidx.compose.ui.graphics.vector.PathParser().parsePathString(
            "M12,2.2a2.3,2.3 0,1 1,0 4.6a2.3,2.3 0,1 1,0 -4.6z" +
            "M8.4,9.2h5.6v10.2h2.2v2.4h-8v-2.4h2.4v-7.8h-2.2z"
        ).toNodes(), fill = androidx.compose.ui.graphics.SolidColor(Color.Black))
    }.build()
}
