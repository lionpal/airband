package dev.airband.app

// Questions put before something that cannot be taken back (TakeOver.swift): taking an agent over from its
// terminal. Stopping what one is doing is not asked: one tap stops it.

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import uniffi.airband_radio.DeskMember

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
