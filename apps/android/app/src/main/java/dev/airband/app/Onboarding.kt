package dev.airband.app

// The first run (Onboarding.swift). First the coding agent he uses most; then a screen for each job the core
// lists (what writes his summaries, what listens, what speaks), each with a choice already made that needs
// nothing from him. The last screen puts airband on his computer and pairs the two. Which screen he is on, how
// many there are and what its buttons do are the core's (`DeskSettings.firstRun`).

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.ComputerSetup
import uniffi.airband_radio.DownloadAsk
import uniffi.airband_radio.FirstRun
import uniffi.airband_radio.FirstRunGo
import uniffi.airband_radio.FirstRunNext
import uniffi.airband_radio.FirstRunPage
import uniffi.airband_radio.NoteLevel

/// Whether he has been through the first run on this phone.
object Onboarded {
    private fun prefs(c: Context) = c.getSharedPreferences("airband", Context.MODE_PRIVATE)
    fun done(c: Context): Boolean = prefs(c).getBoolean("onboarded", false)
    fun set(c: Context) = prefs(c).edit().putBoolean("onboarded", true).apply()
}

/// The coding tools this app has a picture for, by the id of their row in the catalogue: the same pictures the
/// iPhone has. The one place a tool is named in the app; a tool without one is drawn as a terminal, or not at all.
val toolMarks = mapOf(
    "claude-code" to R.drawable.harness_claude_code,
    "codex" to R.drawable.harness_codex,
    "opencode" to R.drawable.harness_opencode,
    "antigravity-cli" to R.drawable.harness_antigravity_cli,
)

/// A coding tool's mark, drawn in ink; nothing for a tool [toolMarks] has no picture for.
@Composable
fun ToolMark(id: String, size: Int, tint: Color = Palette.ink) {
    val res = toolMarks[id]
    if (res != null) Icon(painterResource(res), null, tint = tint, modifier = Modifier.size(size.dp))
}

@Composable
fun Onboarding(radio: Radio, close: () -> Unit) {
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    var wrong by remember { mutableStateOf<String?>(null) }
    var downloads by remember { mutableStateOf<DownloadAsk?>(null) }
    var scanning by remember { mutableStateOf(false) }
    DisposableEffect(Unit) {
        radio.desk.firstRunOpen(0u); radio.refresh()
        onDispose { radio.desk.firstRunClose(); radio.refresh() }
    }
    val run = radio.view?.settings?.firstRun
    fun leave(problem: String?) {
        Onboarded.set(context)
        problem?.let { radio.tell(it, NoteLevel.ERROR) }
        close()
    }
    // close, and fetch the models he chose that run on this phone while he uses the app
    fun fetch() {
        radio.work({ radio.desk.finishChoices() }) { it?.let { p -> radio.tell(p, NoteLevel.ERROR) } }
        leave(null)
    }
    fun finish() {
        radio.refresh()
        val ask = radio.view?.settings?.downloads
        if (ask != null) downloads = ask else fetch()
    }
    // paired on the computer's screen, by the scan or by a link, or in the demo
    LaunchedEffect(run?.done) { if (run?.done == true) finish() }
    fun scan() { scanning = true }
    fun next() {
        wrong = null
        when (radio.desk.firstRunGo()) {
            FirstRunNext.MOVED -> radio.refresh()
            FirstRunNext.FINISH -> finish()
            FirstRunNext.SCAN -> scan()
            FirstRunNext.NOTHING -> {}
        }
    }
    if (!scanning) Column(Modifier.fillMaxSize().background(Palette.ground).systemBarsPadding().imePadding().padding(start = 24.dp, end = 24.dp, bottom = 16.dp)) {
        if (run == null) return@Column
        // how far through he is: a bar for each screen
        Row(Modifier.padding(top = 18.dp, bottom = 20.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            repeat(run.steps.toInt()) { i -> Box(Modifier.weight(1f).height(4.dp).clip(CircleShape).background(if (i <= run.at.toInt()) Palette.ink else Palette.raised)) }
        }
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            when (val page = run.page) {
                is FirstRunPage.Tools -> {
                    Headline(ToolsHeadline)
                    Text("airband runs on your computer. Which agent do you use there?", color = Palette.soft, fontSize = 16.sp)
                    ToolsPicker(radio, single = true)
                }
                is FirstRunPage.Job -> {
                    Headline(page.job.headline)
                    Text(page.job.label, color = Palette.quiet, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(top = 2.dp))
                    androidx.compose.runtime.key(run.at) { ChoicePicker(radio, page.job, ChoiceMode.ONBOARDING) }
                }
                is FirstRunPage.Computer -> Computer(radio, context, run.computer)
            }
        }
        wrong?.let { Text(it, color = Color(0xFFFF453A), fontSize = 13.sp, modifier = Modifier.padding(bottom = 10.dp)) }
        Row(
            Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(18.dp)).background(Palette.goFill(run.canGo)).clickable(enabled = run.canGo) { next() },
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        ) {
            if (run.go == FirstRunGo.SCAN) Icon(Icons.Filled.QrCodeScanner, null, tint = Palette.goWords(run.canGo), modifier = Modifier.size(22.dp))
            Text(if (run.go == FirstRunGo.SCAN) "Scan the code" else "Continue", color = Palette.goWords(run.canGo), fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
        }
        // on the first screen, whichever that is: he has airband on another device already, which adds this one, and
        // only what is this phone's own is chosen
        if (run.at == 0u && radio.view?.paired != true) Box(
            Modifier.padding(top = 10.dp).fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(18.dp)).background(Palette.raised).clickable { scan() },
            contentAlignment = Alignment.Center,
        ) { Text(Words.join.already, color = Palette.ink, fontSize = 18.sp, fontWeight = FontWeight.SemiBold) }
        Row(Modifier.padding(top = 12.dp).fillMaxWidth().heightIn(min = 30.dp), verticalAlignment = Alignment.CenterVertically) {
            if (run.back) Text("Back", color = Palette.quiet, fontSize = 15.sp, fontWeight = FontWeight.Medium, modifier = Modifier.clickable { radio.desk.firstRunBack(); radio.refresh() })
            Spacer(Modifier.weight(1f))
            if (run.paste) Text(Words.pasteLink, color = Palette.quiet, fontSize = 15.sp, fontWeight = FontWeight.Medium, modifier = Modifier.clickable {
                wrong = radio.pair(clipboard.getText()?.text ?: "")
            })
        }
    }
    // paired from the first screen, by a code another of his devices showed: on to what is this phone's own to
    // choose, what listens and what speaks
    if (scanning) ScanSheet(radio) {
        scanning = false
        val v = radio.view
        if (v != null && v.paired && !v.demo && run?.done != true) { radio.desk.firstRunJoined(); radio.refresh() }
    }
    downloads?.let { ask ->
        AlertDialog({ downloads = null; leave(null) }, { TextButton({ downloads = null; fetch() }) { Text(ask.button, color = Palette.ink) } },
            dismissButton = { TextButton({ downloads = null; leave(null) }) { Text("Not now", color = Palette.soft) } },
            title = { Text(ask.title) }, containerColor = Palette.card)
    }
}

