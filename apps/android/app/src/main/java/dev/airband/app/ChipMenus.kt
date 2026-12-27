package dev.airband.app

// The menus on the chips at the top (AgentMenu.swift, TeamMenu.swift, NewAgentButton.swift). The chip of the team or
// agent he is looking at opens its menu, drawn from the core's `DeskTeamMenu` and `DeskAgentMenu`, which decide what
// is in it, what can be picked and what asks him first. Where the iPhone opens a menu within the menu (Move to,
// Color, a setting), it opens here in place, under its own row.

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ExitToApp
import androidx.compose.material.icons.automirrored.outlined.Login
import androidx.compose.material.icons.automirrored.outlined.Logout
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.outlined.Archive
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.AutoAwesome
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material.icons.outlined.Group
import androidx.compose.material.icons.outlined.HighlightOff
import androidx.compose.material.icons.outlined.Palette as PaletteIcon
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material.icons.outlined.Unarchive
import androidx.compose.material.icons.outlined.Visibility
import androidx.compose.material.icons.outlined.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.DeskAgentMenu
import uniffi.airband_radio.DeskConfirm
import uniffi.airband_radio.DeskMenuItem
import uniffi.airband_radio.DeskRoom
import uniffi.airband_radio.DeskTeamMenu
import uniffi.airband_radio.DeskTeamMenuItem
import uniffi.airband_radio.DeskTeamPick
import uniffi.airband_radio.DeskView
import uniffi.airband_radio.NoteLevel
import uniffi.airband_radio.agentWords

private val words = agentWords()
private val Red = Color(0xFFFF453A)
/// What each team colour is called, in the order the phone hands them out (Badges.swift `TeamColours.names`).
private val colourNames = listOf("Blue", "Orange", "Violet", "Magenta", "Amber", "Green")

/// One row of a chip's menu: its symbol and its name; one that opens more has an arrow, down while it is open.
@Composable
private fun MenuItem(label: String, icon: ImageVector?, colour: Color = Palette.ink, opens: Boolean? = null, enabled: Boolean = true, tap: () -> Unit) {
    DropdownMenuItem(
        { Text(label, color = if (enabled) colour else Palette.quiet, fontSize = 16.sp, fontWeight = if (opens == true) FontWeight.SemiBold else FontWeight.Normal) },
        tap, enabled = enabled,
        leadingIcon = icon?.let { { Icon(it, null, tint = if (colour == Red) Red else Palette.signal, modifier = Modifier.size(20.dp)) } },
        trailingIcon = opens?.let { open -> { Icon(if (open) Icons.Filled.KeyboardArrowDown else Icons.Filled.KeyboardArrowRight, null, tint = Palette.soft, modifier = Modifier.size(20.dp)) } },
    )
}

/// A choice inside a part of the menu opened in place: set in from the rows around it, with a tick on the one chosen.
@Composable
private fun SubItem(label: String, chosen: Boolean = false, enabled: Boolean = true, lead: (@Composable () -> Unit)? = null, tap: () -> Unit) {
    DropdownMenuItem(
        { Text(label, color = if (enabled || chosen) Palette.ink else Palette.quiet, fontSize = 16.sp) }, tap, enabled = enabled,
        leadingIcon = {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.width(18.dp)) { if (chosen) Icon(Icons.Filled.Check, null, tint = Palette.ink, modifier = Modifier.size(16.dp)) }
                lead?.invoke()
            }
        },
    )
}

@Composable
private fun Note(text: String) = Text(text, color = Palette.quiet, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp).widthIn(max = 260.dp))

