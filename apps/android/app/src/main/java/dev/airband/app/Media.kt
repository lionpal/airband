package dev.airband.app

// What comes with a message (Pictures.swift, AttachTray.swift): its pictures and videos in a row, full screen with
// zoom; the files an agent sent, fetched and opened on a tap; and its web addresses, as cards or small buttons.
// The core fetches each picture once and keeps it as a file; what is shown here is decoded from that file at the
// size it is drawn, so a row of screenshots costs little memory.

import android.content.ActivityNotFoundException
import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.positionChanged
import androidx.core.content.ContextCompat
import uniffi.airband_radio.ButtonWords
import uniffi.airband_radio.labelWords
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.LruCache
import androidx.compose.material.icons.filled.Save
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
import androidx.compose.foundation.layout.aspectRatio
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
import kotlinx.coroutines.launch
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

    /// The picture's size in pixels, turned the way it is seen, read from the file's header alone.
    fun pixels(path: String): Pair<Int, Int>? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        if (bounds.outWidth <= 0) return null
        val turned = runCatching { androidx.exifinterface.media.ExifInterface(path).rotationDegrees % 180 != 0 }.getOrDefault(false)
        return if (turned) bounds.outHeight to bounds.outWidth else bounds.outWidth to bounds.outHeight
    }

    /// Of two files of the same picture, the one with more pixels; either, when there is only one.
    fun sharper(a: String?, b: String?): String? {
        if (a == null || b == null) return a ?: b
        fun long(path: String) = pixels(path)?.let { max(it.first, it.second) } ?: 0
        return if (long(b) > long(a)) b else a
    }

    /// Whether the file begins with a GIF header (`GIF87a` / `GIF89a`).
    fun isGif(path: String): Boolean = runCatching {
        java.io.FileInputStream(path).use { s ->
            val head = ByteArray(6)
            s.read(head) == 6 && head[0] == 'G'.code.toByte() && head[1] == 'I'.code.toByte() && head[2] == 'F'.code.toByte() && head[3] == '8'.code.toByte()
        }
    }.getOrDefault(false)

    /// Decode an animated GIF into an `AnimatedImageDrawable` on Android 9+ (API 28+); null for static images or older Android.
    fun animated(path: String, side: Int): android.graphics.drawable.AnimatedImageDrawable? {
        if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.P || !isGif(path)) return null
        return runCatching {
            val source = android.graphics.ImageDecoder.createSource(java.io.File(path))
            val drawable = android.graphics.ImageDecoder.decodeDrawable(source) { decoder, info, _ ->
                val longSide = max(info.size.width, info.size.height)
                if (longSide > side && side > 0) {
                    val scale = side.toFloat() / longSide.toFloat()
                    decoder.setTargetSize(max(1, (info.size.width * scale).toInt()), max(1, (info.size.height * scale).toInt()))
                }
            }
            drawable as? android.graphics.drawable.AnimatedImageDrawable
        }.getOrNull()
    }

    /// The long side a picture is decoded at full screen: as large as it was sent, up to this.
    const val fullSide = 4096
}

/// One picture at a given size: grey until it has been fetched and decoded. `full`: full screen, the sharpest copy
/// there is, the phone's or his computer's (`pictureFile`).
@Composable
fun PictureImage(radio: Radio, m: ChatMessage, p: ChatPicture, side: Int, fill: Boolean = true, modifier: Modifier = Modifier, full: Boolean = false) {
    // one of his own: the phone's picture of it while kept; otherwise fetched from his computer. Full screen,
    // his computer's copy is fetched too, and the sharper of the two shown
    val here = p.onPhone?.takeIf { File(it).isFile }
    val fetched = radio.pictureFiles[p.id]
    LaunchedEffect(p.id, here == null) { if (here == null || full) radio.loadPicture(m, p) }
    var loaded by remember(p.id) { mutableStateOf<Pair<android.graphics.drawable.AnimatedImageDrawable?, Bitmap?>>(null to null) }
    LaunchedEffect(p.id, here, fetched, side) {
        val result = withContext(Dispatchers.IO) {
            val local = here?.takeIf { File(it).isFile }
            val path = if (full) PictureLoader.sharper(local, fetched) else local ?: fetched
            if (path == null) null to null
            else PictureLoader.animated(path, side)?.let { it to null } ?: (null to PictureLoader.image(path, side))
        }
        if (result.first != null || result.second != null) loaded = result
        else if (fetched == null) radio.loadPicture(m, p)
    }
    DisposableEffect(loaded.first) {
        val anim = loaded.first
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) anim?.start()
        onDispose { if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) anim?.stop() }
    }
    Box(modifier, contentAlignment = Alignment.Center) {
        val anim = loaded.first
        val shown = loaded.second
        if (anim != null && android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) {
            androidx.compose.ui.viewinterop.AndroidView(
                factory = { ctx ->
                    android.widget.ImageView(ctx).apply {
                        scaleType = if (fill) android.widget.ImageView.ScaleType.CENTER_CROP else android.widget.ImageView.ScaleType.FIT_CENTER
                        setImageDrawable(anim)
                    }
                },
                update = { view ->
                    view.scaleType = if (fill) android.widget.ImageView.ScaleType.CENTER_CROP else android.widget.ImageView.ScaleType.FIT_CENTER
                    if (view.drawable !== anim) view.setImageDrawable(anim)
                },
                modifier = Modifier.fillMaxSize(),
            )
        } else if (shown != null) Image(shown.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = if (fill) ContentScale.Crop else ContentScale.Fit)
        else {
            Box(Modifier.fillMaxSize().background(Palette.raised))
            Icon(Icons.Outlined.Image, null, tint = Palette.quiet, modifier = Modifier.size(20.dp))
        }
    }
}

