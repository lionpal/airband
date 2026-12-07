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
import androidx.compose.material.icons.outlined.Edit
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
    var tools by remember { mutableStateOf(false) }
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
                    is DeskTeamMenuItem.NewAgent -> MenuItem(words.newAgent, Icons.Filled.Add) {
                        open = false
                        // with several coding tools in use, it asks which; with none known yet, the core picks
                        if (view.newAgent.tool == null && view.tools.isNotEmpty()) tools = true
                        else radio.call("The agent did not start.") { radio.desk.newAgent(menu.room, view.newAgent.tool) }
                    }
                }
            }
        }
        ToolsMenu(radio, view, tools, { tools = false }, menu.room)
    }
    asking?.let { Ask(radio, it) { asking = null } }
}

/// Which coding tool a new agent starts in, when he uses several.
@Composable
private fun ToolsMenu(radio: Radio, view: DeskView, open: Boolean, close: () -> Unit, room: String) {
    DropdownMenu(open, close, containerColor = Palette.card, shape = RoundedCornerShape(22.dp)) {
        view.tools.forEach { t ->
            DropdownMenuItem({ Text(t.name, color = Palette.ink) }, { close(); radio.call("The agent did not start.") { radio.desk.newAgent(room, t) } },
                leadingIcon = { ToolMark(t.id, 18) })
        }
    }
}

/// The + beside a team's chips: a new agent in that team, on its computer and in its folder.
@Composable
fun NewAgentPlus(radio: Radio, view: DeskView, room: DeskRoom) {
    var tools by remember { mutableStateOf(false) }
    Box {
        Box(
            Modifier.size(34.dp).clip(CircleShape).background(Palette.field).clickable {
                if (view.newAgent.tool == null && view.tools.isNotEmpty()) tools = true
                else radio.call("The agent did not start.") { radio.desk.newAgent(room.id, view.newAgent.tool) }
            },
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Filled.Add, "New agent in ${room.name}", tint = Palette.ink, modifier = Modifier.size(18.dp)) }
        ToolsMenu(radio, view, tools, { tools = false }, room.id)
    }
}

/// The agent he is looking at: its chip opens Stop, its settings, Rename, Move to, Take over, Pin, Archive, Hide and
/// End, as the core lists them.
@Composable
fun AgentMenu(radio: Radio, view: DeskView, menu: DeskAgentMenu, chip: @Composable () -> Unit) {
    var open by remember { mutableStateOf(false) }
    /// Which part of the menu is open in place: "move", or a setting's id.
    var part by remember { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf<Asking?>(null) }
    var confirming by remember { mutableStateOf<Triple<String, String, DeskConfirm>?>(null) }
    val (agent, _) = radio.member(menu.agent) ?: (null to null)
    val desk = radio.desk
    fun close() { open = false; part = null }
    Box {
        Box(Modifier.clip(CircleShape).clickable { open = true; part = null }) { chip() }
        DropdownMenu(open, ::close, containerColor = Palette.card, shape = RoundedCornerShape(22.dp)) {
            menu.items.forEach { item ->
                when (item) {
                    is DeskMenuItem.Stop -> MenuItem(words.stop + "…", Icons.Filled.Stop) { close(); desk.askStop(menu.agent); radio.refresh() }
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
                    is DeskMenuItem.Rename -> MenuItem(words.rename, Icons.Outlined.Edit) { close(); agent?.let { asking = Asking.RenameAgent(it) } }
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
                    is DeskMenuItem.End -> MenuItem(words.end + "…", Icons.Outlined.HighlightOff, colour = Red) { close(); agent?.let { asking = Asking.End(it) } }
                }
            }
        }
    }
    asking?.let { Ask(radio, it) { asking = null } }
    confirming?.let { (setting, choice, ask) ->
        AlertDialog({ confirming = null }, { TextButton({ confirming = null; radio.call("It was not changed.") { desk.setSetting(menu.agent, setting, choice, true) } }) { Text(ask.yes, color = Palette.ink) } },
            dismissButton = { TextButton({ confirming = null }) { Text(words.cancel, color = Palette.soft) } },
            title = { Text(ask.title) }, containerColor = Palette.card)
    }
}

