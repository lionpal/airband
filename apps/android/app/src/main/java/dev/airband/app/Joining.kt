package dev.airband.app

// A new client added from one he already has (Joining.swift, docs/pairing-from-phone.md): the code one device
// shows, the question the other asks, and the computers taking it. Every word and every rule is the core's
// (`JoinView`): these screens draw what it says, its stage choosing only the layout, and check that the owner is
// here before a yes the core says needs it.

import android.app.Activity
import android.app.KeyguardManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.RadioButtonUnchecked
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.floor
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.DesktopWindows
import androidx.compose.material.icons.outlined.LaptopMac
import androidx.compose.material.icons.outlined.PhoneAndroid
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.TextButton
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.text.style.TextOverflow
import uniffi.airband_radio.ClientRow
import uniffi.airband_radio.ClientsView
import uniffi.airband_radio.Disconnect
import uniffi.airband_core.Role
import uniffi.airband_radio.JoinQr
import uniffi.airband_radio.JoinStage
import uniffi.airband_radio.JoinView

/// The code to scan, drawn from the core's squares: black on white, with a quiet margin of four squares, each square
/// on whole pixels so a camera reads its edges. As large as it is given room for.
@Composable
fun JoinQR(qr: JoinQr, modifier: Modifier = Modifier) {
    Canvas(modifier.aspectRatio(1f).clip(RoundedCornerShape(12.dp))) {
        val count = qr.size.toInt()
        val side = minOf(size.width, size.height)
        // whole pixels to a square; what is left over is margin
        val cell = maxOf(1f, floor(side / (count + 8)))
        val drawn = cell * count
        val x0 = floor((size.width - drawn) / 2)
        val y0 = floor((size.height - drawn) / 2)
        drawRect(Color.White)
        for (row in 0 until count) for (column in 0 until count) {
            if (qr.dots[row * count + column]) drawRect(Color.Black, Offset(x0 + column * cell, y0 + row * cell), Size(cell, cell))
        }
    }
}

/// The phone's own unlock, before something the core says needs the owner: `check(then)` runs `then` only once he
/// passed it. Cancelled, failed, or with no way to unlock set up: no.
@Composable
fun rememberOwnerCheck(reason: String): (() -> Unit) -> Unit {
    val context = LocalContext.current
    var after by remember { mutableStateOf<(() -> Unit)?>(null) }
    val unlock = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        val then = after
        after = null
        if (result.resultCode == Activity.RESULT_OK) then?.invoke()
    }
    return { then ->
        val keyguard = context.getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager
        @Suppress("DEPRECATION")
        val ask = if (keyguard.isDeviceSecure) keyguard.createConfirmDeviceCredentialIntent(null, reason) else null
        if (ask != null) { after = then; unlock.launch(ask) }
    }
}

