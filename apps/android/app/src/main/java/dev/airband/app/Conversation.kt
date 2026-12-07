package dev.airband.app

// A conversation between agents on two of his computers, opened from one of its messages in the chat
// (Conversation.swift): who asked whom, each message in order, and where a task with no answer stands. The core
// fetches it and keeps it current while it is open (`view.thread`).

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_core.PeerState
import uniffi.airband_radio.DeskThreadState
import uniffi.airband_radio.ThreadTurn

/// Shows the conversation he opened while the core has one open, and closes it when he puts it away.
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ConversationSheet(radio: Radio) {
    val thread = radio.view?.thread ?: return
    val close = { radio.desk.closeThread(); radio.refresh() }
    ModalBottomSheet(close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = Palette.ground, contentColor = Palette.ink) {
        val state = thread.state
        val turns = (state as? DeskThreadState.Here)?.turns ?: emptyList()
        // the two agents talking, by the first message: who asked, then who was asked
        val title = turns.firstOrNull()?.let { "${it.from.agent} and ${it.to.agent}" } ?: "Conversation"
        Column(Modifier.fillMaxSize()) {
            Row(Modifier.fillMaxWidth().padding(start = 18.dp, end = 8.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(title, color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Text("Done", color = Palette.soft, fontSize = 17.sp, modifier = Modifier.clickable(onClick = close).padding(12.dp))
            }
            when (state) {
                is DeskThreadState.Here -> LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 18.dp, vertical = 14.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
                    items(state.turns, key = { it.id }) { Turn(it) }
                }
                is DeskThreadState.Failed -> Column(Modifier.fillMaxSize().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically)) {
                    Text("Couldn’t load this conversation. ${state.why}", color = Palette.ask, fontSize = 15.sp, textAlign = TextAlign.Center)
                    Text("Try again", color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { radio.desk.openThread(thread.id); radio.refresh() }.padding(8.dp))
                }
                else -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = Palette.quiet) }
            }
        }
    }
}

/// One message: who to whom, its words, and how its task stands when it has no answer.
@Composable
private fun Turn(t: ThreadTurn) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("${t.from.computer} · ${t.from.agent} → ${t.to.computer} · ${t.to.agent}", color = Palette.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
        SelectionContainer { Prose(t.text, 17.sp) }
        t.state?.let { Text(words(it), color = Palette.dim, fontSize = 13.sp) }
    }
}

private fun words(state: PeerState): String = when (state) {
    PeerState.WAITING -> "Waiting"
    PeerState.WORKING -> "Working"
    PeerState.DONE -> "Done"
    PeerState.FAILED -> "Failed"
    PeerState.STOPPED -> "Stopped"
    PeerState.TURNED_DOWN -> "Turned down"
}
