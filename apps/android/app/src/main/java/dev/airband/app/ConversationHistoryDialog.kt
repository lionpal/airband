package dev.airband.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.airband_core.ConversationHistory
import uniffi.airband_core.ConversationPoint
import uniffi.airband_core.HistoryAction

@Composable
internal fun ConversationHistoryDialog(radio: Radio, agent: String, close: () -> Unit) {
    var history by remember(agent) { mutableStateOf<ConversationHistory?>(null) }
    var selected by remember(agent) { mutableStateOf<ConversationPoint?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    var applying by remember { mutableStateOf(false) }
    var attempt by remember { mutableIntStateOf(0) }
    LaunchedEffect(agent, attempt) {
        history = null
        selected = null
        problem = null
        radio.fetch({ radio.desk.conversationHistory(agent) }) { result, error ->
            history = result
            problem = error
        }
    }
    fun apply(action: HistoryAction) {
        val revision = history?.revision ?: return
        val point = selected ?: return
        if (applying) return
        applying = true
        radio.fetch({ radio.desk.continueFrom(agent, revision, point.id, action) }) { id, error ->
            applying = false
            problem = error
            if (id != null) { close(); radio.look(agent = id) }
        }
    }
    AlertDialog(onDismissRequest = { if (!applying) close() }, title = { Text("Rewind conversation") },
        text = {
            val replies = history?.points
            val point = selected
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                when {
                    problem != null -> {
                        Text(problem.orEmpty())
                        TextButton(onClick = { attempt++ }) { Text("Reload replies") }
                    }
                    point != null -> {
                        Text(point.preview, maxLines = 5)
                        Text("Rewind archives the original chat. Fork keeps both chats open. Both use the files currently in your workspace.")
                        TextButton(enabled = !applying, onClick = { apply(HistoryAction.REWIND) }) { Text("Rewind here") }
                        TextButton(enabled = !applying, onClick = { apply(HistoryAction.FORK) }) { Text("Fork from here") }
                        TextButton(enabled = !applying, onClick = { selected = null }) { Text("Choose another reply") }
                        if (applying) CircularProgressIndicator()
                    }
                    replies == null -> CircularProgressIndicator()
                    replies.isEmpty() -> Text("There are no completed replies to rewind to yet.")
                    else -> {
                        Text("Choose a reply to continue after")
                        LazyColumn { items(replies, key = { it.id }) { reply ->
                            Text(reply.preview, Modifier.fillMaxWidth().clickable { selected = reply }.padding(vertical = 10.dp))
                        } }
                    }
                }
            }
        }, confirmButton = { TextButton(enabled = !applying, onClick = close) { Text("Cancel") } })
}