@Composable
private fun Headline(text: String) = Text(text, color = Palette.ink, fontSize = 30.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.6).sp, lineHeight = 36.sp)

/// The last step: put airband on his computer, then scan the code it shows.
@Composable
private fun Computer(radio: Radio, context: Context, setup: ComputerSetup) {
    val clipboard = LocalClipboardManager.current
    var copied by remember { mutableStateOf<String?>(null) }
    fun copy(cmd: String) {
        clipboard.setText(AnnotatedString(cmd))
        copied = cmd
    }
    Column(verticalArrangement = Arrangement.spacedBy(18.dp)) {
        Headline("Last, your computer.")
        Text(setup.open, color = Palette.soft, fontSize = 16.sp)
        Column(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Palette.card).border(1.dp, Palette.raised, RoundedCornerShape(16.dp)).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(setup.commandLabel, color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                Text(setup.command, color = Palette.signal, fontSize = 14.sp, fontWeight = FontWeight.Medium, fontFamily = FontFamily.Monospace)
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Box(
                    Modifier.weight(1f).heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).background(Palette.raised).clickable { copy(setup.command) },
                    contentAlignment = Alignment.Center,
                ) { Text(if (copied == setup.command) "Copied" else "Copy", color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold) }
                Box(
                    Modifier.weight(1.6f).heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).background(Palette.raised).clickable {
                        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, setup.command)
                        context.startActivity(Intent.createChooser(send, null))
                    },
                    contentAlignment = Alignment.Center,
                ) { Text("Send to your computer", color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold) }
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.raised))
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(setup.altCommandLabel, color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                    Text(setup.altCommand, color = Palette.signal, fontSize = 13.sp, fontWeight = FontWeight.Medium, fontFamily = FontFamily.Monospace)
                }
                Box(
                    Modifier.heightIn(min = 34.dp).clip(RoundedCornerShape(10.dp)).background(Palette.raised).clickable { copy(setup.altCommand) }.padding(horizontal = 12.dp),
                    contentAlignment = Alignment.Center,
                ) { Text(if (copied == setup.altCommand) "Copied" else "Copy", color = Palette.ink, fontSize = 13.sp, fontWeight = FontWeight.SemiBold) }
            }
        }
        Text(setup.then, color = Palette.soft, fontSize = 15.sp)
        setup.toolNote?.let { Text(it, color = Palette.quiet, fontSize = 14.sp) }
        // for someone with no computer to pair yet
        Text(Words.tryDemo, color = Palette.quiet, fontSize = 15.sp, fontWeight = FontWeight.Medium, modifier = Modifier.clickable { radio.tryDemo() })
    }
}