/// The team he is looking at: its chip opens Rename, its colour and a new agent in it.
@Composable
fun TeamMenu(radio: Radio, view: DeskView, menu: DeskTeamMenu, team: DeskRoom, chip: @Composable () -> Unit) {
    var open by remember { mutableStateOf(false) }
    var colours by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf<Asking?>(null) }
    Box {
        Box(Modifier.clip(CircleShape).clickable { open = true; colours = false }) { chip() }
        DropdownMenu(open, { open = false }, containerColor = Palette.card, shape = RoundedCornerShape(22.dp)) {
            menu.items.forEach { item ->
                when (item) {
                    is DeskTeamMenuItem.Rename -> MenuItem(words.renameTeam, Icons.Outlined.Edit) { open = false; asking = Asking.RenameTeam(team) }
                    is DeskTeamMenuItem.Colour -> {
                        MenuItem(words.colour, Icons.Outlined.PaletteIcon, opens = colours) { colours = !colours }
                        if (colours) {
                            HorizontalDivider(color = Palette.raised)
                            item.choices.forEach { c ->
                                SubItem(colourNames[c.place.toInt() % colourNames.size], chosen = c.chosen, lead = { Box(Modifier.size(16.dp).clip(CircleShape).background(Palette.team(c.place))) }) {
                                    open = false
                                    radio.call("Its color did not change.") { radio.desk.recolourTeam(menu.room, c.place) }
                                }
                            }
                        }
                    }
                    is DeskTeamMenuItem.Org -> MenuItem(words.org, Icons.Outlined.Group) { open = false; radio.orgAsk = team }
                    // the New agent card, filled in as the team has it
                    is DeskTeamMenuItem.NewAgent -> MenuItem(words.newAgent, Icons.Filled.Add) { open = false; radio.askNewAgent(menu.room) }
                }
            }
        }
    }
    asking?.let { Ask(radio, it) { asking = null } }
}

/// The + beside a team's chips: the New agent card, filled in as the team has it (NewAgentButton.swift).
@Composable
fun NewAgentPlus(radio: Radio, room: DeskRoom) {
    Box(
        Modifier.size(34.dp).clip(CircleShape).background(Palette.field).clickable { radio.askNewAgent(room.id) },
        contentAlignment = Alignment.Center,
    ) { Icon(Icons.Filled.Add, "New chat in ${room.name}", tint = Palette.ink, modifier = Modifier.size(18.dp)) }
}

