package dev.airband.app

// One message in the chat, each kind drawn its own way, as Messages.swift and Answers.swift draw them: a report,
// a question, something he said, and something of his that has not gone yet.

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.CloseFullscreen
import androidx.compose.material.icons.filled.OpenInFull
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.outlined.Circle
import androidx.compose.material.icons.filled.Done
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.text.DateFormat
import java.util.Date
import uniffi.airband_radio.AnswerButton
import uniffi.airband_radio.ChatMessage
import uniffi.airband_radio.ChatWho
import uniffi.airband_radio.DeskAsk
import uniffi.airband_radio.DeskMember
import uniffi.airband_radio.DeskOutgoing
import uniffi.airband_radio.DeskTake
import uniffi.airband_radio.DeskWhole
import uniffi.airband_radio.Fold
import uniffi.airband_radio.LineMark
import uniffi.airband_radio.Stage
import uniffi.airband_radio.Tapped
import uniffi.airband_radio.answerButtons

/// A message between agents on two of his computers: their whole conversation, in a sheet (Conversation.kt).
private fun openThread(radio: Radio, m: ChatMessage) {
    val peer = m.peer ?: return
    radio.desk.openThread(peer.thread)
    radio.refresh()
}

/// Who said a message, as the small line above it, with its marks. A tap shows only that agent; between agents,
/// each name opens that agent's own chat, and the arrow the conversation.
@Composable
private fun Speaker(radio: Radio, m: ChatMessage) {
    val reader = m.reader
    if (m.peer != null && reader != null) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            End(radio, m, m.writer)
            Box(Modifier.size(24.dp).clip(CircleShape).clickable { openThread(radio, m) }, contentAlignment = Alignment.Center) {
                Icon(Icons.AutoMirrored.Filled.ArrowForward, "See the whole conversation", tint = Palette.dim, modifier = Modifier.size(12.dp))
            }
            End(radio, m, reader)
            LineMarks(m)
        }
    } else {
        Row(
            Modifier.clickable { if (m.peer != null) openThread(radio, m) else radio.look(agent = m.agent) },
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            LineHead(m)
            LineMarks(m)
        }
    }
}

/// One end of a message between agents: its agent's chat, or the conversation when the agent is not known here.
@Composable
private fun End(radio: Radio, m: ChatMessage, who: ChatWho) {
    Box(Modifier.clickable { val a = who.agent; if (a != null && radio.member(a) != null) radio.look(agent = a) else openThread(radio, m) }) {
        Who(who, 13.sp, FontWeight.SemiBold, Palette.quiet, 20.dp)
    }
}

