package dev.airband.app

// Drawing on a picture (Markup.swift): a picture full screen, to zoom into and move around, with a pen. What he
// draws is drawn onto the picture when he is done, and that picture is the one sent: in the tray in place of the one
// he drew on, or, for a picture in the chat, as a new one in the tray for his next message.

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Paint
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Undo
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.ByteArrayOutputStream
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.airband_radio.NoteLevel

/// The colours the pen draws in. Pink first: it shows on almost any picture.
enum class PenColour(val words: String, val color: Color) {
    PINK("Pink", Color(0xFFFF2D95)),
    RED("Red", Color(0xFFFF3B30)),
    YELLOW("Yellow", Color(0xFFFFD60A)),
    GREEN("Green", Color(0xFF30D158)),
    BLUE("Blue", Color(0xFF0A84FF)),
    WHITE("White", Color.White),
    BLACK("Black", Color.Black),
}

/// One line he drew: its points as fractions of the picture's width and height, and its width as a fraction of the
/// picture's long side, so it lands in the same place at any size the picture is shown or sent.
data class PenStroke(val points: List<Offset>, val colour: PenColour, val width: Float)

object Markup {
    /// How wide the pen draws, on the screen.
    val pen = 5.dp

    /// The picture in this file, no larger on its long side than a photo is sent, turned the way it is seen.
    fun picture(path: String): Bitmap? = PictureLoader.image(path, Attaching.rules.photoLongSide.toInt())

    /// The picture with his lines drawn on it, as a JPEG, for the core to make ready as it does any photo.
    fun flatten(picture: Bitmap, strokes: List<PenStroke>): ByteArray? {
        val drawn = picture.copy(Bitmap.Config.ARGB_8888, true) ?: return null
        val (w, h) = drawn.width.toFloat() to drawn.height.toFloat()
        val canvas = android.graphics.Canvas(drawn)
        for (stroke in strokes) {
            val first = stroke.points.firstOrNull() ?: continue
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = stroke.colour.color.toArgb()
                strokeWidth = stroke.width * max(w, h)
                strokeCap = Paint.Cap.ROUND
                strokeJoin = Paint.Join.ROUND
                style = Paint.Style.STROKE
            }
            // one touch is a dot
            if (stroke.points.size == 1) {
                canvas.drawCircle(first.x * w, first.y * h, paint.strokeWidth / 2, Paint(paint).apply { style = Paint.Style.FILL })
                continue
            }
            val path = android.graphics.Path().apply {
                moveTo(first.x * w, first.y * h)
                stroke.points.drop(1).forEach { lineTo(it.x * w, it.y * h) }
            }
            canvas.drawPath(path, paint)
        }
        return ByteArrayOutputStream().use { out -> if (drawn.compress(Bitmap.CompressFormat.JPEG, 95, out)) out.toByteArray() else null }
    }
}

/// A picture full screen, with the pen. Its buttons are in a bar of their own above the picture: Close on the left;
/// on the right the pen, while it is on its colour and Undo, and Done once he has drawn. Close shuts it, and so does
/// a swipe down (or up) while the pen is off, or Back. Pen off: pinch to zoom, drag to move around. Pen on: a finger
/// draws. Done hands over the picture with his lines on it. Opened from a picture in the chat (`reply`), a bar under
/// it has the microphone and the keyboard, as the viewer has.
@Composable
fun MarkupScreen(radio: Radio, path: String, drawing: Boolean = false, close: () -> Unit, reply: ViewerReply? = null, done: (ByteArray) -> Unit) {
    BackHandler(onBack = close)
    val picture by produceState<Bitmap?>(null, path) { value = withContext(Dispatchers.IO) { Markup.picture(path) } }
    val strokes = remember { mutableStateListOf<PenStroke>() }
    var pen by remember { mutableStateOf(drawing) }
    var colour by remember { mutableStateOf(PenColour.PINK) }
    var choosing by remember { mutableStateOf(false) }
    var pull by remember { mutableFloatStateOf(0f) }
    var finishing by remember { mutableStateOf(false) }
    val away = min(abs(pull) / 700f, 1f)
    val scope = rememberCoroutineScope()

    /// His lines drawn onto the picture, off the main thread.
    fun flattened(then: (ByteArray) -> Unit) {
        val shown = picture ?: return
        val lines = strokes.toList()
        finishing = true
        scope.launch {
            val drawn = withContext(Dispatchers.Default) { Markup.flatten(shown, lines) }
            finishing = false
            if (drawn != null) then(drawn) else radio.tell(Attaching.notDrawn, NoteLevel.ERROR)
        }
    }

    Column(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 1f - 0.75f * away))) {
        Column(Modifier.alpha(1f - away)) {
            ViewerTopBar(close) {
                PenTools(pen, { pen = !pen; choosing = false }, colour, { choosing = !choosing }, strokes.isNotEmpty()) { strokes.removeAt(strokes.lastIndex) }
                if (strokes.isNotEmpty()) Box(Modifier.height(52.dp).padding(start = 4.dp), contentAlignment = Alignment.Center) {
                    Text(
                        "Done", color = Palette.ground, fontSize = 16.sp, fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.clip(CircleShape).background(Palette.ink).clickable(enabled = !finishing) { flattened { done(it); close() } }.padding(horizontal = 18.dp, vertical = 9.dp),
                    )
                }
            }
            // the colours, in the bar under its buttons: they open there and never over the picture
            if (pen && choosing) Box(Modifier.fillMaxWidth().background(Palette.ground).padding(horizontal = 8.dp).padding(bottom = 6.dp), contentAlignment = Alignment.CenterEnd) {
                Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                    PenColour.entries.forEach { c ->
                        Box(Modifier.size(44.dp).clip(CircleShape).clickable { colour = c; choosing = false }, contentAlignment = Alignment.Center) {
                            Box(Modifier.size(28.dp).background(c.color, CircleShape).border(if (c == colour) 3.dp else 1.dp, Palette.ink.copy(alpha = if (c == colour) 1f else 0.5f), CircleShape))
                        }
                    }
                }
            }
        }
        Box(Modifier.weight(1f).fillMaxWidth().clipToBounds(), contentAlignment = Alignment.Center) {
            val shown = picture
            if (shown != null) MarkupCanvas(shown, strokes, pen, colour, { pull = it }, close)
            else CircularProgressIndicator(color = Color.White, strokeWidth = 2.5.dp, modifier = Modifier.size(28.dp))
        }
        if (reply != null) Box(Modifier.alpha(1f - away)) {
            ViewerReplyBar(radio, ViewerReply(reply.to) { way, _ ->
                if (finishing) return@ViewerReply
                // his message about the picture, with his lines drawn on it when he drew
                if (strokes.isEmpty() || picture == null) reply.start(way, null) else flattened { reply.start(way, it) }
            })
        }
    }
}