/// An adding as the core says it stands: its words, the code to scan or to compare, his computers as they take it,
/// and the core's buttons. `close` is called once it has been cancelled or closed here.
@Composable
fun JoinPanel(radio: Radio, view: JoinView, cancelWhileShowing: Boolean = true, close: () -> Unit) {
    val context = LocalContext.current
    var copied by remember { mutableStateOf(false) }
    val owner = rememberOwnerCheck(Words.join.ownerAdd)
    fun say() {
        val yes = { radio.desk.joinYes(); radio.refresh() }
        if (view.owner) owner(yes) else yes()
    }
    fun cancel() { radio.desk.joinCancel(); radio.refresh(); close() }
    Column(verticalArrangement = Arrangement.spacedBy(18.dp)) {
        Text(view.title, color = Palette.ink, fontSize = 30.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.6).sp, lineHeight = 36.sp)
        if (view.body.isNotEmpty()) Text(view.body, color = Palette.soft, fontSize = 16.sp)
        view.qr?.let { qr -> Box(Modifier.fillMaxWidth().padding(vertical = 6.dp), contentAlignment = Alignment.Center) { JoinQR(qr, Modifier.widthIn(max = 340.dp).fillMaxWidth()) } }
        val link = view.link
        val copy = view.copy
        if (link != null && copy != null) Row(
            Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).background(Palette.raised).clickable {
                (context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(ClipData.newPlainText("airband", link))
                copied = true
            },
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
        ) {
            Icon(if (copied) Icons.Filled.Check else Icons.Outlined.ContentCopy, null, tint = Palette.ink, modifier = Modifier.size(16.dp))
            Text(if (copied) Words.join.copied else copy, color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
        }
        view.code?.let { code ->
            Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Palette.card).border(1.dp, Palette.raised, RoundedCornerShape(16.dp)).padding(vertical = 16.dp), contentAlignment = Alignment.Center) {
                Text(code, color = Palette.ink, fontSize = 44.sp, fontWeight = FontWeight.SemiBold, fontFamily = FontFamily.Monospace)
            }
        }
        if (view.stage == JoinStage.WORKING && view.computers.isEmpty()) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            CircularProgressIndicator(color = Palette.soft, strokeWidth = 2.dp, modifier = Modifier.size(18.dp))
            Text(Words.join.asking, color = Palette.soft, fontSize = 15.sp)
        }
        if (view.computers.isNotEmpty()) Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Palette.card).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            view.computers.forEach { c ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Icon(if (c.added) Icons.Filled.CheckCircle else Icons.Outlined.RadioButtonUnchecked, null, tint = if (c.added) Palette.signal else Palette.quiet, modifier = Modifier.size(20.dp))
                    Text(c.name, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                    Spacer(Modifier.weight(1f))
                    Text(c.state, color = Palette.quiet, fontSize = 14.sp)
                }
            }
        }
        // the buttons, as the first run's: the main one, and the other under it as its Back
        val over = view.stage == JoinStage.DONE || view.stage == JoinStage.FAILED
        val yes = view.yes
        when {
            yes != null -> { JoinBig(yes, ::say); JoinSmall(view.no, ::cancel) }
            over -> JoinBig(view.no, ::cancel)
            cancelWhileShowing || view.stage != JoinStage.SHOWING -> JoinSmall(view.no, ::cancel)
        }
    }
}

@Composable
private fun JoinBig(words: String, tap: () -> Unit) = Box(
    Modifier.padding(top = 8.dp).fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(18.dp)).background(Palette.ink).clickable(onClick = tap),
    contentAlignment = Alignment.Center,
) { Text(words, color = Palette.ground, fontSize = 18.sp, fontWeight = FontWeight.SemiBold) }

@Composable
private fun JoinSmall(words: String, tap: () -> Unit) = Box(Modifier.fillMaxWidth().heightIn(min = 30.dp).clickable(onClick = tap), contentAlignment = Alignment.Center) {
    Text(words, color = Palette.quiet, fontSize = 15.sp, fontWeight = FontWeight.Medium)
}

/// An adding drawn as a page of its own, at the first run's sizes, with the core's view as it stands now.
@Composable
fun JoinPage(radio: Radio, hold: Boolean = true, close: () -> Unit) {
    if (hold) DisposableEffect(Unit) { radio.joinHeld++; onDispose { radio.joinHeld-- } }
    val view = radio.join ?: return
    BackHandler { radio.desk.joinCancel(); radio.refresh(); close() }
    Column(Modifier.fillMaxSize().background(Palette.ground).systemBarsPadding().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp).padding(top = 24.dp, bottom = 16.dp)) {
        JoinPanel(radio, view, close = close)
    }
}

/// A code shown here, as the new device (`JOINER`) or as the one inviting it (`INVITER`): asked of the core when
/// this appears, and cancelled when it goes. What it shows after is the adding's. `close`: Cancel or Done, for the
/// screen it is on; nothing, and a new code is shown in place of one that ended.
@Composable
fun JoinShow(radio: Radio, role: Role, close: (() -> Unit)?) {
    fun start() { radio.desk.joinShow(role); radio.refresh() }
    DisposableEffect(Unit) {
        radio.joinHeld++
        // one shown already (by a development switch, for a screenshot) is drawn as it is
        if (radio.join == null) start()
        onDispose { radio.joinHeld--; radio.desk.joinCancel(); radio.refresh() }
    }
    val view = radio.join
    if (view == null) Box(Modifier.fillMaxWidth().heightIn(min = 320.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = Palette.soft, strokeWidth = 2.dp, modifier = Modifier.size(24.dp)) }
    else JoinPanel(radio, view, cancelWhileShowing = close != null) { if (close != null) close() else start() }
}