/// The sharpest file of this picture on the phone: the photo he sent from here, or the copy fetched from his
/// computer. Reads the files' headers: for a tap, not for drawing.
fun pictureFile(radio: Radio, p: ChatPicture): String? = PictureLoader.sharper(p.onPhone?.takeIf { File(it).isFile }, radio.pictureFiles[p.id])

/// Something to do once the microphone is allowed: at once when it is, or once he allows it.
@Composable
fun rememberWithMic(radio: Radio): (() -> Unit) -> Unit {
    val context = LocalContext.current
    var after by remember { mutableStateOf<(() -> Unit)?>(null) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) after?.invoke() else radio.tell("Allow the microphone for airband in Settings to talk.", uniffi.airband_radio.NoteLevel.WARNING)
        after = null
    }
    return { then ->
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) then()
        else { after = then; ask.launch(Manifest.permission.RECORD_AUDIO) }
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
/// drag up or down, closes it. Its buttons are in bars of their own above and below the picture, never over it: a
/// screenshot has buttons of its own. Above, Close and the pen; below, the microphone and the keyboard, each of which
/// puts the picture (with his lines, when he drew) in the tray and starts his message about it.
@Composable
private fun PictureViewer(radio: Radio, m: ChatMessage, start: String, close: () -> Unit) {
    val context = LocalContext.current
    val pages = rememberPagerState(m.pictures.indexOfFirst { it.id == start }.coerceAtLeast(0)) { m.pictures.size }
    var pull by remember { mutableFloatStateOf(0f) }
    // the file of the picture he is drawing on, once he turned the pen on
    var marking by remember { mutableStateOf<String?>(null) }
    val away = min(abs(pull) / 700f, 1f)
    val withMic = rememberWithMic(radio)
    // the picture shown, when it is a picture (not a video) the phone has a file of
    val shown = m.pictures.getOrNull(pages.currentPage)
    val savePath = shown?.let { picture ->
        picture.video?.let { (radio.view?.videos?.get(it.id) as? DeskVideo.Here)?.path }
            ?: if (picture.video == null) pictureFile(radio, picture) else null
    }
    var saving by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf<String?>(null) }
    val saveScope = androidx.compose.runtime.rememberCoroutineScope()
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
        val source = saving
        saving = null
        if (uri != null && source != null) saveScope.launch {
            val ok = withContext(Dispatchers.IO) {
                runCatching {
                    requireNotNull(context.contentResolver.openOutputStream(uri)).use { output ->
                        File(source).inputStream().use { input -> input.copyTo(output) }
                    }
                }.isSuccess
            }
            if (!ok) radio.tell("The file could not be saved.", uniffi.airband_radio.NoteLevel.ERROR)
        }
    }
    val drawable = shown?.takeIf { it.video == null && (it.onPhone != null || radio.pictureFiles[it.id] != null) }

    /// The microphone or the keyboard: the picture in the tray as an upload (`drawn`, with his lines, when he drew),
    /// the viewer closed, and the microphone open or the box up. Nothing is sent until he sends. An agent's picture:
    /// his words answer its line. One of his own: they go where his pick says.
    fun reply(way: ViewerReply.Way, drawn: ByteArray?) {
        if (drawn != null) Attaching.addPicture(radio, context, drawn, m.id)
        else (marking ?: drawable?.let { pictureFile(radio, it) })?.let { Attaching.addPictureFile(radio, context, it, m.id) }
        val re = if (m.his) null else m.id
        close()
        when (way) {
            ViewerReply.Way.TALK -> withMic { radio.talk(re) }
            ViewerReply.Way.TYPE -> {
                re?.let { radio.pick(it) }
                // once the viewer has gone: the box takes the keyboard only when nothing covers it
                android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({ radio.typeNow = true }, 400)
            }
        }
    }

    // with the pen on: that picture alone, drawn on; Done puts the picture with his lines in the tray
    marking?.let { path ->
        MarkupScreen(radio, path, drawing = true, close = close, reply = ViewerReply(m) { way, drawn -> reply(way, drawn) }) { drawn ->
            Attaching.addPicture(radio, context, drawn, m.id)
        }
        return
    }
    BackHandler(onBack = close)
    Column(Modifier.fillMaxSize()) {
        Box(Modifier.alpha(1f - away)) {
            ViewerTopBar(close) {
                if (savePath != null) Box(Modifier.clickable {
                    saving = savePath
                    save.launch(File(savePath).name)
                }) { ViewerGlyph(Icons.Filled.Save, "Save to device") }
                if (drawable != null) Box(Modifier.clickable { marking = pictureFile(radio, drawable) }) { ViewerGlyph(Icons.Filled.Edit, "Draw") }
            }
        }
        // the pictures, between the bars and inside them only
        Box(Modifier.weight(1f).fillMaxWidth().clipToBounds().background(Color.Black.copy(alpha = 1f - 0.75f * away))) {
            HorizontalPager(pages, Modifier.fillMaxSize()) { i ->
                val p = m.pictures[i]
                val video = p.video
                if (video != null) VideoPage(radio, m, p, video, pages.currentPage == i, { pull = it }, close)
                else Zoomable(radio, m, p, pages.currentPage == i, { pull = it }, close)
            }
        }
        Box(Modifier.alpha(1f - away)) {
            ViewerReplyBar(radio, ViewerReply(m) { way, _ -> reply(way, null) }, dots = if (m.pictures.size > 1) m.pictures.size to pages.currentPage else null)
        }
    }
}

