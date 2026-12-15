package dev.airband.app

// What he can choose for each job, as cards (Choices.swift): the same picker is the body of a first-run screen
// and of that job's Settings page. What can be chosen, and how each stands, is the core's to say.

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.PlayCircle
import androidx.compose.material.icons.filled.StopCircle
import androidx.compose.material.icons.outlined.Circle
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.Choice
import uniffi.airband_radio.ChoiceJob
import uniffi.airband_radio.ChoicePlace
import uniffi.airband_radio.ChoiceState
import uniffi.airband_radio.VoiceChoice

/// Where a picker is shown: on the first run a choice is noted and fetched at the end; in Settings it is asked
/// about, then made at once.
enum class ChoiceMode { ONBOARDING, SETTINGS }

private val Red = Color(0xFFFF453A)

/// The words a job is introduced and asked about with, on the first run and in Settings alike.
val ChoiceJob.title get() = when (this) { ChoiceJob.READS -> "Summaries"; ChoiceJob.EARS -> "Listening"; ChoiceJob.VOICE -> "Voice" }
val ChoiceJob.headline get() = when (this) {
    ChoiceJob.READS -> "Long messages, cut down to what you need to read."
    ChoiceJob.EARS -> "Talk to your agents."
    ChoiceJob.VOICE -> "Your agents talk back."
}
val ChoiceJob.label get() = when (this) {
    ChoiceJob.READS -> "Model that writes the summaries"
    ChoiceJob.EARS -> "Model that writes down what you say"
    ChoiceJob.VOICE -> "Model that speaks"
}
fun ChoiceJob.asks(name: String, megabytes: UInt?): String {
    val fetch = megabytes?.let { "Download $name ($it MB) and " }
    return when (this) {
        ChoiceJob.READS -> "Have $name write your summaries?"
        ChoiceJob.EARS -> fetch?.let { it + "listen with it?" } ?: "Listen with $name on this phone?"
        ChoiceJob.VOICE -> fetch?.let { it + "speak with it?" } ?: "Speak with $name on this phone?"
    }
}
const val ToolsHeadline = "All your coding agents on one channel."

private val Choice.megabytesToFetch: UInt?
    get() = when (val s = state) { is ChoiceState.NeedsDownload -> s.megabytes; is ChoiceState.Stale -> s.megabytes; else -> null }

/// One thing he can choose, as a card: a tick, what it is, one line about it, and when it is the one chosen (or
/// being set up) whatever else it needs underneath.
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun ChoiceCard(title: String, subtitle: String, chosen: Boolean, open: Boolean = false, tag: String? = null, licenseUrl: String? = null, mark: (@Composable () -> Unit)? = null, hold: (() -> Unit)? = null, tap: () -> Unit, extra: @Composable () -> Unit = {}) {
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Palette.card)
            .border(2.dp, if (chosen) Palette.ink else Palette.raised, RoundedCornerShape(16.dp)).padding(horizontal = 14.dp, vertical = 13.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Row(Modifier.weight(1f).combinedClickable(onLongClick = hold, onClick = tap), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Icon(if (chosen) Icons.Filled.CheckCircle else Icons.Outlined.Circle, null, tint = if (chosen) Palette.ink else Palette.dim, modifier = Modifier.size(24.dp))
                mark?.invoke()
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(title, color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                        if (tag != null) Text(tag, color = Palette.ink, fontSize = 11.sp, fontWeight = FontWeight.Bold, modifier = Modifier.clip(CircleShape).background(Palette.raised).padding(horizontal = 6.dp, vertical = 1.dp))
                    }
                    if (subtitle.isNotEmpty()) Text(subtitle, color = Palette.soft, fontSize = 14.sp)
                }
            }
            if (licenseUrl != null) {
                val browser = LocalUriHandler.current
                Box(Modifier.heightIn(min = 48.dp).clickable(role = Role.Button, onClickLabel = "Open license for $title in browser") {
                    browser.openUri(licenseUrl)
                }, contentAlignment = Alignment.Center) {
                    Text("License \u2197", color = Palette.soft, fontSize = 13.sp)
                }
            }
        }
        if (chosen || open) extra()
    }
}

