package dev.airband.app

// Everyone, each team, and each agent in it, as a list to pick from (AgentsMenu.swift): what he picks is all the
// feed shows, and who hears what he says next. Each row carries the same dot as the teams bar. Hold an agent for
// what can be done with it; Settings stays at the foot.

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Terminal
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.DeskMenuItem
import uniffi.airband_radio.DeskAgentMenu
import uniffi.airband_radio.AgentState
import uniffi.airband_radio.DeskComputer
import uniffi.airband_radio.DeskGivenBack
import uniffi.airband_radio.DeskMember
import uniffi.airband_radio.DeskRoom
import uniffi.airband_radio.DeskTeamPick
import uniffi.airband_radio.DeskView

/// One of the questions the menu asks before it acts, while it is open.
internal sealed interface Asking {
    data class RenameTeam(val room: DeskRoom) : Asking
    data class RenameAgent(val agent: DeskMember) : Asking
    data class NewTeam(val agent: DeskMember) : Asking
    data class Restart(val id: String, val question: uniffi.airband_radio.DeskRestartQuestion) : Asking
    data class End(val id: String, val callsign: String) : Asking
    data class MoveTo(val agent: DeskMember, val to: DeskComputer) : Asking
    data class GivenBack(val given: DeskGivenBack) : Asking
    data class TakeOver(val agent: DeskMember) : Asking
}

@Composable
fun Drawer(radio: Radio, view: DeskView, openSettings: () -> Unit) {
    // the chat behind, dimmed; a tap on it closes the list
    AnimatedVisibility(view.agentsOpen, enter = fadeIn(), exit = fadeOut()) {
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.45f)).clickable { radio.showAgents(false) })
    }
    AnimatedVisibility(view.agentsOpen, enter = slideInHorizontally { -it }, exit = slideOutHorizontally { -it }) {
        AgentsPanel(radio, view, openSettings, pinned = false)
    }
}

