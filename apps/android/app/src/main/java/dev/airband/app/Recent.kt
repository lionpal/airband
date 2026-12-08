package dev.airband.app

// His photos and videos, newest first, in a row across the top of the + panel (Attach.swift's RecentStrip), with the
// camera at its start, as the HarmonyOS app has it. A tap attaches that one at once, the way one picked from the whole
// library is; a photo or a video taken with the camera is attached the same way. Android has no picker to embed that
// runs apart from the app, so the row reads his library itself, once he allows it; until then its place offers to.

import android.Manifest
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.util.Size
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.PhotoCamera
import androidx.compose.material.icons.outlined.PhotoLibrary
import androidx.compose.material.icons.outlined.Videocam
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.airband_radio.AttachKind
import uniffi.airband_radio.NoteLevel

/// One of his recent photos or videos: where it is, and for a video how long it is, in seconds.
private data class Recent(val uri: Uri, val video: Boolean, val seconds: Double?)

private object Library {
    /// What the phone asks before the app may see his photos and videos.
    val asks: Array<String> = when {
        Build.VERSION.SDK_INT >= 34 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
        Build.VERSION.SDK_INT >= 33 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
        else -> arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
    }

    /// He allowed it, all of his library or the ones he chose.
    fun allowed(context: Context): Boolean = asks.any { ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED }

    /// His newest photos and videos, as many as the core says the row holds and a few more to scroll to.
    fun newest(context: Context, most: Int): List<Recent> {
        val photos = AttachKind.PHOTO in Attaching.rules.kinds
        val videos = AttachKind.VIDEO in Attaching.rules.kinds
        val types = listOfNotNull(
            MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE.takeIf { photos },
            MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO.takeIf { videos },
        )
        if (types.isEmpty()) return emptyList()
        val where = "${MediaStore.Files.FileColumns.MEDIA_TYPE} IN (${types.joinToString(",")})"
        val columns = arrayOf(MediaStore.Files.FileColumns._ID, MediaStore.Files.FileColumns.MEDIA_TYPE, MediaStore.Video.VideoColumns.DURATION)
        val found = mutableListOf<Recent>()
        runCatching {
            context.contentResolver.query(MediaStore.Files.getContentUri("external"), columns, where, null, "${MediaStore.Files.FileColumns.DATE_ADDED} DESC")?.use { c ->
                while (c.moveToNext() && found.size < most) {
                    val id = c.getLong(0)
                    val video = c.getInt(1) == MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO
                    val base = if (video) MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI
                    found += Recent(ContentUris.withAppendedId(base, id), video, if (video && !c.isNull(2)) c.getLong(2) / 1000.0 else null)
                }
            }
        }.onFailure { Log.line("recent: ${it.javaClass.simpleName}") }
        return found
    }

    /// The small picture of one, as the system keeps it.
    fun thumb(context: Context, r: Recent): Bitmap? = runCatching {
        if (Build.VERSION.SDK_INT >= 29) context.contentResolver.loadThumbnail(r.uri, Size(240, 240), null)
        else if (r.video) MediaMetadataRetriever().run { setDataSource(context, r.uri); getFrameAtTime(0).also { release() } }
        else context.contentResolver.openInputStream(r.uri)?.use { BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = 8 }) }
    }.getOrNull()
}

/// The camera's photos and videos, kept until they are made ready to send: a file of the app's own for the camera to
/// write into, handed over by the app's file provider.
private object Camera {
    fun file(context: Context, video: Boolean): Uri {
        val dir = File(context.cacheDir, "camera").apply { mkdirs() }
        // those taken before an hour ago are made ready by now
        dir.listFiles()?.filter { it.lastModified() < System.currentTimeMillis() - 3_600_000 }?.forEach { it.delete() }
        val file = File(dir, "${UUID.randomUUID()}." + if (video) "mp4" else "jpg")
        return FileProvider.getUriForFile(context, "${context.packageName}.files", file)
    }
}

