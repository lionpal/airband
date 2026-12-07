package dev.airband.app

// What the lines of the chat offer beyond a tap (Messages.swift, NoWayIn.swift, AgentMenu.swift's feet, FeedView's
// default computer): a long press's menu, the recording of something he said to play, the line where he types that
// says an agent cannot be sent messages, the foot that brings back an agent he hid or put away, and the question of
// which computer is his default.

import android.media.MediaPlayer
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.outlined.Redo
import androidx.compose.material.icons.filled.FormatClear
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Share
import androidx.compose.material.icons.outlined.Unarchive
import androidx.compose.material.icons.outlined.Visibility
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.airband_radio.ChatMessage
import uniffi.airband_radio.DeskMember
import uniffi.airband_radio.DeskNoWayIn
import uniffi.airband_radio.DeskTakeOver
import uniffi.airband_radio.DeskView
import uniffi.airband_radio.LineMark
import uniffi.airband_radio.MicState
import uniffi.airband_radio.NoteLevel
import uniffi.airband_radio.markWords

private val Red = Color(0xFFFF453A)

/// What the screens ask of each other about the lines, kept here so no screen holds it for another.
object Lines {
    /// He asked for his accounts on one computer, by its id ("" when he has only one), from a line whose failure is
    /// the account's: the app opens Settings on them.
    var accountsAsked by mutableStateOf<String?>(null)
}

/// A press held on this, as the iPhone's context menu opens: `hold` is called once the press has lasted, and the
/// finger lifting after it taps nothing under it. Seen before what is inside it, so a tappable line still holds.
fun Modifier.held(hold: () -> Unit): Modifier = pointerInput(Unit) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        // lifted, or moved away (a scroll, not a press), before the press has lasted
        var over = false
        withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
            while (!over) {
                val e = awaitPointerEvent(PointerEventPass.Initial)
                over = e.changes.all { !it.pressed } || e.changes.any { (it.position - down.position).getDistance() > viewConfiguration.touchSlop }
            }
        }
        if (!over) {
            hold()
            while (true) {
                val e = awaitPointerEvent(PointerEventPass.Initial)
                e.changes.forEach { it.consume() }
                if (e.changes.all { !it.pressed }) break
            }
        }
    }
}

/// The mark a line carries for each thing true of it, beside who said it (LineMenu.symbol).
fun markIcon(mark: LineMark): ImageVector = when (mark) {
    is LineMark.Unjudged -> Icons.Filled.FormatClear
    is LineMark.NotRead -> Icons.AutoMirrored.Filled.VolumeOff
}

/// The marks of a line, each small and dim, with what it means said for who cannot see it.
@Composable
fun LineMarks(m: ChatMessage) {
    m.marks.forEach { Icon(markIcon(it), markWords(it), tint = Palette.dim, modifier = Modifier.size(12.dp)) }
}

/// One row of a held line's menu.
@Composable
private fun HeldItem(label: String, icon: ImageVector, colour: Color = Palette.ink, opens: Boolean? = null, tap: () -> Unit) {
    DropdownMenuItem(
        { Text(label, color = colour, fontSize = 16.sp) }, tap,
        leadingIcon = { Icon(icon, null, tint = colour, modifier = Modifier.size(20.dp)) },
        trailingIcon = opens?.let { open -> { Icon(if (open) Icons.Filled.KeyboardArrowDown else Icons.Filled.KeyboardArrowRight, null, tint = Palette.soft, modifier = Modifier.size(20.dp)) } },
    )
}

/// Delete a line from his chat on this phone: his computers keep it (`Desk.deleteLine`).
private fun deleteLine(radio: Radio, m: ChatMessage) {
    if (radio.view?.composer?.picked == m.id) radio.desk.pick(null)
    radio.desk.deleteLine(m.id)
    radio.refresh()
}

/// What a long press on something an agent said offers: its words to copy and, for one that was not read aloud
/// while he was listening, why, above them; then Delete.
@Composable
fun LineMenu(radio: Radio, m: ChatMessage, open: Boolean, close: () -> Unit) {
    val clipboard = LocalClipboardManager.current
    DropdownMenu(open, close, containerColor = Palette.card, shape = RoundedCornerShape(18.dp)) {
        if (m.marks.isNotEmpty()) {
            Text(m.marks.joinToString(" ") { markWords(it) }, color = Palette.quiet, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp).width(240.dp))
            HorizontalDivider(color = Palette.raised)
        }
        HeldItem("Copy", Icons.Outlined.ContentCopy) { close(); clipboard.setText(AnnotatedString(radio.whole(m))) }
        HeldItem("Delete", Icons.Outlined.Delete, Red) { close(); deleteLine(radio, m) }
    }
}

