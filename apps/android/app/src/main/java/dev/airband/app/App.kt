package dev.airband.app

// One screen: a feed (FeedView.swift). Everything his agents report or ask arrives in one stream, newest at the
// bottom, with what he said back. Above it, his teams and what each is doing. Below it, the talk button, with
// attaching to its left and the keyboard to its right. The design is the one on airband.dev.

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.ChevronLeft
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.MoreHoriz
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.WifiOff
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.zIndex
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.Dp
import androidx.compose.animation.core.animateFloat
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import uniffi.airband_radio.AgentState
import uniffi.airband_radio.ButtonWords
import uniffi.airband_radio.DeskPoking
import uniffi.airband_radio.DeskRoom
import uniffi.airband_radio.DeskUnreachable
import uniffi.airband_radio.DeskView
import uniffi.airband_radio.MicState
import uniffi.airband_radio.NoteLevel
import uniffi.airband_radio.RadioStatus
import uniffi.airband_radio.labelWords

@Composable
fun App(radio: Radio) {
    MaterialTheme(colorScheme = darkColorScheme(background = Palette.ground, surface = Palette.card, primary = Palette.signal, onBackground = Palette.ink, onSurface = Palette.ink), typography = InterType) {
        val view = radio.view
        val paired = view != null && (view.paired || view.demo)
        val context = LocalContext.current
        var onboarding by remember { mutableStateOf(!Onboarded.done(context)) }
        if (onboarding) {
            Onboarding(radio) { onboarding = false }
            return@MaterialTheme
        }
        if (Dev.on && Dev.proseSample) {
            Box(Modifier.fillMaxSize().background(Palette.ground).systemBarsPadding().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 20.dp)) { Prose(Dev.PROSE, 17.sp, Palette.ink) }
            return@MaterialTheme
        }
        var settings by remember { mutableStateOf(false) }
        // his accounts, asked for from a line whose failure is the account's: over the chat, on that computer
        LaunchedEffect(Lines.accountsAsked) { Lines.accountsAsked?.let { radio.showAccounts(it); Lines.accountsAsked = null } }
        if (settings) {
            BackHandler { settings = false; Lines.accountsAsked = null }
            Settings(radio) { settings = false; Lines.accountsAsked = null }
            return@MaterialTheme
        }
        // the New agent card, Org & comms sheet, and one computer's accounts opened from a line: each a page over the chat
        radio.newAgentAsk?.let { NewAgentCard(radio, it.room, it.helper); return@MaterialTheme }
        radio.orgAsk?.let { TeamOrgSheet(radio, it) { radio.orgAsk = null }; return@MaterialTheme }
        radio.accountsAsked?.let { AccountsSheet(radio, it); return@MaterialTheme }
        androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize().background(Palette.ground).systemBarsPadding().imePadding()) {
            // a wide screen (an unfolded phone, a tablet): the teams and agents stay open down the left, and the
            // chat has the rest, as on an iPad
            val wide = paired && maxWidth >= 600.dp
            // back, the swipe from the screen's edge, as the iPhone's swipe from the left: it closes the list of
            // agents; in a team or with one agent, back to everyone; on the view of everyone it opens the list of
            // agents (always open on a wide screen). It never puts the app away: the swipe up from the bottom does
            BackHandler(enabled = paired) {
                val v = radio.view ?: return@BackHandler
                when {
                    v.agentsOpen -> radio.showAgents(false)
                    v.focus.room != null || v.focus.agent != null -> radio.look(null, null)
                    !wide -> radio.showAgents(true)
                }
            }
            Row(Modifier.fillMaxSize()) {
                if (wide) {
                    AgentsPanel(radio, view!!, { settings = true }, pinned = true)
                    Box(Modifier.fillMaxHeight().width(1.dp).background(Palette.raised))
                }
                Column(Modifier.weight(1f).fillMaxHeight()) {
                    Header(radio, view, paired, wide) { settings = true }
                    if (!paired) Unpaired(radio) else Below(radio, view!!)
                }
            }
            if (paired && !wide) Drawer(radio, view!!) { settings = true }
            if (paired) LiveOverlay(radio)
            if (paired) { ConversationSheet(radio); ChooseMain(radio) }
            // an adding no screen of its own holds (one asked of this phone from another device): a page over all
            if (radio.join != null && radio.joinHeld == 0) JoinPage(radio, hold = false) {}
        }
    }
}

/// What sits over the chat: the chat shows through it, darkened (the iPhone blurs it too).
fun Modifier.frosted(shape: Shape, strength: Float = 0.5f): Modifier =
    clip(shape).background(Palette.raised.copy(alpha = 0.55f)).background(Palette.field.copy(alpha = strength))

/// The top: the list of agents, the mark and the name, and Poke (FeedView+Top.swift `header`).
@Composable
private fun Header(radio: Radio, view: DeskView?, paired: Boolean, wide: Boolean = false, openSettings: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(start = 8.dp, end = 12.dp, top = 2.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        if (paired && !wide) Box(Modifier.clip(CircleShape).clickable { radio.showAgents(true) }) { RoundIcon(Icons.Filled.Menu, 40.dp, 20.dp, description = "Agents") }
        // the mark and the name open the agents drawer when paired (pairing when not); at home, the mark has a house
        val logoClick: (() -> Unit)? = when {
            !paired -> openSettings
            !wide -> ({ radio.showAgents(true) })
            else -> null
        }
        Row(
            Modifier.clip(RoundedCornerShape(10.dp)).then(if (logoClick != null) Modifier.clickable(onClick = logoClick) else Modifier),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            HeaderMark(view?.near == true)
            Text("airband", color = Palette.ink, fontSize = 26.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.6).sp, maxLines = 1)
        }
        // some of his computers cannot be reached and another can: a small sign, which says which and tries again
        if (view?.unreachable is DeskUnreachable.SomeAway) AwaySign(radio, view)
        Spacer(Modifier.weight(1f))
        if (paired && view!!.online) Poke(radio, view)
    }
}