/// Something an agent reported: who, its line, and a button to see everything it wrote. A tap picks it as the
/// message he is answering; held, it offers its words to copy, and Delete.
@Composable
fun Report(radio: Radio, m: ChatMessage) {
    val picked = radio.view?.composer?.picked == m.id
    val chosen = radio.chosenWhole[m.id]
    // a request for leave that is over is worth a glance, however long its command, even when he reads everything
    val whole = chosen ?: (if (m.permission) false else m.starts == Fold.OPEN || radio.showWhole)
    val unshortened = m.marks.any { it is LineMark.Unjudged } && (m.long || m.text.length > 280)
    val cut = (unshortened || (m.long && m.permission)) && !whole
    var menu by remember { mutableStateOf(false) }
    // opened, all of what it wrote is fetched, as the line comes on screen when he reads everything
    LaunchedEffect(m.id, whole) { if (whole) radio.loadFull(m) }
    val tap = { if (m.peer != null) openThread(radio, m) else radio.pick(if (picked) null else m.id) }
    Box {
    Column(
        Modifier.fillMaxWidth()
            .held { menu = true }
            .then(if (picked) Modifier.background(Palette.card, RoundedCornerShape(16.dp)) else Modifier)
            .padding(horizontal = 6.dp, vertical = if (picked) 8.dp else 0.dp),
        verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Speaker(radio, m)
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            val call = m.call
            // a call it asked leave to make, answered: the call itself, never its input as JSON
            if (call != null) Box(Modifier.weight(1f, fill = false).clickable(onClick = tap)) { CallCard(m, call) }
            // opened whole, it is drawn as it was meant; the short version is its words as they stand
            else if (whole) Prose(radio.whole(m), 17.sp, Palette.ink, Modifier.weight(1f, fill = false).clickable(onClick = tap))
            else Text(
                prose(m.text, 17.sp),
                color = Palette.soft,
                fontSize = 17.sp, lineHeight = 22.sp,
                maxLines = if (cut) 5 else Int.MAX_VALUE, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false).clickable(onClick = tap),
            )
            if (m.long || unshortened) {
                Box(
                    Modifier.size(30.dp).background(Palette.field, CircleShape).clickable { radio.chosenWhole[m.id] = !whole },
                    contentAlignment = Alignment.Center,
                ) {
                    // while all of it is on its way, the button says so in its own place; else the same mark as a
                    // question's way to see more: arrows out to open it whole, in to close it
                    if (whole && radio.view?.whole?.get(m.id) is DeskWhole.Loading) CircularProgressIndicator(Modifier.size(14.dp), color = Palette.quiet, strokeWidth = 2.dp)
                    else Icon(if (whole) Icons.Filled.CloseFullscreen else Icons.Filled.OpenInFull, if (whole) "Show the short version" else "Show everything it wrote", tint = Palette.quiet, modifier = Modifier.size(15.dp))
                }
            }
        }
        (radio.view?.whole?.get(m.id) as? DeskWhole.Failed)?.takeIf { whole }?.let { failed ->
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Couldn’t load the full reply. ${failed.why}", color = Palette.ask, fontSize = 13.sp)
                Text("Try again", color = Palette.ink, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { radio.loadFull(m) })
            }
        }
        if (m.pictures.isNotEmpty()) Box(Modifier.padding(top = 3.dp)) { PictureStrip(radio, m, 150.dp) }
        if (m.files.isNotEmpty()) Box(Modifier.padding(top = 3.dp)) { AgentFiles(radio, m) }
        if (m.links.isNotEmpty()) Box(Modifier.padding(top = 3.dp)) { LinkRow(m) }
        // files that went between agents, and the way to his accounts from a failure that is the account's
        remember(m, radio.view) { m.transfer(radio) }?.let { TransferLine(it) }
        AccountLink(m)
    }
    LineMenu(radio, m, menu) { menu = false }
    }
}

