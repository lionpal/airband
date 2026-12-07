package dev.airband.app

// Settings (Settings.swift): a grouped list as the iPhone's, each row opening its own page. A row for each job the
// core lists (what listens, what speaks, what writes the summaries) opens the same picker the first run showed;
// then his coding agents, whole messages, his computers with the way to add one, support and the legal pages.
// While it is open the core says what its choices show (`settingsOpen`).

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material.icons.filled.UnfoldMore
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.DesktopMac
import androidx.compose.material.icons.outlined.DesktopWindows
import androidx.compose.material.icons.outlined.Dns
import androidx.compose.material.icons.outlined.Laptop
import androidx.compose.material.icons.outlined.Memory
import androidx.compose.material.icons.outlined.Pets
import androidx.compose.material.icons.outlined.Storage
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.ChoiceJob
import uniffi.airband_radio.ComputerPicture
import uniffi.airband_radio.ContactNote
import uniffi.airband_radio.DeskComputer
import androidx.compose.material.icons.outlined.PersonAddAlt
import uniffi.airband_radio.RadioException
import uniffi.airband_radio.acknowledgments
import uniffi.airband_radio.errorWords

/// One page of Settings: the list, or one of the pages it opens.
private sealed interface Page {
    data object List : Page
    data class Job(val job: ChoiceJob) : Page
    data object Brief : Page
    data object Tools : Page
    data object Thanks : Page
    data object Invite : Page
    data object Clients : Page
}

private val Red = Color(0xFFFF453A)
/// The grey of the iPhone's grouped settings sheet, and of its cards and the lines between rows.
private val Sheet = Color(0xFF1C1C1E)
private val Card = Color(0xFF2C2C2E)
private val Rule = Color(0xFF3A3A3C)

@Composable
fun Settings(radio: Radio, close: () -> Unit) {
    val pages = remember { mutableStateListOf<Page>(Page.List) }
    var scanning by remember { mutableStateOf(false) }
    DisposableEffect(Unit) {
        radio.desk.settingsOpen(true); radio.refresh()
        onDispose { radio.desk.settingsOpen(false); radio.refresh() }
    }
    BackHandler { if (pages.size > 1) pages.removeAt(pages.lastIndex) else close() }
    val page = pages.last()
    Column(Modifier.fillMaxSize().background(Sheet).systemBarsPadding().imePadding()) {
        // the bar: back on a page it opened, Done on the list; the page's name in the middle
        Box(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 8.dp)) {
            if (page != Page.List) Box(Modifier.align(Alignment.CenterStart).size(44.dp).clip(CircleShape).clickable { pages.removeAt(pages.lastIndex) }, contentAlignment = Alignment.Center) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back", tint = Palette.ink, modifier = Modifier.size(22.dp))
            }
            Text(title(page), color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.align(Alignment.Center))
            if (page == Page.List) Text("Done", color = Palette.signal, fontSize = 17.sp, fontWeight = FontWeight.SemiBold,
                modifier = Modifier.align(Alignment.CenterEnd).clip(CircleShape).background(Card).clickable(onClick = close).padding(horizontal = 18.dp, vertical = 9.dp))
        }
        when (page) {
            Page.List -> SettingsList(radio, open = { pages.add(it) }, scan = { scanning = true }, close = close)
            is Page.Job -> ChoicePage(page.job.headline) { androidx.compose.runtime.key(page.job) { ChoicePicker(radio, page.job, ChoiceMode.SETTINGS) } }
            Page.Tools -> ChoicePage(ToolsHeadline) {
                Text("Check the ones you use.", color = Palette.soft, fontSize = 15.sp)
                ToolsPicker(radio, single = false)
            }
            Page.Brief -> BriefPage(radio)
            Page.Invite -> Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp)) {
                JoinShow(radio, uniffi.airband_core.Role.INVITER) { pages.removeAt(pages.lastIndex) }
            }
            Page.Clients -> ClientsPage(radio)
            Page.Thanks -> Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                acknowledgments().forEach { Text(it, color = Palette.soft, fontSize = 14.sp) }
            }
        }
    }
    if (scanning) ScanSheet(radio) { scanning = false }
}

