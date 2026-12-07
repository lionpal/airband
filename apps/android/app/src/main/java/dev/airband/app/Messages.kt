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
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.outlined.Circle
import androidx.compose.material.icons.filled.Done
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.text.DateFormat
import java.util.Date
import uniffi.airband_radio.AnswerButton
import uniffi.airband_radio.ChatMessage
import uniffi.airband_radio.DeskAsk
import uniffi.airband_radio.DeskOutgoing
import uniffi.airband_radio.DeskTake
import uniffi.airband_radio.DeskWhole
import uniffi.airband_radio.Fold
import uniffi.airband_radio.LineMark
import uniffi.airband_radio.Stage
import uniffi.airband_radio.Tapped
import uniffi.airband_radio.answerButtons

private val noRipple = Modifier

/// Who said a message, as the small line above it. A tap shows only that agent.
@Composable
private fun Speaker(radio: Radio, m: ChatMessage) {
    Box(Modifier.clickable { radio.look(agent = m.agent) }) { LineHead(m) }
}

/// Something an agent reported: who, its line, and a button to see everything it wrote. A tap picks it as the
/// message he is answering.
@Composable
fun Report(radio: Radio, m: ChatMessage) {
    val picked = radio.view?.composer?.picked == m.id
    val chosen = radio.chosenWhole[m.id]
    val whole = chosen ?: (m.starts == Fold.OPEN || radio.showWhole)
    val unshortened = m.marks.any { it is LineMark.Unjudged } && (m.long || m.text.length > 280)
    val cut = unshortened && !whole
    Column(
        Modifier.fillMaxWidth()
            .then(if (picked) Modifier.background(Palette.card, RoundedCornerShape(16.dp)) else Modifier)
            .padding(horizontal = 6.dp, vertical = if (picked) 8.dp else 0.dp),
        verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Speaker(radio, m)
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            // opened whole, it is drawn as it was meant; the short version is its words as they stand
            if (whole) Prose(radio.whole(m), 17.sp, Palette.ink, Modifier.weight(1f, fill = false).clickable { radio.pick(if (picked) null else m.id) })
            else Text(
                prose(m.text, 17.sp),
                color = Palette.soft,
                fontSize = 17.sp, lineHeight = 22.sp,
                maxLines = if (cut) 5 else Int.MAX_VALUE, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false).clickable { radio.pick(if (picked) null else m.id) },
            )
            if (m.long || unshortened) {
                Box(
                    Modifier.size(30.dp).background(Palette.field, CircleShape).clickable {
                        radio.chosenWhole[m.id] = !whole
                        if (!whole) radio.loadFull(m)
                    },
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(if (whole) Icons.Filled.KeyboardArrowUp else Icons.Filled.KeyboardArrowDown, if (whole) "Show the short version" else "Show everything it wrote", tint = Palette.quiet, modifier = Modifier.size(18.dp))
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
    }
}

/// A question. While it is open it has an amber edge and its answers as buttons; once answered it folds down to
/// the question alone. A tap on the sentence picks it: what he says or types next is its answer.
@Composable
fun Question(radio: Radio, m: ChatMessage) {
    val picked = radio.view?.composer?.picked == m.id
    var showContext by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(false) }
    if (showContext) androidx.compose.ui.window.Dialog({ showContext = false }, androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        ContextPage(radio, m) { showContext = false }
    }
    val size = if (m.open) 18.sp else 16.sp
    val shape = RoundedCornerShape(24.dp)
    Box(
        Modifier.fillMaxWidth()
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
            Text(
                prose(m.text, size),
                color = if (m.open) Palette.ink else Palette.soft,
                fontSize = size, lineHeight = (size.value + 6).sp,
                fontWeight = if (m.open) FontWeight.SemiBold else FontWeight.Normal,
                maxLines = if (m.starts == Fold.FOLDED && m.permission) 3 else Int.MAX_VALUE, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth().padding(end = if (m.open) 72.dp else 0.dp).clickable(enabled = m.open) { radio.pick(if (picked) null else m.id) },
            )
            if (m.pictures.isNotEmpty()) PictureStrip(radio, m, if (m.open) 150.dp else 96.dp)
            if (m.files.isNotEmpty()) AgentFiles(radio, m)
            if (m.links.isNotEmpty()) LinkRow(m)
            if (m.open) Answers(radio, m)
        }
        if (m.open) {
            // more about it, and beside it the way to let it go unanswered
            Row(Modifier.align(Alignment.TopEnd).padding(end = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Box(Modifier.size(38.dp, 44.dp).clickable { showContext = true }, contentAlignment = Alignment.Center) { RoundIcon(InfoGlyph, 28.dp, 13.dp, Palette.soft, "More about this question") }
                Box(Modifier.size(38.dp, 44.dp).clickable { radio.dismiss(m) }, contentAlignment = Alignment.Center) { RoundIcon(Icons.Filled.Close, 28.dp, 14.dp, Palette.soft, "Ignore this question") }
            }
        }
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
    when {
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

/// Something he said: on the right, ink on light, with who it went to above it and how far it got below.
@Composable
fun Mine(radio: Radio, m: ChatMessage, follows: Boolean) {
    var whole by remember(m.id) { mutableStateOf(false) }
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
        Column(
            Modifier.alpha(if (m.queued || m.heldThere) 0.6f else 1f)
                .background(Palette.ink, RoundedCornerShape(topStart = 18.dp, bottomStart = 18.dp, bottomEnd = 6.dp, topEnd = 18.dp))
                .clickable { if (!whole && m.long) radio.loadFull(m); whole = !whole }
                .padding(horizontal = 14.dp, vertical = 9.dp),
            horizontalAlignment = Alignment.End,
        ) {
            Text(if (whole) radio.whole(m) else m.text, color = Palette.ground, fontSize = 16.sp, fontWeight = FontWeight.Medium, maxLines = if (whole) Int.MAX_VALUE else 5, overflow = TextOverflow.Ellipsis)
            if (m.long) Icon(if (whole) Icons.Filled.KeyboardArrowUp else Icons.Filled.KeyboardArrowDown, null, tint = Palette.ground.copy(alpha = 0.45f), modifier = Modifier.size(16.dp))
        }
        }
        }
        // on its way, delivered, and read by the agent: one line of the same height throughout
        radio.view?.latest?.takeIf { it.message == m.id }?.let { d ->
            Row(Modifier.height(14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                val tint = if (d.readAt != null) Palette.signal.copy(alpha = 0.85f) else Palette.dim
                if (d.sending) Text("sending", color = tint, fontSize = 11.sp, fontWeight = FontWeight.Medium)
                else {
                    Icon(if (d.readAt != null) Icons.Filled.CheckCircle else Icons.Filled.Done, null, tint = tint, modifier = Modifier.size(11.dp))
                    Text(d.readAt?.let { "read " + DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(it.toLong())) } ?: "delivered", color = tint, fontSize = 11.sp, fontWeight = FontWeight.Medium)
                }
            }
        }
    }
}