/// A question. While it is open it has an amber edge and its answers as buttons; once answered it folds down to
/// the question alone. A tap on the sentence picks it: what he says or types next is its answer. The button in the
/// corner opens everything behind the question.
@Composable
fun Question(radio: Radio, m: ChatMessage) {
    val picked = radio.view?.composer?.picked == m.id
    var showContext by remember { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    if (showContext) androidx.compose.ui.window.Dialog({ showContext = false }, androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        ContextPage(radio, m) { showContext = false }
    }
    // a request for leave whose command is taller than the cap is drawn cut to it until he opens it
    var tall by remember(m.id) { mutableStateOf(false) }
    var opened by remember(m.id) { mutableStateOf(false) }
    val call = m.call
    val capped = m.permission && m.open && tall && !opened && call == null
    // a request for leave, or any long question, already answered is worth a glance: three lines, and a tap shows it all
    val settled = m.starts == Fold.FOLDED && (m.permission || tall)
    val long = with(LocalDensity.current) { 240.dp.toPx() }
    val size = if (m.open) 18.sp else 16.sp
    val shape = RoundedCornerShape(24.dp)
    val tap = {
        // a long command opens and closes under his finger; Allow and Deny are buttons of their own below
        if (m.permission && m.open && tall && call == null) opened = !opened
        else if (m.open) radio.pick(if (picked) null else m.id) else showContext = true
    }
    Box(
        Modifier.fillMaxWidth()
            .held { menu = true }
            .background(Palette.card, shape)
            .then(
                if (picked) Modifier.border(2.dp, Palette.ink, shape)
                else if (m.open) Modifier.border(1.dp, Palette.ask.copy(alpha = 0.45f), shape) else Modifier,
            ),
    ) {
        Column(
            Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = if (m.open) 14.dp else 12.dp),
            verticalArrangement = Arrangement.spacedBy(if (m.open) 12.dp else 6.dp),
        ) {
            Speaker(radio, m)
            if (call != null) Box(Modifier.clickable(onClick = tap)) {
                // a call it asks leave to make: the call itself, never its input as JSON
                CallCard(m, call, size, if (m.open) FontWeight.SemiBold else FontWeight.Normal, if (m.open) Palette.ink else Palette.soft, if (m.open) 72.dp else 0.dp)
            } else Box(Modifier.fillMaxWidth().then(if (capped) Modifier.heightIn(max = 200.dp).clipToBounds() else Modifier).clickable(onClick = tap)) {
                Text(
                    prose(m.text, size),
                    color = if (m.open) Palette.ink else Palette.soft,
                    fontSize = size, lineHeight = (size.value + 6).sp,
                    fontWeight = if (m.open) FontWeight.SemiBold else FontWeight.Normal,
                    maxLines = if (settled) 3 else Int.MAX_VALUE, overflow = TextOverflow.Ellipsis,
                    // once answered it is measured folded, and so looks short: it stays long once seen so
                    onTextLayout = { val now = it.multiParagraph.height > long; if (now || m.open) tall = now },
                    modifier = Modifier.fillMaxWidth().padding(end = if (m.open) 72.dp else 0.dp),
                )
                // cut: it fades out at the foot, with the way to see the rest, so nothing is hidden unsaid
                if (capped) Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(56.dp).background(Brush.verticalGradient(listOf(Palette.card.copy(alpha = 0f), Palette.card))))
            }
            if (m.permission && m.open && tall && call == null) ShowAll(opened) { opened = !opened }
            if (m.pictures.isNotEmpty()) PictureStrip(radio, m, if (m.open) 150.dp else 96.dp)
            if (m.files.isNotEmpty()) AgentFiles(radio, m)
            if (m.links.isNotEmpty()) LinkRow(m)
            // a request to send secret files: what it would send, from whom, to whom and why, above Allow and Deny
            if (m.open) remember(m, radio.view) { m.secretSend(radio) }?.let { SecretSendCard(it) }
            AccountLink(m)
            if (m.open) Answers(radio, m)
        }
        if (m.open) {
            // more about it, and beside it the way to let it go unanswered
            Row(Modifier.align(Alignment.TopEnd).padding(end = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Box(Modifier.size(38.dp, 44.dp).clickable { showContext = true }, contentAlignment = Alignment.Center) { RoundIcon(Icons.Filled.OpenInFull, 28.dp, 12.dp, Palette.soft, "More about this question") }
                Box(Modifier.size(38.dp, 44.dp).clickable { radio.dismiss(m) }, contentAlignment = Alignment.Center) { RoundIcon(Icons.Filled.Close, 28.dp, 14.dp, Palette.soft, "Ignore this question") }
            }
        }
        LineMenu(radio, m, menu) { menu = false }
    }
}

/// The answer row under a question, as the core gives it: the agent's choices, then the small one that hands the
/// decision back to the agent. A request for leave has its own two: Allow large and green, Deny small at the side.
@Composable
fun Answers(radio: Radio, m: ChatMessage, after: () -> Unit = {}) {
    val row = answerButtons(m.permission, m.options, m.recommended)
    val buttons = row.filter { it.tapped !is Tapped.YourCall }
    val handBack = row.firstOrNull { it.tapped is Tapped.YourCall }
    val allow = row.firstOrNull { it.tapped is Tapped.Allow }
    val deny = row.firstOrNull { it.tapped is Tapped.Deny }
    val tap = { b: AnswerButton -> radio.tap(m, b.tapped); after() }
    // the agent that asked, when the core says an answer from here would not count
    val apart = if (m.answerApart) m.agent?.let { radio.member(it)?.first } else null
    when {
        apart != null -> AnswerApart(radio, m, apart, buttons, handBack, after)
        m.permission && allow != null && deny != null -> Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(Modifier.weight(1f).heightIn(min = 50.dp).background(Palette.signal, RoundedCornerShape(16.dp)).clickable { tap(allow) }, contentAlignment = Alignment.Center) {
                Text(allow.words, color = Palette.ground, fontSize = 16.sp, fontWeight = FontWeight.Bold)
            }
            Box(Modifier.defaultMinSize(50.dp, 50.dp).background(Palette.raised, RoundedCornerShape(16.dp)).clickable { tap(deny) }.padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
                Text(deny.words, color = Palette.soft, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            }
        }
        m.multiple && buttons.isNotEmpty() -> Several(radio, m, buttons, handBack, after)
        buttons.size > 2 || buttons.any { it.words.length > 16 } -> Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            buttons.dropLast(1).forEach { Choice(it, Modifier.fillMaxWidth()) { tap(it) } }
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Choice(buttons.last(), Modifier.weight(1f)) { tap(buttons.last()) }
                if (handBack != null) { Respond(radio, m, false, after); YourCall(handBack) { tap(handBack) } }
            }
        }
        else -> Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            buttons.forEach { b -> Choice(b, Modifier.weight(1f)) { tap(b) } }
            if (handBack != null) {
                Respond(radio, m, buttons.isEmpty(), after, if (buttons.isEmpty()) Modifier.weight(1f) else Modifier)
                YourCall(handBack) { tap(handBack) }
            }
        }
    }
}

