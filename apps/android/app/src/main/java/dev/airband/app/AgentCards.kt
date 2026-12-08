package dev.airband.app

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.airband_radio.*

private val pictures = object : LruCache<Pair<String,String>, Bitmap>(4 * 1024 * 1024) {
    override fun sizeOf(key: Pair<String,String>, value: Bitmap) = value.byteCount
}

@Composable
internal fun AgentAvatar(radio: Radio, card: DeskAgentCard, colour: UByte?, size: Dp = 32.dp) {
    val name = card.definedAs
    val version = card.avatar
    val bitmap by produceState<Bitmap?>(null, name, version) {
        value = null
        if (name != null && version != null) {
            val key = name to version
            value = pictures.get(key) ?: withContext(Dispatchers.IO) {
                val avatar = try { radio.desk.definedAvatar(name, version) } catch (_: RadioException) { return@withContext null }
                if (avatar.version != version) return@withContext null
                BitmapFactory.decodeByteArray(avatar.jpeg, 0, avatar.jpeg.size)?.also { pictures.put(key, it) }
            }
        }
    }
    bitmap?.let { Image(it.asImageBitmap(), null, Modifier.size(size).clip(RoundedCornerShape(8.dp)), contentScale = ContentScale.Crop) }
        ?: Badge(card.badge, colour, size)
}

@Composable
internal fun AgentCard(radio: Radio, card: DeskAgentCard, colour: UByte?, modifier: Modifier = Modifier) {
    Surface(modifier.fillMaxWidth(), color = Palette.card, shape = RoundedCornerShape(16.dp)) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                AgentAvatar(radio, card, colour, 44.dp)
                Column {
                    Text(card.name, color = Palette.ink)
                    Text(card.line, color = Palette.soft)
                }
            }
            val words = remember { agentCardWords() }
            listOfNotNull(card.purpose, card.stateLine, card.workingOn?.let { words.workingOn + " · " + it },
                card.lately?.let { words.lately + " · " + it }).forEach { Text(it, color = Palette.soft) }
        }
    }
}

@Composable
internal fun DefinedAgentsDialog(radio: Radio, close: () -> Unit) {
    var page by remember { mutableStateOf<DefinedAgents?>(null) }
    var selected by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var creating by remember { mutableStateOf(false) }
    var brief by remember { mutableStateOf("") }
    var revision by remember { mutableIntStateOf(0) }
    LaunchedEffect(revision) { radio.fetch({ radio.desk.definedAgents() }) { result, problem -> page = result; error = problem } }
    var file by remember(selected) { mutableStateOf<DefinedFile?>(null) }
    val agents = page?.agents.orEmpty()
    val detail = agents.find { it.name == selected }
    fun create(computer: String?) {
        if (busy) return
        busy = true
        val said = brief.trim().ifEmpty { null }
        radio.fetch({ radio.desk.startNamedAgentChat(computer, said) }) { chat, problem ->
            busy = false
            if (problem != null) error = problem
            else {
                close()
                radio.showAgents(false)
                radio.look(agent = chat)
                if (chat == null) radio.tell("Open the new agent’s first message to continue.", NoteLevel.WARNING)
            }
        }
    }
    fun pause(names: List<String>, paused: Boolean) {
        busy = true
        radio.work({ names.forEach { radio.desk.pauseDefined(it, paused) } }) { problem ->
            busy = false
            if (problem == null) revision++ else error = problem
        }
    }
    AlertDialog(onDismissRequest = close, title = { Text(detail?.name ?: "Agents") }, text = {
        LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (error != null) item { Text(error.orEmpty()); TextButton(onClick = { revision++ }) { Text("Reload") } }
            else if (page == null) item { CircularProgressIndicator() }
            else if (detail != null) item {
                val card = detail.agentCard
                AgentCard(radio, card, null)
                val words = remember { agentCardWords() }
                listOfNotNull(
                    detail.why,
                    card.computer?.let { words.place + ": " + it },
                    card.runs?.let { words.runs + ": " + it },
                    card.lastRunLine?.let { words.lastRun + ": " + it },
                    card.reportsTo?.let { words.reportsTo + ": " + it },
                ).forEach { Text(it) }
                listOf(words.may to card.may, words.asks to card.asks, words.never to card.never.map { it.says }).forEach { (label, lines) ->
                    if (lines.isNotEmpty()) { Text(label); lines.forEach { Text(it) } }
                }
                detail.card?.let { message ->
                    Row {
                        listOf("Allow" to Tapped.Allow, "Deny" to Tapped.Deny).forEach { (label, action) ->
                            TextButton(enabled = !busy, onClick = {
                                busy = true
                                radio.work({ radio.desk.tap(message, action) }) { problem ->
                                    busy = false
                                    if (problem == null) revision++ else error = problem
                                }
                            }) { Text(label) }
                        }
                    }
                }
                TextButton(onClick = {
                    radio.fetch({ radio.desk.definedFile(detail.name) }) { result, problem -> file = result; error = problem }
                }) { Text("Its file") }
                file?.let { loaded -> Text(loaded.path); Text(loaded.file); loaded.notes.forEach { Text(it.path) } }
                if (detail.state in listOf(DefinedState.RUNNING, DefinedState.PAUSED)) {
                    val paused = detail.state == DefinedState.RUNNING
                    TextButton(enabled = !busy, onClick = { pause(listOf(detail.name), paused) }) { Text(if (paused) "Pause" else "Run again") }
                }
                detail.agent?.let { id -> TextButton(onClick = { close(); radio.showAgents(false); radio.look(agent = id) }) { Text("Open chat") } }
            } else {
                val view = radio.view
                if (page?.known == true && view != null && !view.demo) item {
                    if (!creating) TextButton(onClick = { creating = true }) { Text("New named agent") }
                    else Column {
                        OutlinedTextField(value = brief, onValueChange = { brief = it }, enabled = !busy,
                            label = { Text("What should this agent do?") })
                        if (view.severalComputers && view.mainComputer == null) {
                            view.stations.forEach { computer ->
                                TextButton(enabled = !busy, onClick = { create(computer.id) }) { Text("Open chat on " + computer.name) }
                            }
                        } else TextButton(enabled = !busy, onClick = { create(view.mainComputer) }) { Text("Open creation chat") }
                    }
                }
                if (agents.isEmpty()) item { Text(if (page?.known == true) "No agents are defined in memory yet." else "Update airband on your computers to see your agents here.") }
                val pauseAll = agents.any { it.state == DefinedState.RUNNING }
                val affected = agents.filter { it.state == if (pauseAll) DefinedState.RUNNING else DefinedState.PAUSED }
                if (affected.isNotEmpty()) item { TextButton(enabled = !busy, onClick = { pause(affected.map { it.name }, pauseAll) }) { Text(if (pauseAll) "Pause all" else "Run all again") } }
                items(agents, key = { it.name }) { agent ->
                    AgentCard(radio, agent.agentCard, null, Modifier.padding(start = (agent.depth.toInt() * 12).coerceAtMost(48).dp).clickable { selected = agent.name })
                }
            }
        }
    }, confirmButton = { TextButton(onClick = { if (selected == null) close() else selected = null }) { Text(if (selected == null) "Done" else "Back") } })
}
