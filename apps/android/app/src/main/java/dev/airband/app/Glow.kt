package dev.airband.app

// While the microphone records (RecordingGlow.swift): a wash of colours behind the recording buttons, rising from
// the foot of the screen and turning slowly. The turn is read only while drawing, so nothing is composed again for
// it, and a still wash is all that shows when the phone's animations are off.

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import kotlin.math.sqrt

/// The colours, round once and back to the first, so the turn has no seam.
private val washColours = listOf(
    Color(0.36f, 0.55f, 1.00f), // blue
    Color(0.70f, 0.40f, 1.00f), // violet
    Color(1.00f, 0.38f, 0.62f), // pink
    Color(1.00f, 0.62f, 0.30f), // orange
    Color(0.32f, 0.86f, 0.72f), // green
    Color(0.36f, 0.55f, 1.00f),
)

/// Behind the recording buttons, at the foot of the screen, while `on`: the colours, rising and fading out towards
/// the top. Taps pass through it.
@Composable
fun RecordingWash(on: Boolean, modifier: Modifier = Modifier) {
    AnimatedVisibility(on, modifier, enter = fadeIn(tween(350)), exit = fadeOut(tween(350))) {
        val turning = rememberInfiniteTransition("wash")
        // one turn in nine seconds
        val angle = turning.animateFloat(0f, 360f, infiniteRepeatable(tween(9000, easing = LinearEasing)), "turn")
        Box(
            Modifier.fillMaxWidth().height(300.dp)
                // drawn apart, so the fade towards the top can take the colours away with it
                .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                .drawBehind {
                    // the point the colours turn round is below the screen, so only their sweep shows
                    val centre = Offset(size.width / 2, size.height * 1.2f)
                    val reach = sqrt(size.width * size.width + (size.height * 2.4f) * (size.height * 2.4f))
                    rotate(angle.value, centre) { drawCircle(Brush.sweepGradient(washColours, centre), reach, centre) }
                    drawRect(
                        Brush.verticalGradient(0f to Color.Transparent, 0.55f to Color.Black.copy(alpha = 0.35f), 1f to Color.Black.copy(alpha = 0.6f)),
                        blendMode = BlendMode.DstIn,
                    )
                },
        )
    }
}