/// In place of the answers, when one from here would not count: why, and the answers to tap, each of which takes
/// the agent over first and then gives it. While it is being taken over, that is what it says. Under them, as under
/// every question, his own words: they go to the agent as any message does.
@Composable
private fun AnswerApart(radio: Radio, m: ChatMessage, agent: DeskMember, buttons: List<AnswerButton>, handBack: AnswerButton?, after: () -> Unit) {
    var takingWith by remember { mutableStateOf<AnswerButton?>(null) }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(agent.takingOverLine ?: "Answer this on your computer, or take it over and answer here.", color = Palette.soft, fontSize = 14.sp)
        if (!agent.beingTakenOver) buttons.forEach { b ->
            Box(
                Modifier.fillMaxWidth().heightIn(min = 46.dp).background(Palette.raised, RoundedCornerShape(16.dp)).clickable { takingWith = b }.padding(horizontal = 12.dp, vertical = 6.dp),
                contentAlignment = Alignment.Center,
            ) { Text(b.words, color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, maxLines = 2, lineHeight = 17.sp) }
        }
        // his own words, wide, with the keyboard and the hand-back as small squares beside them
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Respond(radio, m, true, after, Modifier.weight(1f))
            if (!agent.beingTakenOver && handBack != null) YourCall(handBack) { takingWith = handBack }
        }
    }
    takingWith?.let { b ->
        AlertDialog(
            { takingWith = null },
            { TextButton({ takingWith = null; radio.call("It was not taken over.") { radio.desk.takeOverAndAnswer(m.id, b.tapped) }; after() }) { Text("Take over and answer", color = Palette.ink) } },
            dismissButton = { TextButton({ takingWith = null }) { Text("Cancel", color = Palette.soft) } },
            title = { Text("Take over ${agent.callsign}?") },
            text = { Text("Its terminal session ends and airband carries on the same conversation, then gives it your answer.") },
            containerColor = Palette.card,
        )
    }
}