/// Poke: set going again whoever has stopped without finishing, with their badges in it. Faint until someone has.
@Composable
private fun Poke(radio: Radio, view: DeskView) {
    val none = view.poked.isEmpty()
    val sending = view.poking is DeskPoking.Sending
    val done = view.poking is DeskPoking.Done
    PokeFailed(radio, view.poking)
    Row(
        Modifier.heightIn(min = 40.dp).clip(RoundedCornerShape(13.dp)).background(Palette.raised.copy(alpha = if (none && !done) 0.3f else 1f))
            .clickable(enabled = !none && !sending) { radio.poke() }
            .padding(start = if (none || done) 16.dp else 10.dp, end = 16.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (!none && !done) BadgePile(view.poked, most = 3, step = 12.dp, size = 20.dp, ground = Palette.raised)
        if (sending) CircularProgressIndicator(Modifier.size(14.dp), color = Palette.ink, strokeWidth = 2.dp)
        if (done) Icon(Icons.Filled.Check, null, tint = Palette.signal, modifier = Modifier.size(15.dp))
        Text(if (done) "Poked" else "Poke", color = Palette.ink.copy(alpha = if (none && !done) 0.3f else 1f), fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
    }
}

/// The team he is in: the one he picked, or the team of the agent he is looking at.
private fun team(radio: Radio, view: DeskView): DeskRoom? =
    view.focus.room?.let { r -> view.rooms.firstOrNull { it.id == r } } ?: view.focus.agent?.let { radio.member(it)?.second }

/// The flat top bar below the header: back button, current chat identity flat on the background, and a right-side
/// settings/actions dropdown menu. No horizontal scrolling strip.
@Composable
private fun Teams(radio: Radio, view: DeskView) {
    val team = team(radio, view)
    val hiddenMenu = view.agentMenu?.takeIf { it.hidden }
    val focusedAgent = team?.members?.firstOrNull { it.id == view.focus.agent }
    val focusedWorker = if (focusedAgent == null) view.focus.agent?.let { id -> view.workers.firstOrNull { it.id == id } } else null
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp).padding(bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (team != null || hiddenMenu != null || focusedWorker != null) {
            Box {
                Box(Modifier.size(34.dp).clip(CircleShape).clickable { radio.look() }, contentAlignment = Alignment.Center) {
                    Icon(Icons.Filled.ChevronLeft, "All teams", tint = Palette.ink)
                }
                Unread(view.unreadElsewhere, Modifier.align(Alignment.TopEnd).offset(4.dp, (-2).dp))
            }
        }

        if (hiddenMenu != null) {
            val hidden = view.hidden.firstOrNull { it.id == hiddenMenu.agent }
            Text(hidden?.callsign ?: hiddenMenu.agent, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            AgentMenu(radio, view, hiddenMenu) {
                RoundIcon(Icons.Filled.MoreHoriz, 34.dp, 18.dp, description = "Agent menu")
            }
        } else if (team != null && focusedAgent != null) {
            val title = focusedAgent.agentCard.name.ifBlank { focusedAgent.number.ifEmpty { focusedAgent.callsign } }
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                Box {
                    Badge(focusedAgent.badge, team.colour, 28.dp, focusedAgent.id)
                    Box(Modifier.align(Alignment.BottomEnd).offset(2.dp, 2.dp).clip(CircleShape).background(Palette.ground).padding(1.dp)) {
                        StateDot(focusedAgent.state, false)
                    }
                }
                Column(Modifier.weight(1f)) {
                    Text(title, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        Row(
                            Modifier.clip(RoundedCornerShape(6.dp)).clickable { radio.look(room = team.id) },
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Box(Modifier.size(6.dp).clip(CircleShape).background(Palette.team(team.colour)))
                            Text(team.name, color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        if (focusedAgent.model.isNotEmpty()) {
                            Text("· ${focusedAgent.model}", color = Palette.dim, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
            NewAgentPlus(radio, team)
            view.agentMenu?.takeIf { it.agent == focusedAgent.id }?.let { agentMenu ->
                AgentMenu(radio, view, agentMenu) {
                    RoundIcon(Icons.Filled.MoreHoriz, 34.dp, 18.dp, description = "Agent menu")
                }
            }
        } else if (focusedWorker != null) {
            val title = focusedWorker.agentCard.name.ifBlank { focusedWorker.callsign }
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                Box {
                    Badge(focusedWorker.badge, team?.colour, 28.dp, focusedWorker.id)
                    Box(Modifier.align(Alignment.BottomEnd).offset(2.dp, 2.dp).clip(CircleShape).background(Palette.ground).padding(1.dp)) {
                        StateDot(focusedWorker.state, false)
                    }
                }
                Column(Modifier.weight(1f)) {
                    Text(title, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (focusedWorker.lead.isNotEmpty()) {
                        Text("reports to ${focusedWorker.lead}", color = Palette.quiet, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
            view.agentMenu?.takeIf { it.agent == focusedWorker.id }?.let { agentMenu ->
                AgentMenu(radio, view, agentMenu) {
                    RoundIcon(Icons.Filled.MoreHoriz, 34.dp, 18.dp, description = "Agent menu")
                }
            }
        } else if (team != null) {
            var agentsOpen by remember(team.id) { mutableStateOf(false) }
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                StateDot(team.state, team.working)
                Text(
                    team.name,
                    color = Palette.ink,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.then(if (team.colour != null) Modifier.underline(Palette.team(team.colour)) else Modifier).padding(bottom = 2.dp),
                )
                if (team.members.isNotEmpty()) {
                    Box {
                        Row(
                            Modifier.clip(RoundedCornerShape(8.dp)).clickable { agentsOpen = true }.padding(horizontal = 6.dp, vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            Text("${team.members.size}", color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                            Icon(Icons.Filled.KeyboardArrowDown, "Agents in ${team.name}", tint = Palette.quiet, modifier = Modifier.size(14.dp))
                        }
                        DropdownMenu(agentsOpen, { agentsOpen = false }, containerColor = Palette.card, shape = RoundedCornerShape(18.dp)) {
                            team.members.forEach { a ->
                                val short = a.number.ifEmpty { a.callsign }
                                DropdownMenuItem(
                                    text = { Text(if (a.unread > 0u) "$short (${a.unread})" else short, color = Palette.ink) },
                                    onClick = { agentsOpen = false; radio.look(room = team.id, agent = a.id) },
                                )
                            }
                        }
                    }
                }
            }
            NewAgentPlus(radio, team)
            view.teamMenu?.takeIf { it.room == team.id }?.let { teamMenu ->
                TeamMenu(radio, view, teamMenu, team) {
                    RoundIcon(Icons.Filled.MoreHoriz, 34.dp, 18.dp, description = "Team menu")
                }
            }
        } else {
            var jumpOpen by remember { mutableStateOf(false) }
            Box {
                Row(
                    Modifier.heightIn(min = 34.dp).clip(RoundedCornerShape(8.dp)).clickable { jumpOpen = true }.padding(end = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text("All chats", color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                    Icon(Icons.Filled.KeyboardArrowDown, "All chats", tint = Palette.quiet, modifier = Modifier.size(16.dp))
                }
                DropdownMenu(jumpOpen, { jumpOpen = false }, containerColor = Palette.card, shape = RoundedCornerShape(18.dp)) {
                    DropdownMenuItem(
                        text = { Text("All chats", color = Palette.ink, fontWeight = FontWeight.SemiBold) },
                        leadingIcon = { Icon(Icons.Filled.Check, null, tint = Palette.ink, modifier = Modifier.size(16.dp)) },
                        onClick = { jumpOpen = false; radio.look() },
                    )
                    if (view.rooms.isNotEmpty()) {
                        HorizontalDivider(color = Palette.raised)
                        view.rooms.forEach { room ->
                            DropdownMenuItem(
                                text = { Text(if (room.unread > 0u) "${room.name} (${room.unread})" else room.name, color = Palette.ink) },
                                onClick = { jumpOpen = false; radio.look(room = room.id) },
                            )
                        }
                    }
                }
            }
            if (view.pinned.isNotEmpty()) {
                PinnedBar(radio, view.pinned, Modifier.weight(1f))
            } else {
                Spacer(Modifier.weight(1f))
            }
        }
    }
}

/// Pinned agent avatars on the homepage bar: tap to open, long-press and drag left/right to reorder.
@Composable
private fun PinnedBar(radio: Radio, pins: List<uniffi.airband_radio.DeskPin>, modifier: Modifier = Modifier) {
    val density = LocalDensity.current
    val stepPx = with(density) { 42.dp.toPx() }
    val latestPins by rememberUpdatedState(pins)
    var dragging by remember { mutableStateOf<String?>(null) }
    var dragOffset by remember { mutableStateOf(0f) }
    Row(
        modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 4.dp, vertical = 2.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        pins.forEach { pin ->
            val active = dragging == pin.agent
            Box(
                Modifier
                    .zIndex(if (active) 2f else 0f)
                    .graphicsLayer {
                        if (active) {
                            translationX = dragOffset
                            scaleX = 1.12f
                            scaleY = 1.12f
                            alpha = 0.9f
                        }
                    }
                    .clickable { radio.look(agent = pin.agent) }
                    .pointerInput(pin.agent) {
                        detectDragGesturesAfterLongPress(
                            onDragStart = {
                                dragging = pin.agent
                                dragOffset = 0f
                            },
                            onDragEnd = {
                                dragging = null
                                dragOffset = 0f
                            },
                            onDragCancel = {
                                dragging = null
                                dragOffset = 0f
                            },
                            onDrag = { change, amount ->
                                change.consume()
                                dragOffset += amount.x
                                val list = latestPins
                                val idx = list.indexOfFirst { it.agent == pin.agent }
                                if (idx < 0) return@detectDragGesturesAfterLongPress
                                if (dragOffset > stepPx * 0.6f && idx + 1 < list.size) {
                                    radio.desk.movePin(pin.agent, list[idx + 1].agent)
                                    radio.refresh()
                                    dragOffset -= stepPx
                                } else if (dragOffset < -stepPx * 0.6f && idx - 1 >= 0) {
                                    radio.desk.movePin(pin.agent, list[idx - 1].agent)
                                    radio.refresh()
                                    dragOffset += stepPx
                                }
                            },
                        )
                    },
            ) {
                PinnedAgent(pin)
            }
        }
    }
}

/// Paired: the teams, the chat and the bar, one under another. The chat runs on under the buttons: they sit over
/// it, and it fades towards the bottom edge.
@Composable
private fun Below(radio: Radio, view: DeskView) {
    if (view.rooms.size > 1 || view.focus.agent != null || view.focus.room != null || view.pinned.isNotEmpty()) Teams(radio, view)
    // each named agent's picture, and which session each lead runs in, asked of his computers as soon as his agents
    // are known and again as they change: here, on the screen always shown, not only when the agents list is open,
    // so the badges in the chat show their pictures from the start
    val known = remember(view.rooms, view.workers) { view.rooms.flatMap { r -> r.members.map { it.id } } + view.workers.map { it.lead } }
    LaunchedEffect(known) {
        if (view.demo || view.rooms.isEmpty()) return@LaunchedEffect
        kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { radio.desk.definedAgents() } }
        radio.refresh()
    }
    // the blank page takes the chat's place only once it has had nothing in it for a moment: a chat that empties for
    // an instant (a computer reconnecting, a tower updating) keeps where he is in it, not swapped out and back
    val emptyNow = view.feed.isEmpty() && view.sending.isEmpty() && view.takes.isEmpty()
    var empty by remember { mutableStateOf(emptyNow) }
    LaunchedEffect(emptyNow) {
        if (emptyNow == empty) return@LaunchedEffect
        // something to show: at once; nothing: only once it has stayed that way
        if (emptyNow) kotlinx.coroutines.delay(1500)
        empty = emptyNow
    }
    // the microphone recording: the colours rise behind the buttons, from the foot of the screen (Glow.kt)
    val recording = view.mic == MicState.OPEN || view.mic == MicState.REPLY
    if (empty) {
        Box(Modifier.fillMaxSize()) {
            RecordingWash(recording, Modifier.align(Alignment.BottomCenter))
            Column(Modifier.fillMaxSize()) {
                Box(Modifier.weight(1f).fillMaxWidth()) { Blank(radio, view) }
                Foot(radio, view) { Bar(radio, view) }
            }
        }
        return
    }
    var barHeight by remember { mutableStateOf(0.dp) }
    val density = LocalDensity.current
    Box(Modifier.fillMaxSize()) {
        // where he is in each chat, and the way back to the latest (Feed.kt)
        val place = remember { FeedPlace() }
        FeedList(radio, view, place, barHeight)
        RecordingWash(recording, Modifier.align(Alignment.BottomCenter))
        Box(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                .background(Brush.verticalGradient(0f to Palette.ground.copy(alpha = 0f), 0.4f to Palette.ground.copy(alpha = 0.5f), 1f to Palette.ground.copy(alpha = 0.82f)))
                .onSizeChanged { barHeight = with(density) { it.height.toDp() } },
        ) {
            Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                if (view.connecting) Row(Modifier.frosted(CircleShape).padding(horizontal = 12.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                    CircularProgressIndicator(Modifier.size(12.dp), color = Palette.quiet, strokeWidth = 2.dp)
                    Text(Words.desk.connecting, color = Palette.soft, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                } else if (view.unreachable is DeskUnreachable.AllAway) Row(
                    Modifier.heightIn(min = 30.dp).frosted(CircleShape).clickable { radio.reconnect() }.padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(view.cannotReach, color = Palette.ask, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                    Icon(Icons.Filled.Refresh, "Try again", tint = Palette.soft, modifier = Modifier.size(13.dp))
                }
                Foot(radio, view) { Bar(radio, view) }
            }
            // scrolled back: a thin pill at the very bottom takes him to the latest again
            LatestPill(place, !radio.typingOpen && view.feed.isNotEmpty(), Modifier.align(Alignment.BottomCenter))
        }
    }
}

/// Nothing to show, said in the middle of where it would be.
@Composable
private fun Blank(radio: Radio, view: DeskView) {
    Column(Modifier.fillMaxSize().padding(horizontal = 32.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterVertically)) {
        when {
            view.connecting -> {
                CircularProgressIndicator(color = Palette.quiet)
                Text(Words.desk.connecting, color = Palette.quiet, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            }
            view.online -> OnlineBlank(radio, view)
            else -> {
                Icon(Icons.Filled.WifiOff, null, tint = Palette.dim, modifier = Modifier.size(28.dp))
                Text(view.cannotReach, color = Palette.ink, fontSize = 19.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
                Text("Check it’s awake and online.\nThen run airband status on it.", color = Palette.quiet, fontSize = 16.sp, textAlign = TextAlign.Center)
                Row(Modifier.padding(top = 12.dp).heightIn(min = 46.dp).clip(RoundedCornerShape(15.dp)).background(Palette.ink).clickable { radio.reconnect() }.padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Icon(Icons.Filled.Refresh, null, tint = Palette.ground)
                    Text("Try again", color = Palette.ground, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                }
            }
        }
    }
}

/// Nothing paired: how to pair, pasting the link `airband pair` prints, and the demo (FeedView+Top.swift `unpaired`).
@Composable
private fun Unpaired(radio: Radio) {
    val clipboard = LocalClipboardManager.current
    var scanning by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().padding(32.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(18.dp, Alignment.CenterVertically)) {
        Text(Words.howToPair(), color = Palette.quiet, fontSize = 17.sp, textAlign = TextAlign.Center)
        Row(
            Modifier.heightIn(min = 52.dp).clip(RoundedCornerShape(16.dp)).background(Palette.ink).clickable { scanning = true }.padding(horizontal = 26.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(Icons.Filled.QrCodeScanner, null, tint = Palette.ground, modifier = Modifier.size(20.dp))
            Text(Words.scanCode, color = Palette.ground, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
        }
        Text(Words.pasteLink, color = Palette.quiet, fontSize = 15.sp, modifier = Modifier.heightIn(min = 44.dp).clickable {
            val link = clipboard.getText()?.text
            if (link.isNullOrBlank()) radio.tell("Copy the link first.", NoteLevel.WARNING) else radio.pair(link)?.let { radio.tell(it, NoteLevel.ERROR) }
        }.padding(12.dp))
        Text(Words.tryDemo, color = Palette.quiet, fontSize = 15.sp, modifier = Modifier.heightIn(min = 44.dp).clickable { radio.tryDemo() }.padding(12.dp))
        radio.notice?.let { (text, level) -> Text(text, color = if (level == NoteLevel.ERROR) Color(0xFFFF453A) else Palette.quiet, fontSize = 13.sp, textAlign = TextAlign.Center) }
    }
    if (scanning) ScanSheet(radio) { scanning = false }
}

/// The bottom of the chat: what he is told, who he is answering, and the buttons (FeedView+Bar.swift).
@Composable
private fun Bar(radio: Radio, view: DeskView) {
    var typingOpen by radio::typingOpen
    var draft by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf("") }
    // the + panel: the way to attach, and the commands
    var showQuick by remember { mutableStateOf(false) }
    fun redraft(text: String) { draft = text; radio.typing(text, view.composer.agent) }
    // after a send: words nothing could take yet come back to where he typed them, before anything typed since
    fun putBack(back: String?) = redraft(listOf(back ?: "", draft).filter { it.isNotBlank() }.joinToString(" "))
    val context = LocalContext.current
    val allowed = { ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED }
    var afterAllowed by remember { mutableStateOf<(() -> Unit)?>(null) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) afterAllowed?.invoke() else radio.tellMicMissing()
        afterAllowed = null
    }
    val withMic = { then: () -> Unit -> if (allowed()) then() else { afterAllowed = then; ask.launch(Manifest.permission.RECORD_AUDIO) } }
    LaunchedEffect(radio.returnedWords) {
        if (radio.returnedWords.isNotBlank()) {
            redraft(listOf(draft, radio.returnedWords).filter { it.isNotBlank() }.joinToString(" "))
            radio.returnedWords = ""
            typingOpen = true
        }
    }
    LaunchedEffect(radio.typeNow) { if (radio.typeNow) { radio.typeNow = false; typingOpen = true } }
    LaunchedEffect(view.mic) { if (view.mic != MicState.SHUT) typingOpen = false }
    // he pressed send while talking, with words typed before: what he said is sent with them once it is made out
    var sendWhenInBox by remember { mutableStateOf(false) }
    // send pressed while he talked: the box, with what he said after it, is sent, and he stays where he was,
    // talking. Words nothing could take yet open the box again, to send another way.
    fun sendTypedAndSaid() {
        val text = draft
        draft = ""
        radio.send(text) { back -> putBack(back); if (back != null) typingOpen = true }
    }
    // what he said before he moved to the keyboard, made out: after what he has typed since
    LaunchedEffect(view.composer.intoBox) {
        view.composer.intoBox?.let { words ->
            draft += (if (draft.isEmpty() || draft.last().isWhitespace()) "" else " ") + words.text
            radio.inBox(words.turn)
            // he pressed send: all of it goes, what he typed and then what he said
            if (sendWhenInBox) { sendWhenInBox = false; sendTypedAndSaid() } else typingOpen = true
        }
    }
    // he pressed send while talking and nothing he said was made out: what he typed goes on its own
    LaunchedEffect(view.composer.intoBoxWaiting) {
        if (!view.composer.intoBoxWaiting && sendWhenInBox && view.composer.intoBox == null) {
            sendWhenInBox = false
            sendTypedAndSaid()
        }
    }
    val listening = view.mic == MicState.OPEN || view.mic == MicState.REPLY
    // the hint from the speaker button, and the line that says reading aloud is on (Talking.kt)
    val speakerHint = speakerHint(radio, view)
    var joined by remember { mutableStateOf(false) }
    var joinedNote by remember { mutableStateOf(0) }
    Column(Modifier.fillMaxWidth().padding(vertical = 6.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        val menu = view.agentMenu
        if (menu != null && menu.agent == view.focus.agent && uniffi.airband_radio.DeskMenuItem.Stop in menu.items) {
            val state = radio.member(menu.agent)?.first?.state ?: view.workers.firstOrNull { it.id == menu.agent }?.state
            if (state == AgentState.STALLED) {
                androidx.compose.material3.TextButton(onClick = { radio.call("It did not stop.") { radio.desk.stopAgent(menu.agent) } }) {
                    Text("Stop", color = Palette.ink, fontWeight = FontWeight.SemiBold)
                }
            }
        }
        radio.notice?.let { (text, level) ->
            Text(
                text, color = when (level) { NoteLevel.ERROR -> Color(0xFFFF453A); NoteLevel.WARNING -> Color(0xFFFF9F0A); else -> Palette.soft }, fontSize = 13.sp,
                modifier = Modifier.padding(horizontal = 8.dp).fillMaxWidth().frosted(RoundedCornerShape(12.dp)).clickable {
                    // the microphone not allowed: the phone's settings for airband, where it is
                    if (radio.notice === radio.micNotice) context.startActivity(android.content.Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, android.net.Uri.fromParts("package", context.packageName, null)))
                    radio.notice = null
                }.padding(horizontal = 12.dp, vertical = 7.dp),
            )
        }
        view.asking?.let { AskCard(radio, it) }
        view.noWayIn?.let { NoWayIn(radio, it) }
        if (radio.tray.isNotEmpty()) Tray(radio, sends = !listening && !typingOpen)
        // what he pasted, to go with what he says next; the tray's arrow sends both when both are there
        view.composer.pasted?.let { PastedChip(radio, it, sends = !listening && !typingOpen && radio.tray.isEmpty()) }
        ClipboardWatch(radio)
        if (showQuick) QuickPanel(radio, draft, close = { showQuick = false }) {
            // the commands: as if he had typed "/"
            showQuick = false
            redraft("/")
            typingOpen = true
        }
        // the commands and skills of the agent his words go to, while the box holds "/" and the start of a name
        // several agents' at once: each command once per team, with the pile of its agents, and which runs it
        val rows = remember(view.commands) { if (view.commands != null) radio.desk.commandRows() else null }
        if (typingOpen && rows != null) CommandPileList(radio, rows, view.commands?.title ?: "") { text -> redraft(text) }
        else if (typingOpen) view.commands?.let { list ->
            CommandList(radio, list) { picked ->
                // one of another agent's: his words go to that agent now
                picked.agent?.let { a -> if (a.id != view.composer.agent) radio.look(a.room, a.id) }
                redraft(picked.insert)
            }
        }
        // the agents he can send to, while the word he types starts with "@"
        if (typingOpen) view.mentions?.let { list -> MentionList(list) { picked -> redraft(picked.insert) } }
        if (typingOpen) {
            view.composer.sendTo?.let { to ->
                Row(
                    Modifier.frosted(CircleShape).clickable { if (to.undo != null) radio.pick(null) }.padding(horizontal = 12.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    Text("to", color = Palette.soft, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                    val badge = to.badge
                    if (badge != null) Badge(badge, to.colour, 16.dp) else Box(Modifier.size(10.dp).background(Palette.team(to.colour), RoundedCornerShape(3.dp)))
                    Text(to.name, color = Palette.soft, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                    to.undo?.let { Text("· $it", color = Palette.soft, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1) }
                }
            }
            TypingRow(radio, view, draft, ::redraft, showQuick, { showQuick = !showQuick }, talk = { withMic { showQuick = false; typingOpen = false; radio.talk() } }, close = { showQuick = false; typingOpen = false }) {
                showQuick = false
                // the box empties at once; words nothing could take yet come back to it
                val text = draft
                draft = ""
                radio.send(text) { back -> putBack(back); if (back != null) it() }
            }
        } else {
            // while the panel is open it rests on the buttons: the line above them waits until it closes
            if (!showQuick) TalkingStatus(radio, view)
            if (!showQuick && draft.isNotBlank()) {
                Text(if (listening) "Tap \u2191 to send this with what you typed" else "What you typed is kept",
                    color = Palette.soft, fontSize = 13.sp, modifier = Modifier.clickable(enabled = !listening) { typingOpen = true })
            }
            // what the speaker does, once: a line of its own above the buttons, so it covers none of them
            if (speakerHint.first && !listening && !showQuick) SpeakerPop(speakerHint.second)
            Box(Modifier.fillMaxWidth()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
                // +: attach; while he talks, the way out: a cross that closes the microphone and sends nothing
                val cancellable = view.mic != MicState.SHUT
                Box {
                Box(
                    Modifier.size(56.dp).then(if (cancellable || showQuick) Modifier.clip(CircleShape).background(Palette.ink) else Modifier.frosted(CircleShape))
                        .clickable { if (cancellable) radio.cancelTalk() else showQuick = !showQuick },
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Filled.Add, if (cancellable) "Cancel" else "Attach", tint = if (cancellable || showQuick) Palette.ground else Palette.ink, modifier = Modifier.size(28.dp).rotate(if (cancellable || showQuick) 45f else 0f)) }
                // something copied and not yet pasted: a small paste button over its corner (Paste.kt)
                if (view.composer.paste && !listening && !cancellable) PasteOffer(radio, Modifier.align(Alignment.TopEnd).offset(x = 27.dp, y = (-27).dp))
                }
                Spacer(Modifier.weight(1f))
                // reading aloud, hands free: as large as the microphone beside it. Green while it is on. While he
                // talks its place is the way to add a photo or a video to what he is saying
                if (listening) AttachButton(radio) else Box(Modifier.size(96.dp, 112.dp), contentAlignment = Alignment.Center) {
                    Box(
                        Modifier.size(88.dp).then(if (view.calling) Modifier.clip(CircleShape).background(Palette.signal) else Modifier.frosted(CircleShape))
                            .clickable {
                                if (!view.calling) withMic { radio.setCalling(true); joinedNote += 1; joined = true }
                                else { radio.setCalling(false); joined = false }
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            if (view.calling) Icons.AutoMirrored.Filled.VolumeUp else Icons.AutoMirrored.Filled.VolumeOff,
                            if (view.calling) "Stop reading aloud" else labelWords(ButtonWords.READ_ALOUD),
                            tint = if (view.calling) Palette.ground else Palette.ink, modifier = Modifier.size(34.dp),
                        )
                    }
                }
                Spacer(Modifier.weight(1f))
                // the microphone: open, it is the send button; nothing goes until he taps it
                val waiting = !view.micOpens && !listening
                Box(Modifier.size(104.dp, 112.dp), contentAlignment = Alignment.Center) {
                    val readying = view.micReadying
                    // the listening model he chose is getting ready: how far, around the microphone
                    if (readying != null) MicRing(readying, modifier = Modifier.size(102.dp))
                    else if (listening) Box(Modifier.size(104.dp).clip(CircleShape).background(Palette.signal.copy(alpha = 0.25f)))
                    Box(
                        Modifier.size(88.dp).clip(CircleShape).background(if (listening) Palette.signal else if (waiting) Palette.raised else Palette.ink)
                            .clickable(enabled = !waiting) { showQuick = false; if (listening && draft.isNotBlank()) { sendWhenInBox = true; radio.recordToKeyboard() } else if (listening) radio.talk() else withMic { radio.talk() } },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(if (listening) Icons.Filled.ArrowUpward else Icons.Filled.Mic, if (listening && draft.isNotBlank()) "Send it with what you typed" else if (listening) "Send what you said" else labelWords(ButtonWords.TALK), tint = if (waiting) Palette.soft else Palette.ground, modifier = Modifier.size(38.dp))
                    }
                }
                Spacer(Modifier.weight(1f))
                // the keyboard; while he talks, what he said so far goes into the box to carry on typing
                Box(Modifier.size(56.dp).frosted(CircleShape).clickable { if (listening) radio.recordToKeyboard(); typingOpen = true }, contentAlignment = Alignment.Center) {
                    Icon(Icons.Filled.Keyboard, "Type", tint = Palette.ink, modifier = Modifier.size(24.dp))
                }
            }
            // said once when he joins, then gone: what the green button now does
            JoinedNote(joinedNote, joined, { joined = false }, Modifier.align(Alignment.TopCenter).offset(y = (-30).dp))
            }
        }
    }
}

/// One quiet line above the buttons: what he is saying, who he is answering, or what the radio is doing. Before
/// his first words to nobody in particular, the hint of how to reach one agent, or start one.
@Composable
private fun TalkingStatus(radio: Radio, view: DeskView) {
    val micOpen = view.mic == MicState.OPEN
    val readying = view.micReadying
    // what the voice is saying, the words lighting up as it says them
    val caption = radio.caption
    if (caption != null && radio.hearing.isEmpty() && !micOpen) { CaptionLine(radio, caption); return }
    if (radio.hearing.isNotEmpty()) {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            // whoever it goes to
            view.composer.to?.let { aim ->
                Row(Modifier.frosted(CircleShape).padding(horizontal = 10.dp, vertical = 3.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    Text("to", color = Palette.soft, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                    view.composer.agent?.let { radio.member(it) }?.let { (a, t) -> Badge(a.badge, t.colour, 16.dp) }
                    Text(aim, color = Palette.soft, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                }
            }
            // his own words, as he says them; a tap closes the microphone and puts them in the box to finish by hand
            Text(
                "\u201C${radio.hearing}\u201D", color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                modifier = Modifier.padding(horizontal = 8.dp).fillMaxWidth().frosted(RoundedCornerShape(16.dp), 0.8f).clickable { radio.recordToKeyboard() }.padding(horizontal = 14.dp, vertical = 4.dp),
            )
            // still on their way to the listening service: said quietly under them
            Text(if (radio.behind != null) "Catching up\u2026" else " ", color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.Medium)
        }
        return
    }
    if (micOpen && !view.micOpens && readying != null) {
        // talking before the listening model is ready, with nothing to hear him meanwhile: what he says is kept, and
        // heard once it is
        Text(
            readying.talking, color = Palette.soft, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 2, textAlign = TextAlign.Center,
            modifier = Modifier.padding(horizontal = 8.dp).fillMaxWidth().frosted(RoundedCornerShape(16.dp), 0.8f).padding(horizontal = 14.dp, vertical = 5.dp),
        )
        return
    }
    val hint = view.composer.hint
    if ((micOpen || (Dev.on && Dev.micHint)) && hint != null && radio.micHintDue) MicHint(radio, hint)
    val line = view.composer.line ?: when (val s = radio.status) {
        is RadioStatus.Listening -> "listening \u00B7 tap to send"
        is RadioStatus.Sending -> "sending"
        is RadioStatus.Speaking -> s.callsign ?: "airband"
        else -> readying?.line
    }
    Row(
        Modifier.height(26.dp).then(if (line != null) Modifier.frosted(CircleShape) else Modifier).clickable { if (view.mic == MicState.SHUT) radio.pick(null) }.padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        val agent = view.composer.agent
        if (view.composer.showsTo && agent != null) radio.member(agent)?.let { (a, t) -> Badge(a.badge, t.colour, 16.dp) }
        Text(line ?: " ", color = if (line == null) Palette.quiet else Palette.soft, fontSize = 14.sp, fontWeight = FontWeight.Medium)
    }
}

/// Where his words will show, quieter than they will be: name an agent, with one of his as the example; or, with
/// none to name, say what to work on (Hints.swift).
@Composable
private fun MicHint(radio: Radio, hint: uniffi.airband_radio.DeskMicHint) {
    val example = hint.example?.let { "e.g. \u201C$it, check the tests\u201D" } ?: "e.g. \u201Cclone github.com/you/app and fix the sign-in\u201D"
    // his first words take its place: he has used it once more
    DisposableEffect(Unit) { onDispose { if (radio.hearing.isNotEmpty()) radio.spokeWithMicHint() } }
    Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 4.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(3.dp)) {
        val style = androidx.compose.ui.text.font.FontStyle.Italic
        Text(if (hint.example == null) "Hint: say what to work on, and where" else "Hint: say an agent\u2019s name to talk to it directly", color = Palette.ink.copy(alpha = 0.45f), fontSize = 15.sp, fontStyle = style, textAlign = TextAlign.Center)
        Text(example, color = Palette.ink.copy(alpha = 0.45f), fontSize = 15.sp, fontStyle = style, textAlign = TextAlign.Center)
    }
}

/// How far the listening model he chose has got: a ring around the microphone, the step it is on pulsing ahead of
/// what is done.
@Composable
fun MicRing(readying: uniffi.airband_radio.Readying, width: Dp = 5.dp, modifier: Modifier = Modifier) {
    val pulse by androidx.compose.animation.core.rememberInfiniteTransition(label = "ring").animateFloat(
        0.15f, 0.5f, androidx.compose.animation.core.infiniteRepeatable(androidx.compose.animation.core.tween(1000), androidx.compose.animation.core.RepeatMode.Reverse), label = "pulse",
    )
    androidx.compose.foundation.Canvas(modifier) {
        val w = width.toPx()
        val inset = w / 2
        val box = androidx.compose.ui.geometry.Size(size.width - w, size.height - w)
        val at = androidx.compose.ui.geometry.Offset(inset, inset)
        drawArc(Palette.raised, 0f, 360f, false, at, box, style = androidx.compose.ui.graphics.drawscope.Stroke(w))
        val done = readying.done.toFloat(); val ends = readying.stepEnds.toFloat()
        if (ends > done) drawArc(Palette.signal.copy(alpha = pulse), -90f + done * 360f, (ends - done) * 360f, false, at, box, style = androidx.compose.ui.graphics.drawscope.Stroke(w))
        drawArc(Palette.signal, -90f, done * 360f, false, at, box, style = androidx.compose.ui.graphics.drawscope.Stroke(w, cap = androidx.compose.ui.graphics.StrokeCap.Round))
    }
}

/// The box he types in, with the way to attach and the button that sends; empty, it is the way back to talking.
/// While the keyboard is up, a small button over the far right puts it down.
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun TypingRow(radio: Radio, view: DeskView, draft: String, onDraft: (String) -> Unit, plusOpen: Boolean, plus: () -> Unit, talk: () -> Unit, close: () -> Unit, send: (notSent: () -> Unit) -> Unit) {
    val focus = remember { FocusRequester() }
    val focusManager = androidx.compose.ui.platform.LocalFocusManager.current
    LaunchedEffect(Unit) { focus.requestFocus() }
    val keyboard = androidx.compose.foundation.layout.WindowInsets.isImeVisible
    // the keyboard coming up, however it was brought up, closes what lies over the chat (the live panel, the list
    // of agents), so the two are never on screen at once
    LaunchedEffect(keyboard) {
        if (!keyboard) return@LaunchedEffect
        if (radio.liveOpen) radio.showLive(false)
        if (radio.view?.agentsOpen == true) radio.showAgents(false)
    }
    var boxSend by followBoxSend(view, draft)
    // what he pasted or attached is something to send with nothing typed
    val empty = draft.isBlank() && radio.tray.isEmpty() && view.composer.pasted == null
    // what he just sent shows on the button until it has gone; anything typed meanwhile is sent as usual
    val shows = if (empty) boxSend else null
    Box(Modifier.fillMaxWidth()) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Box(Modifier.size(54.dp).clip(CircleShape).background(if (plusOpen) Palette.ink else Palette.field).clickable(onClick = plus), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.Add, "Attach", tint = if (plusOpen) Palette.ground else Palette.ink, modifier = Modifier.size(24.dp).rotate(if (plusOpen) 45f else 0f))
        }
        Box(Modifier.weight(1f).heightIn(min = 54.dp).frosted(RoundedCornerShape(27.dp), 0.8f).padding(horizontal = 14.dp, vertical = 14.dp), contentAlignment = Alignment.CenterStart) {
            if (draft.isEmpty()) Text(view.composer.placeholder, color = Palette.quiet, fontSize = 17.sp)
            BasicTextField(draft, onDraft, Modifier.fillMaxWidth().focusRequester(focus), textStyle = TextStyle(color = Palette.ink, fontSize = 17.sp, fontFamily = Inter), cursorBrush = SolidColor(Palette.signal), maxLines = 4)
        }
        SendButton(view, empty, shows) {
            if (shows == BoxSend.FAILED && view.sending.isNotEmpty()) {
                boxSend = BoxSend.GOING
                radio.sendAgain(view.sending.last())
            } else if (empty) {
                // nothing typed: back to talking
                focusManager.clearFocus()
                close()
            } else {
                boxSend = BoxSend.GOING
                send { boxSend = null }
            }
        }
    }
    // not over a list that is open above the box, or the + panel
    if (keyboard && view.commands == null && view.mentions == null && !plusOpen) {
        Box(Modifier.align(Alignment.TopEnd).padding(end = 66.dp).offset(y = -(44.dp + if (view.composer.sendTo != null) 44.dp else 10.dp)).size(44.dp).frosted(CircleShape).clickable(enabled = view.micOpens, onClick = talk), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.Mic, "Back to talking", tint = Palette.ink)
        }
        HideKeyboard(
        Modifier.align(Alignment.TopEnd).padding(end = 13.dp).offset(y = -(44.dp + if (view.composer.sendTo != null) 44.dp else 10.dp)),
    ) { focusManager.clearFocus() }
    }
    }
}

/// What the + opens above the buttons: the way to attach, and the commands. The commands are there while the box
/// is empty or names one: what is in the box would be lost to a "/".
@Composable
private fun QuickPanel(radio: Radio, draft: String, close: () -> Unit, commands: () -> Unit) {
    BackHandler(onBack = close)
    Column(Modifier.padding(horizontal = 8.dp).fillMaxWidth().clip(RoundedCornerShape(26.dp)).background(Palette.card).padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        RecentStrip(radio, done = close)
        AttachTiles(radio, done = close)
        if (draft.isBlank() || draft.startsWith("/")) radio.view?.composer?.commandsTitle?.takeIf { it.isNotEmpty() }?.let { CommandsTile(it, commands) }
    }
}
