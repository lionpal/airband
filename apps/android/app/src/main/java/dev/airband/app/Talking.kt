package dev.airband.app

// Pieces of the bar the chat ends in (FeedView+Bar.swift): the words the voice is saying, lit as it says them; the
// speaker's hint and the line that says reading aloud is on; and the button that sends what he typed, which shows
// it going, there, or not sent; and the way to put the keyboard down.

import android.content.Context
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.KeyboardHide
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import uniffi.airband_radio.DeskView

/// The hints that are shown once in a while (Hints.swift): when each is due.
object Hints {
    private val prefs get() = AirbandApp.instance.getSharedPreferences("airband", Context.MODE_PRIVATE)
    /// From the speaker button, once, after his first message is answered, while he has not used it lately.
    const val speaker = "Hint: turn on the speaker and airband reads you what matters, hands-free"
    /// Not used for this long counts as not used.
    private const val forgotten = 30L * 24 * 3600 * 1000
    val speakerHintDue: Boolean get() {
        val used = prefs.getLong("speaker.used", 0); val hinted = prefs.getLong("speaker.hinted", 0)
        val lately = used > 0 && System.currentTimeMillis() - used < forgotten
        return !lately && hinted <= used
    }
    fun speakerHinted() = prefs.edit().putLong("speaker.hinted", System.currentTimeMillis()).apply()
    fun speakerUsed() = prefs.edit().putLong("speaker.used", System.currentTimeMillis()).apply()
    /// When this run of the app began, as messages are timed: his messages since then are the ones a reply can be to.
    val since = System.currentTimeMillis().toULong()
    /// The speaker's hint has been shown this run.
    var speakerHinted = false
}

/// The moment to say what the speaker does, once: his first message this run is answered, and nothing is being
/// said or read. True while the hint is up; turning the speaker on puts it away for a long while.
@Composable
fun speakerHint(radio: Radio, view: DeskView): Pair<Boolean, () -> Unit> {
    var up by remember { mutableStateOf(false) }
    LaunchedEffect(view.calling) { if (view.calling) { Hints.speakerUsed(); up = false } }
    LaunchedEffect(view.feed.lastOrNull()?.id) {
        val last = view.feed.lastOrNull() ?: return@LaunchedEffect
        if (Hints.speakerHinted || view.calling || view.mic != uniffi.airband_radio.MicState.SHUT || radio.caption != null || !Hints.speakerHintDue) return@LaunchedEffect
        if (last.his || view.feed.none { it.his && it.at >= Hints.since && it.at <= last.at }) return@LaunchedEffect
        Hints.speakerHinted = true
        Hints.speakerHinted()
        up = true
    }
    return up to { up = false }
}

/// From the speaker button, once: what it does. A tap on it puts it away.
@Composable
fun SpeakerPop(close: () -> Unit) {
    Text(
        Hints.speaker, color = Palette.ink, fontSize = 14.sp, fontWeight = FontWeight.Medium,
        modifier = Modifier.widthIn(max = 320.dp).frosted(RoundedCornerShape(14.dp), 0.95f).clickable(onClick = close).padding(horizontal = 14.dp, vertical = 10.dp),
    )
}

