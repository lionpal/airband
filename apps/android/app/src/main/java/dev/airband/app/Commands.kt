package dev.airband.app

// The commands and skills of the agent his words go to, shown right above the box while it holds "/" and the
// start of a name; and the agents he can pick while he types an "@" word (Commands.swift). The core decides what
// is offered and in what order (`DeskView.commands`, `DeskView.mentions`); this only shows it.

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.CommandOffer
import uniffi.airband_radio.CommandsView
import uniffi.airband_radio.MentionOffer
import uniffi.airband_radio.MentionsView

/// The list above the box. A tap puts "/name " in the box, for him to add what it is given. As tall as five of its
/// rows, and it scrolls for the rest. When none of them runs from here, they are shown quieter under the line
/// that says so, with Take over when the agent can be.
@Composable
fun CommandList(radio: Radio, list: CommandsView, pick: (CommandOffer) -> Unit) {
    var taking by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf<uniffi.airband_radio.DeskMember?>(null) }
    taking?.let { TakeOverAsk(radio, it) { taking = null } }
    Column(Modifier.padding(horizontal = 8.dp).fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(Palette.card)) {
        Text(list.title, color = Palette.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 4.dp))
        if (list.asking && list.items.isEmpty()) {
            Row(Modifier.fillMaxWidth().heightIn(min = 44.dp), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                CircularProgressIndicator(color = Palette.soft, strokeWidth = 2.dp, modifier = Modifier.width(20.dp).height(20.dp))
            }
        } else list.note?.let { note ->
            Row(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 14.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                val agent = list.takeOver?.let { radio.member(it)?.first }
                Text(agent?.let { uniffi.airband_radio.takingOverLine(it.takingOver) } ?: note, color = Palette.soft, fontSize = 15.sp, modifier = Modifier.weight(1f))
                if (agent != null && agent.takingOver !is uniffi.airband_radio.DeskTakeOver.Taking) Text("Take over", color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.clickable { taking = agent })
            }
        }
        if (list.items.isNotEmpty()) LazyColumn(Modifier.heightIn(max = (5 * 50 + 6).dp).padding(bottom = 6.dp)) {
            items(list.items) { c -> CommandRow(c) { pick(c) } }
        }
    }
}

@Composable
private fun CommandRow(c: CommandOffer, tap: () -> Unit) {
    Column(Modifier.fillMaxWidth().clickable(onClick = tap).padding(horizontal = 16.dp, vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("/" + c.name, color = if (c.runs) Palette.ink else Palette.soft, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
            c.hint?.let { Text(it, color = Palette.quiet, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false)) }
            Spacer(Modifier.weight(1f))
            val a = c.agent
            if (a != null) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                Badge(a.badge, a.colour, 16.dp, a.id)
                Text(a.callsign, color = Palette.soft, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1)
            } else c.kind?.let { Text(it, color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.Medium) }
        }
        if (c.about.isNotEmpty()) Text(c.about, color = Palette.soft, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/// The agents whose names hold the "@" word he is typing. A tap sends his words to that agent and takes the word
/// out of the box.
@Composable
fun MentionList(list: MentionsView, pick: (MentionOffer) -> Unit) {
    LazyColumn(Modifier.padding(horizontal = 8.dp).fillMaxWidth().heightIn(max = (5 * 48 + 8).dp).clip(RoundedCornerShape(22.dp)).background(Palette.card).padding(vertical = 4.dp)) {
        items(list.items, key = { it.agent.id }) { m ->
            Row(Modifier.fillMaxWidth().height(48.dp).clickable { pick(m) }.padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Badge(m.agent.badge, m.agent.colour, 24.dp, m.agent.id)
                Text(m.agent.callsign, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
            }
        }
    }
}