/// A field as the iPhone draws it: on the field colour, rounded, with what it is for until he types.
@Composable
fun Field(value: String, onValue: (String) -> Unit, hint: String, secret: Boolean = false, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp)).background(Palette.field).padding(horizontal = 12.dp), contentAlignment = Alignment.CenterStart) {
        if (value.isEmpty()) Text(hint, color = Palette.quiet, fontSize = 16.sp)
        BasicTextField(value, onValue, Modifier.fillMaxWidth(), singleLine = true, textStyle = TextStyle(color = Palette.ink, fontSize = 16.sp, fontFamily = Inter), cursorBrush = SolidColor(Palette.signal),
            visualTransformation = if (secret) PasswordVisualTransformation() else androidx.compose.ui.text.input.VisualTransformation.None)
    }
}

/// A full-width button: ink when it can go; quiet words on a raised fill when it cannot yet.
@Composable
fun BigButton(text: String, enabled: Boolean = true, height: Int = 44, corner: Int = 12, busy: Boolean = false, onTap: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = height.dp).clip(RoundedCornerShape(corner.dp)).background(Palette.goFill(enabled)).clickable(enabled = enabled, onClick = onTap),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
    ) {
        Text(text, color = Palette.goWords(enabled), fontSize = if (height > 50) 18.sp else 16.sp, fontWeight = FontWeight.SemiBold)
        if (busy) CircularProgressIndicator(Modifier.size(14.dp), color = Palette.ground, strokeWidth = 2.dp)
    }
}

/// What a service needs before it can be used: its key unless one is kept, and anything else it is told. "Use it"
/// has the core try the key first; one that does not pass is not kept.
@Composable
private fun ServiceEntry(choice: Choice, use: (String?, Map<String, String>, (String?) -> Unit) -> Unit) {
    var key by remember { mutableStateOf("") }
    val told = remember { mutableStateMapOf<String, String>() }
    var more by remember { mutableStateOf(false) }
    var checking by remember { mutableStateOf(false) }
    var wrong by remember { mutableStateOf<String?>(null) }
    var replacing by remember { mutableStateOf(false) }
    val kept = choice.hasKey && !replacing
    val ready = !checking && !(choice.key && !kept && key.isBlank())
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (choice.voices.isNotEmpty()) VoiceGrid(choice.voices, told["voice"] ?: choice.voice) { told["voice"] = it.name }
        if (choice.key) {
            if (kept) Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Uses the key you already gave", color = Palette.soft, fontSize = 14.sp, modifier = Modifier.weight(1f))
                Text("Change key", color = Palette.ink, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { replacing = true })
            } else Field(key, { key = it }, choice.keyName, secret = true)
        }
        val asks = choice.asks.filter { choice.voices.isEmpty() || it.field != "voice" }
        if (asks.isNotEmpty()) {
            if (more) asks.forEach { a -> Field(told[a.field] ?: "", { told[a.field] = it }, if (a.usual.isEmpty()) a.question else "${a.question}: ${a.usual}") }
            else Text("More settings", color = Palette.quiet, fontSize = 14.sp, fontWeight = FontWeight.Medium, modifier = Modifier.clickable { more = true })
        }
        BigButton("Use it", enabled = ready, busy = checking) {
            checking = true; wrong = null
            use(key.trim().ifEmpty { null }, told.filterValues { it.isNotBlank() }) { problem ->
                checking = false; wrong = problem
                if (problem == null) { key = ""; replacing = false }
            }
        }
        wrong?.let { Text(it, color = Red, fontSize = 13.sp) }
    }
}

