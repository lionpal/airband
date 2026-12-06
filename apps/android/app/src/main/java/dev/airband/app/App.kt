package dev.airband.app

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.ChatMessage
import uniffi.airband_radio.DeskView
import uniffi.airband_radio.NoteLevel

/// The app's screens: the first run until a computer is paired (or the demo opened), then the chat.
@Composable
fun App(radio: Radio) {
    MaterialTheme(colorScheme = darkColorScheme(background = Palette.ground, surface = Palette.card, primary = Palette.signal, onBackground = Palette.ink, onSurface = Palette.ink)) {
        Box(Modifier.fillMaxSize().background(Palette.ground).systemBarsPadding().imePadding()) {
            val view = radio.view
            if (view == null || (!view.paired && !view.demo)) Welcome(radio) else Chat(radio, view)
            radio.notice?.let { (text, level) -> Notice(text, level, Modifier.align(Alignment.TopCenter)) { radio.notice = null } }
        }
    }
}

@Composable
private fun Notice(text: String, level: NoteLevel, modifier: Modifier, dismiss: () -> Unit) {
    val tint = if (level == NoteLevel.ERROR) Color(0.95f, 0.35f, 0.30f) else Palette.raised
    Text(
        text,
        color = Palette.ink,
        modifier = modifier.padding(12.dp).clip(RoundedCornerShape(12.dp)).background(tint).clickable(onClick = dismiss).padding(horizontal = 16.dp, vertical = 10.dp),
    )
}

/// Nothing paired yet: how to pair a computer, a box to paste its link, and the demo to try meanwhile.
@Composable
private fun Welcome(radio: Radio) {
    var link by remember { mutableStateOf("") }
    Column(Modifier.fillMaxSize().padding(28.dp), verticalArrangement = Arrangement.Center) {
        Text("airband", fontSize = 34.sp, fontWeight = FontWeight.Bold, color = Palette.ink)
        Spacer(Modifier.height(20.dp))
        Text(Words.desk.howToPairBefore, color = Palette.soft)
        Text(Words.desk.pairCommand, fontFamily = FontFamily.Monospace, color = Palette.signal, modifier = Modifier.padding(vertical = 8.dp))
        Text(Words.desk.howToPairAfter, color = Palette.soft)
        Spacer(Modifier.height(20.dp))
        OutlinedTextField(link, { link = it }, label = { Text(Words.desk.pasteLink) }, singleLine = true, modifier = Modifier.fillMaxWidth())
        Spacer(Modifier.height(12.dp))
        Button(onClick = { if (radio.pair(link) == null) link = "" }, enabled = link.isNotBlank(), modifier = Modifier.fillMaxWidth()) { Text("Pair") }
        TextButton(onClick = { radio.tryDemo() }, modifier = Modifier.fillMaxWidth()) { Text(Words.desk.tryDemo, color = Palette.soft) }
    }
}

/// The chat: everything said with his agents, newest at the bottom, and the box he types in.
@Composable
private fun Chat(radio: Radio, view: DeskView) {
    Column(Modifier.fillMaxSize()) {
        Top(radio, view)
        val list = rememberLazyListState()
        LaunchedEffect(view.feed.lastOrNull()?.id) { if (view.feed.isNotEmpty()) list.scrollToItem(view.feed.size - 1) }
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), state = list) {
            if (view.feed.isEmpty()) item { Text(Words.desk.noMessages, color = Palette.dim, modifier = Modifier.padding(24.dp)) }
            items(view.feed, key = { it.id }) { Line(radio, it) }
        }
        Composer(radio, view)
    }
}

@Composable
private fun Top(radio: Radio, view: DeskView) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        val dot = when {
            view.online -> Palette.signal
            view.connecting -> Palette.ask
            else -> Palette.dim
        }
        Box(Modifier.size(9.dp).clip(CircleShape).background(dot))
        Spacer(Modifier.width(10.dp))
        Text(if (view.connecting && !view.online) Words.desk.connecting else "airband", color = Palette.ink, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
        if (view.demo) TextButton(onClick = { radio.leaveDemo() }) { Text(Words.feed.close, color = Palette.soft) }
    }
}

/// One line of the chat: who said it, under their badge, and what they said.
@Composable
private fun Line(radio: Radio, m: ChatMessage) {
    val whole = radio.view?.whole?.get(m.id)
    val text = (whole as? uniffi.airband_radio.DeskWhole.Here)?.text ?: m.text
    Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 6.dp), horizontalArrangement = if (m.his) Arrangement.End else Arrangement.Start) {
        if (!m.his) {
            Box(Modifier.size(30.dp).clip(CircleShape).background(Palette.team(m.colour)), contentAlignment = Alignment.Center) {
                Text(m.badge, color = Color.Black, fontSize = 11.sp, fontWeight = FontWeight.Bold)
            }
            Spacer(Modifier.width(8.dp))
        }
        Column(Modifier.weight(1f, fill = false)) {
            if (!m.his) Text(m.from, color = if (m.needsYou) Palette.ask else Palette.soft, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            Text(
                text,
                color = Palette.ink,
                modifier = Modifier
                    .clip(RoundedCornerShape(14.dp))
                    .background(if (m.his) Palette.raised else Palette.card)
                    .clickable(enabled = m.long) { radio.openWhole(m) }
                    .padding(horizontal = 12.dp, vertical = 8.dp),
            )
            if (m.options.isNotEmpty()) Options(radio, m)
        }
    }
}

/// The answers a question offers: a tap sends one.
@Composable
private fun Options(radio: Radio, m: ChatMessage) {
    Column(Modifier.padding(top = 6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        m.options.forEachIndexed { i, option ->
            val recommended = m.recommended?.toInt() == i
            Button(
                onClick = { radio.tap(m, uniffi.airband_radio.Tapped.Option(i.toUInt())) },
                colors = ButtonDefaults.buttonColors(containerColor = if (recommended) Palette.signal.copy(alpha = 0.25f) else Palette.raised, contentColor = Palette.ink),
            ) { Text(option) }
        }
    }
}

/// The box he types in, and its send button.
@Composable
private fun Composer(radio: Radio, view: DeskView) {
    var text by remember { mutableStateOf("") }
    Row(Modifier.fillMaxWidth().padding(10.dp), verticalAlignment = Alignment.CenterVertically) {
        TextField(
            text, { text = it },
            placeholder = { Text(view.composer.placeholder, color = Palette.dim) },
            modifier = Modifier.weight(1f).clip(RoundedCornerShape(22.dp)),
            colors = TextFieldDefaults.colors(focusedContainerColor = Palette.field, unfocusedContainerColor = Palette.field, focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent),
        )
        IconButton(onClick = { val back = radio.send(text); text = back ?: "" }, enabled = text.isNotBlank()) {
            Icon(Icons.AutoMirrored.Filled.Send, contentDescription = Words.feed.send, tint = if (text.isNotBlank()) Palette.signal else Palette.dim)
        }
    }
}
