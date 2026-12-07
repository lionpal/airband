package dev.airband.app

// What comes with a message (Pictures.swift, AttachTray.swift): its pictures and videos in a row, full screen with
// zoom; the files an agent sent, fetched and opened on a tap; and its web addresses, as cards or small buttons.
// The core fetches each picture once and keeps it as a file; what is shown here is decoded from that file at the
// size it is drawn, so a row of screenshots costs little memory.

import android.content.ActivityNotFoundException
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.LruCache
import android.widget.VideoView
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.CallMade
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.outlined.Article
import androidx.compose.material.icons.outlined.CallMerge
import androidx.compose.material.icons.outlined.Image
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material3.Icon
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.FileProvider
import java.io.File
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.airband_radio.ChatFile
import uniffi.airband_radio.ChatLink
import uniffi.airband_radio.ChatMessage
import uniffi.airband_radio.ChatPicture
import uniffi.airband_radio.ChatVideo
import uniffi.airband_radio.DeskVideo

object PictureLoader {
    private val cache = object : LruCache<String, Bitmap>(24 * 1024 * 1024) {
        override fun sizeOf(key: String, value: Bitmap) = value.allocationByteCount
    }

    /// The picture in this file, decoded no larger than about `side` pixels on its long side, turned as its camera
    /// said.
    fun image(path: String, side: Int): Bitmap? {
        val key = "$path#$side"
        cache.get(key)?.let { return it }
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        if (bounds.outWidth <= 0) return null
        var sample = 1
        while (max(bounds.outWidth, bounds.outHeight) / (sample * 2) >= side) sample *= 2
        var bitmap = BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample }) ?: return null
        val turn = runCatching {
            when (androidx.exifinterface.media.ExifInterface(path).getAttributeInt(androidx.exifinterface.media.ExifInterface.TAG_ORIENTATION, 1)) {
                androidx.exifinterface.media.ExifInterface.ORIENTATION_ROTATE_90 -> 90f
                androidx.exifinterface.media.ExifInterface.ORIENTATION_ROTATE_180 -> 180f
                androidx.exifinterface.media.ExifInterface.ORIENTATION_ROTATE_270 -> 270f
                else -> 0f
            }
        }.getOrDefault(0f)
        if (turn != 0f) bitmap = Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, android.graphics.Matrix().apply { postRotate(turn) }, true)
        cache.put(key, bitmap)
        return bitmap
    }
}

/// One picture at a given size: grey until it has been fetched and decoded.
@Composable
fun PictureImage(radio: Radio, m: ChatMessage, p: ChatPicture, side: Int, fill: Boolean = true, modifier: Modifier = Modifier) {
    // one of his own: the phone's picture of it; otherwise fetched from his computer
    LaunchedEffect(p.id) { if (p.onPhone == null) radio.loadPicture(m, p) }
    val path = p.onPhone ?: radio.pictureFiles[p.id]
    val image by produceState<Bitmap?>(null, path, side) { value = path?.let { withContext(Dispatchers.IO) { PictureLoader.image(it, side) } } }
    Box(modifier, contentAlignment = Alignment.Center) {
        val shown = image
        if (shown != null) Image(shown.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = if (fill) ContentScale.Crop else ContentScale.Fit)
        else {
            Box(Modifier.fillMaxSize().background(Palette.raised))
            Icon(Icons.Outlined.Image, null, tint = Palette.quiet, modifier = Modifier.size(20.dp))
        }
    }
}

/// How far something has got, as a white ring over a picture.
@Composable
private fun Ring(got: Double, colour: Color = Color.White, side: Dp = 26.dp, width: Dp = 3.dp) {
    Canvas(Modifier.size(side)) {
        val w = width.toPx()
        drawCircle(colour.copy(alpha = 0.3f), style = Stroke(w), radius = (size.minDimension - w) / 2)
        drawArc(colour, -90f, 360f * got.toFloat().coerceIn(0f, 1f), false, Offset(w / 2, w / 2), androidx.compose.ui.geometry.Size(size.width - w, size.height - w), style = Stroke(w, cap = StrokeCap.Round))
    }
}

