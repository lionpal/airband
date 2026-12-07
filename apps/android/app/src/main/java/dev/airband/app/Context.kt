package dev.airband.app

// More about a question (Answers.swift's ContextView): the last few things between him and this agent before it,
// as the core says while this is open, then the question whole, then its answers. The answers, and his own way of
// answering, close this and answer from the chat.

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.ChatMessage

@Composable
fun ContextPage(radio: Radio, m: ChatMessage, close: () -> Unit) {
    DisposableEffect(m.id) {
        radio.loadFull(m)
        radio.desk.contextOpen(m.id); radio.refresh()
        onDispose { radio.desk.contextOpen(null); radio.refresh() }
    }
    BackHandler(onBack = close)
    val before = radio.view?.context ?: emptyList()
    val list = rememberLazyListState()
    // the question at the top, with what came before it above, to scroll back to
    LaunchedEffect(before.size) { list.scrollToItem(before.size + 1) }
    Column(Modifier.fillMaxSize().background(Palette.ground).systemBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            LineHead(m, size = 20.sp, weight = FontWeight.Bold, colour = Palette.ink, badge = 28.dp)
            Spacer(Modifier.weight(1f))
            Box(Modifier.clickable(onClick = close)) { RoundIcon(Icons.Filled.Close, 34.dp, 14.dp, Palette.ink, "Close") }
        }
        LazyColumn(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 16.dp), state = list, verticalArrangement = Arrangement.spacedBy(16.dp)) {
            items(before, key = { it.id }) { b ->
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(b.from, color = Palette.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                    Prose(b.text, 17.sp, Palette.soft)
                }
            }
            item(key = "media") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (m.pictures.isNotEmpty()) PictureStrip(radio, m, 200.dp)
                    if (m.files.isNotEmpty()) AgentFiles(radio, m)
                    if (m.links.isNotEmpty()) LinkRow(m)
                }
            }
            item(key = "question") {
                SelectionContainer {
                    Box(Modifier.fillMaxWidth().background(Palette.card, RoundedCornerShape(22.dp)).padding(16.dp)) { Prose(radio.whole(m), 17.sp, Palette.ink) }
                }
            }
        }
        Column(Modifier.padding(horizontal = 16.dp).padding(top = 10.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Answers(radio, m, after = close)
        }
    }
}
