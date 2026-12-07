package dev.airband.app

// Scanning the code airband shows on his computer (Scanner.swift): the camera full screen, what to point it at
// above, and pasting the link instead below. The code is read on the phone, with ZXing: no Google service, so
// a Huawei phone reads it as well.

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.NotFoundException
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executors
import uniffi.airband_radio.NoteLevel
import uniffi.airband_radio.isJoinCode

@Composable
fun ScanSheet(radio: Radio, close: () -> Unit) {
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    var allowed by remember { mutableStateOf<Boolean?>(null) }
    var wrong by remember { mutableStateOf<String?>(null) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed = it }
    LaunchedEffect(Unit) {
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) allowed = true
        else ask.launch(Manifest.permission.CAMERA)
    }
    BackHandler(onBack = close)
    var read by remember { mutableStateOf(false) }
    fun scanned(text: String) {
        if (read) return
        read = true
        // a code to add a device: the adding is shown here, in place of the camera, until it is over
        if (isJoinCode(text)) { radio.desk.joinScan(text); radio.refresh(); return }
        radio.pair(text)?.let { radio.tell(it, NoteLevel.ERROR) }
        close()
    }
    if (radio.join != null) { JoinPage(radio, close = close); return }
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        when (allowed) {
            true -> Camera(::scanned)
            false -> Column(Modifier.align(Alignment.Center).padding(40.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(18.dp)) {
                Text("airband can’t use the camera. Allow it in Settings, or paste the link.", color = Color.White.copy(alpha = 0.8f), fontSize = 17.sp, textAlign = TextAlign.Center)
                Text("Open Settings", color = Color.White, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable {
                    context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
                })
            }
            null -> {}
        }
        Row(Modifier.systemBarsPadding().padding(horizontal = 16.dp, vertical = 10.dp).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text("Point at the code airband shows", color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.Medium,
                modifier = Modifier.clip(CircleShape).background(Color.Black.copy(alpha = 0.55f)).padding(horizontal = 14.dp, vertical = 9.dp))
            Spacer(Modifier.weight(1f))
            Box(Modifier.size(40.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.55f)).clickable(onClick = close), contentAlignment = Alignment.Center) {
                Icon(Icons.Filled.Close, "Close", tint = Color.White, modifier = Modifier.size(18.dp))
            }
        }
        // a link sent to the phone: pasted in place of the code
        Column(Modifier.align(Alignment.BottomCenter).systemBarsPadding().padding(horizontal = 24.dp, vertical = 16.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            wrong?.let { Text(it, color = Color(0xFFFF453A), fontSize = 13.sp, textAlign = TextAlign.Center) }
            Box(
                Modifier.heightIn(min = 44.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.55f)).clickable {
                    wrong = radio.pair(clipboard.getText()?.text ?: "")
                    if (wrong == null) close()
                }.padding(horizontal = 16.dp),
                contentAlignment = Alignment.Center,
            ) { Text(Words.pasteLink, color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.Medium) }
        }
    }
}

/// The back camera, full screen, reading every frame for a QR code until one is read.
@Composable
private fun Camera(found: (String) -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val worker = remember { Executors.newSingleThreadExecutor() }
    val main = remember { ContextCompat.getMainExecutor(context) }
    DisposableEffect(Unit) { onDispose { worker.shutdown() } }
    AndroidView(
        factory = { c ->
            val view = PreviewView(c).apply { scaleType = PreviewView.ScaleType.FILL_CENTER }
            val future = ProcessCameraProvider.getInstance(c)
            future.addListener({
                val provider = future.get()
                val preview = Preview.Builder().build().also { it.surfaceProvider = view.surfaceProvider }
                val reader = MultiFormatReader().apply { setHints(mapOf(DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE), DecodeHintType.TRY_HARDER to true)) }
                val analysis = ImageAnalysis.Builder().setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build()
                analysis.setAnalyzer(worker) { image -> read(reader, image)?.let { text -> main.execute { found(text) } } }
                runCatching {
                    provider.unbindAll()
                    provider.bindToLifecycle(owner, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
                }.onFailure { Log.line("camera: ${it.javaClass.simpleName}") }
            }, main)
            view
        },
        modifier = Modifier.fillMaxSize(),
        onRelease = { runCatching { ProcessCameraProvider.getInstance(it.context).get().unbindAll() } },
    )
}

/// A QR code's text in one camera frame, if it holds one. The frame's brightness alone is enough to read it.
private fun read(reader: MultiFormatReader, image: ImageProxy): String? = try {
    val plane = image.planes[0]
    val buffer = plane.buffer
    val bytes = ByteArray(buffer.remaining()).also { buffer.get(it) }
    val source = PlanarYUVLuminanceSource(bytes, plane.rowStride, image.height, 0, 0, image.width, image.height, false)
    reader.decodeWithState(BinaryBitmap(HybridBinarizer(source))).text
} catch (_: NotFoundException) {
    null
} catch (e: Exception) {
    Log.line("scan: ${e.javaClass.simpleName}")
    null
} finally {
    reader.reset()
    image.close()
}
