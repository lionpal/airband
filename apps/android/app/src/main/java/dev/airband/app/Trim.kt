package dev.airband.app

// Trimming a video he attached, before it is sent (Trim.swift).

import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import android.media.MediaPlayer
import android.os.Build
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.airband_radio.trimEnd
import uniffi.airband_radio.trimKept
import uniffi.airband_radio.trimStart

private fun clock(seconds: Double): String {
    val s = if (seconds.isFinite()) seconds.toInt().coerceAtLeast(0) else 0
    return "%d:%02d".format(s / 60, s % 60)
}

/// Watch a video he attached and keep only part of it: a strip of its frames with a handle at each end, and a play
/// button that starts at the first handle and stops at the second. Only the kept part is sent. `done`: the part
/// kept, in seconds, or nothing for all of it.
@Composable
fun TrimView(source: String, kept: Pair<Double, Double>?, close: () -> Unit, done: (Pair<Double, Double>?) -> Unit) {
    BackHandler(onBack = close)
    val player = remember { MediaPlayer() }
    var ready by remember { mutableStateOf(false) }
    var shape by remember { mutableStateOf(16f / 9f) }
    var length by remember { mutableDoubleStateOf(0.0) }
    var start by remember { mutableDoubleStateOf(kept?.first ?: 0.0) }
    var end by remember { mutableDoubleStateOf(kept?.second ?: 0.0) }
    var at by remember { mutableDoubleStateOf(0.0) }
    var playing by remember { mutableStateOf(false) }
    fun seek(seconds: Double) { if (ready) player.seekTo((seconds * 1000).toLong(), MediaPlayer.SEEK_CLOSEST) }
    fun pause() { if (ready && player.isPlaying) player.pause(); playing = false }
    // from the first handle, every time
    fun toggle() {
        if (playing) return pause()
        if (!ready) return
        seek(start)
        player.start()
        playing = true
    }
    DisposableEffect(source) {
        player.setOnPreparedListener {
            length = it.duration / 1000.0
            if (end <= 0 || end > length) end = length
            if (it.videoHeight > 0) shape = it.videoWidth.toFloat() / it.videoHeight
            ready = true
            seek(start)
        }
        player.setOnCompletionListener { playing = false }
        runCatching { player.setDataSource(source); player.prepareAsync() }
        onDispose { player.release() }
    }
    // where it is playing, twenty times a second; it stops at the second handle
    LaunchedEffect(ready) {
        while (ready) {
            runCatching { at = player.currentPosition / 1000.0 }
            if (playing && at >= end) pause()
            delay(50)
        }
    }
    // eight small frames along it, made off the main thread
    val frames by produceState(emptyList<Bitmap>(), source, length) {
        if (length <= 0) return@produceState
        value = withContext(Dispatchers.IO) {
            runCatching {
                val r = MediaMetadataRetriever().apply { setDataSource(source) }
                val made = (0 until 8).mapNotNull { i ->
                    val us = (length * (i + 0.5) / 8 * 1_000_000).toLong()
                    if (Build.VERSION.SDK_INT >= 27) r.getScaledFrameAtTime(us, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, 160, 160)
                    else r.getFrameAtTime(us, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)?.let { f ->
                        val k = 160f / maxOf(f.width, f.height)
                        Bitmap.createScaledBitmap(f, (f.width * k).toInt().coerceAtLeast(1), (f.height * k).toInt().coerceAtLeast(1), true)
                    }
                }
                r.release()
                made
            }.getOrDefault(emptyList())
        }
    }

    Column(Modifier.fillMaxSize().background(Color.Black).systemBarsPadding(), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.clip(CircleShape).clickable(onClick = close)) { RoundIcon(Icons.Filled.Close, 40.dp, 18.dp, description = "Cancel") }
            Spacer(Modifier.weight(1f))
            Text(if (length > 0) clock(end - start) else "", color = Palette.soft, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, fontFamily = FontFamily.Monospace)
            Spacer(Modifier.weight(1f))
            Text(
                "Use", color = Palette.ground, fontSize = 16.sp, fontWeight = FontWeight.SemiBold,
                modifier = Modifier.clip(CircleShape).background(Palette.ink).clickable {
                    pause()
                    // all of it kept is the same as never trimmed: the core says what a trim keeps
                    done(trimKept(start, end, length)?.let { it.start to it.end })
                    close()
                }.padding(horizontal = 18.dp, vertical = 10.dp),
            )
        }
        Box(Modifier.weight(1f).fillMaxWidth().padding(vertical = 12.dp).pointerInput(Unit) { detectTapGestures { toggle() } }, contentAlignment = Alignment.Center) {
            Box(Modifier.aspectRatio(shape, matchHeightConstraintsFirst = shape < 1f).then(if (shape < 1f) Modifier.fillMaxHeight() else Modifier.fillMaxWidth())) {
                AndroidView({ c ->
                    SurfaceView(c).apply {
                        holder.addCallback(object : SurfaceHolder.Callback {
                            override fun surfaceCreated(h: SurfaceHolder) { runCatching { player.setDisplay(h) } }
                            override fun surfaceChanged(h: SurfaceHolder, format: Int, width: Int, height: Int) {}
                            override fun surfaceDestroyed(h: SurfaceHolder) { runCatching { player.setDisplay(null) } }
                        })
                    }
                }, Modifier.fillMaxSize())
            }
        }
        Box(Modifier.padding(bottom = 16.dp).size(60.dp).clip(CircleShape).background(Palette.ink).clickable { toggle() }, contentAlignment = Alignment.Center) {
            Icon(if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (playing) "Pause" else "Play from the start of what is kept", tint = Palette.ground, modifier = Modifier.size(28.dp))
        }
        Strip(frames, length, start, end, at, playing, Modifier.padding(horizontal = 28.dp).padding(bottom = 26.dp)) { handle, seconds ->
            pause()
            if (handle == 0) { start = trimStart(seconds, end, length); seek(start) } else { end = trimEnd(seconds, start, length); seek(end) }
        }
    }
}

