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
    /// A button that cannot be pressed yet: its words, readable but quiet, on a raised fill, so it reads as waiting
    /// for something and not as broken. Ready, it is ground on ink.
    fun goWords(ready: Boolean): Color = if (ready) ground else soft.copy(alpha = 0.5f)
    fun goFill(ready: Boolean): Color = if (ready) ink else raised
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
    /// How to pair, on a phone (which has a camera to scan with): the command in type that looks like it.
    fun howToPair(after: String = ""): androidx.compose.ui.text.AnnotatedString = androidx.compose.ui.text.buildAnnotatedString {
        append("Run ")
        pushStyle(androidx.compose.ui.text.SpanStyle(fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace)); append(desk.pairCommand); pop()
        append(" on your computer, then scan the code it shows.$after")
    }
}

/// The app's typeface: Inter, the nearest free font to the iPhone's system font (SF Pro, which only Apple's systems
/// may carry), in the weights the screens use. Glyphs it lacks come from the phone's own fonts.
val Inter = androidx.compose.ui.text.font.FontFamily(
    androidx.compose.ui.text.font.Font(R.font.inter_regular, androidx.compose.ui.text.font.FontWeight.Normal),
    androidx.compose.ui.text.font.Font(R.font.inter_medium, androidx.compose.ui.text.font.FontWeight.Medium),
    androidx.compose.ui.text.font.Font(R.font.inter_semibold, androidx.compose.ui.text.font.FontWeight.SemiBold),
    androidx.compose.ui.text.font.Font(R.font.inter_bold, androidx.compose.ui.text.font.FontWeight.Bold),
)

/// Every style of the theme in Inter.
val InterType: androidx.compose.material3.Typography = androidx.compose.material3.Typography().let { t ->
    fun androidx.compose.ui.text.TextStyle.inter() = copy(fontFamily = Inter, letterSpacing = androidx.compose.ui.unit.TextUnit.Unspecified)
    t.copy(
        displayLarge = t.displayLarge.inter(), displayMedium = t.displayMedium.inter(), displaySmall = t.displaySmall.inter(),
        headlineLarge = t.headlineLarge.inter(), headlineMedium = t.headlineMedium.inter(), headlineSmall = t.headlineSmall.inter(),
        titleLarge = t.titleLarge.inter(), titleMedium = t.titleMedium.inter(), titleSmall = t.titleSmall.inter(),
        bodyLarge = t.bodyLarge.inter(), bodyMedium = t.bodyMedium.inter(), bodySmall = t.bodySmall.inter(),
        labelLarge = t.labelLarge.inter(), labelMedium = t.labelMedium.inter(), labelSmall = t.labelSmall.inter(),
    )
}