private fun minutes(seconds: Double): String {
    val s = if (seconds.isFinite()) seconds.toInt().coerceAtLeast(0) else 0
    return "%d:%02d".format(s / 60, s % 60)
}

/// The pictures of one message in a row. Tap one to see it full screen. `still`: as wide as its pictures and no
/// wider, at most three, without scrolling: for a few that must line up with something else.
@Composable
fun PictureStrip(radio: Radio, m: ChatMessage, height: Dp, still: Boolean = false) {
    var viewing by remember { mutableStateOf<String?>(null) }
    val row = @Composable {
        (if (still) m.pictures.take(3) else m.pictures).forEach { p ->
            val ratio = if (p.height > 0u) p.width.toFloat() / p.height.toFloat() else 1f
            // a phone screenshot is shown whole; only a very tall or very wide picture is cropped in the row
            val w = (height * ratio).coerceIn(height * 0.4f, height * 2.4f).let { if (still) min(it.value, 96f).dp else it }
            Box(Modifier.width(w).height(height).clip(RoundedCornerShape(14.dp)).clickable { viewing = p.id }, contentAlignment = Alignment.Center) {
                PictureImage(radio, m, p, 720, modifier = Modifier.fillMaxSize())
                // a video of his: how long it is; on its way: how far it has got, over it
                p.seconds?.let {
                    Text(minutes(it), color = Color.White, fontSize = 11.sp, fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.align(Alignment.BottomEnd).padding(5.dp).background(Color.Black.copy(alpha = 0.5f), CircleShape).padding(horizontal = 5.dp, vertical = 2.dp))
                }
                if (p.video != null && p.sent == null) Box(Modifier.size(36.dp).background(Color.Black.copy(alpha = 0.45f), CircleShape), contentAlignment = Alignment.Center) {
                    Icon(Icons.Filled.PlayArrow, "Video", tint = Color.White, modifier = Modifier.size(20.dp))
                }
                p.sent?.let { Ring(it) }
            }
        }
    }
    if (still) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { row() }
    else Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) { row() }
    viewing?.let { start ->
        Dialog({ viewing = null }, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
            PictureViewer(radio, m, start) { viewing = null }
        }
    }
}

/// Full screen: swipe between a message's pictures, pinch or double-tap to zoom, drag to move around; a tap, or a
/// drag up or down, closes it. The talk button is here too: what he says about it goes to the agent that sent it.
@Composable
private fun PictureViewer(radio: Radio, m: ChatMessage, start: String, close: () -> Unit) {
    BackHandler(onBack = close)
    val pages = rememberPagerState(m.pictures.indexOfFirst { it.id == start }.coerceAtLeast(0)) { m.pictures.size }
    var pull by remember { mutableFloatStateOf(0f) }
    val away = min(abs(pull) / 700f, 1f)
    val listening = radio.view?.mic.let { it == uniffi.airband_radio.MicState.OPEN || it == uniffi.airband_radio.MicState.REPLY }
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 1f - 0.75f * away))) {
        HorizontalPager(pages, Modifier.fillMaxSize()) { i ->
            val p = m.pictures[i]
            val video = p.video
            if (video != null) VideoPage(radio, m, p, video, pages.currentPage == i, { pull = it }, close)
            else Zoomable(radio, m, p, { pull = it }, close)
        }
        Box(Modifier.systemBarsPadding().align(Alignment.TopEnd).padding(end = 10.dp, top = 4.dp).size(52.dp).alpha(1f - away).clickable(onClick = close), contentAlignment = Alignment.Center) {
            Box(Modifier.size(38.dp).background(Color.White.copy(alpha = 0.18f), CircleShape), contentAlignment = Alignment.Center) {
                Icon(Icons.Filled.Close, "Close", tint = Color.White, modifier = Modifier.size(18.dp))
            }
        }
        Column(Modifier.systemBarsPadding().align(Alignment.BottomCenter).padding(bottom = 26.dp).alpha(1f - away), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(if (listening) radio.hearing.ifEmpty { "listening" } else "tell ${m.from}", color = Color.White.copy(alpha = 0.7f), fontSize = 14.sp, fontWeight = FontWeight.Medium,
                maxLines = 2, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center, modifier = Modifier.padding(horizontal = 24.dp))
            Box(Modifier.size(76.dp).clip(CircleShape).background(if (listening) Palette.signal else Palette.ink).clickable { radio.talk(re = m.id) }, contentAlignment = Alignment.Center) {
                Icon(if (listening) Icons.Filled.ArrowUpward else Icons.Filled.Mic, if (listening) "Send what you said" else "Talk to ${m.from} about this picture", tint = Palette.ground, modifier = Modifier.size(30.dp))
            }
        }
    }
}

