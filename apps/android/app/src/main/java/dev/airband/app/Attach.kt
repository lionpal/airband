package dev.airband.app

// What he attaches (Attach.swift, AttachTray.swift, AttachPrepare.swift): the + panel's tiles, the tray of what he
// picked above the bar, and making each one ready to send. The core takes each from the moment he picks it
// (`attachLater`), sends it with his next words even while it is still being made ready, and says how far it has
// got (`view.uploads`). A photo is made ready by the core (`shrinkPhoto`, or `shrinkPixels` for a kind it does not
// read); a video is made smaller on the phone, to the size the core says, and trimmed when he trims it; any other
// file is copied as it is. The pickers are the system's own: no Google service, so a Huawei phone attaches as well.

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Handler
import android.os.HandlerThread
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.OptIn
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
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
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material.icons.outlined.Block
import androidx.compose.material.icons.outlined.PhotoLibrary
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.exifinterface.media.ExifInterface
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.effect.Presentation
import androidx.media3.transformer.Composition
import androidx.media3.transformer.EditedMediaItem
import androidx.media3.transformer.Effects
import androidx.media3.transformer.ExportException
import androidx.media3.transformer.ExportResult
import androidx.media3.transformer.Transformer
import java.io.File
import java.nio.ByteBuffer
import java.util.Collections
import java.util.UUID
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import uniffi.airband_radio.AttachKind
import uniffi.airband_radio.DeskLook
import uniffi.airband_radio.DeskUpload
import uniffi.airband_radio.NoteLevel
import uniffi.airband_radio.RadioException
import uniffi.airband_radio.UploadState
import uniffi.airband_radio.VideoSize
import uniffi.airband_radio.attachName
import uniffi.airband_radio.attachRefusal
import uniffi.airband_radio.attachRules
import uniffi.airband_radio.errorWords
import uniffi.airband_radio.shrinkPhoto
import uniffi.airband_radio.shrinkPixels
import uniffi.airband_radio.thumbPixels

/// One thing in the tray. `key` is the app's own for it and never changes; `id` is the desk's, given the moment he
/// picked it, and a new one when he trims or draws on it (the old one is let go of). Nothing when the desk could not
/// take it (`why` says why).
data class TrayItem(
    val key: String = UUID.randomUUID().toString(),
    val id: String?,
    val name: String,
    val bytes: Long,
    /// Shown by its picture (a photo or a video), not as a file's chip.
    val photo: Boolean,
    val video: Boolean = false,
    val thumb: ImageBitmap? = null,
    val why: String? = null,
    /// What it is called when sent: the `number`th thing he attached.
    val number: Int = 1,
    /// Which making-ready of it counts: each trim or drawing starts a new one, and only the newest is sent.
    val making: Int = 0,
    /// A video: the phone's copy of the one he picked, kept until it is sent or taken off, to trim again.
    val source: String? = null,
    /// A video: the part of it he kept, in seconds. Nothing is all of it.
    val kept: Pair<Double, Double>? = null,
    /// A photo: the file made ready to send, to see full screen and draw on. Nothing until it is made.
    val made: String? = null,
    /// The preview image kept for the chat and Take back (photo or video first frame). Nothing for plain files.
    val still: String? = null,
)

/// Making what he picked ready to send, off the main thread: photos and files one at a time, videos one at a time
/// beside them, so a long video does not hold up a photo.
object Attaching {
    private val worker = Executors.newSingleThreadExecutor()
    private val videoWorker = Executors.newSingleThreadExecutor()
    val rules by lazy { attachRules() }
    /// What he took off, by key: anything still being made for it is thrown away when it is done.
    private val removed = Collections.synchronizedSet(mutableSetOf<String>())

    const val notSmaller = "This video could not be made small enough to send."
    const val unread = "This could not be read on the phone."
    const val notDrawn = "The drawing could not be added."