/// The teams and agents, and Settings at the foot: over the chat on a phone, or kept open down the left of a wide
/// screen (an unfolded phone, a tablet), as an iPad keeps it (`pinned`).
@Composable
fun AgentsPanel(radio: Radio, view: DeskView, openSettings: () -> Unit, pinned: Boolean) {
    val close = { if (!pinned) radio.showAgents(false) }
    run {
        var asking by remember { mutableStateOf<Asking?>(null) }
        var definedOpen by remember { mutableStateOf(false) }
        if (definedOpen) DefinedAgentsDialog(radio) { definedOpen = false }
        var archivedOpen by remember { mutableStateOf(false) }
        var hiddenOpen by remember { mutableStateOf(false) }
        val focus = view.focus
        val pick = { room: String?, agent: String? -> radio.look(room, agent); close() }
        // an agent held and dragged onto a team joins it; why it did not, in the core's words, said where he dropped it
        val drag = remember { AgentDrag() }
        var notMoved by remember { mutableStateOf<String?>(null) }
        var origin by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
        Box(Modifier.fillMaxHeight().width(320.dp).onGloballyPositioned { origin = it.positionInRoot() }) {
        Column(Modifier.fillMaxHeight().width(320.dp).background(if (pinned) Palette.card else Palette.ground)) {
            // built lazily, the workers grouped once for the whole list: a long list is not laid out at once
            val workers = remember(view.workers) { Workers(view.workers) }
            var leadsOpen by remember { mutableStateOf(setOf<String>()) }
            LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 18.dp, bottom = 10.dp)) {
                item(key = "all") { MenuRow(null, "all agents", strong = true, on = focus.room == null && focus.agent == null, inset = 0.dp) { pick(null, null) } }
                view.listed.forEach { room ->
                    item(key = "room:" + room.id) {
                        Box(Modifier.padding(top = 4.dp).dropOn(drag, "room:" + room.id, room.id).dropRing(drag.over == room.id, room.colour)) {
                            TeamRow(radio, view, room, on = focus.room == room.id && focus.agent == null, onRename = { asking = Asking.RenameTeam(room) }) {
                                // a second tap on the one he is looking at goes back to everyone
                                val was = focus.room == room.id && focus.agent == null
                                pick(if (was) null else room.id, null)
                            }
                        }
                    }
                    room.members.forEach { agent ->
                        item(key = "agent:" + agent.id) {
                            AgentRow(radio, view, room, agent, on = focus.agent == agent.id, ask = { asking = it }, drag = drag, refused = { notMoved = it }) {
                                pick(room.id, if (focus.agent == agent.id) null else agent.id)
                            }
                        }
                        workers.byAgent[agent.id]?.forEach { worker ->
                            item(key = "worker:" + worker.id) {
                                AgentCard(radio, worker.agentCard, room.colour, Modifier.padding(start = 22.dp).clickable { pick(null, worker.id) }, selected = focus.agent == worker.id)
                            }
                        }
                    }
                }
                workers.leads.forEach { lead ->
                    val reports = workers.byLead[lead].orEmpty()
                    val expanded = lead in leadsOpen
                    item(key = "lead:" + lead) {
                        MenuRow(null, lead + " (" + reports.size + ")", strong = true, on = false, inset = 0.dp) { leadsOpen = if (expanded) leadsOpen - lead else leadsOpen + lead }
                    }
                    if (expanded) reports.forEach { worker ->
                        item(key = "worker:" + worker.id) {
                            AgentCard(radio, worker.agentCard, null, Modifier.padding(start = 22.dp).clickable { pick(null, worker.id) }, selected = focus.agent == worker.id)
                        }
                    }
                }
                if (view.online) item(key = "new") {
                    Row(
                        Modifier.padding(top = 6.dp).fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(14.dp))
                            .clickable { radio.askNewAgent(focus.room) }.padding(horizontal = 14.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Icon(Icons.Filled.Add, null, tint = Palette.soft, modifier = Modifier.size(18.dp))
                        Text("New chat", color = Palette.soft, fontSize = 16.sp, fontWeight = FontWeight.Medium)
                    }
                }
                // the agents he put away, faded, at the very foot: closed until he opens it
                item(key = "archived") {
                    PutAway("Archived", view.archived, archivedOpen, top = 14.dp, focus.agent, { archivedOpen = !archivedOpen }, radio, hidden = false, ask = { asking = it }) { pick(null, it) }
                }
                // the agents he hid, apart from the ones he put away: not followed at all, still running
                item(key = "hidden") {
                    PutAway("Hidden", view.hidden, hiddenOpen, top = 6.dp, focus.agent, { hiddenOpen = !hiddenOpen }, radio, hidden = true, ask = { asking = it }) { pick(null, it) }
                }
            }
            MenuRow(null, "Agents", strong = true, on = false, inset = 0.dp) { definedOpen = true }
            // Settings stays at the bottom, whatever the list above it is scrolled to
            Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.raised))
            Row(
                Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable { close(); openSettings() }.padding(horizontal = 26.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Icon(Icons.Outlined.Settings, null, tint = Palette.ink, modifier = Modifier.size(22.dp))
                Text("Settings", color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.Medium)
            }
        }
        DragChip(drag, origin)
        }
        asking?.let { Ask(radio, it) { asking = null } }
        notMoved?.let { why ->
            AlertDialog({ notMoved = null }, { TextButton({ notMoved = null }) { Text("OK", color = Palette.ink) } }, title = { Text(why) }, containerColor = Palette.card)
        }
    }
}