/// Settings, Clients: every client paired with his computers, this one first, each with Disconnect but this one.
/// Asked of each computer as the page opens, off the main thread.
@Composable
fun ClientsPage(radio: Radio, inline: Boolean = false) {
    var list by remember { mutableStateOf<ClientsView?>(null) }
    var loading by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf<ClientRow?>(null) }
    var busy by remember { mutableStateOf<String?>(null) }
    var said by remember { mutableStateOf<String?>(null) }
    val owner = rememberOwnerCheck(Words.join.ownerDisconnect)
    fun load() {
        loading = true
        Thread { val got = radio.desk.clients(); radio.post { list = got; loading = false } }.start()
    }
    fun disconnect(row: ClientRow, d: Disconnect) {
        val go = {
            busy = row.id
            Thread {
                val words = radio.desk.disconnectClient(row.id)
                val now = radio.desk.clients()
                radio.post { said = words; list = now; busy = null }
            }.start()
        }
        if (d.owner) owner(go) else go()
    }
    LaunchedEffect(Unit) { if (list == null) load() }
    // inline: inside the list of Settings, which scrolls it
    Column((if (inline) Modifier.fillMaxWidth() else Modifier.fillMaxSize().verticalScroll(rememberScrollState())).padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Spacer(Modifier.weight(1f))
            if (loading) CircularProgressIndicator(color = Palette.soft, strokeWidth = 2.dp, modifier = Modifier.size(20.dp))
            else Icon(Icons.Filled.Refresh, "Check again", tint = Palette.signal, modifier = Modifier.size(24.dp).clickable { load() })
        }
        list?.let { l ->
            if (l.rows.isEmpty()) Text(l.empty, color = Palette.quiet, fontSize = 15.sp, modifier = Modifier.padding(horizontal = 6.dp))
            l.rows.forEach { r ->
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(Palette.card)
                        .border(1.dp, if (r.you) Palette.signal.copy(alpha = 0.45f) else Color.Transparent, RoundedCornerShape(20.dp)).padding(16.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    Icon(clientIcon(r.icon), null, tint = Palette.soft, modifier = Modifier.size(26.dp))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Text(r.name, color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                        Text(listOf(r.kind, r.computers).filter { it.isNotEmpty() }.joinToString(" \u00B7 "), color = Palette.quiet, fontSize = 13.sp)
                        if (r.seen.isNotEmpty()) Text(r.seen, color = Palette.quiet, fontSize = 13.sp)
                    }
                    val d = r.disconnect
                    if (busy == r.id) CircularProgressIndicator(color = Palette.soft, strokeWidth = 2.dp, modifier = Modifier.size(20.dp))
                    else if (d != null) Text(d.button, color = Color(0xFFFF453A), fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.clickable(enabled = busy == null) { asking = r })
                }
            }
            l.note?.let { Text(it, color = Palette.quiet, fontSize = 14.sp, modifier = Modifier.padding(horizontal = 6.dp)) }
        }
        said?.let { Text(it, color = Palette.soft, fontSize = 15.sp, modifier = Modifier.padding(horizontal = 6.dp)) }
    }
    asking?.let { row ->
        val d = row.disconnect ?: return@let
        AlertDialog(
            onDismissRequest = { asking = null },
            title = { Text(d.title) },
            text = { Text(d.message) },
            confirmButton = { TextButton({ asking = null; disconnect(row, d) }) { Text(d.confirm, color = Color(0xFFFF453A)) } },
            dismissButton = { TextButton({ asking = null }) { Text("Cancel") } },
        )
    }
}

/// The picture for the core's `icon`.
private fun clientIcon(icon: String) = when (icon) {
    "phone" -> Icons.Outlined.PhoneAndroid
    "mac" -> Icons.Outlined.LaptopMac
    "pc" -> Icons.Outlined.Computer
    else -> Icons.Outlined.DesktopWindows
}
