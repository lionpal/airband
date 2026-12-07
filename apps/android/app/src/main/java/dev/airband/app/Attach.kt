package dev.airband.app

// What he attaches (Attach.swift, AttachTray.swift, AttachPrepare.swift): the + panel's tiles, the tray of what he
// picked above the bar, and making each one ready to send. The core takes each from the moment he picks it
// (`attachLater`), sends it with his next words even while it is still being made ready, and says how far it has
// got (`view.uploads`). A photo is made no larger than the core's rules say and kept as JPEG; any other file is
// copied as it is. The pickers are the system's own: no Google service, so a Huawei phone attaches as well.

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.InsertDriveFile
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material.icons.outlined.Block
import androidx.compose.material.icons.outlined.PhotoLibrary
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.exifinterface.media.ExifInterface
import java.io.File
import java.util.concurrent.Executors
import uniffi.airband_radio.DeskLook
import uniffi.airband_radio.DeskUpload
import uniffi.airband_radio.NoteLevel
import uniffi.airband_radio.RadioException
import uniffi.airband_radio.UploadState
import uniffi.airband_radio.attachRefusal
import uniffi.airband_radio.attachRules
import uniffi.airband_radio.errorWords

/// One thing in the tray: the desk's id for it, its name and size, and its small picture once there is one.
data class TrayItem(val id: String, val name: String, val bytes: Long, val photo: Boolean, val thumb: ImageBitmap? = null, val why: String? = null)

/// Making what he picked ready to send, one at a time, off the main thread.
object Attaching {
    private val worker = Executors.newSingleThreadExecutor()
    private val rules by lazy { attachRules() }

    /// Put what he picked in the tray at once, then make each ready and hand it to the desk.
    fun add(radio: Radio, context: Context, uris: List<Uri>, photos: Boolean) {
        val focus = radio.view?.focus
        for (uri in uris) {
            val (name, bytes) = about(context, uri)
            // larger than his computer takes: refused before any of it is copied
            attachRefusal(bytes.coerceAtLeast(0).toULong())?.let { radio.tell(it, NoteLevel.ERROR); continue }
            val id = try { radio.desk.attachLater(null, focus?.room, focus?.agent) } catch (e: RadioException) {
                radio.tell(errorWords(e), NoteLevel.ERROR); return
            }
            val photo = photos || context.contentResolver.getType(uri)?.startsWith("image/") == true
            radio.tray.add(TrayItem(id, name, bytes, photo))
            radio.refresh()
            worker.execute { make(radio, context, uri, id, name, photo) }
        }
    }

    private fun make(radio: Radio, context: Context, uri: Uri, id: String, name: String, photo: Boolean) {
        val dir = File(context.cacheDir, "attach/$id").apply { mkdirs() }
        try {
            if (photo) {
                val (file, look, thumb) = shrink(context, uri, dir, name)
                radio.post { radio.trayChange(id) { it.copy(thumb = thumb) } }
                radio.desk.attachMade(id, file.path, file.name, look)
            } else {
                val file = File(dir, name)
                context.contentResolver.openInputStream(uri)!!.use { input -> file.outputStream().use { input.copyTo(it) } }
                radio.desk.attachMade(id, file.path, name, null)
            }
        } catch (e: Exception) {
            Log.line("attach: ${e.javaClass.simpleName}")
            val why = (e as? RadioException)?.let { errorWords(it) } ?: "It couldn’t be read on this phone."
            runCatching { radio.desk.attachUnmade(id, why) }
            radio.post { radio.trayChange(id) { it.copy(why = why) } }
        }
        radio.post { radio.refresh() }
    }