/// The agent he is looking at: its chip opens Stop, its settings, Rename, Move to, Take over, Pin, Archive, Hide,
/// End and Remove, as the core lists them.
@Composable
fun AgentMenu(radio: Radio, view: DeskView, menu: DeskAgentMenu, chip: @Composable () -> Unit) {
    var open by remember { mutableStateOf(false) }
    /// Which part of the menu is open in place: "move", or a setting's id.
    var part by remember { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf<Asking?>(null) }
    var confirming by remember { mutableStateOf<Triple<String, String, DeskConfirm>?>(null) }
    var history by remember(menu.agent) { mutableStateOf(false) }
    val (agent, _) = radio.member(menu.agent) ?: (null to null)
    val desk = radio.desk
    fun close() { open = false; part = null }
    Box {
        Box(Modifier.clip(CircleShape).clickable { open = true; part = null }) { chip() }
        DropdownMenu(open, ::close, containerColor = Palette.card, shape = RoundedCornerShape(22.dp)) {
            if (menu.history) MenuItem("Rewind conversation", null) { close(); history = true }
            menu.items.forEach { item ->
                when (item) {
                    is DeskMenuItem.Stop -> MenuItem("Stop", Icons.Filled.Stop) { close(); radio.call("It did not stop.") { desk.stopAgent(menu.agent) } }
                    is DeskMenuItem.CreateAgent -> MenuItem(words.createAgent, Icons.Outlined.AutoAwesome) {
                        close()
                        radio.fetch({ desk.createAgentFrom(menu.agent) }) { chat, problem ->
                            if (problem != null) radio.tell(problem, NoteLevel.WARNING)
                            else {
                                radio.look(agent = chat)
                                if (chat == null) radio.tell("Open Agent Builder’s first message to continue.", NoteLevel.WARNING)
                            }
                        }
                    }
                    is DeskMenuItem.Setting -> {
                        val s = item.setting
                        MenuItem("${s.name} · ${s.now}", Icons.Outlined.Tune, opens = part == s.id) { part = if (part == s.id) null else s.id }
                        if (part == s.id) {
                            s.choices.forEach { c ->
                                SubItem(c.name, chosen = c.chosen, enabled = s.editable && !c.chosen) {
                                    close()
                                    val ask = c.asksFirst
                                    if (ask != null) confirming = Triple(s.id, c.id, ask)
                                    else radio.call("It was not changed.") { desk.setSetting(menu.agent, s.id, c.id, false) }
                                }
                            }
                            s.note?.let { Note(it) }
                        }
                    }
                    is DeskMenuItem.Rename -> {
                        val defined = agent?.definedAs ?: view.workers.firstOrNull { it.id == menu.agent }?.agentCard?.definedAs
                        if (defined != null) {
                            MenuItem("Edit agent", Icons.Outlined.Edit) { close(); radio.editAgentAsk = defined }
                        } else {
                            MenuItem(words.rename, Icons.Outlined.Edit) { close(); agent?.let { asking = Asking.RenameAgent(it) } }
                        }
                    }
                    is DeskMenuItem.Move -> {
                        MenuItem(words.moveTo, Icons.AutoMirrored.Outlined.ExitToApp, opens = part == "move") { part = if (part == "move") null else "move" }
                        if (part == "move" && agent != null) {
                            view.rooms.filter { it.id in agent.moveTo }.forEach { other ->
                                SubItem(other.name) { close(); radio.call("It did not move.") { desk.moveAgent(agent.id, DeskTeamPick.Room(other.id)) } }
                            }
                            if (agent.cannotMove.isNotEmpty()) Note(agent.cannotMove)
                            MenuItem(words.newTeam, Icons.Filled.Add) { close(); asking = Asking.NewTeam(agent) }
                        }
                    }
                    is DeskMenuItem.TakeOver -> MenuItem(words.takeOver, Icons.AutoMirrored.Outlined.Login) { close(); agent?.let { asking = Asking.TakeOver(it) } }
                    is DeskMenuItem.GiveBack -> MenuItem(words.giveBack, Icons.AutoMirrored.Outlined.Logout) {
                        close()
                        radio.call("It was not given back.") { val given = desk.giveBack(menu.agent); radio.post { asking = Asking.GivenBack(given) } }
                    }
                    is DeskMenuItem.Pin -> MenuItem(words.pin, Icons.Outlined.PushPin) { close(); desk.pin(menu.agent); radio.refresh() }
                    is DeskMenuItem.Unpin -> MenuItem(words.unpin, Icons.Outlined.PushPin) { close(); desk.unpin(menu.agent); radio.refresh() }
                    is DeskMenuItem.Archive -> MenuItem(words.archive, Icons.Outlined.Archive) { close(); radio.call("It was not archived.") { desk.archiveAgent(menu.agent, true) } }
                    is DeskMenuItem.Unarchive -> MenuItem(words.unarchive, Icons.Outlined.Unarchive) { close(); radio.call("It was not unarchived.") { desk.archiveAgent(menu.agent, false) } }
                    is DeskMenuItem.Hide -> MenuItem(words.hide, Icons.Outlined.VisibilityOff) { close(); radio.call("It was not hidden.") { desk.hideAgent(menu.agent, true) } }
                    is DeskMenuItem.Show -> MenuItem(words.show, Icons.Outlined.Visibility) { close(); radio.call("It was not shown.") { desk.hideAgent(menu.agent, false) } }
                    is DeskMenuItem.Restart -> MenuItem("Restart chat", Icons.Outlined.Refresh) {
                        close()
                        desk.restartQuestion(menu.agent)?.let { asking = Asking.Restart(menu.agent, it) }
                    }
                    is DeskMenuItem.End -> MenuItem(words.end, Icons.Outlined.HighlightOff, colour = Red) { close(); asking = Asking.End(menu.agent, agent?.callsign ?: view.hidden.firstOrNull { it.id == menu.agent }?.callsign ?: menu.agent) }
                    // an archived or hidden one, forgotten for good: back to everyone, as it leaves the lists
                    is DeskMenuItem.Remove -> MenuItem("Remove", Icons.Outlined.Delete, colour = Red) {
                        close()
                        radio.look()
                        radio.call("It was not removed.") { desk.removeAgents(listOf(menu.agent)) }
                    }
                }
            }
        }
    }
    asking?.let { Ask(radio, it) { asking = null } }
    if (history) ConversationHistoryDialog(radio, menu.agent) { history = false }
    confirming?.let { (setting, choice, ask) ->
        AlertDialog({ confirming = null }, { TextButton({ confirming = null; radio.call("It was not changed.") { desk.setSetting(menu.agent, setting, choice, true) } }) { Text(ask.yes, color = Palette.ink) } },
            dismissButton = { TextButton({ confirming = null }) { Text(words.cancel, color = Palette.soft) } },
            title = { Text(ask.title) }, containerColor = Palette.card)
    }
}