/// One row of the list (AgentsMenu.swift `row`): its dot, its badge or its team's colour, its name with the model
/// and what it is doing small under it, and a tick on the one he is looking at.
@Composable
@OptIn(ExperimentalFoundationApi::class)
private fun MenuRow(
    dot: AgentState?, title: String, strong: Boolean, on: Boolean, inset: Dp, reserve: Dp = 0.dp, colour: UByte? = null, badge: String? = null,
    avatar: (@Composable () -> Unit)? = null, lead: String = "", engine: List<String> = emptyList(), doing: String? = null, onHold: (() -> Unit)? = null, onTap: () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(14.dp)).background(if (on) Palette.card else Color.Transparent)
            .combinedClickable(onLongClick = onHold, onClick = onTap).padding(start = 14.dp + inset, end = 14.dp + reserve),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (dot != null) StateDot(dot)
        // an agent's badge on its team's colour; a team's own row carries the colour as a small mark
        if (avatar != null) avatar() else if (colour != null && badge != null) Badge(badge, colour) else if (colour != null) Box(Modifier.size(10.dp).background(Palette.team(colour), RoundedCornerShape(3.dp)))
        Column(Modifier.weight(1f)) {
            Text(title, color = Palette.ink, fontSize = 17.sp, fontWeight = if (strong) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (lead.isNotEmpty() || engine.isNotEmpty() || doing != null) {
                // one line, always: the model stays, and while it works what follows gives way to what it is doing
                Row {
                    if (lead.isNotEmpty() && doing == null) Text("$lead · ", color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                    if (doing != null) Text(doing, color = Palette.signal.copy(alpha = 0.9f), fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    else Text(engine.joinToString(" · "), color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        if (on) Icon(Icons.Filled.Check, null, tint = Palette.signal, modifier = Modifier.size(18.dp))
    }
}

/// A team's row, with its rename on a hold and a new agent for it at the end.
@Composable
private fun TeamRow(radio: Radio, view: DeskView, room: DeskRoom, on: Boolean, onRename: () -> Unit, onTap: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Box {
        MenuRow(room.state, room.name, strong = true, on = on, inset = 0.dp, reserve = 40.dp, colour = room.colour, onHold = { menu = true }, onTap = onTap)
        // a new agent for this team: the New agent card, filled in as the team has it
        Box(Modifier.align(Alignment.CenterEnd).padding(end = 6.dp)) {
            Box(Modifier.clip(CircleShape).clickable { radio.askNewAgent(room.id) }) {
                RoundIcon(Icons.Filled.Add, 34.dp, 17.dp, description = "New chat in ${room.name}")
            }
        }
        DropdownMenu(menu, { menu = false }, containerColor = Palette.card) {
            DropdownMenuItem({ Text("Rename team", color = Palette.ink) }, { menu = false; onRename() })
            DropdownMenuItem({ Text("Org & comms", color = Palette.ink) }, { menu = false; radio.orgAsk = room })
        }
    }
}

/// An agent's row: its pin and its tool at the end; held, everything that can be done with it.
@Composable
private fun AgentRow(radio: Radio, view: DeskView, room: DeskRoom, agent: DeskMember, on: Boolean, ask: (Asking) -> Unit, drag: AgentDrag, refused: (String) -> Unit, onTap: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    val desk = radio.desk
    val doing = agent.takingOverLine ?: agent.doing
    // held, its menu; held and moved, it is dragged, and dropped on a team (or one of its agents) it joins that team
    Box(Modifier.dropOn(drag, "agent:" + agent.id, room.id).holdOrDrag(
        onHold = { menu = true },
        onDragStart = { menu = false; drag.agent = agent to room.colour; drag.at = it },
        onDrag = { drag.at = it },
        onDrop = {
            val to = drag.over
            drag.agent = null
            if (to != null && to != room.id) radio.work({ desk.moveAgent(agent.id, DeskTeamPick.Room(to)) }) { wrong -> wrong?.let(refused) }
        },
        onCancel = { drag.agent = null },
    )) {
        MenuRow(
            agent.state, agent.agentCard.name, strong = false, on = on, inset = 22.dp, reserve = agent.marksWidth(), colour = room.colour, badge = agent.badge,
            avatar = { AgentAvatar(radio, agent.agentCard, room.colour) }, engine = listOf(agent.agentCard.line), doing = doing ?: agent.agentCard.workingOn, onTap = onTap,
        )
        // how far along its task list is (a tap for the list); which tool it is, and which computer it is on when there
        // are several; then its pin last, at the edge, away from the marks a tap on the row passes over
        Row(Modifier.align(Alignment.CenterEnd).padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            TasksButton(agent.tasks)
            AgentMarks(view, agent)
            Box(Modifier.size(24.dp, 44.dp).clickable { radio.call("It was not pinned.") { if (agent.pinned) desk.unpin(agent.id) else desk.pin(agent.id) } }, contentAlignment = Alignment.Center) {
                Icon(if (agent.pinned) Icons.Filled.PushPin else Icons.Outlined.PushPin, if (agent.pinned) "Unpin ${agent.callsign}" else "Pin ${agent.callsign}", tint = if (agent.pinned) Palette.ink else Palette.dim, modifier = Modifier.size(15.dp))
            }
        }
        DropdownMenu(menu, { menu = false }, containerColor = Palette.card) {
            val item = @Composable { label: String, colour: Color, act: () -> Unit -> DropdownMenuItem({ Text(label, color = colour) }, { menu = false; act() }) }
            item(if (agent.pinned) "Unpin" else "Pin", Palette.ink) { radio.call("It was not pinned.") { if (agent.pinned) desk.unpin(agent.id) else desk.pin(agent.id) } }
            val defined = agent.definedAs
            if (defined != null) item("Edit agent", Palette.ink) { radio.editAgentAsk = defined }
            else if (agent.renames) item("Rename", Palette.ink) { ask(Asking.RenameAgent(agent)) }
            view.rooms.filter { it.id in agent.moveTo }.forEach { other -> item("Move to ${other.name}", Palette.ink) { radio.call("It was not moved.") { desk.moveAgent(agent.id, DeskTeamPick.Room(other.id)) } } }
            if (agent.cannotMove.isNotEmpty()) DropdownMenuItem({ Text(agent.cannotMove, color = Palette.quiet, fontSize = 13.sp) }, {}, enabled = false)
            // its whole session to another of his computers: asked first, with its work or without
            agent.moveToComputers.forEach { c -> item("Move to ${c.name}", Palette.ink) { ask(Asking.MoveTo(agent, c)) } }
            item("New team", Palette.ink) { ask(Asking.NewTeam(agent)) }
            if (!agent.held && !agent.beingTakenOver) item("Take over from the terminal", Palette.ink) { ask(Asking.TakeOver(agent)) }
            if (agent.canStop) item("Stop", Palette.ink) { radio.call("It did not stop.") { desk.stopAgent(agent.id) } }
            if (agent.givesBack) item("Give back to the terminal", Palette.ink) { radio.call("It was not given back.") { val given = desk.giveBack(agent.id); android.os.Handler(android.os.Looper.getMainLooper()).post { ask(Asking.GivenBack(given)) } } }
            if (agent.archives) {
                item("Archive", Palette.ink) { radio.call("It was not archived.") { desk.archiveAgent(agent.id, true) } }
                item("Hide", Palette.ink) { radio.call("It was not hidden.") { desk.hideAgent(agent.id, true) } }
            }
            if (agent.ends) item("End this agent", Color(0xFFFF453A)) { ask(Asking.End(agent.id, agent.callsign)) }
        }
    }
}

/// The workers of agent teams, grouped once for the list: under the agent listed as their lead, or by the name of a
/// lead listed nowhere he can see, those leads in the order first seen.
private class Workers(reports: List<uniffi.airband_radio.DeskReport>) {
    val byAgent = mutableMapOf<String, MutableList<uniffi.airband_radio.DeskReport>>()
    val byLead = mutableMapOf<String, MutableList<uniffi.airband_radio.DeskReport>>()
    val leads = mutableListOf<String>()
    init {
        reports.forEach { r ->
            val under = r.under
            if (under != null) byAgent.getOrPut(under) { mutableListOf() }.add(r)
            else {
                if (r.lead !in byLead) leads.add(r.lead)
                byLead.getOrPut(r.lead) { mutableListOf() }.add(r)
            }
        }
    }
}

/// Forget agents he put away or hid, for good: they leave his lists, and one his computer runs is ended. Looking at
/// one of them, he is taken back to everyone.
private fun remove(radio: Radio, agents: List<String>) {
    if (radio.view?.focus?.agent in agents) radio.look()
    radio.call("It was not removed.") { radio.desk.removeAgents(agents) }
}

/// The agents he put away (`hidden` false), or hid: a faded heading with how many, and the list under it when he
/// opens it. Each holds its menu (Unarchive, or what the core lists for a hidden one; and Remove); Remove all, asked
/// first, is the list's last row.
@Composable
private fun PutAway(title: String, agents: List<uniffi.airband_radio.DeskArchived>, open: Boolean, top: Dp, only: String?, toggle: () -> Unit, radio: Radio, hidden: Boolean, ask: (Asking) -> Unit, pick: (String) -> Unit) {
    if (agents.isEmpty()) return
    var removingAll by remember { mutableStateOf(false) }
    Column {
        Row(
            Modifier.padding(top = top).fillMaxWidth().heightIn(min = 44.dp).alpha(0.7f).clickable(onClick = toggle).padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Icon(if (open) Icons.Filled.KeyboardArrowDown else Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = Palette.soft, modifier = Modifier.size(16.dp))
            Text(title, color = Palette.soft, fontSize = 15.sp, fontWeight = FontWeight.Medium)
            Text("${agents.size}", color = Palette.dim, fontSize = 13.sp, fontWeight = FontWeight.Medium)
        }
        if (open) {
            agents.forEach { a ->
                var menu by remember(a.id) { mutableStateOf<List<DeskMenuItem>?>(null) }
                Box {
                    Box(Modifier.alpha(0.55f)) {
                        MenuRow(null, a.callsign, strong = false, on = only == a.id, inset = 22.dp, badge = a.badge,
                            onHold = { menu = if (hidden) radio.desk.hiddenAgentMenu(a.id)?.items else listOf(DeskMenuItem.Unarchive, DeskMenuItem.Remove) }) { pick(a.id) }
                    }
                    if (menu != null) DropdownMenu(true, { menu = null }, containerColor = Palette.card) {
                        menu?.forEach { item ->
                            when (item) {
                                is DeskMenuItem.Show -> DropdownMenuItem({ Text("Show") }, { menu = null; radio.call("It was not shown.") { radio.desk.hideAgent(a.id, false) } })
                                is DeskMenuItem.Archive -> DropdownMenuItem({ Text("Archive") }, { menu = null; radio.call("It was not archived.") { radio.desk.archiveAgent(a.id, true) } })
                                is DeskMenuItem.Unarchive -> DropdownMenuItem({ Text("Unarchive") }, { menu = null; radio.call("It was not brought back.") { radio.desk.archiveAgent(a.id, false) } })
                                is DeskMenuItem.End -> DropdownMenuItem({ Text("End\u2026", color = Color(0xFFFF453A)) }, { menu = null; ask(Asking.End(a.id, a.callsign)) })
                                is DeskMenuItem.Remove -> DropdownMenuItem({ Text("Remove", color = Color(0xFFFF453A)) }, { menu = null; remove(radio, listOf(a.id)) })
                                else -> Unit
                            }
                        }
                    }
                }
            }
            Text(
                "Remove all", color = Palette.ask, fontSize = 14.sp, fontWeight = FontWeight.Medium,
                modifier = Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(RoundedCornerShape(14.dp)).clickable { removingAll = true }
                    .padding(start = 36.dp, end = 14.dp).wrapContentHeight(Alignment.CenterVertically),
            )
        }
    }
    if (removingAll) AlertDialog(
        { removingAll = false },
        {
            TextButton({
                removingAll = false
                if (agents.any { it.id == only }) radio.look()
                radio.call("They were not removed.") { radio.desk.removeAllPutAway(hidden) }
            }) { Text("Remove all", color = Color(0xFFFF453A)) }
        },
        dismissButton = { TextButton({ removingAll = false }) { Text("Cancel", color = Palette.soft) } },
        title = { Text(if (hidden) "Remove every hidden chat?" else "Remove every archived chat?") },
        text = { Text("They leave this list for good. One still running on your computer is ended.") },
        containerColor = Palette.card,
    )
}

/// The questions the menu asks before it acts, as the iPhone's alerts ask them.
@Composable
internal fun Ask(radio: Radio, asking: Asking, done: () -> Unit) {
    val desk = radio.desk
    val initialName by remember(asking) {
        mutableStateOf(when (asking) { is Asking.RenameTeam -> asking.room.name; is Asking.RenameAgent -> asking.agent.callsign; else -> "" })
    }
    var value by remember(asking) { mutableStateOf(androidx.compose.ui.text.input.TextFieldValue(initialName, androidx.compose.ui.text.TextRange(0, initialName.length))) }
    val name = value.text
    val clipboard = LocalClipboardManager.current
    val field = @Composable { OutlinedTextField(value, { value = it }, singleLine = true, label = { Text("Name") }) }
    val button = @Composable { label: String, colour: Color, act: () -> Unit -> TextButton({ done(); act() }) { Text(label, color = colour) } }
    val cancel = @Composable { TextButton(done) { Text("Cancel", color = Palette.soft) } }
    when (asking) {
        is Asking.RenameTeam -> AlertDialog(done, { button("Rename", Palette.ink) { radio.call("It was not renamed.") { desk.renameTeam(asking.room.id, name) } } }, dismissButton = cancel,
            title = { Text("Rename team") }, text = { Column { Text("Its agents keep working in it."); field() } }, containerColor = Palette.card)
        is Asking.RenameAgent -> AlertDialog(done, { button("Rename", Palette.ink) { radio.call("It was not renamed.") { desk.renameAgent(asking.agent.id, name) } } }, dismissButton = cancel,
            title = { Text("Rename agent") }, text = { Column { Text("Say this name to talk to it."); field() } }, containerColor = Palette.card)
        is Asking.NewTeam -> AlertDialog(done, { button("Move", Palette.ink) { radio.call("It was not moved.") { desk.moveAgent(asking.agent.id, DeskTeamPick.New(name)) } } }, dismissButton = cancel,
            title = { Text("New team") }, text = { Column { Text("${asking.agent.callsign} moves to it."); field() } }, containerColor = Palette.card)
        is Asking.Restart -> AlertDialog(done, { button(asking.question.confirm, Color(0xFFFF453A)) { radio.call("The chat did not restart.") { desk.restartAgent(asking.id) } } }, dismissButton = cancel,
            title = { Text(asking.question.title) }, text = asking.question.note?.let { { Text(it) } }, containerColor = Palette.card)
        is Asking.End -> AlertDialog(done, { button("End", Color(0xFFFF453A)) { radio.call("It was not ended.") { desk.endAgent(asking.id) } } }, dismissButton = cancel,
            title = { Text("End ${asking.callsign}?") }, containerColor = Palette.card)
        is Asking.MoveTo -> {
            val from = asking.agent.station?.let { s -> radio.view?.stations?.firstOrNull { it.id == s }?.name } ?: "its computer"
            AlertDialog(done, {
                Row {
                    button("With its work", Palette.ink) { radio.call("It was not moved.") { desk.moveToComputer(asking.agent.id, asking.to.id, true) } }
                    button("Conversation only", Palette.ink) { radio.call("It was not moved.") { desk.moveToComputer(asking.agent.id, asking.to.id, false) } }
                }
            }, dismissButton = cancel, title = { Text("Move ${asking.agent.callsign} to ${asking.to.name}?") },
                text = { Text("It carries on there and ends on $from once it's running. Its work is its branch and what isn't committed yet.") }, containerColor = Palette.card)
        }
        is Asking.TakeOver -> TakeOverAsk(radio, asking.agent, done)
        is Asking.GivenBack -> AlertDialog(done, { button("Copy", Palette.ink) { clipboard.setText(AnnotatedString(asking.given.command)) } }, dismissButton = { TextButton(done) { Text("Done", color = Palette.soft) } },
            title = { Text("Carry it on in a terminal") }, text = { Text(asking.given.command) }, containerColor = Palette.card)
    }
}
