package dev.airband.app

// The commands of several agents at once (everyone's chat, or a team's), each shown once per team: a pile of the
// badges of its agents that have it, with the team's name (CommandPile.swift). Picking one that several have asks
// which of them runs it; one that one agent has goes to it at once. The rows, the agents to ask about and where his
// words then go are the core's (`Desk.commandRows`, `commandAgents`, `pickCommand`); this only shows them.

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ChevronLeft
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.AgentPick
import uniffi.airband_radio.DeskCommandAgent
import uniffi.airband_radio.DeskCommandRow

/// The list of rows, and the second step once he picked a row several agents have. `picked` is given what the box
/// is to hold once a row and its agent are picked.
@Composable
fun CommandPileList(radio: Radio, rows: List<DeskCommandRow>, title: String, picked: (String) -> Unit) {
    /// The row he picked whose agents he is asked to pick from, with them.
    var asking by remember { mutableStateOf<Pair<DeskCommandRow, List<DeskCommandAgent>>?>(null) }
    LaunchedEffect(rows.map { it.name }) { asking = null }
    Column(Modifier.padding(horizontal = 8.dp).fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(Palette.card)) {
        val ask = asking
        if (ask != null) {
            // the second step: which of its agents runs it, and the way back to the commands
            Row(Modifier.padding(start = 10.dp, end = 10.dp, top = 6.dp, bottom = 2.dp).height(32.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.size(28.dp).clip(CircleShape).clickable { asking = null }, contentAlignment = Alignment.Center) {
                    Icon(Icons.Filled.ChevronLeft, "Back to the commands", tint = Palette.soft, modifier = Modifier.size(18.dp))
                }
                Text(ask.first.which, color = Palette.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
            }
            LazyColumn(Modifier.heightIn(max = (5 * 48 + 6).dp).padding(bottom = 6.dp)) {
                items(ask.second, key = { it.agent.id }) { a ->
                    Row(
                        Modifier.fillMaxWidth().height(48.dp).clickable { picked(radio.desk.pickCommand(ask.first, a.agent.id)) }.padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Badge(a.agent.badge, a.agent.colour, 24.dp)
                        Text(a.agent.callsign, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                        a.computer?.let { Text(it, color = Palette.quiet, fontSize = 13.sp, maxLines = 1) }
                    }
                }
            }
        } else {
            Text(title, color = Palette.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 4.dp))
            LazyColumn(Modifier.heightIn(max = (5 * 54 + 6).dp).padding(bottom = 6.dp)) {
                items(rows) { r ->
                    PileRow(r) {
                        // asked which agent runs it when several have it, else straight to its one
                        val agents = radio.desk.commandAgents(r)
                        if (agents.isEmpty()) picked(radio.desk.pickCommand(r, null)) else asking = r to agents
                    }
                }
            }
        }
    }
}

@Composable
private fun PileRow(r: DeskCommandRow, tap: () -> Unit) {
    Column(Modifier.fillMaxWidth().clickable(onClick = tap).padding(horizontal = 16.dp, vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("/" + r.name, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
            r.hint?.let { Text(it, color = Palette.quiet, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false)) }
            Spacer(Modifier.weight(1f))
            Pile(r.agents)
            Text(r.team, color = Palette.soft, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1)
        }
        if (r.about.isNotEmpty()) Text(r.about, color = Palette.soft, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/// The badges of the agents that have a command, each over the one before: at most four, and how many more.
@Composable
private fun Pile(agents: List<AgentPick>) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy((-6).dp)) {
        agents.take(4).forEach { a ->
            Box(Modifier.background(Palette.card, RoundedCornerShape(7.dp)).padding(1.5.dp)) { Badge(a.badge, a.colour, 18.dp) }
        }
        if (agents.size > 4) Text("+${agents.size - 4}", color = Palette.quiet, fontSize = 11.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(start = 15.dp))
    }
}