    /// The kinds the core makes ready itself, as the system's photo picker asks for them.
    fun pickable(): ActivityResultContracts.PickVisualMedia.VisualMediaType {
        val photos = AttachKind.PHOTO in rules.kinds
        val videos = AttachKind.VIDEO in rules.kinds
        return when {
            photos && !videos -> ActivityResultContracts.PickVisualMedia.ImageOnly
            videos && !photos -> ActivityResultContracts.PickVisualMedia.VideoOnly
            else -> ActivityResultContracts.PickVisualMedia.ImageAndVideo
        }
    }

    /// The folder an item's files are kept in until it is sent or taken off (Radio.letGoOfSent deletes it).
    fun folder(context: Context, key: String) = File(context.cacheDir, "attach/$key").apply { mkdirs() }

    /// The number the next thing he attaches is called by: one past the highest in the tray, so a removal never
    /// lets two have the same name.
    private fun nextNumber(radio: Radio) = (radio.tray.maxOfOrNull { it.number } ?: 0) + 1

    /// The desk's id for a new one, from now on going with whatever he sends next; or why not.
    private fun reserve(radio: Radio, re: String?): Pair<String?, String?> {
        val focus = radio.view?.focus
        return try { radio.desk.attachLater(re, focus?.room, focus?.agent) to null } catch (e: RadioException) { null to errorWords(e) }
    }

    /// A new item in the tray, shown at once while it is made ready.
    private fun newItem(radio: Radio, name: String, bytes: Long, photo: Boolean, video: Boolean, re: String? = null): TrayItem {
        val (id, why) = reserve(radio, re)
        val item = TrayItem(id = id, name = name, bytes = bytes, photo = photo, video = video, why = why, number = nextNumber(radio))
        radio.tray.add(item)
        radio.refresh()
        return item
    }

    private fun item(radio: Radio, key: String) = radio.trayOrSent(key)
    private fun change(radio: Radio, key: String, edit: (TrayItem) -> TrayItem) = radio.changeTrayOrSent(key, edit)

    /// He picked these, from his photos (`photos`) or as files: each in the tray at once, then made ready. A photo
    /// or a video goes as one; anything else, or one from Files the phone could not make ready, as it is.
    fun add(radio: Radio, context: Context, uris: List<Uri>, photos: Boolean, re: String? = null) {
        for (uri in uris.take(rules.mostAtOnce.toInt().coerceAtLeast(1))) {
            val (name, bytes) = about(context, uri)
            // larger than his computer takes: refused before any of it is copied
            if (bytes >= 0) attachRefusal(bytes.toULong())?.let { radio.tell(it, NoteLevel.ERROR); continue }
            val type = context.contentResolver.getType(uri).orEmpty()
            val video = type.startsWith("video/") && AttachKind.VIDEO in rules.kinds
            val photo = !video && (type.startsWith("image/") || (photos && !type.startsWith("video/"))) && AttachKind.PHOTO in rules.kinds
            val item = newItem(radio, name, bytes, photo || video, video, re)
            if (video) videoWorker.execute { makeVideo(radio, context, item, uri, fallback = !photos) }
            else worker.execute { makePicked(radio, context, item, uri, photo, fallback = !photos) }
        }
    }

    /// A picture in the chat, as he drew on it or as it is: in the tray as a new photo for his next message. `re`:
    /// the message it is from, whose computer it goes to unless the tray holds something for another already.
    fun addPicture(radio: Radio, context: Context, bytes: ByteArray, re: String?) {
        val item = newItem(radio, "photo", bytes.size.toLong(), photo = true, video = false, re = re)
        worker.execute { done(radio, item.key, item.making, item.id, photo(context, item, bytes) ?: Made(why = unread)) }
    }

    /// The same, from the picture's file on the phone, read off the main thread.
    fun addPictureFile(radio: Radio, context: Context, path: String, re: String?) {
        val item = newItem(radio, "photo", File(path).length(), photo = true, video = false, re = re)
        worker.execute {
            val bytes = runCatching { File(path).readBytes() }.getOrNull()
            done(radio, item.key, item.making, item.id, bytes?.let { photo(context, item, it) } ?: Made(why = unread))
        }
    }