private fun title(page: Page): String = when (page) {
    Page.List -> "Settings"
    is Page.Job -> page.job.title
    Page.Brief -> "Summary instructions"
    Page.Tools -> "Coding agents"
    Page.Thanks -> "Acknowledgments"
    Page.Invite -> Words.join.pairNew
    Page.Clients -> Words.join.clients
}

/// A page a row opens: its headline over its picker, scrolling.
@Composable
private fun ChoicePage(headline: String, picker: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Text(headline, color = Palette.ink, fontSize = 26.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.5).sp, lineHeight = 31.sp)
        picker()
    }
}

@Composable
private fun SettingsList(radio: Radio, open: (Page) -> Unit, scan: () -> Unit, close: () -> Unit) {
    val view = radio.view ?: return
    val settings = view.settings
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    var forgetting by remember { mutableStateOf<DeskComputer?>(null) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(top = 8.dp, bottom = 32.dp)) {
        // what writes the summaries sits last, right above how it is told to write them
        val jobs = settings?.jobs.orEmpty().let { all -> all.filter { it.job != ChoiceJob.READS } + all.filter { it.job == ChoiceJob.READS } }
        Group {
            jobs.forEachIndexed { i, j ->
                if (i > 0) Line()
                NavRow(j.job.title, j.chosen) { open(Page.Job(j.job)) }
            }
            if (jobs.isNotEmpty()) Line()
            NavRow("Summary instructions") { open(Page.Brief) }
        }
        Group { NavRow("Coding agents", view.tools.joinToString(", ") { it.name }) { open(Page.Tools) } }
        Group {
            SwitchRow("Show whole messages", radio.showWhole) { radio.keepShowWhole(it) }
        }
        Footer("Messages read aloud stay short.")
        if (view.stations.isNotEmpty() && !view.demo) {
            Heading("Experimental")
            Group {
                // off until he turns it on; on, his computers are introduced to each other
                SwitchRow("Agents on your computers can message each other", settings?.peers == true) { radio.desk.setPeers(it); radio.refresh() }
                if (settings?.peers == true) {
                    Line()
                    SwitchRow("Agents can start agents", settings.peersStart) { radio.desk.setPeersStart(it); radio.refresh() }
                    Line()
                    SwitchRow("Computers can take sessions from each other", settings.peersMove) { radio.desk.setPeersMove(it); radio.refresh() }
                }
            }
        }
        // his computers, each with an ✕ to forget it, and the way to pair another under them
        Heading("Computers")
        Group {
            if (view.severalComputers) {
                MainComputer(radio, view.stations, view.mainComputer)
                Line()
            }
            view.stations.forEach { c ->
                Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 18.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(c.name, color = Palette.ink, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    PicturePicker(c) { radio.desk.setComputerPicture(c.id, it); radio.refresh() }
                    if (!view.demo) Box(Modifier.padding(start = 6.dp).size(28.dp).clip(CircleShape).background(Palette.raised).clickable { forgetting = c }, contentAlignment = Alignment.Center) {
                        Icon(Icons.Filled.Close, "Forget ${c.name}", tint = Palette.soft, modifier = Modifier.size(14.dp))
                    }
                }
                Line()
            }
            // the camera takes the code `airband pair` shows, and the one another of his airband apps shows
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClick = scan).padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Icon(Icons.Filled.QrCodeScanner, null, tint = Palette.signal, modifier = Modifier.size(26.dp))
                Text(Words.join.add, color = Palette.signal, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            }
            Line()
            // the other way in, for a link sent to the phone: smaller, under the scan
            Text(Words.pasteLink, color = Palette.soft, fontSize = 15.sp, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable {
                val link = clipboard.getText()?.text
                // an invitation pasted opens the adding where the scanner would
                if (link.isNullOrBlank()) radio.tell("Copy the link first.", uniffi.airband_radio.NoteLevel.WARNING)
                else if (radio.pair(link) == null) { if (radio.join != null) scan() else close() }
            }.padding(horizontal = 18.dp, vertical = 15.dp))
            // an invitation for a new device to scan, or paste: this one adds it to his computers
            if (view.stations.isNotEmpty() && !view.demo) {
                Line()
                Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { open(Page.Invite) }.padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                    Icon(Icons.Outlined.PersonAddAlt, null, tint = Palette.signal, modifier = Modifier.size(26.dp))
                    Text(Words.join.pairNew, color = Palette.signal, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                }
            }
            if (view.demo) {
                Line()
                Text("Leave the demo", color = Red, fontSize = 17.sp, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable { radio.leaveDemo(); close() }.padding(horizontal = 18.dp, vertical = 14.dp))
            }
        }
        if (view.severalComputers) Footer("New agents start here.")
        Footer(Words.howToPair(" Keep the link private."))
        if (view.paired && !view.demo) Group { NavRow(Words.join.clients) { open(Page.Clients) } }
        settings?.contact?.let { ways ->
            Heading("Support")
            Group {
                Row(Modifier.fillMaxWidth().padding(14.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    SupportButton(ways.text.label, Modifier.weight(1f)) { text(context, ways.text) }
                    ways.whatsapp?.let { w -> SupportButton(w.label, Modifier.weight(1f)) { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(w.url))) } }
                }
            }
        }
        Spacer(Modifier.height(28.dp))
        Group {
            LinkRow("Privacy policy") { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://airband.dev/privacy"))) }
            Line()
            LinkRow("Terms") { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://airband.dev/terms"))) }
            Line()
            NavRow("Acknowledgments") { open(Page.Thanks) }
        }
    }
    forgetting?.let { c ->
        AlertDialog({ forgetting = null }, { TextButton({ forgetting = null; radio.forget(c.id) }) { Text("Forget", color = Red) } },
            dismissButton = { TextButton({ forgetting = null }) { Text("Cancel", color = Palette.soft) } },
            title = { Text("Forget ${c.name}?") }, text = { Text("Its agents leave this phone. Pair it again any time.") }, containerColor = Palette.card)
    }
}

