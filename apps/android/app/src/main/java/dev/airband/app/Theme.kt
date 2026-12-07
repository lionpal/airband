package dev.airband.app

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.ui.graphics.Color
import uniffi.airband_radio.Rgb
import uniffi.airband_radio.colours
import uniffi.airband_radio.deskWords
import uniffi.airband_radio.feedWords

// How the app looks, as Theme.swift and Common/Badges.swift say it on the iPhone: its colours, dark first, flat;
// a fade and a soft shadow only where something sits over the chat. Each of the three accents means one thing.

object Palette {
    private val core = colours()
    private fun Rgb.color() = Color(red.toFloat(), green.toFloat(), blue.toFloat())
    val ground = Color(0.043f, 0.043f, 0.047f)
    val ink = Color(0.957f, 0.957f, 0.941f)
    /// Green: someone is working; and the answer an agent itself recommends.
    val signal = Color(0.24f, 0.86f, 0.59f)
    /// Amber: someone is waiting on him.
    val ask = Color(0.96f, 0.77f, 0.32f)
    val card = Color(0.078f, 0.090f, 0.086f)
    val raised = Color(0.149f, 0.161f, 0.165f)
    val field = Color(0.102f, 0.106f, 0.110f)
    val quiet = core.noTeam.color()
    val soft = Color(0.788f, 0.788f, 0.773f)
    val dim = Color(0.333f, 0.341f, 0.353f)
    /// Light blue: something to read in full.
    val read = Color(0.36f, 0.80f, 0.95f)
    /// A colour for each team, in the order the phone hands them out (the core's, as every host draws them).
    fun team(place: UByte?): Color = place?.toInt()?.let { core.teams.getOrNull(it % core.teams.size)?.color() } ?: quiet
}

/// The core's words for the screens, the same on every host.
object Words {
    /// The app's own words, as the iPhone's (Common/Words.swift).
    const val scanCode = "Scan code"
    const val pasteLink = "Paste a link instead"
    const val tryDemo = "Try the demo"
    val desk = deskWords()
    val feed = feedWords()
    val join = uniffi.airband_radio.joinWords(uniffi.airband_radio.DeviceKind.PHONE)
}