    private fun makePicked(radio: Radio, context: Context, item: TrayItem, uri: Uri, photo: Boolean, fallback: Boolean) {
        val made = try {
            if (photo) {
                val bytes = context.contentResolver.openInputStream(uri)!!.use { it.readBytes() }
                photo(context, item, bytes)?.takeIf { it.why == null } ?: if (fallback) asFile(context, item, uri) else Made(why = unread)
            } else asFile(context, item, uri)
        } catch (e: Exception) {
            Log.line("attach: ${e.javaClass.simpleName}")
            Made(why = unread)
        }
        done(radio, item.key, item.making, item.id, made)
    }

    private fun makeVideo(radio: Radio, context: Context, item: TrayItem, uri: Uri, fallback: Boolean) {
        val dir = folder(context, item.key)
        val source = File(dir, "source" + item.name.substringAfterLast('.', "mp4").let { ".$it" })
        val copied = runCatching { context.contentResolver.openInputStream(uri)!!.use { input -> source.outputStream().use { input.copyTo(it) } } }.isSuccess
        if (!copied) return done(radio, item.key, item.making, item.id, Made(why = unread))
        radio.post { change(radio, item.key) { it.copy(source = source.path) } }
        val made = video(context, source, dir, item.number, null)
        // from Files, one the phone could not make smaller is sent as it is
        done(radio, item.key, item.making, item.id, if (made.why != null && fallback) asFile(context, item, uri) else made)
    }

    /// A file sent as it is, under its own name.
    private fun asFile(context: Context, item: TrayItem, uri: Uri): Made {
        val file = File(folder(context, item.key), item.name)
        context.contentResolver.openInputStream(uri)!!.use { input -> file.outputStream().use { input.copyTo(it) } }
        return Made(file, item.name, asFile = true)
    }

    /// What came of making something ready: the file, what to call it, how it looks in the chat and its small
    /// picture for the tray; or why not.
    class Made(val file: File? = null, val name: String = "", val look: DeskLook? = null, val thumb: ImageBitmap? = null, val why: String? = null, val asFile: Boolean = false)

    /// The phone has made it ready (or could not): hand it to the desk under the id it was given, unless it was
    /// taken off, or trimmed or drawn on again meanwhile (then a newer one is on its way and this one is thrown away).
    private fun done(radio: Radio, key: String, making: Int, id: String?, made: Made) {
        radio.post {
            val now = item(radio, key)
            if (key in removed || (now != null && now.making != making)) {
                if (made.file != null && made.file.path != now?.source) worker.execute { made.file.delete() }
                return@post
            }
            if (made.why != null) {
                change(radio, key) { it.copy(why = made.why) }
                // the message it went with says why it was not delivered
                id?.let { worker.execute { runCatching { radio.desk.attachUnmade(it, made.why) }; radio.post { radio.refresh() } } }
                radio.refresh()
                return@post
            }
            change(radio, key) {
                it.copy(
                    thumb = made.thumb ?: it.thumb,
                    made = if (it.video || made.asFile) null else made.file?.path,
                    still = if (made.asFile) null else made.look?.still ?: it.still,
                    photo = !made.asFile && it.photo,
                    video = !made.asFile && it.video,
                    name = if (made.asFile) made.name else it.name,
                )
            }
            val file = made.file ?: return@post
            if (id == null) return@post
            worker.execute {
                val why = try { radio.desk.attachMade(id, file.path, made.name, made.look); null } catch (e: RadioException) { errorWords(e) } catch (e: Exception) { "It was not sent." }
                radio.post { if (why != null) change(radio, key) { it.copy(why = why) }; radio.refresh() }
            }
        }
    }

    /// A photo made ready by the core, in the item's folder: as JPEG at the size the rules say, its look beside it.
    private fun photo(context: Context, item: TrayItem, bytes: ByteArray): Made? {
        val shrunk = shrinkPhoto(bytes) ?: pixels(bytes)?.let { (rgba, w, h) -> shrinkPixels(rgba, w.toUInt(), h.toUInt(), null) } ?: return null
        val dir = folder(context, item.key)
        val name = attachName(AttachKind.PHOTO, item.number.toUInt())
        val file = File(dir, "${UUID.randomUUID()}-$name")
        file.writeBytes(shrunk.jpeg)
        // the chat's picture of it: the photo itself, kept beside it under a name of its own
        val still = File(file.path + ".still.jpg")
        file.copyTo(still, overwrite = true)
        val thumb = BitmapFactory.decodeByteArray(shrunk.thumb, 0, shrunk.thumb.size)?.asImageBitmap()
        return Made(file, name, DeskLook(still.path, shrunk.width, shrunk.height, null, false), thumb)
    }