    /// A photo made no larger than the rules say on its long side, turned the way it was taken, as JPEG; with
    /// how it looks in the chat, and its small square picture for the tray.
    private fun shrink(context: Context, uri: Uri, dir: File, name: String): Triple<File, DeskLook, ImageBitmap> {
        val resolver = context.contentResolver
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        resolver.openInputStream(uri)!!.use { BitmapFactory.decodeStream(it, null, bounds) }
        val long = rules.photoLongSide.toInt()
        var sample = 1
        while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= long) sample *= 2
        var bitmap = resolver.openInputStream(uri)!!.use { BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = sample }) }
            ?: error("not a picture")
        val turn = runCatching { resolver.openInputStream(uri)!!.use { ExifInterface(it).rotationDegrees } }.getOrDefault(0)
        val scale = minOf(1f, long.toFloat() / maxOf(bitmap.width, bitmap.height))
        if (turn != 0 || scale < 1f) {
            val m = Matrix().apply { postScale(scale, scale); postRotate(turn.toFloat()) }
            bitmap = Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, m, true)
        }
        val file = File(dir, name.substringBeforeLast('.').ifBlank { "photo" } + ".jpg")
        file.outputStream().use { bitmap.compress(Bitmap.CompressFormat.JPEG, (rules.photoQuality * 100).toInt().coerceIn(1, 100), it) }
        // the chat's picture of it: the photo itself, kept beside it
        val still = File(dir, "still.jpg")
        file.copyTo(still, overwrite = true)
        val side = rules.thumbSide.toInt()
        val short = minOf(bitmap.width, bitmap.height)
        val square = Bitmap.createBitmap(bitmap, (bitmap.width - short) / 2, (bitmap.height - short) / 2, short, short)
        val thumb = Bitmap.createScaledBitmap(square, side, side, true).asImageBitmap()
        return Triple(file, DeskLook(still.path, bitmap.width.toUInt(), bitmap.height.toUInt(), null, false), thumb)
    }

    /// A picked file's name and size, as the system gives them.
    private fun about(context: Context, uri: Uri): Pair<String, Long> {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                val name = c.getString(0)?.takeIf { it.isNotBlank() } ?: "file"
                val size = if (c.isNull(1)) -1L else c.getLong(1)
                return name.replace('/', '_') to size
            }
        }
        return (uri.lastPathSegment?.substringAfterLast('/') ?: "file") to -1L
    }

    /// Take one off again before it is sent.
    fun remove(radio: Radio, context: Context, item: TrayItem) {
        radio.desk.detach(item.id)
        radio.tray.removeAll { it.id == item.id }
        worker.execute { File(context.cacheDir, "attach/${item.id}").deleteRecursively() }
        radio.refresh()
    }
}

/// The two tiles in the + panel, side by side: his photos, and any file.
@Composable
fun AttachTiles(radio: Radio, done: () -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val most = attachRules().mostAtOnce.toInt().coerceAtLeast(2)
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(most)) { uris ->
        if (uris.isNotEmpty()) { Attaching.add(radio, context, uris, photos = true); done() }
    }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) { Attaching.add(radio, context, uris, photos = false); done() }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        AttachTile(Icons.Outlined.PhotoLibrary, "Photos", Modifier.weight(1f)) {
            photos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
        }
        AttachTile(Icons.AutoMirrored.Outlined.InsertDriveFile, "File", Modifier.weight(1f)) { files.launch(arrayOf("*/*")) }
    }
}

@Composable
private fun AttachTile(icon: ImageVector, name: String, modifier: Modifier, tap: () -> Unit) {
    val shape = RoundedCornerShape(16.dp)
    Row(
        modifier.heightIn(min = 54.dp).clip(shape).background(Palette.raised).border(1.dp, Palette.read.copy(alpha = 0.55f), shape).clickable(onClick = tap).padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(icon, null, tint = Palette.ink, modifier = Modifier.size(22.dp))
        Text(name, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
    }
}

/// The way to the commands and skills of the agent his words go to: "/" in the box.
@Composable
fun CommandsTile(title: String, open: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 54.dp).clip(RoundedCornerShape(16.dp)).background(Palette.raised).clickable(onClick = open).padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(Icons.Outlined.Block, null, tint = Palette.ink, modifier = Modifier.size(22.dp).offset(y = 0.dp))
        Text(title, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
    }
}