/// A drag up or down that takes the page away: past a little way, or flung, it closes.
private fun Modifier.pullAway(enabled: () -> Boolean, pull: (Float) -> Unit, close: () -> Unit): Modifier = pointerInput(Unit) {
    var dragged = 0f
    detectVerticalDragGestures(
        onDragStart = { dragged = 0f },
        onDragEnd = { if (abs(dragged) > 110.dp.toPx()) close() else pull(0f); dragged = 0f },
        onDragCancel = { dragged = 0f; pull(0f) },
    ) { change, by ->
        if (!enabled()) return@detectVerticalDragGestures
        change.consume()
        dragged += by
        pull(dragged)
    }
}

@Composable
private fun Zoomable(radio: Radio, m: ChatMessage, p: ChatPicture, pull: (Float) -> Unit, close: () -> Unit) {
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    var dragged by remember { mutableFloatStateOf(0f) }
    PictureImage(
        radio, m, p, 1600, fill = false,
        modifier = Modifier.fillMaxSize()
            .pointerInput(Unit) {
                detectTapGestures(
                    onDoubleTap = { scale = if (scale > 1f) 1f else 2.5f; offset = Offset.Zero },
                    onTap = { close() },
                )
            }
            // zoomed in, a drag moves the picture; not zoomed, a drag up or down takes it away
            .pointerInput(Unit) {
                detectTransformGestures(panZoomLock = true) { _, pan, zoom, _ ->
                    scale = (scale * zoom).coerceIn(1f, 6f)
                    offset = if (scale > 1f) offset + pan else Offset.Zero
                }
            }
            .then(if (scale <= 1f) Modifier.pullAway({ scale <= 1f }, { dragged = it; pull(it) }, close) else Modifier)
            .graphicsLayer {
                val shrink = 1f - min(abs(dragged) / 1600f, 0.12f)
                scaleX = scale * shrink; scaleY = scale * shrink
                translationX = offset.x; translationY = offset.y + dragged
            },
    )
}