/// The pen, and while it is on, Undo and its colour. The colour button opens the colours.
@Composable
private fun PenTools(drawing: Boolean, toggle: () -> Unit, colour: PenColour, choose: () -> Unit, canUndo: Boolean, undo: () -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        if (drawing) {
            Box(Modifier.alpha(if (canUndo) 1f else 0.4f).clickable(enabled = canUndo, onClick = undo)) { ViewerGlyph(Icons.AutoMirrored.Filled.Undo, "Undo") }
            Box(Modifier.size(50.dp, 52.dp).clickable(onClick = choose), contentAlignment = Alignment.Center) {
                Box(Modifier.size(40.dp).background(Palette.raised, CircleShape), contentAlignment = Alignment.Center) {
                    Box(Modifier.size(22.dp).background(colour.color, CircleShape).border(2.dp, Palette.ink, CircleShape))
                }
            }
        }
        Box(Modifier.clickable(onClick = toggle)) { ViewerGlyph(Icons.Filled.Edit, "Draw", on = drawing) }
    }
}

/// The picture, fitted to its space, with his lines over it.
@Composable
private fun MarkupCanvas(picture: Bitmap, strokes: MutableList<PenStroke>, drawing: Boolean, colour: PenColour, pull: (Float) -> Unit, close: () -> Unit) {
    val image = remember(picture) { picture.asImageBitmap() }
    var line by remember { mutableStateOf<PenStroke?>(null) }
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    var dragged by remember { mutableFloatStateOf(0f) }
    val penPx = with(LocalDensity.current) { Markup.pen.toPx() }
    BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        val density = LocalDensity.current
        val spaceW = with(density) { maxWidth.toPx() }
        val spaceH = with(density) { maxHeight.toPx() }
        val k = min(spaceW / picture.width, spaceH / picture.height)
        val fitW = picture.width * k
        val fitH = picture.height * k
        val gestures = if (drawing) Modifier else Modifier
            .pointerInput(Unit) { detectTapGestures(onDoubleTap = { scale = if (scale > 1f) 1f else 2.5f; offset = Offset.Zero }) }
            .pointerInput(Unit) {
                detectTransformGestures(panZoomLock = true) { _, pan, zoom, _ ->
                    scale = (scale * zoom).coerceIn(1f, 6f)
                    offset = if (scale > 1f) offset + pan else Offset.Zero
                }
            }
            .then(if (scale <= 1f) Modifier.pullAway({ scale <= 1f }, { dragged = it; pull(it) }, close) else Modifier)
        Box(Modifier.fillMaxSize().then(gestures), contentAlignment = Alignment.Center) {
            Box(
                Modifier.size(with(density) { fitW.toDp() }, with(density) { fitH.toDp() })
                    .graphicsLayer {
                        val shrink = 1f - min(abs(dragged) / 1600f, 0.12f)
                        scaleX = scale * shrink; scaleY = scale * shrink
                        translationX = offset.x; translationY = offset.y + dragged
                    }
                    // the pen: a line follows the finger, in the picture's own fractions. Zoomed in, it draws as wide
                    // on the screen and so finer on the picture
                    .then(if (!drawing) Modifier else Modifier.pointerInput(fitW, fitH, colour) {
                        fun at(p: Offset) = Offset((p.x / size.width).coerceIn(0f, 1f), (p.y / size.height).coerceIn(0f, 1f))
                        awaitEachGesture {
                            val down = awaitFirstDown()
                            down.consume()
                            var now = PenStroke(listOf(at(down.position)), colour, penPx / max(size.width, size.height).toFloat() / scale)
                            line = now
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) break
                                change.consume()
                                now = now.copy(points = now.points + at(change.position))
                                line = now
                            }
                            strokes.add(now)
                            line = null
                        }
                    }),
            ) {
                Image(image, "Picture", Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
                Canvas(Modifier.fillMaxSize()) {
                    (strokes + listOfNotNull(line)).forEach { stroke ->
                        val first = stroke.points.firstOrNull() ?: return@forEach
                        val width = stroke.width * max(size.width, size.height)
                        fun at(p: Offset) = Offset(p.x * size.width, p.y * size.height)
                        if (stroke.points.size == 1) drawCircle(stroke.colour.color, width / 2, at(first))
                        else drawPath(
                            Path().apply { moveTo(at(first).x, at(first).y); stroke.points.drop(1).forEach { lineTo(at(it).x, at(it).y) } },
                            stroke.colour.color, style = Stroke(width, cap = StrokeCap.Round, join = StrokeJoin.Round),
                        )
                    }
                }
            }
        }
    }
    LaunchedEffect(drawing) { if (drawing) { dragged = 0f; pull(0f) } }
}