/// Something he sent that is on its way or was not delivered: why, in the core's line, and what he can do.
@Composable
fun Unsent(radio: Radio, o: DeskOutgoing) {
    var whole by remember(o.id) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(5.dp)) {
        Text(
            o.shown, color = Palette.ground, fontSize = 16.sp, fontWeight = FontWeight.Medium, maxLines = if (whole) Int.MAX_VALUE else 5,
            modifier = Modifier.background(Palette.ink.copy(alpha = if (o.notDelivered == null) 0.45f else 0.3f), RoundedCornerShape(18.dp)).clickable { whole = !whole }.padding(horizontal = 14.dp, vertical = 9.dp),
        )
        val line = o.notDelivered
        if (line != null) {
            Text(line, color = Palette.ask, fontSize = 13.sp, textAlign = TextAlign.End)
            Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                Text("Delete", color = Palette.quiet, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { radio.discardUnsent(o) })
                Text("Try again", color = Palette.ink, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { radio.sendAgain(o) })
            }
        } else if (o.stage == Stage.LEFT) {
            Text("Waiting for your computer.", color = Palette.quiet, fontSize = 13.sp)
        } else o.trying?.let { Text(it, color = Palette.quiet, fontSize = 13.sp, textAlign = TextAlign.End) }
    }
}

/// Something he said aloud that was not heard, or was heard and not sent: one line from the core, and what to do.
@Composable
fun TakeBanner(radio: Radio, take: DeskTake) {
    Column(
        Modifier.fillMaxWidth().background(Palette.ink.copy(alpha = 0.08f), RoundedCornerShape(18.dp)).padding(horizontal = 14.dp, vertical = 9.dp),
        horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Text(take.line, color = Palette.ask, fontSize = 13.sp, textAlign = TextAlign.End)
        Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
            Text("Discard", color = Palette.quiet, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { radio.discardTake(take.id) })
            if (!take.busy) Text("Try again", color = Palette.ink, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { radio.takeAgain(take.id) })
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
    }
}

@Suppress("unused") private val keepImports = noRipple
