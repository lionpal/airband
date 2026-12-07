package dev.airband.app

// Questions put before something that cannot be taken back (TakeOver.swift): taking an agent over from its
// terminal, and stopping what one is doing. The core holds the stop question (`view.stopping`).

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import uniffi.airband_radio.DeskMember
import uniffi.airband_radio.DeskStopAsk

/// Before a take-over: what it means, and the two answers.
@Composable
fun TakeOverAsk(radio: Radio, agent: DeskMember, done: () -> Unit) {
    AlertDialog(
        done,
        { TextButton({ done(); radio.call("It was not taken over.") { radio.desk.takeOver(agent.id) } }) { Text("Take over", color = Palette.ink) } },
        dismissButton = { TextButton(done) { Text("Cancel", color = Palette.soft) } },
        title = { Text("Take over ${agent.callsign}?") },
        text = { Text("Its terminal session ends and airband carries on the same conversation.") },
        containerColor = Palette.card,
    )
}

/// Asks before what an agent is doing is stopped, naming it and its computer, whichever button asked. The question
/// he has just answered is not put to him again while the core lets go of it.
@Composable
fun StopAsk(radio: Radio) {
    var answered by remember { mutableStateOf<DeskStopAsk?>(null) }
    val now = radio.view?.stopping
    LaunchedEffect(now) { if (now == null) answered = null }
    val asking = now?.takeIf { it != answered } ?: return
    val cancel = { answered = asking; radio.desk.cancelStop(); radio.refresh() }
    AlertDialog(
        cancel,
        { TextButton({ answered = asking; radio.call("It did not stop.") { radio.desk.confirmStop() } }) { Text("Stop", color = Color(0xFFFF453A)) } },
        dismissButton = { TextButton(cancel) { Text("Cancel", color = Palette.soft) } },
        title = { Text(asking.title) },
        text = { Text(asking.line) },
        containerColor = Palette.card,
    )
}