    /// A photo the core does not read (HEIC, WebP), read by the phone: turned the way it is seen, no larger on its
    /// long side than a photo is sent, as four bytes a pixel with alpha multiplied in.
    private fun pixels(bytes: ByteArray): Triple<ByteArray, Int, Int>? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        if (bounds.outWidth <= 0) return null
        val long = rules.photoLongSide.toInt()
        var sample = 1
        while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= long) sample *= 2
        var bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample; inPreferredConfig = Bitmap.Config.ARGB_8888 }) ?: return null
        val turn = runCatching { ExifInterface(bytes.inputStream()).rotationDegrees }.getOrDefault(0)
        val scale = minOf(1f, long.toFloat() / maxOf(bitmap.width, bitmap.height))
        if (turn != 0 || scale < 1f) bitmap = Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, Matrix().apply { postScale(scale, scale); postRotate(turn.toFloat()) }, true)
        return rgba(bitmap)?.let { Triple(it, bitmap.width, bitmap.height) }
    }

    /// A bitmap's pixels as the core takes them: red, green, blue, alpha, a byte each.
    private fun rgba(bitmap: Bitmap): ByteArray? {
        val b = if (bitmap.config == Bitmap.Config.ARGB_8888) bitmap else bitmap.copy(Bitmap.Config.ARGB_8888, false) ?: return null
        val buffer = ByteBuffer.allocate(b.byteCount)
        b.copyPixelsToBuffer(buffer)
        return buffer.array()
    }

    /// The short side a video is made, for the size the core says.
    private fun shortSide(size: VideoSize) = when (size) { VideoSize.QHD960X540 -> 540 }

    /// One thread for the system's video codecs to report on.
    private val looper by lazy { HandlerThread("airband-video").apply { start() }.looper }

    /// A video made smaller, to the size the core says, as MP4; `kept` the part of it to send, in seconds, or all
    /// of it. Its first frame (of the part kept) is its picture in the chat and the tray. One that cannot be made
    /// smaller is not sent: the whole recording never goes in its place, and the tray shows it failed. Waits on
    /// the calling thread until it is done.
    @OptIn(UnstableApi::class)
    fun video(context: Context, source: File, dir: File, number: Int, kept: Pair<Double, Double>?): Made {
        val name = attachName(AttachKind.VIDEO, number.toUInt())
        val out = File(dir, "${UUID.randomUUID()}-$name")
        var short = 0
        var length = 0.0
        var frame: Bitmap? = null
        runCatching {
            MediaMetadataRetriever().apply {
                setDataSource(source.path)
                val w = extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)?.toIntOrNull() ?: 0
                val h = extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)?.toIntOrNull() ?: 0
                short = minOf(w, h)
                length = (extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L) / 1000.0
                frame = getFrameAtTime(((kept?.first ?: 0.0) * 1_000_000).toLong(), MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                release()
            }
        }
        val side = shortSide(rules.videoSize)
        val clip = MediaItem.Builder().setUri(Uri.fromFile(source)).apply {
            if (kept != null) setClippingConfiguration(
                MediaItem.ClippingConfiguration.Builder().setStartPositionMs((kept.first * 1000).toLong()).setEndPositionMs((kept.second * 1000).toLong()).build(),
            )
        }.build()
        // smaller only: one already as small is not made larger
        val effects = if (short == 0 || short > side) Effects(listOf(), listOf(Presentation.createForShortSide(side))) else Effects.EMPTY
        val edited = EditedMediaItem.Builder(clip).setEffects(effects).build()
        val finished = CountDownLatch(1)
        var ok = false
        Handler(looper).post {
            runCatching {
                Transformer.Builder(context).setLooper(looper).setVideoMimeType(MimeTypes.VIDEO_H264).setAudioMimeType(MimeTypes.AUDIO_AAC)
                    .addListener(object : Transformer.Listener {
                        override fun onCompleted(composition: Composition, result: ExportResult) { ok = true; finished.countDown() }
                        override fun onError(composition: Composition, result: ExportResult, exception: ExportException) {
                            Log.line("video: ${exception.errorCode}")
                            finished.countDown()
                        }
                    })
                    .build().start(edited, out.path)
            }.onFailure { Log.line("video: ${it.javaClass.simpleName}"); finished.countDown() }
        }
        finished.await()
        if (!ok || !out.exists()) { out.delete(); return Made(why = notSmaller) }
        // its picture: the first frame, made by the core as it makes a photo's small picture, kept beside it
        val still = frame?.let { f ->
            val k = minOf(1f, rules.frameSide.toFloat() / maxOf(f.width, f.height))
            val small = if (k < 1f) Bitmap.createScaledBitmap(f, (f.width * k).toInt().coerceAtLeast(1), (f.height * k).toInt().coerceAtLeast(1), true) else f
            rgba(small)?.let { thumbPixels(it, small.width.toUInt(), small.height.toUInt(), null) }
        }
        val seconds = kept?.let { it.second - it.first } ?: length.takeIf { it > 0 }
        val look = still?.let { jpeg ->
            val file = File(out.path + ".still.jpg").apply { writeBytes(jpeg) }
            val b = BitmapFactory.Options().apply { inJustDecodeBounds = true }.also { BitmapFactory.decodeFile(file.path, it) }
            DeskLook(file.path, b.outWidth.toUInt(), b.outHeight.toUInt(), seconds, true)
        }
        val thumb = still?.let { BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() }
        return Made(out, name, look, thumb)
    }

    /// He trimmed a video in the tray: what was on its way is let go of and the part he kept is sent in its place,
    /// under a new id. Trimmed twice quickly, the second trim wins.
    fun trim(radio: Radio, context: Context, item: TrayItem, kept: Pair<Double, Double>?) {
        val now = item(radio, item.key) ?: return
        val source = now.source ?: return
        if (now.kept == kept) return
        now.id?.let { radio.desk.detach(it) }
        val (id, why) = reserve(radio, null)
        val next = now.copy(id = id, why = why, kept = kept, making = now.making + 1)
        change(radio, item.key) { next }
        radio.refresh()
        if (id == null) return
        videoWorker.execute { done(radio, next.key, next.making, id, video(context, File(source), folder(context, next.key), next.number, kept)) }
    }

    /// He drew on a picture in the tray: the picture with his lines takes its place. The new one is given its id
    /// before the old one is let go of, so it goes to the same computer and the tray never loses a picture: when
    /// the desk will not take the new one, the old one stays as it was.
    fun markUp(radio: Radio, context: Context, item: TrayItem, drawn: ByteArray) {
        worker.execute {
            val made = photo(context, item, drawn)
            radio.post {
                if (made == null) return@post radio.tell(notDrawn, NoteLevel.ERROR)
                val now = item(radio, item.key) ?: return@post
                val (id, why) = reserve(radio, null)
                if (id == null) return@post radio.tell(why ?: notDrawn, NoteLevel.ERROR)
                now.id?.let { radio.desk.detach(it) }
                val next = now.copy(id = id, why = null, making = now.making + 1)
                change(radio, item.key) { next }
                done(radio, next.key, next.making, id, made)
            }
        }
    }

    /// A picked file's name and size, as the system gives them.
    private fun about(context: Context, uri: Uri): Pair<String, Long> {
        runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    val name = c.getString(0)?.takeIf { it.isNotBlank() } ?: "file"
                    val size = if (c.isNull(1)) -1L else c.getLong(1)
                    return name.replace('/', '_') to size
                }
            }
        }
        return (uri.lastPathSegment?.substringAfterLast('/') ?: "file") to -1L
    }

    /// Take one off again before it is sent.
    fun remove(radio: Radio, context: Context, item: TrayItem) {
        removed += item.key
        item.id?.let { radio.desk.detach(it) }
        radio.tray.removeAll { it.key == item.key }
        worker.execute { File(context.cacheDir, "attach/${item.key}").deleteRecursively() }
        radio.refresh()
    }
}