/// A few voices to choose from: a tile each, with a clip to hear first where there is one.
@Composable
fun VoiceGrid(choices: List<VoiceChoice>, chosen: String, pick: (VoiceChoice) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        choices.chunked(2).forEach { pair ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                pair.forEach { v ->
                    val on = chosen == v.name
                    Row(
                        Modifier.weight(1f).clip(RoundedCornerShape(12.dp)).background(if (on) Palette.ink else Palette.raised).clickable { pick(v) }.padding(horizontal = 10.dp, vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp),
                    ) {
                        if (v.preview.isNotEmpty()) {
                            val playing = VoiceClips.previewing == v.name
                            Icon(if (playing) Icons.Filled.StopCircle else Icons.Filled.PlayCircle, if (playing) "Stop ${v.label}" else "Hear ${v.label}", tint = if (on) Palette.ground else Palette.ink,
                                modifier = Modifier.size(30.dp).clip(CircleShape).clickable { VoiceClips.preview(Radio.get(), v) })
                        }
                        Column(Modifier.heightIn(min = 30.dp), verticalArrangement = Arrangement.Center) {
                            Text(v.label, color = if (on) Palette.ground else Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
                            if (v.about.isNotEmpty()) Text(v.about, color = if (on) Palette.ground else Palette.ink, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
                if (pair.size == 1) Spacer(Modifier.weight(1f))
            }
        }
    }
}

/// Settings, a listener that can hear him while the one he chose gets ready: the way to make it the backup, or to
/// stop.
@Composable
private fun BackupButton(isBackup: Boolean, tap: () -> Unit) {
    Box(
        Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).border(1.dp, Palette.dim, RoundedCornerShape(12.dp)).clickable(onClick = tap),
        contentAlignment = Alignment.Center,
    ) {
        Text(if (isBackup) "Stop using as backup" else "Use as backup", color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
    }
}

/// Opens the services that are not among the few shown first.
@Composable
private fun MoreServices(shown: Boolean, show: () -> Unit) {
    if (!shown) Text("More services", color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
        modifier = Modifier.fillMaxWidth().heightIn(min = 36.dp).clickable(onClick = show).padding(horizontal = 2.dp, vertical = 8.dp))
}

/// Everything he can choose for one job, as cards: the one chosen is marked, and tapping another chooses it.
@Composable
fun ChoicePicker(radio: Radio, job: ChoiceJob, mode: ChoiceMode) {
    val all = radio.view?.settings?.jobs?.firstOrNull { it.job == job }?.choices ?: emptyList()
    var open by remember { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf<Choice?>(null) }
    var more by remember { mutableStateOf(false) }
    var wrong by remember { mutableStateOf<String?>(null) }
    fun choose(c: Choice, key: String? = null, settings: Map<String, String> = emptyMap(), done: (String?) -> Unit = {}) {
        wrong = null
        radio.work({ radio.desk.chooseFor(job, c.id, key, settings, mode == ChoiceMode.ONBOARDING) }) { problem ->
            if (problem == null) open = null else if (open != c.id) wrong = problem
            done(problem)
        }
    }
    fun tapped(c: Choice) {
        // one this phone cannot run says why on its card, and is not chosen; the one chosen is readied on its card
        if (c.state is ChoiceState.CannotRun || c.chosen) return
        when {
            c.place == ChoicePlace.SERVICE && (c.key || c.asks.isNotEmpty()) -> open = if (open == c.id) null else c.id
            mode == ChoiceMode.ONBOARDING -> choose(c)
            else -> asking = c
        }
    }
    // Settings: which one hears him while the listening model gets ready, picked from the same list
    fun backUp(id: String?) {
        wrong = null
        radio.work({ radio.desk.chooseBackup(job, id) }) { wrong = it }
    }
    var holding by remember { mutableStateOf<String?>(null) }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        all.filter { more || !it.more || it.chosen }.forEach { c ->
            val backs = mode == ChoiceMode.SETTINGS && (c.backup || c.canBackUp)
            Box {
                ChoiceCard(c.title, c.line, c.chosen, open = open == c.id || c.state is ChoiceState.Working, tag = if (c.backup) "Backup" else null, licenseUrl = c.licenseUrl, hold = if (backs) ({ holding = c.id }) else null, tap = { tapped(c) }) {
                    // what leaves for whom: there before "Use it" or Continue agrees to it
                    c.sends?.let { if (open == c.id || c.chosen) Text(it, color = Palette.soft, fontSize = 13.sp) }
                    val state = c.state
                    when {
                        open == c.id -> Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            ServiceEntry(c) { key, settings, done -> choose(c, key, settings, done) }
                            if (backs) BackupButton(c.backup) { backUp(if (c.backup) null else c.id); open = null }
                        }
                        c.backup -> if (backs) BackupButton(true) { backUp(null); open = null }
                        state is ChoiceState.Working -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            state.fraction?.let { LinearProgressIndicator({ it.toFloat() }, Modifier.fillMaxWidth(), color = Palette.ink, trackColor = Palette.raised) }
                                ?: CircularProgressIndicator(Modifier.size(16.dp), color = Palette.ink, strokeWidth = 2.dp)
                            Row {
                                Text(state.label, color = Palette.soft, fontSize = 13.sp, modifier = Modifier.weight(1f))
                                if (state.fraction != null) Text("Stop", color = Palette.ink, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { radio.call("It did not stop.") { radio.desk.stopModelFetch() } })
                            }
                        }
                        c.chosen -> Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            if (state is ChoiceState.Failed) Text(state.why, color = Red, fontSize = 13.sp)
                            if (state is ChoiceState.NotReady) Text(state.why, color = Red, fontSize = 13.sp)
                            // what gets it ready, in the core's words: a download, an update, another try
                            c.action?.let { Text(it, color = Palette.ink, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { choose(c) }) }
                            if (c.voices.isNotEmpty()) VoiceGrid(c.voices, c.voice) { v -> radio.work({ radio.desk.chooseVoice(v.name) }) { wrong = it } }
                            val hear = job == ChoiceJob.VOICE && c.place == ChoicePlace.SERVICE
                            if (hear || c.key && c.hasKey) Row(verticalAlignment = Alignment.CenterVertically) {
                                if (hear) Text("Hear it", color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { radio.sampleVoice { wrong = it } })
                                Spacer(Modifier.weight(1f))
                                if (c.key && c.hasKey) Text("Change key", color = Palette.ink, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable { open = c.id })
                            }
                        }
                    }
                }
                // a long press on a listener that can hear him while the model gets ready, as the iPhone's menu
                DropdownMenu(holding == c.id && backs, { holding = null }, containerColor = Palette.card) {
                    DropdownMenuItem({ Text(if (c.backup) "Stop using as backup" else "Use as backup", color = Palette.ink) }, { holding = null; backUp(if (c.backup) null else c.id) })
                }
            }
        }
        MoreServices(more) { more = true }
        ContactRow(radio.view?.settings?.jobs?.firstOrNull { it.job == job }?.contact)
        wrong?.let { Text(it, color = Red, fontSize = 13.sp) }
    }
    asking?.let { c ->
        AlertDialog({ asking = null }, { TextButton({ asking = null; choose(c) }) { Text(if (c.megabytesToFetch == null) "Switch" else "Download", color = Palette.ink) } },
            dismissButton = { TextButton({ asking = null }) { Text("Cancel", color = Palette.soft) } },
            title = { Text(job.asks(c.title, c.megabytesToFetch)) }, containerColor = Palette.card)
    }
}

/// The coding tools he uses: one is chosen on the first run (`single`), and more are added in Settings.
@Composable
fun ToolsPicker(radio: Radio, single: Boolean) {
    val settings = radio.view?.settings ?: return
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        settings.codingTools.forEach { tool ->
            val on = tool.id in settings.tools
            ChoiceCard(tool.name, "", on, mark = { ToolMark(tool.id, 24) }, tap = {
                val now = when {
                    single -> listOf(tool.id)
                    on -> settings.tools - tool.id
                    else -> settings.tools + tool.id
                }
                radio.desk.setTools(now); radio.refresh()
            })
        }
        ContactRow(settings.toolsContact)
    }
}