/// What the microphone and the keyboard under a picture do: start his message about it, to whom it was from.
/// `drawn`: the picture with his lines, when he drew on it; nothing for the picture as it is.
class ViewerReply(val to: ChatMessage, val start: (Way, ByteArray?) -> Unit) {
    enum class Way { TALK, TYPE }
}

/// A round symbol in a picture's bar, raised as the app's small buttons are, with a finger's worth around it to hit.
/// On: light, as a switch that is on.
@Composable
fun ViewerGlyph(icon: ImageVector, description: String, on: Boolean = false) {
    Box(Modifier.size(50.dp, 52.dp), contentAlignment = Alignment.Center) {
        Box(Modifier.size(40.dp).background(if (on) Palette.ink else Palette.raised, CircleShape), contentAlignment = Alignment.Center) {
            Icon(icon, description, tint = if (on) Palette.ground else Palette.ink, modifier = Modifier.size(18.dp))
        }
    }
}

/// The bar above a picture shown full screen: a solid strip of its own, so its buttons are never taken for the
/// picture's. Close on the left, the picture's tools on the right.
@Composable
fun ViewerTopBar(close: () -> Unit, tools: @Composable () -> Unit) {
    Column(Modifier.fillMaxWidth().background(Palette.ground)) {
        Row(Modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = 8.dp, vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.clickable(onClick = close)) { ViewerGlyph(Icons.Filled.Close, "Close") }
            Spacer(Modifier.weight(1f))
            tools()
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.raised))
    }
}