/// A text to the person who makes airband, in the phone's messages app, written already.
private fun text(context: android.content.Context, note: ContactNote) {
    val send = Intent(Intent.ACTION_SENDTO, Uri.parse("smsto:" + Uri.encode(note.to))).putExtra("sms_body", note.body)
    runCatching { context.startActivity(send) }
}

/// Which computer new agents start on, when he has several.
@Composable
private fun MainComputer(radio: Radio, computers: List<DeskComputer>, main: String?) {
    var open by remember { mutableStateOf(false) }
    Box {
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { open = true }.padding(start = 18.dp, end = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Default computer", color = Palette.ink, fontSize = 17.sp, modifier = Modifier.weight(1f))
            Text(computers.firstOrNull { it.id == main }?.name ?: "Not chosen", color = Palette.soft, fontSize = 17.sp, maxLines = 1)
            Icon(Icons.Filled.UnfoldMore, null, tint = Palette.soft, modifier = Modifier.padding(start = 6.dp).size(18.dp))
        }
        DropdownMenu(open, { open = false }, containerColor = Palette.card) {
            computers.forEach { c -> DropdownMenuItem({ Text(c.name, color = Palette.ink) }, { open = false; radio.desk.setMainComputer(c.id); radio.refresh() }, leadingIcon = { PictureIcon(c.picture, 22.dp) }) }
        }
    }
}

/// How a computer is drawn, as he chose it: its picture, with the way to change it.
@Composable
private fun PicturePicker(c: DeskComputer, pick: (ComputerPicture) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        Row(Modifier.clip(RoundedCornerShape(10.dp)).clickable { open = true }.padding(6.dp), verticalAlignment = Alignment.CenterVertically) {
            PictureIcon(c.picture, 26.dp, description = "Picture of ${c.name}")
            Icon(Icons.Filled.UnfoldMore, null, tint = Palette.soft, modifier = Modifier.padding(start = 6.dp).size(18.dp))
        }
        if (open) PictureGrid(c.picture, { open = false }) { open = false; pick(it) }
    }
}