/// One of a question's answers, drawn large: green only for the one the agent itself recommended.
@Composable
private fun Choice(b: AnswerButton, modifier: Modifier, onTap: () -> Unit) {
    Box(
        modifier.heightIn(min = 46.dp).background(if (b.recommended) Palette.signal else Palette.raised, RoundedCornerShape(16.dp)).clickable(onClick = onTap).padding(horizontal = 12.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(b.words, color = if (b.recommended) Palette.ground else Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, maxLines = 2, lineHeight = 17.sp)
    }
}

/// The small one at the end that hands the decision back to the agent ("Your call").
@Composable
private fun YourCall(b: AnswerButton, onTap: () -> Unit) {
    Box(Modifier.size(46.dp).background(Palette.raised, RoundedCornerShape(16.dp)).clickable(onClick = onTap), contentAlignment = Alignment.Center) {
        Text(b.stacked ?: b.words, color = Palette.ink, fontSize = 12.sp, fontWeight = FontWeight.ExtraBold, textAlign = TextAlign.Center, lineHeight = 13.sp)
    }
}

/// Answer in his own words: picks this question and opens the microphone at the bottom; beside it, the keyboard.
@Composable
private fun Respond(radio: Radio, m: ChatMessage, wide: Boolean, after: () -> Unit, modifier: Modifier = Modifier) {
    Box(
        modifier.height(46.dp).then(if (wide) Modifier else Modifier.width(46.dp))
            .background(if (wide) Palette.ink else Palette.raised, RoundedCornerShape(16.dp))
            .clickable { radio.pick(m.id); after(); radio.talk() },
        contentAlignment = Alignment.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(Icons.Filled.Mic, "Answer by voice", tint = if (wide) Palette.ground else Palette.ink, modifier = Modifier.size(18.dp))
            if (wide) Text("Respond", color = Palette.ground, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
        }
    }
    Box(
        Modifier.size(46.dp).background(Palette.raised, RoundedCornerShape(16.dp)).clickable { radio.pick(m.id); after(); radio.typeNow = true },
        contentAlignment = Alignment.Center,
    ) { Icon(Icons.Filled.Keyboard, "Type an answer", tint = Palette.ink, modifier = Modifier.size(20.dp)) }
}

/// A question that takes several answers: each toggles a mark, and Send sends all he marked at once.
@Composable
private fun Several(radio: Radio, m: ChatMessage, buttons: List<AnswerButton>, handBack: AnswerButton?, after: () -> Unit) {
    var marked by remember(m.id) { mutableStateOf(setOf<UInt>()) }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        buttons.forEachIndexed { i, b ->
            val index = i.toUInt()
            val on = index in marked
            Row(
                Modifier.fillMaxWidth().heightIn(min = 46.dp).background(Palette.raised, RoundedCornerShape(16.dp))
                    .clickable { marked = if (on) marked - index else marked + index }.padding(horizontal = 14.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Icon(if (on) Icons.Filled.CheckCircle else Icons.Outlined.Circle, null, tint = if (on) Palette.signal else Palette.quiet, modifier = Modifier.size(20.dp))
                Text(b.words, color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 2)
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(
                Modifier.weight(1f).height(46.dp).background(if (marked.isEmpty()) Palette.raised else Palette.signal, RoundedCornerShape(16.dp))
                    .clickable(enabled = marked.isNotEmpty()) { radio.pickSeveral(m, marked.sorted()); marked = emptySet(); after() },
                contentAlignment = Alignment.Center,
            ) { Text("Send", color = if (marked.isEmpty()) Palette.quiet else Palette.ground, fontSize = 16.sp, fontWeight = FontWeight.Bold) }
            if (handBack != null) { Respond(radio, m, false, after); YourCall(handBack) { radio.tap(m, handBack.tapped); after() } }
        }
    }
}

/// Something he said: on the right, ink on light, with who it went to above it and how far it got below. Held, it
/// offers its words to copy, the same words to someone else, and Delete.
@Composable
fun Mine(radio: Radio, m: ChatMessage, follows: Boolean) {
    var whole by remember(m.id) { mutableStateOf(false) }
    // its words take more than the lines shown
    var cut by remember(m.id) { mutableStateOf(false) }
    val long = m.long || cut
    var menu by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(start = 50.dp), horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(3.dp)) {
        if (!follows) {
            if (m.to.isEmpty() && m.sending) Spacer(Modifier.height(26.dp))
            else if (m.to.isNotEmpty()) Row(
                Modifier.heightIn(min = 26.dp).clickable { if (m.toAgents.size == 1) radio.look(agent = m.toAgents[0]) },
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Text("to", color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                val reader = m.reader
                if (reader != null) Who(reader, 12.sp, FontWeight.SemiBold, Palette.quiet, 16.dp)
                else {
                    if (m.badge.isNotEmpty()) Badge(m.badge, m.colour, 16.dp)
                    Text(m.to.joinToString(", "), color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                }
            }
        }
        if (m.queued) Row(Modifier.heightIn(min = 28.dp).clickable { radio.unsend(m) }, verticalAlignment = Alignment.CenterVertically) {
            Text("waiting its turn", color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            Text(" · take back", color = Palette.soft, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
        }
        if (m.heldThere) Text("waiting on your computer", color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.heightIn(min = 28.dp))
        // one upright picture (a screenshot) stands to the left of his words, so it costs no height of its own;
        // anything else he attached sits over his words
        val beside = m.pictures.size == 1 && m.pictures[0].height > m.pictures[0].width
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (beside) PictureStrip(radio, m, 104.dp, still = true)
        Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (m.pictures.isNotEmpty() && !beside) PictureStrip(radio, m, 120.dp, still = true)
        if (m.files.isNotEmpty()) SentFiles(m.files)
        Box {
        Column(
            Modifier.held { menu = true }
                .alpha(if (m.queued || m.heldThere) 0.6f else 1f)
                .background(Palette.ink, RoundedCornerShape(topStart = 18.dp, bottomStart = 18.dp, bottomEnd = 6.dp, topEnd = 18.dp))
                .clickable(enabled = long) {
                    // what the chat carries of a very long one is its opening: the rest is fetched when he opens it
                    if (!whole && m.long) radio.loadFull(m)
                    whole = !whole
                }
                .padding(horizontal = 14.dp, vertical = 9.dp),
            horizontalAlignment = Alignment.End,
        ) {
            Text(
                if (whole) radio.whole(m) else m.text, color = Palette.ground, fontSize = 16.sp, fontWeight = FontWeight.Medium,
                maxLines = if (whole) Int.MAX_VALUE else 5, overflow = TextOverflow.Ellipsis,
                onTextLayout = { if (!whole) cut = it.hasVisualOverflow },
            )
            if (long) Icon(if (whole) Icons.Filled.CloseFullscreen else Icons.Filled.OpenInFull, null, tint = Palette.ground.copy(alpha = 0.45f), modifier = Modifier.size(13.dp))
        }
        MineMenu(radio, m, menu) { menu = false }
        }
        }
        }
        // on its way, delivered, and read by the agent: one line of the same height throughout
        radio.view?.latest?.takeIf { it.message == m.id }?.let { d ->
            Row(Modifier.heightIn(min = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                val tint = if (d.readAt != null) Palette.signal.copy(alpha = 0.85f) else Palette.dim
                if (d.sending) Text("sending", color = tint, fontSize = 11.sp, lineHeight = 14.sp, fontWeight = FontWeight.Medium)
                else {
                    Icon(if (d.readAt != null) Icons.Filled.CheckCircle else Icons.Filled.Done, null, tint = tint, modifier = Modifier.size(11.dp))
                    Text(d.readAt?.let { "read " + DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(it.toLong())) } ?: "delivered", color = tint, fontSize = 11.sp, lineHeight = 14.sp, fontWeight = FontWeight.Medium)
                }
            }
        }
    }
}

/// Something he sent that is on its way or was not delivered. Once it has been trying for a while it says how the
/// last try went, and can be given up on. One not delivered says why, in the core's line, and stays: to try again,
/// copy or delete, and to take over the agent it did not reach when the core says that can be done.
@Composable
fun Unsent(radio: Radio, o: DeskOutgoing) {
    var whole by remember(o.id) { mutableStateOf(false) }
    var taking by remember(o.id) { mutableStateOf(false) }
    val clipboard = LocalClipboardManager.current
    val delete = { TakePlayer.stopIf(o.id); radio.discardUnsent(o); Unit }
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(5.dp)) {
        // what he sent with it, as the phone has it
        if (o.pictures.isNotEmpty()) Row(Modifier.alpha(if (o.notDelivered == null) 1f else 0.6f), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            o.pictures.forEach { UnsentPicture(it.onPhone) }
        }
        if (o.files.isNotEmpty()) SentFiles(o.files)
        Text(
            o.shown, color = Palette.ground, fontSize = 16.sp, fontWeight = FontWeight.Medium, maxLines = if (whole) Int.MAX_VALUE else 5,
            modifier = Modifier.background(Palette.ink.copy(alpha = if (o.notDelivered == null) 0.45f else 0.3f), RoundedCornerShape(18.dp)).clickable { whole = !whole }.padding(horizontal = 14.dp, vertical = 9.dp),
        )
        val line = o.notDelivered
        if (line != null) {
            Text(line, color = Palette.ask, fontSize = 13.sp, textAlign = TextAlign.End)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                if (o.recording) PlayTake(radio, o.id)
                Action("Delete", Palette.quiet, delete)
                Action("Copy", Palette.quiet) { clipboard.setText(AnnotatedString(o.text)) }
                if (o.pick) Action("Pick agent", Palette.ink) { radio.desk.pickFor(o.id); radio.refresh() }
                else Action("Try again", Palette.ink) { radio.sendAgain(o) }
            }
            o.takeOver?.let { radio.member(it)?.first }?.let { agent ->
                Action("Take over and send", Palette.ink) { taking = true }
                if (taking) AlertDialog(
                    { taking = false },
                    { TextButton({ taking = false; radio.call("It was not taken over.") { radio.desk.takeOverAndSend(o.id) } }) { Text("Take over and send", color = Palette.ink) } },
                    dismissButton = { TextButton({ taking = false }) { Text("Cancel", color = Palette.soft) } },
                    title = { Text("Take over ${agent.callsign}?") },
                    text = { Text("Its terminal session ends and airband carries on the same conversation, then sends this.") },
                    containerColor = Palette.card,
                )
            }
        } else if (o.stage == Stage.LEFT) {
            Text("Waiting for your computer.", color = Palette.quiet, fontSize = 13.sp, textAlign = TextAlign.End)
        } else o.trying?.let { trying ->
            val since = o.tryingSince?.let { "Trying since ${DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(it.toLong()))}." } ?: "Trying."
            Text("$since $trying", color = Palette.quiet, fontSize = 13.sp, textAlign = TextAlign.End)
            // one that has been tried for a while can be given up on: it stops being tried and leaves the chat; its
            // words can be copied while it is still being tried, as once it was not delivered
            Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                Action("Delete", Palette.quiet, delete)
                Action("Copy", Palette.quiet) { clipboard.setText(AnnotatedString(o.text)) }
            }
        }
    }
}

