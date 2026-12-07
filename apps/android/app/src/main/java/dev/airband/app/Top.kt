package dev.airband.app

// The header's small parts (FeedView+Top.swift, Marks.swift `HomeMark`): the mark, which has a house in it while he
// is at home talking straight to his computer; the sign that some of his computers cannot be reached; and Poke's
// failure, told on the line at the foot of the chat.

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.DeskPoking
import uniffi.airband_radio.DeskView
import uniffi.airband_radio.NoteLevel

/// The app's mark in the header; at home, talking straight to the computer, the plane under the waves gives way to a
/// house.
@Composable
fun HeaderMark(near: Boolean) {
    Box(Modifier.size(30.dp).clip(RoundedCornerShape(7.dp))) {
        Crossfade(near, animationSpec = tween(250), label = "home") { home ->
            if (home) HomeMark(Modifier.size(30.dp)) else Image(painterResource(R.drawable.mark), null, Modifier.size(30.dp))
        }
    }
}

/// The mark with a house where the plane is: the same three waves, drawn to the measure of the logo.
@Composable
fun HomeMark(modifier: Modifier = Modifier) {
    Canvas(modifier.background(Palette.ground)) {
        val k = size.width / 512f
        // the logo's waves: arcs about one centre, a quarter turn wide, opening upwards
        val centre = Offset(256 * k, 350 * k)
        for (radius in listOf(132f, 214f, 296f)) {
            val r = radius * 0.88f * k
            drawArc(Palette.signal, -135f, 90f, false, Offset(centre.x - r, centre.y - r), Size(r * 2, r * 2), style = Stroke(40 * 0.88f * k, cap = StrokeCap.Round))
        }
        // the house: a roof and a body, where the plane sits
        val cx = 256 * k; val top = 300 * k; val w = 104 * k; val h = 104 * k
        val house = Path().apply {
            moveTo(cx, top)
            lineTo(cx + w / 2 + 10 * k, top + h * 0.46f)
            lineTo(cx + w / 2 - 9 * k, top + h * 0.46f)
            lineTo(cx + w / 2 - 9 * k, top + h)
            lineTo(cx - w / 2 + 9 * k, top + h)
            lineTo(cx - w / 2 + 9 * k, top + h * 0.46f)
            lineTo(cx - w / 2 - 10 * k, top + h * 0.46f)
            close()
        }
        drawPath(house, Palette.ink)
        drawPath(house, Palette.ink, style = Stroke(8 * k, join = StrokeJoin.Round))
    }
}

/// The small sign by the logo while some of his computers cannot be reached and another can: a tap says which, and
/// tries again. Once every computer answers again, or none does and the banner says so, it goes with what it opened.
@Composable
fun AwaySign(radio: Radio, view: DeskView) {
    var open by remember { mutableStateOf(false) }
    Box {
        Box(Modifier.size(32.dp, 40.dp).clickable { open = true }, contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.Warning, view.cannotReach, tint = Palette.ask, modifier = Modifier.size(17.dp))
        }
        DropdownMenu(open, { open = false }, containerColor = Palette.card, shape = RoundedCornerShape(16.dp)) {
            Row(
                Modifier.widthIn(max = 280.dp).clickable { radio.reconnect(); open = false }.padding(16.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(view.cannotReach, color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f, fill = false))
                Icon(Icons.Filled.Refresh, "Try again", tint = Palette.soft, modifier = Modifier.size(15.dp))
            }
        }
    }
}

/// Poke did not reach someone: why, on the line at the foot of the chat.
@Composable
fun PokeFailed(radio: Radio, poking: DeskPoking?) {
    LaunchedEffect(poking) { if (poking is DeskPoking.Failed) radio.tell(poking.why.joinToString(" "), NoteLevel.ERROR) }
}