/// The system's photo picker, for photos and videos as the core takes them, as many at once as it says.
@Composable
fun rememberMediaPicker(radio: Radio, done: () -> Unit): () -> Unit {
    val context = LocalContext.current
    val most = Attaching.rules.mostAtOnce.toInt().coerceAtLeast(2)
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(most)) { uris ->
        if (uris.isNotEmpty()) { Attaching.add(radio, context, uris, photos = true); done() }
    }
    return { photos.launch(PickVisualMediaRequest(Attaching.pickable())) }
}

/// The two tiles in the + panel, side by side: his photos and videos, and any file.
@Composable
fun AttachTiles(radio: Radio, done: () -> Unit) {
    val context = LocalContext.current
    val photos = rememberMediaPicker(radio, done)
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) { Attaching.add(radio, context, uris, photos = false); done() }
    }
    BoxWithConstraints {
        // the whole name where it fits, the short one on a narrow phone
        val wide = maxWidth >= 360.dp
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            AttachTile(Icons.Outlined.PhotoLibrary, if (wide) "Photo or video" else "Photos", Modifier.weight(1f), photos)
            AttachTile(Icons.AutoMirrored.Outlined.InsertDriveFile, "File", Modifier.weight(1f)) { files.launch(arrayOf("*/*")) }
        }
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