/// One of the small worded buttons under something of his that did not go.
@Composable
private fun Action(label: String, colour: androidx.compose.ui.graphics.Color, tap: () -> Unit) {
    Text(label, color = colour, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable(onClick = tap).padding(vertical = 4.dp))
}

/// Something he said aloud that was not heard, or was heard and not sent: one line from the core, and what he can
/// do with it. The recording is kept until it goes or he lets it go.
@Composable
fun TakeBanner(radio: Radio, take: DeskTake) {
    Column(
        Modifier.fillMaxWidth().background(Palette.ink.copy(alpha = 0.08f), RoundedCornerShape(18.dp)).padding(horizontal = 14.dp, vertical = 9.dp),
        horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Text(take.line, color = Palette.ask, fontSize = 13.sp, textAlign = TextAlign.End)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(18.dp)) {
            PlayTake(radio, take.id)
            // he can always let one go, even while it is being heard again
            Action("Discard", Palette.quiet) { TakePlayer.stopIf(take.id); radio.discardTake(take.id) }
            if (!take.busy) Action("Try again", Palette.ink) { radio.takeAgain(take.id) }
        }
    }
}

/// His words could not be placed: who are they for? One tap sends them; the cross lets them go.
@Composable
fun AskCard(radio: Radio, ask: DeskAsk) {
    Column(
        Modifier.padding(horizontal = 8.dp).fillMaxWidth().background(Palette.card, RoundedCornerShape(22.dp)).border(1.dp, Palette.ask.copy(alpha = 0.5f), RoundedCornerShape(22.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text("Who is this for?", color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                Text("“${ask.text}”", color = Palette.quiet, fontSize = 14.sp, maxLines = 2)
            }
            Box(Modifier.clip(CircleShape).clickable { radio.choose(null) }) { RoundIcon(Icons.Filled.Close, 32.dp, 14.dp, description = "Send it to nobody") }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (ask.all > 1u) Box(Modifier.heightIn(min = 44.dp).background(Palette.raised, CircleShape).clickable { radio.chooseAll() }.padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
                Text("Send to all ${ask.all}", color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
            }
            ask.choices.forEach { c ->
                Row(Modifier.heightIn(min = 44.dp).background(Palette.raised, CircleShape).clickable { radio.choose(c.id) }.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                    Badge(c.badge, c.colour, 20.dp)
                    Text(c.callsign, color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                }
            }
        }
        if (ask.recent.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("Recent", color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    ask.recent.forEach { c ->
                        Row(Modifier.heightIn(min = 44.dp).background(Palette.raised, CircleShape).clickable { radio.choose(c.id) }.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                            Badge(c.badge, c.colour, 20.dp)
                            Text(c.callsign, color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                        }
                    }
                }
            }
        }
    }
}