/// A video, full screen: its first frame while the file is fetched from his computer, with how much has come, then
/// the video, playing from the start. A tap plays or pauses it; below it, the button that does the same and the bar
/// to move through it.
@Composable
private fun VideoPage(radio: Radio, m: ChatMessage, p: ChatPicture, video: ChatVideo, current: Boolean, pull: (Float) -> Unit, close: () -> Unit) {
    LaunchedEffect(video.id) { radio.desk.openVideo(m.id, video); radio.refresh() }
    val state = radio.view?.videos?.get(video.id)
    val file = (state as? DeskVideo.Here)?.path
    var player by remember { mutableStateOf<VideoView?>(null) }
    var playing by remember { mutableStateOf(false) }
    var at by remember { mutableFloatStateOf(0f) }
    var length by remember { mutableFloatStateOf((p.seconds ?: 0.0).toFloat()) }
    var dragged by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(current, player) { player?.let { if (current) { it.start(); playing = true } else { it.pause(); playing = false } } }
    // where it is, four times a second
    LaunchedEffect(player) {
        while (player != null) {
            player?.let { v -> at = v.currentPosition / 1000f; if (v.duration > 0) length = v.duration / 1000f }
            kotlinx.coroutines.delay(250)
        }
    }
    fun toggle() { val v = player ?: return; if (playing) v.pause() else v.start(); playing = !playing }
    Box(
        Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures(onTap = { toggle() }) }
            .pullAway({ true }, { dragged = it; pull(it) }, close)
            .graphicsLayer { translationY = dragged; val s = 1f - min(abs(dragged) / 1600f, 0.12f); scaleX = s; scaleY = s },
        contentAlignment = Alignment.Center,
    ) {
        if (file != null) AndroidView({ c ->
            VideoView(c).apply {
                setVideoPath(file)
                setOnCompletionListener { playing = false; seekTo(0) }
                setOnPreparedListener { if (current) { start(); playing = true } }
                player = this
            }
        }, Modifier.fillMaxSize(), onRelease = { it.stopPlayback(); player = null })
        else {
            PictureImage(radio, m, p, 1600, fill = false, modifier = Modifier.fillMaxSize())
            when (state) {
                is DeskVideo.Loading -> Ring(state.got, side = 44.dp)
                is DeskVideo.Failed -> Column(Modifier.padding(horizontal = 32.dp).background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(14.dp)).padding(16.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(state.why, color = Color.White, fontSize = 14.sp, textAlign = TextAlign.Center)
                    Text("Try again", color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { radio.desk.openVideo(m.id, video); radio.refresh() })
                }
                else -> {}
            }
        }
        if (player != null) Row(Modifier.align(Alignment.BottomCenter).padding(start = 16.dp, end = 16.dp, bottom = 150.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.size(44.dp).clickable { toggle() }, contentAlignment = Alignment.Center) {
                Icon(if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (playing) "Pause" else "Play", tint = Color.White, modifier = Modifier.size(24.dp))
            }
            Text(minutes(at.toDouble()), color = Color.White.copy(alpha = 0.8f), fontSize = 12.sp, fontWeight = FontWeight.Medium)
            Slider(at, { at = it; player?.seekTo((it * 1000).toInt()) }, Modifier.weight(1f), valueRange = 0f..max(length, 0.1f),
                colors = SliderDefaults.colors(thumbColor = Color.White, activeTrackColor = Color.White, inactiveTrackColor = Color.White.copy(alpha = 0.3f)))
            Text(minutes(length.toDouble()), color = Color.White.copy(alpha = 0.8f), fontSize = 12.sp, fontWeight = FontWeight.Medium)
        }
    }
}

/// A file's size, as people say it.
fun sizeWords(bytes: ULong): String {
    val b = bytes.toDouble()
    return when {
        b < 1000 -> "${bytes} bytes"
        b < 1_000_000 -> "%.0f KB".format(b / 1000)
        b < 1_000_000_000 -> "%.1f MB".format(b / 1_000_000)
        else -> "%.1f GB".format(b / 1_000_000_000)
    }
}

@Composable
private fun FileChip(name: String, bytes: ULong, modifier: Modifier = Modifier, mark: @Composable () -> Unit, below: (@Composable () -> Unit)? = null) {
    Row(
        modifier.widthIn(max = 260.dp).heightIn(min = 56.dp).clip(RoundedCornerShape(14.dp)).background(Palette.raised)
            .border(1.dp, Color.White.copy(alpha = 0.08f), RoundedCornerShape(14.dp)).padding(start = 12.dp, end = 16.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.width(26.dp), contentAlignment = Alignment.Center) { mark() }
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(name, color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            Text(sizeWords(bytes), color = Palette.ink.copy(alpha = 0.6f), fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1)
            below?.invoke()
        }
    }
}

/// The files with no picture that went with one of his messages, each a chip by its name and size, with a ring
/// while it is still on its way to his computer.
@Composable
fun SentFiles(files: List<ChatFile>) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        files.forEach { f ->
            FileChip(f.name, f.bytes, mark = {
                Icon(Icons.Filled.Description, "File", tint = Palette.soft, modifier = Modifier.size(22.dp).alpha(if (f.sent == null) 1f else 0.35f))
                f.sent?.let { Ring(max(0.04, it), Palette.ink, 22.dp, 2.5.dp) }
            })
        }
    }
}