/// A round button that opens the photo picker and nothing else: for adding to what he is saying while the
/// microphone is open, in the place of the read-aloud button.
@Composable
fun AttachButton(radio: Radio) {
    val pick = rememberMediaPicker(radio) {}
    Box(Modifier.size(96.dp, 112.dp), contentAlignment = Alignment.Center) {
        Box(Modifier.size(56.dp).frosted(CircleShape).clickable(onClick = pick), contentAlignment = Alignment.Center) {
            Icon(Icons.Outlined.PhotoLibrary, "Attach a photo or a video", tint = Palette.ink, modifier = Modifier.size(22.dp))
        }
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
/// take it off. When they are all there, an arrow sends them with nothing said. A tap on a video opens it to be
/// watched and trimmed; on a photo, to be seen full screen and drawn on; on one that did not go, says why.
@Composable
fun Tray(radio: Radio, sends: Boolean) {
    val context = LocalContext.current
    val uploads = radio.view?.uploads.orEmpty()
    val ready = radio.tray.isNotEmpty() && radio.tray.all { item -> uploads.firstOrNull { it.id == item.id }?.state == UploadState.READY }
    var trimming by remember { mutableStateOf<TrayItem?>(null) }
    var viewing by remember { mutableStateOf<TrayItem?>(null) }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()).padding(start = 16.dp, top = 12.dp, bottom = 8.dp, end = 12.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            radio.tray.forEach { item ->
                val upload = uploads.firstOrNull { it.id == item.id }
                Box(Modifier.clickable {
                    (item.why ?: upload?.why)?.let { radio.tell(it, NoteLevel.ERROR) }
                    if (item.video && item.source != null) trimming = item else if (item.made != null) viewing = item
                }) {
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
            Modifier.padding(end = 16.dp).size(46.dp).clip(CircleShape).background(Palette.goFill(ready)).clickable(enabled = ready) { radio.send("") },
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Filled.ArrowUpward, "Send what is attached", tint = Palette.goWords(ready), modifier = Modifier.size(22.dp)) }
    }
    trimming?.let { item ->
        val source = item.source
        if (source != null) Dialog({ trimming = null }, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
            TrimView(source, item.kept, close = { trimming = null }) { kept -> Attaching.trim(radio, context, item, kept) }
        }
    }
    viewing?.let { item ->
        val path = item.made
        if (path != null) Dialog({ viewing = null }, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
            MarkupScreen(radio, path, close = { viewing = null }) { drawn -> Attaching.markUp(radio, context, item, drawn) }
        }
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
        } else if (item.video) Icon(Icons.Filled.PlayArrow, "Video", tint = Color.White, modifier = Modifier.size(22.dp))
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