/// What he has attached, above the bar: each with its picture, a ring as it reaches his computer, and a cross to
/// take it off. When they are all there, an arrow sends them with nothing said.
@Composable
fun Tray(radio: Radio, sends: Boolean) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val uploads = radio.view?.uploads.orEmpty()
    val ready = radio.tray.all { item -> uploads.firstOrNull { it.id == item.id }?.state == UploadState.READY }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()).padding(start = 16.dp, top = 12.dp, bottom = 8.dp, end = 12.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            radio.tray.forEach { item ->
                val upload = uploads.firstOrNull { it.id == item.id }
                // one that did not go says why
                Box(Modifier.clickable { (item.why ?: upload?.why)?.let { radio.tell(it, NoteLevel.ERROR) } }) {
                    if (item.photo) TrayThumb(item, upload) else TrayFile(item, upload)
                    // the cross that takes it off
                    Box(
                        Modifier.align(Alignment.TopEnd).offset(x = 8.dp, y = (-8).dp).size(24.dp).clip(CircleShape).background(Palette.ground).padding(2.dp)
                            .clip(CircleShape).background(Palette.raised).clickable { Attaching.remove(radio, context, item) },
                        contentAlignment = Alignment.Center,
                    ) { Icon(Icons.Filled.Close, "Remove", tint = Palette.ink, modifier = Modifier.size(12.dp)) }
                }
            }
        }
        if (sends) Box(
            Modifier.padding(end = 16.dp).size(46.dp).clip(CircleShape).background(if (ready) Palette.ink else Palette.dim).clickable(enabled = ready) { radio.send("") },
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Filled.ArrowUpward, "Send what is attached", tint = Palette.ground, modifier = Modifier.size(22.dp)) }
    }
}

/// How far one thing in the tray has got, over it: a ring that fills as it reaches his computer, a spinner while
/// the phone still makes it ready, a warning when it did not go. Nothing once it is there.
@Composable
private fun TrayProgress(item: TrayItem, upload: DeskUpload?, side: Int = 30) {
    when {
        upload?.state == UploadState.READY -> {}
        item.why != null || upload?.state == UploadState.FAILED -> Icon(Icons.Filled.Warning, "Did not send", tint = Palette.ask, modifier = Modifier.size((side * 0.7).dp))
        upload?.part != null -> CircularProgressIndicator(progress = { upload.part!!.toFloat().coerceAtLeast(0.04f) }, color = Color.White, trackColor = Color.White.copy(alpha = 0.25f), strokeWidth = 3.dp, modifier = Modifier.size(side.dp))
        else -> CircularProgressIndicator(color = Color.White, strokeWidth = 2.5.dp, modifier = Modifier.size((side * 0.8).dp))
    }
}

@Composable
private fun TrayThumb(item: TrayItem, upload: DeskUpload?) {
    val shape = RoundedCornerShape(16.dp)
    Box(Modifier.size(68.dp).clip(shape).background(Palette.raised).border(1.dp, Color.White.copy(alpha = 0.08f), shape), contentAlignment = Alignment.Center) {
        item.thumb?.let { Image(it, null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize()) }
        // dimmed until it has arrived, with the ring over it
        if (upload?.state != UploadState.READY) {
            Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.45f)))
            TrayProgress(item, upload)
        }
    }
}

/// A file sent as it is, by a document mark, its name cut in the middle so its ending shows, and its size.
@Composable
private fun TrayFile(item: TrayItem, upload: DeskUpload?) {
    val shape = RoundedCornerShape(16.dp)
    Row(
        Modifier.widthIn(max = 220.dp).heightIn(min = 68.dp).clip(shape).background(Palette.raised).border(1.dp, Color.White.copy(alpha = 0.08f), shape).padding(start = 12.dp, end = 18.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.size(30.dp), contentAlignment = Alignment.Center) {
            Icon(Icons.AutoMirrored.Outlined.InsertDriveFile, null, tint = Palette.soft.copy(alpha = if (upload?.state == UploadState.READY) 1f else 0.35f), modifier = Modifier.size(24.dp))
            TrayProgress(item, upload, 24)
        }
        Column(Modifier.padding(vertical = 10.dp)) {
            Text(middle(item.name), color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(item.why ?: size(item.bytes), color = Palette.ink.copy(alpha = 0.6f), fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1)
        }
    }
}

/// A long name cut in the middle, so its ending (what kind of file it is) still shows.
private fun middle(name: String, most: Int = 22): String = if (name.length <= most) name else name.take(most / 2 - 1) + "…" + name.takeLast(most / 2)

private fun size(bytes: Long): String = when {
    bytes < 0 -> ""
    bytes < 1_000 -> "$bytes bytes"
    bytes < 1_000_000 -> "${bytes / 1_000} KB"
    else -> String.format(java.util.Locale.ROOT, "%.1f MB", bytes / 1_000_000.0)
}