/// The frames, the part outside the handles dimmed, a handle at each end to drag, and a line where it is playing.
/// `move`: a handle (0 the start, 1 the end) dragged to that many seconds.
@Composable
private fun Strip(frames: List<Bitmap>, length: Double, start: Double, end: Double, at: Double, playing: Boolean, modifier: Modifier, move: (Int, Double) -> Unit) {
    BoxWithConstraints(modifier.fillMaxWidth().height(72.dp)) {
        val density = LocalDensity.current
        val width = with(density) { maxWidth.toPx() }
        fun x(seconds: Double) = if (length > 0) (width * seconds / length).toFloat() else 0f
        fun px(v: Float) = with(density) { v.toDp() }
        val shape = RoundedCornerShape(10.dp)
        Box(Modifier.fillMaxWidth().height(56.dp).align(Alignment.Center).clip(shape).background(Palette.raised)) {
            Row(Modifier.fillMaxSize()) {
                frames.forEach { f -> Image(f.asImageBitmap(), null, Modifier.weight(1f).fillMaxHeight(), contentScale = ContentScale.Crop) }
            }
            Box(Modifier.width(px(x(start))).fillMaxHeight().background(Color.Black.copy(alpha = 0.6f)))
            Box(Modifier.offset { IntOffset(x(end).roundToInt(), 0) }.width(px((width - x(end)).coerceAtLeast(0f))).fillMaxHeight().background(Color.Black.copy(alpha = 0.6f)))
        }
        Box(Modifier.offset { IntOffset(x(start).roundToInt(), 0) }.width(px((x(end) - x(start)).coerceAtLeast(with(density) { 24.dp.toPx() }))).height(56.dp).align(Alignment.CenterStart).border(3.dp, Palette.ask, shape))
        if (playing || at > start) Box(Modifier.offset { IntOffset((x(at).coerceIn(x(start), x(end)) - 1).roundToInt(), 0) }.width(2.dp).height(64.dp).align(Alignment.CenterStart).background(Color.White))
        listOf(start, end).forEach { s ->
            Box(Modifier.offset { IntOffset((x(s) - with(density) { 5.dp.toPx() }).roundToInt(), 0) }.size(10.dp, 64.dp).align(Alignment.CenterStart).background(Palette.ask, RoundedCornerShape(4.dp)), contentAlignment = Alignment.Center) {
                Box(Modifier.size(2.dp, 22.dp).background(Palette.ground.copy(alpha = 0.7f), CircleShape))
            }
        }
        // a drag picks up the handle nearer where it began, within a finger's worth
        val handles by rememberUpdatedState(start to end)
        Box(Modifier.fillMaxSize().pointerInput(length, width) {
            awaitEachGesture {
                val down = awaitFirstDown()
                val reach = 36.dp.toPx()
                val toStart = abs(down.position.x - x(handles.first))
                val toEnd = abs(down.position.x - x(handles.second))
                if (length <= 0 || minOf(toStart, toEnd) > reach) return@awaitEachGesture
                val handle = if (toStart < toEnd || (toStart == toEnd && down.position.x < x(handles.first))) 0 else 1
                down.consume()
                move(handle, length * down.position.x / width)
                while (true) {
                    val event = awaitPointerEvent()
                    val change = event.changes.firstOrNull { it.id == down.id } ?: break
                    if (!change.pressed) break
                    change.consume()
                    move(handle, length * change.position.x / width)
                }
            }
        })
    }
}
