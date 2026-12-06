package dev.airband.app

import androidx.compose.ui.graphics.Color
import uniffi.airband_radio.Rgb
import uniffi.airband_radio.colours
import uniffi.airband_radio.deskWords
import uniffi.airband_radio.feedWords

/// How the app looks: the colours every host draws with, from the core, and the few the phone adds (Theme.swift).
object Palette {
    private val core = colours()
    private fun Rgb.color() = Color(red.toFloat(), green.toFloat(), blue.toFloat())
    val ground = core.ground.color()
    val ink = core.ink.color()
    /// Green: someone is working.
    val signal = Color(0.24f, 0.86f, 0.59f)
    /// Amber: someone is waiting on him.
    val ask = core.waiting.color()
    val card = Color(0.078f, 0.090f, 0.086f)
    val raised = Color(0.149f, 0.161f, 0.165f)
    val field = Color(0.102f, 0.106f, 0.110f)
    val soft = Color(0.788f, 0.788f, 0.773f)
    val dim = Color(0.333f, 0.341f, 0.353f)
    /// Light blue: something to read in full.
    val read = Color(0.36f, 0.80f, 0.95f)
    private val quiet = core.noTeam.color()
    /// A team's colour, by its place in the order the phone hands them out.
    fun team(place: UByte?): Color = place?.toInt()?.let { core.teams.getOrNull(it)?.color() } ?: quiet
}

/// The core's words for the screens, the same on every host.
object Words {
    val desk = deskWords()
    val feed = feedWords()
}