/// What a long press on something he said offers: copy it, send the same words to someone else, or delete it.
@Composable
fun MineMenu(radio: Radio, m: ChatMessage, open: Boolean, close: () -> Unit) {
    val clipboard = LocalClipboardManager.current
    var others by remember { mutableStateOf(false) }
    val shut = { others = false; close() }
    DropdownMenu(open, shut, containerColor = Palette.card, shape = RoundedCornerShape(18.dp)) {
        HeldItem("Copy", Icons.Outlined.ContentCopy) { shut(); clipboard.setText(AnnotatedString(radio.whole(m))) }
        HeldItem("Send to someone else", Icons.AutoMirrored.Outlined.Redo, opens = others) { others = !others }
        if (others) {
            radio.view?.rooms?.flatMap { it.members }?.forEach { agent ->
                DropdownMenuItem({ Text(agent.callsign, color = Palette.ink, fontSize = 16.sp, modifier = Modifier.padding(start = 30.dp)) }, {
                    shut()
                    radio.call("It was not sent.") { radio.desk.resend(m.id, agent.id) }
                })
            }
            HorizontalDivider(color = Palette.raised)
        }
        HeldItem("Delete", Icons.Outlined.Delete, Red) { shut(); deleteLine(radio, m) }
    }
}

/// The line its row shows while a take-over he asked for is under way, or why it failed.
val DeskMember.takingOverLine: String?
    get() = when (val t = takingOver) {
        is DeskTakeOver.Taking -> "Taking over…"
        is DeskTakeOver.Failed -> t.why
        null -> null
    }

/// A take-over he asked for is under way: it is not asked for again meanwhile.
val DeskMember.beingTakenOver: Boolean get() = takingOver is DeskTakeOver.Taking

/// The recordings of what he said, played one at a time through the phone's player (RadioModel+Takes.swift).
object TakePlayer {
    /// The recording playing now, by its id.
    var playing by mutableStateOf<String?>(null)
        private set
    private var player: MediaPlayer? = null

    /// Play a recording; tapped again, stop it. Never while the microphone is open.
    fun play(radio: Radio, id: String) {
        if (playing == id) { stop(); return }
        stop()
        if (radio.view?.mic?.let { it != MicState.SHUT } == true) {
            radio.tell("Close the microphone to play your recording.", NoteLevel.WARNING)
            return
        }
        playing = id
        var sound: ByteArray? = null
        radio.work({ sound = radio.desk.takeSound(id) }) { wrong ->
            if (playing != id) return@work
            val data = sound
            if (data == null) { playing = null; radio.tell(wrong ?: UNPLAYABLE, NoteLevel.ERROR); return@work }
            try {
                val file = File(AirbandApp.instance.cacheDir, "take.wav").apply { writeBytes(data) }
                player = MediaPlayer().apply {
                    setDataSource(file.path)
                    setOnCompletionListener { if (player === it) { it.release(); player = null; playing = null } }
                    prepare()
                    start()
                }
            } catch (e: Exception) {
                Log.line("a recording did not play: ${e.javaClass.simpleName}")
                player?.release(); player = null; playing = null
                radio.tell(UNPLAYABLE, NoteLevel.ERROR)
            }
        }
    }

    fun stop() {
        player?.let { runCatching { it.stop() }; it.release() }
        player = null
        playing = null
    }

    /// The recording is let go: it stops if it was playing.
    fun stopIf(id: String) { if (playing == id) stop() }

    private const val UNPLAYABLE = "That recording could not be played."
}

/// Play the recording of something he said; tapped again, stop.
@Composable
fun PlayTake(radio: Radio, id: String) {
    val on = TakePlayer.playing == id
    Box(Modifier.size(32.dp).clip(RoundedCornerShape(8.dp)).clickable { TakePlayer.play(radio, id) }, contentAlignment = Alignment.Center) {
        Icon(if (on) Icons.Filled.Stop else Icons.Filled.PlayArrow, if (on) "Stop" else "Play", tint = Palette.ink, modifier = Modifier.size(18.dp))
    }
}

/// A picture he sent with something not delivered: small, from the phone's own copy.
@Composable
fun UnsentPicture(path: String?) {
    val image by produceState<android.graphics.Bitmap?>(null, path) { value = path?.let { withContext(Dispatchers.IO) { PictureLoader.image(it, 192) } } }
    Box(Modifier.size(64.dp).clip(RoundedCornerShape(12.dp)).background(Palette.raised)) {
        image?.let { androidx.compose.foundation.Image(it.asImageBitmap(), null, Modifier.size(64.dp), contentScale = ContentScale.Crop) }
    }
}