/// The bar under a picture shown full screen: the microphone, and the keyboard to its right. With several pictures,
/// which one is shown, above them.
@Composable
fun ViewerReplyBar(radio: Radio, reply: ViewerReply, dots: Pair<Int, Int>? = null) {
    val view = radio.view
    val listening = view?.mic.let { it == uniffi.airband_radio.MicState.OPEN || it == uniffi.airband_radio.MicState.REPLY }
    // the listening model he chose is getting ready and nothing else can hear him: it opens nothing, and looks it
    val waiting = view != null && !view.micOpens && !listening
    val talk = if (reply.to.his) labelWords(ButtonWords.TALK) else "Talk to ${reply.to.from} about this picture"
    Column(Modifier.fillMaxWidth().background(Palette.ground)) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.raised))
        Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(top = 12.dp, bottom = 8.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
            dots?.let { (count, shown) ->
                Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                    repeat(count) { i -> Box(Modifier.size(7.dp).background(Palette.ink.copy(alpha = if (i == shown) 0.9f else 0.3f), CircleShape)) }
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(22.dp)) {
                // as wide as the keyboard, so the microphone is in the middle
                Spacer(Modifier.size(56.dp))
                Box(
                    Modifier.size(76.dp).clip(CircleShape).background(if (waiting) Palette.raised else Palette.ink).clickable(enabled = !waiting) { reply.start(ViewerReply.Way.TALK, null) },
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Filled.Mic, talk, tint = if (waiting) Palette.soft else Palette.ground, modifier = Modifier.size(30.dp)) }
                Box(Modifier.size(56.dp).clip(CircleShape).background(Palette.raised).clickable { reply.start(ViewerReply.Way.TYPE, null) }, contentAlignment = Alignment.Center) {
                    Icon(Icons.Filled.Keyboard, "Type", tint = Palette.ink, modifier = Modifier.size(22.dp))
                }
            }
        }
    }
}

/// A drag up or down that takes the page away: past a little way, or flung, it closes.
fun Modifier.pullAway(enabled: () -> Boolean, pull: (Float) -> Unit, close: () -> Unit): Modifier = pointerInput(Unit) {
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

/// One picture full screen. Pinched, or zoomed in, it is the picture's own to move; one finger at its whole size is
/// left to the pages (sideways) and to the drag that takes it away (up or down).
@Composable
private fun Zoomable(radio: Radio, m: ChatMessage, p: ChatPicture, current: Boolean, pull: (Float) -> Unit, close: () -> Unit) {
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    var dragged by remember { mutableFloatStateOf(0f) }
    // it is not the page shown any more: back to its whole size
    LaunchedEffect(current) { if (!current) { scale = 1f; offset = Offset.Zero } }
    PictureImage(
        radio, m, p, PictureLoader.fullSide, fill = false, full = true,
        modifier = Modifier.fillMaxSize()
            .pointerInput(Unit) {
                detectTapGestures(
                    onDoubleTap = { scale = if (scale > 1f) 1f else 2.5f; offset = Offset.Zero },
                    // one tap anywhere closes it
                    onTap = { close() },
                )
            }
            .pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    do {
                        val event = awaitPointerEvent()
                        val pinch = event.changes.count { it.pressed } > 1
                        if (pinch || scale > 1f) {
                            scale = (scale * event.calculateZoom()).coerceIn(1f, 6f)
                            offset = if (scale > 1f) offset + event.calculatePan() else Offset.Zero
                            event.changes.forEach { if (it.positionChanged()) it.consume() }
                        }
                    } while (event.changes.any { it.pressed })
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
        if (player != null) Row(Modifier.align(Alignment.BottomCenter).padding(start = 16.dp, end = 16.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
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
private fun pdfPreview(path: String): Bitmap? = runCatching {
    android.os.ParcelFileDescriptor.open(File(path), android.os.ParcelFileDescriptor.MODE_READ_ONLY).use { file ->
        android.graphics.pdf.PdfRenderer(file).use { pdf ->
            if (pdf.pageCount == 0) return null
            pdf.openPage(0).use { page ->
                val scale = 640.0 / maxOf(page.width, page.height, 1)
                Bitmap.createBitmap(maxOf(1, (page.width * scale).toInt()), maxOf(1, (page.height * scale).toInt()), Bitmap.Config.ARGB_8888).also {
                    it.eraseColor(android.graphics.Color.WHITE)
                    page.render(it, null, null, android.graphics.pdf.PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                }
            }
        }
    }
}.getOrNull()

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
            if (id != null && f.name.endsWith(".pdf", ignoreCase = true) && f.bytes <= 20_000_000uL) {
                LaunchedEffect(id) { if (fetching == null) radio.desk.openFile(m.id, f) }
                (fetching as? DeskVideo.Here)?.path?.let { path ->
                    val preview by produceState<Bitmap?>(null, path) {
                        value = withContext(Dispatchers.IO) { pdfPreview(path) }
                    }
                    preview?.let { Image(it.asImageBitmap(), "Open " + f.name,
                        Modifier.width(220.dp).clickable { show(path) }.aspectRatio(it.width.toFloat() / it.height)) }
                }
            }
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