/// The row: the camera, for a photo and for a video, then his newest photos and videos. `done` closes the panel.
@Composable
fun RecentStrip(radio: Radio, done: () -> Unit) {
    val context = LocalContext.current
    var allowed by remember { mutableStateOf(BuildConfig.FLAVOR == "huawei" && Library.allowed(context)) }
    // where the camera writes what it takes, kept while the camera is open, through the app being recreated
    var taking by rememberSaveable { mutableStateOf<String?>(null) }
    val most = (Attaching.rules.recentAtOnce.toInt() * 3).coerceAtLeast(24)
    val recents by produceState(emptyList<Recent>(), allowed) { if (allowed) value = withContext(Dispatchers.IO) { Library.newest(context, most) } }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { allowed = Library.allowed(context) }
    fun took(ok: Boolean) {
        val uri = taking?.let(Uri::parse)
        taking = null
        if (ok && uri != null) { Attaching.add(radio, context, listOf(uri), photos = true); done() }
    }
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture(), ::took)
    val video = rememberLauncherForActivityResult(ActivityResultContracts.CaptureVideo(), ::took)
    var after by remember { mutableStateOf<(() -> Unit)?>(null) }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) after?.invoke() else radio.tell("Allow the camera for airband in Settings to take a photo.", NoteLevel.WARNING)
        after = null
    }
    // the app asks for the camera (it scans pairing codes), so the phone's camera app opens only once it is allowed
    fun open(isVideo: Boolean) {
        val go: () -> Unit = {
            val uri = Camera.file(context, isVideo)
            taking = uri.toString()
            runCatching { if (isVideo) video.launch(uri) else photo.launch(uri) }.onFailure { taking = null; radio.tell("This phone has no camera app to take it with.", NoteLevel.WARNING) }; Unit
        }
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) go()
        else { after = go; camera.launch(Manifest.permission.CAMERA) }
    }
    Row(
        Modifier.fillMaxWidth().height(92.dp).clip(RoundedCornerShape(16.dp)).horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (AttachKind.PHOTO in Attaching.rules.kinds) CameraCell(Icons.Outlined.PhotoCamera, "Take a photo") { open(false) }
        if (AttachKind.VIDEO in Attaching.rules.kinds) CameraCell(Icons.Outlined.Videocam, "Take a video") { open(true) }
        if (!allowed && BuildConfig.FLAVOR == "huawei") {
            Column(
                Modifier.width(184.dp).fillMaxHeight().background(Palette.raised).clickable { ask.launch(Library.asks) }.padding(horizontal = 12.dp),
                verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Icon(Icons.Outlined.PhotoLibrary, null, tint = Palette.soft, modifier = Modifier.size(22.dp))
                Text("Show your recent photos here", color = Palette.soft, fontSize = 13.sp, fontWeight = FontWeight.Medium, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 4.dp))
            }
        }
        recents.forEach { r ->
            Box(Modifier.size(92.dp).background(Palette.raised).clickable { Attaching.add(radio, context, listOf(r.uri), photos = true); done() }, contentAlignment = Alignment.Center) {
                val thumb by produceState<Bitmap?>(null, r.uri) { value = withContext(Dispatchers.IO) { Library.thumb(context, r) } }
                thumb?.let { Image(it.asImageBitmap(), if (r.video) "Video" else "Photo", Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
                // a video: how long it is
                r.seconds?.let { s ->
                    val whole = s.toInt().coerceAtLeast(0)
                    Text(
                        "%d:%02d".format(whole / 60, whole % 60), color = Color.White, fontSize = 11.sp, fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.align(Alignment.BottomEnd).padding(5.dp).background(Color.Black.copy(alpha = 0.5f), CircleShape).padding(horizontal = 5.dp, vertical = 2.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun CameraCell(icon: ImageVector, words: String, tap: () -> Unit) {
    Box(Modifier.size(92.dp).background(Palette.raised).clickable(onClick = tap), contentAlignment = Alignment.Center) {
        Icon(icon, words, tint = Palette.ink, modifier = Modifier.size(28.dp))
    }
}