/// Said where he types, before he does: the agent he is looking at cannot be sent messages, and the way to make it
/// one that can. What he sends it anyway is kept in the chat as not delivered.
@Composable
fun NoWayIn(radio: Radio, shut: DeskNoWayIn) {
    var taking by remember { mutableStateOf<DeskMember?>(null) }
    val agent = radio.member(shut.agent)?.first
    Row(
        Modifier.padding(horizontal = 8.dp).fillMaxWidth().frosted(RoundedCornerShape(12.dp)).padding(horizontal = 12.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // while it is being taken over, that is what it says, and then why not if it was not
        Text(agent?.takingOverLine ?: shut.line, color = Palette.soft, fontSize = 13.sp, modifier = Modifier.weight(1f))
        if (shut.takeOver && agent != null && !agent.beingTakenOver) {
            Text("Take over", color = Palette.ink, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { taking = agent }.padding(vertical = 4.dp))
        }
    }
    taking?.let { TakeOverAsk(radio, it) { taking = null } }
}

/// Where the box he types in would be: in the chat of an agent he hid, the way to follow it again; of one he put
/// away, the way to bring it back; otherwise the bar itself.
@Composable
fun Foot(radio: Radio, view: DeskView, bar: @Composable () -> Unit) {
    val menu = view.agentMenu
    when {
        menu != null && menu.hidden -> FootButton("Show", Icons.Outlined.Visibility) { radio.call("It was not shown.") { radio.desk.hideAgent(menu.agent, false) } }
        menu != null && menu.archived -> FootButton("Unarchive", Icons.Outlined.Unarchive) { radio.call("It was not brought back.") { radio.desk.archiveAgent(menu.agent, false) } }
        else -> bar()
    }
}

@Composable
private fun FootButton(label: String, icon: ImageVector, tap: () -> Unit) {
    Box(Modifier.fillMaxWidth().padding(vertical = 12.dp), contentAlignment = Alignment.Center) {
        Row(
            Modifier.heightIn(min = 48.dp).clip(RoundedCornerShape(15.dp)).background(Palette.ink).clickable(onClick = tap).padding(horizontal = 22.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(icon, null, tint = Palette.ground, modifier = Modifier.size(20.dp))
            Text(label, color = Palette.ground, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
        }
    }
}

/// Several computers and no default one chosen: he is asked once, before anything can be sent. Each is named as
/// the core names it to him.
@Composable
fun ChooseMain(radio: Radio) {
    val view = radio.view ?: return
    if (!view.chooseMain || view.stations.isEmpty()) return
    AlertDialog(
        {}, {},
        title = { Text("Default computer") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("New agents start here.", color = Palette.soft, fontSize = 14.sp, modifier = Modifier.padding(bottom = 8.dp))
                view.stations.forEach { c ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp)).background(Palette.raised)
                            .clickable { radio.desk.setMainComputer(c.id); radio.refresh() }.padding(horizontal = 14.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        PictureIcon(c.picture, 22.dp, Palette.ink)
                        Text(c.name, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.Medium)
                    }
                }
            }
        },
        containerColor = Palette.card,
    )
}

/// A Markdown file he opened from an agent's line, drawn as the chat draws an agent's words, with its name above,
/// a way to share it, and Done.
@Composable
fun MarkdownFile(path: String, name: String, close: () -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val text by produceState<String?>(null, path) { value = withContext(Dispatchers.IO) { runCatching { File(path).readText() }.getOrNull() ?: "This file could not be read." } }
    androidx.compose.ui.window.Dialog(close, androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Column(Modifier.fillMaxSize().background(Palette.ground).systemBarsPadding()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Done", color = Palette.soft, fontSize = 17.sp, modifier = Modifier.clickable(onClick = close).padding(12.dp))
                Text(name, color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.MiddleEllipsis, textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.weight(1f))
                Box(Modifier.size(44.dp).clip(RoundedCornerShape(10.dp)).clickable {
                    val uri = androidx.core.content.FileProvider.getUriForFile(context, "${context.packageName}.files", File(path))
                    val send = android.content.Intent(android.content.Intent.ACTION_SEND).setType("text/markdown").putExtra(android.content.Intent.EXTRA_STREAM, uri).addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    runCatching { context.startActivity(android.content.Intent.createChooser(send, null)) }
                }, contentAlignment = Alignment.Center) { Icon(Icons.Outlined.Share, "Share", tint = Palette.ink, modifier = Modifier.size(22.dp)) }
            }
            androidx.compose.foundation.text.selection.SelectionContainer(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                Box(Modifier.fillMaxWidth().padding(18.dp)) { text?.let { Prose(it, 16.sp, Palette.ink) } }
            }
        }
    }
}