/// The files an agent sent him that have no picture (a PDF, a zip, a log), each a chip by its name and size. A tap
/// fetches it from his computer, with a ring while it comes, and opens it on the phone; once fetched it opens at once.
@Composable
fun AgentFiles(radio: Radio, m: ChatMessage) {
    val context = LocalContext.current
    var opening by remember { mutableStateOf<String?>(null) }
    // a Markdown file he opened, with its name: drawn here as the chat draws words (MarkdownFile, Lines.kt)
    var markdown by remember { mutableStateOf<Pair<String, String>?>(null) }
    markdown?.let { (path, name) -> MarkdownFile(path, name) { markdown = null } }
    val files = radio.view?.files
    fun show(path: String) {
        if (path.substringAfterLast('.', "").lowercase() in setOf("md", "markdown", "mdown")) { markdown = path to File(path).name; return }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", File(path))
        val type = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(path.substringAfterLast('.', "").lowercase()) ?: "*/*"
        try { context.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)) }
        catch (_: ActivityNotFoundException) { radio.tell("No app on this phone opens this kind of file.", uniffi.airband_radio.NoteLevel.WARNING) }
    }
    // the one he tapped, once the core has it on the phone
    LaunchedEffect(files, opening) {
        val id = opening ?: return@LaunchedEffect
        (files?.get(id) as? DeskVideo.Here)?.let { opening = null; show(it.path) }
    }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        m.files.forEach { f ->
            val id = f.id
            val fetching = id?.let { files?.get(it) }
            FileChip(
                f.name, f.bytes,
                Modifier.clickable(enabled = id != null) {
                    val here = fetching as? DeskVideo.Here
                    if (here != null) show(here.path) else { opening = id; radio.desk.openFile(m.id, f); radio.refresh() }
                },
                mark = {
                    Icon(Icons.Filled.Description, "File", tint = Palette.soft, modifier = Modifier.size(22.dp))
                    (fetching as? DeskVideo.Loading)?.let { Ring(max(0.04, it.got), Palette.ink, 22.dp, 2.5.dp) }
                },
                below = (fetching as? DeskVideo.Failed)?.let { failed -> { Text(failed.why, color = Palette.ask, fontSize = 13.sp, maxLines = 2) } },
            )
        }
    }
}

/// The mark for a kind of link, by the name the catalogue gives it in Apple's set; none for one there is none for.
private fun linkMark(symbol: String) = when (symbol) {
    "arrow.triangle.pull" -> Icons.Outlined.CallMerge
    "doc.richtext" -> Icons.Outlined.Article
    else -> if (symbol.isEmpty()) null else Icons.Outlined.Link
}

/// The web addresses that go with a message. One whose maker's tool said what it is (a pull request, a published
/// page) is a card: what it is called and what kind of thing it is. Any other is a small button called by the site
/// it goes to. A tap opens the address, in the app that owns such addresses when it is installed.
@Composable
fun LinkRow(m: ChatMessage) {
    val context = LocalContext.current
    fun open(link: ChatLink) { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(link.address))) } }
    val made = m.links.filter { it.kind.isNotEmpty() || it.title.isNotEmpty() }
    val plain = m.links.filter { it.kind.isEmpty() && it.title.isEmpty() }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        made.forEach { link ->
            val title = link.title.ifEmpty { link.host }
            Row(
                Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(14.dp)).background(Palette.raised).clickable { open(link) }.padding(horizontal = 12.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp),
            ) {
                linkMark(link.symbol)?.let { Box(Modifier.size(32.dp).background(Palette.field, RoundedCornerShape(9.dp)), contentAlignment = Alignment.Center) { Icon(it, null, tint = Palette.soft, modifier = Modifier.size(17.dp)) } }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(title, color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (link.kind.isNotEmpty()) Text(link.kind, color = Palette.quiet, fontSize = 13.sp, maxLines = 1)
                }
                Icon(Icons.AutoMirrored.Filled.CallMade, "Open", tint = Palette.quiet, modifier = Modifier.size(14.dp))
            }
        }
        if (plain.isNotEmpty()) Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            plain.forEach { link ->
                Row(Modifier.heightIn(min = 44.dp).clip(CircleShape).background(Palette.raised).clickable { open(link) }.padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(link.host.ifEmpty { "Link" }, color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                    Icon(Icons.AutoMirrored.Filled.CallMade, null, tint = Palette.ink, modifier = Modifier.size(13.dp))
                }
            }
        }
    }
}