/// How the summaries are written: his own instructions, saved when he says, or the usual ones back.
@Composable
private fun BriefPage(radio: Radio) {
    val kept = radio.view?.settings?.brief ?: ""
    var text by remember(kept) { mutableStateOf(kept) }
    var wrong by remember { mutableStateOf<String?>(null) }
    var resetting by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().padding(horizontal = 20.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        BasicTextField(text, { text = it }, Modifier.fillMaxWidth().weight(1f).clip(RoundedCornerShape(12.dp)).background(Palette.field).padding(12.dp),
            textStyle = TextStyle(color = Palette.ink, fontSize = 15.sp, fontFamily = Inter), cursorBrush = SolidColor(Palette.signal))
        wrong?.let { Text(it, color = Red, fontSize = 13.sp) }
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text("Reset", color = Palette.soft, fontSize = 16.sp, fontWeight = FontWeight.Medium, modifier = Modifier.clickable { resetting = true }.padding(10.dp))
            Spacer(Modifier.weight(1f))
            Text("Save", color = if (text != kept) Palette.signal else Palette.dim, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.clickable(enabled = text != kept) {
                wrong = try { radio.desk.setSummaryBrief(text); null } catch (e: RadioException) { errorWords(e) }
                radio.refresh()
            }.padding(10.dp))
        }
    }
    if (resetting) AlertDialog({ resetting = false }, { TextButton({ resetting = false; radio.desk.resetSummaryBrief(); radio.refresh() }) { Text("Reset", color = Red) } },
        dismissButton = { TextButton({ resetting = false }) { Text("Cancel", color = Palette.soft) } },
        title = { Text("Go back to the usual instructions?") }, containerColor = Palette.card)
}

/// A group of rows on one rounded card, as the iPhone's grouped lists.
@Composable
private fun Group(rows: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.padding(top = 20.dp).fillMaxWidth().clip(RoundedCornerShape(26.dp)).background(Card), content = rows)
}

@Composable
private fun Line() = HorizontalDivider(Modifier.padding(start = 18.dp, end = 14.dp), thickness = 0.5.dp, color = Rule)

@Composable
private fun Heading(text: String) = Text(text, color = Palette.soft, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(start = 18.dp, top = 22.dp, bottom = 0.dp))

@Composable
private fun Footer(text: String) = Footer(androidx.compose.ui.text.AnnotatedString(text))

@Composable
private fun Footer(text: androidx.compose.ui.text.AnnotatedString) = Text(text, color = Palette.quiet, fontSize = 14.sp, modifier = Modifier.padding(start = 18.dp, end = 18.dp, top = 8.dp))

/// A row that opens a page: what it is, what is chosen for it now, and the chevron.
@Composable
private fun NavRow(title: String, now: String = "", tap: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClick = tap).padding(start = 18.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(title, color = Palette.ink, fontSize = 17.sp, maxLines = 1)
        Text(now, color = Palette.soft, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.End, modifier = Modifier.weight(1f))
        Icon(Icons.Filled.ChevronRight, null, tint = Palette.soft, modifier = Modifier.size(22.dp))
    }
}

@Composable
private fun LinkRow(title: String, tap: () -> Unit) =
    Text(title, color = Palette.signal, fontSize = 17.sp, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClick = tap).padding(horizontal = 18.dp, vertical = 16.dp))

@Composable
private fun SwitchRow(title: String, on: Boolean, set: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { set(!on) }.padding(start = 18.dp, end = 14.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, color = Palette.ink, fontSize = 17.sp, modifier = Modifier.weight(1f))
        Switch(on, set, colors = SwitchDefaults.colors(checkedTrackColor = Palette.signal, checkedThumbColor = Color.White, uncheckedTrackColor = Palette.raised, uncheckedThumbColor = Color.White, uncheckedBorderColor = Color.Transparent))
    }
}

@Composable
private fun SupportButton(label: String, modifier: Modifier, tap: () -> Unit) {
    Box(modifier.widthIn(min = 80.dp).heightIn(min = 46.dp).clip(CircleShape).background(Palette.signal.copy(alpha = 0.25f)).clickable(onClick = tap), contentAlignment = Alignment.Center) {
        Text(label, color = Palette.signal, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
    }
}