/// Said once when he turns reading aloud on, then gone after a few seconds: what the green button now does.
@Composable
fun JoinedNote(note: Int, shown: Boolean, gone: () -> Unit, modifier: Modifier = Modifier) {
    LaunchedEffect(note) { if (shown) { delay(3000); gone() } }
    AnimatedVisibility(shown, modifier, enter = fadeIn(), exit = fadeOut()) {
        Box(Modifier.height(28.dp).frosted(CircleShape, 0.9f).padding(horizontal = 14.dp), contentAlignment = Alignment.Center) {
            Text("New messages will be read aloud", color = Palette.soft, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
        }
    }
}

/// What the voice is saying, the words lighting up as it says them; a long message followed along, the words just
/// said and the ones coming (the core decides how much shows).
@Composable
fun CaptionLine(radio: Radio, caption: Radio.Caption) {
    var shown by remember(caption) { mutableStateOf(radio.captionShown(caption)) }
    LaunchedEffect(caption) {
        while (true) { shown = radio.captionShown(caption); delay(60) }
    }
    Text(
        buildAnnotatedString {
            withStyle(SpanStyle(color = Palette.ink)) { append(shown.said) }
            withStyle(SpanStyle(color = Palette.quiet)) { append(shown.coming) }
        },
        fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 2, textAlign = TextAlign.Center,
        modifier = Modifier.padding(horizontal = 8.dp).fillMaxWidth().frosted(RoundedCornerShape(16.dp), 0.8f).heightIn(min = 18.dp).padding(horizontal = 14.dp, vertical = 4.dp),
    )
}

/// What he sent from the box, as its button shows it: on its way, there (a tick for a moment), or not sent (try
/// again). Nothing once the button is the microphone again.
enum class BoxSend { GOING, THERE, FAILED }

/// Follows what he sent from the box to where it got, as the core says: there once its computer has it (or it waits
/// its turn there), not sent when it comes back undelivered. The tick goes after a moment, and at his next letter.
@Composable
fun followBoxSend(view: DeskView, draft: String): androidx.compose.runtime.MutableState<BoxSend?> {
    val state = remember { mutableStateOf<BoxSend?>(null) }
    var send by state
    LaunchedEffect(view.latest) { val now = view.latest; if (send == BoxSend.GOING && now != null && !now.sending) send = BoxSend.THERE }
    val mine = view.feed.lastOrNull { it.his }
    LaunchedEffect(mine?.id, mine?.queued, mine?.heldThere) { if (send == BoxSend.GOING && mine != null && (mine.queued || mine.heldThere)) send = BoxSend.THERE }
    var sending by remember { mutableStateOf(view.sending.size) }
    var failed by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(view.sending.map { it.id }) {
        if (send == BoxSend.GOING && view.sending.size > sending) { send = BoxSend.FAILED; failed = view.sending.last().id }
        // it has left the list since: sent once he said who it is for, or deleted
        else if (send == BoxSend.FAILED && view.sending.none { it.id == failed }) send = null
        sending = view.sending.size
    }
    LaunchedEffect(send) { if (send == BoxSend.THERE) { delay(800); if (send == BoxSend.THERE) send = null } }
    LaunchedEffect(draft) { if (draft.isNotBlank() && send == BoxSend.THERE) send = null }
    return state
}

/// The button beside the box: the arrow that sends, or with nothing typed the microphone (the way back to
/// talking); what he just sent shows on it until it has gone. Dark on light while there is something to send.
@Composable
fun SendButton(view: DeskView, empty: Boolean, shows: BoxSend?, onTap: () -> Unit) {
    val mic = empty && shows == null
    Box(Modifier.size(54.dp), contentAlignment = Alignment.Center) {
        // the microphone, while the listening model gets ready: how far, as around the big one. Only while it is the
        // microphone: never around the send button or a tick
        val readying = view.micReadying
        if (mic && readying != null) MicRing(readying, 3.dp, Modifier.requiredSize(62.dp))
        Box(
            Modifier.size(54.dp).background(if (mic) Palette.raised else Palette.ink, CircleShape).clickable(onClick = onTap),
            contentAlignment = Alignment.Center,
        ) {
            AnimatedContent(if (shows != null) shows.name else if (mic) "mic" else "send", transitionSpec = { (fadeIn() + scaleIn(initialScale = 0.6f)) togetherWith fadeOut() }, label = "send") { what ->
                val tint = if (what == "mic") Palette.ink else Palette.ground
                when (what) {
                    "GOING" -> CircularProgressIndicator(Modifier.size(22.dp), color = Palette.ground, strokeWidth = 2.5.dp)
                    "THERE" -> Icon(Icons.Filled.Check, "Sent", tint = tint, modifier = Modifier.size(24.dp))
                    "FAILED" -> Icon(Icons.Filled.Refresh, "Not sent. Try again.", tint = tint, modifier = Modifier.size(24.dp))
                    "mic" -> Icon(Icons.Filled.Mic, "Back to talking", tint = tint, modifier = Modifier.size(26.dp))
                    else -> Icon(Icons.Filled.ArrowUpward, view.composer.sendTo?.let { "Send to ${it.name}" } ?: "Send", tint = tint, modifier = Modifier.size(26.dp))
                }
            }
        }
    }
}

/// The keyboard is up: a small round button that puts it down, floating at the far right above the one that sends.
@Composable
fun HideKeyboard(modifier: Modifier = Modifier, onTap: () -> Unit) {
    Box(modifier.size(44.dp).frosted(CircleShape).clickable(onClick = onTap), contentAlignment = Alignment.Center) {
        Icon(Icons.Filled.KeyboardHide, "Hide the keyboard", tint = Palette.ink, modifier = Modifier.size(20.dp))
    }
}
