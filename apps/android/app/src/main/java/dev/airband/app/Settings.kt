package dev.airband.app

// Settings (Settings.swift): a grouped list as the iPhone's, each row opening its own page. A row for each job the
// core lists (what listens, what speaks, what writes the summaries) opens the same picker the first run showed;
// then whole messages, what every coding agent gets, each computer in a box of its own with the way to add one,
// support and the legal pages.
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
import androidx.compose.material.icons.filled.Add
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
    data object Thanks : Page
    data object Invite : Page
    data object NewAgents : Page
    data class ComputerAccounts(val station: String, val name: String) : Page
    data object Connection : Page
    data object AddComputer : Page
    data object AddDevice : Page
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
            Text(title(radio, page), color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.align(Alignment.Center))
            if (page == Page.List) Text("Done", color = Palette.signal, fontSize = 17.sp, fontWeight = FontWeight.SemiBold,
                modifier = Modifier.align(Alignment.CenterEnd).clip(CircleShape).background(Card).clickable(onClick = close).padding(horizontal = 18.dp, vertical = 9.dp))
        }
        when (page) {
            Page.List -> SettingsList(radio, open = { pages.add(it) }, scan = { scanning = true }, close = close)
            is Page.Job -> ChoicePage(page.job.headline) { androidx.compose.runtime.key(page.job) { ChoicePicker(radio, page.job, ChoiceMode.SETTINGS) } }
            Page.Brief -> BriefPage(radio)
            Page.Invite -> Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp)) {
                JoinShow(radio, uniffi.airband_core.Role.INVITER) { pages.removeAt(pages.lastIndex) }
            }
            Page.NewAgents -> NewAgentsSettings(radio)
            is Page.ComputerAccounts -> ComputerAccountsPage(radio, page.station)
            Page.Connection -> ConnectionPage(radio)
            Page.AddComputer -> AddComputerPage(radio, scan = { scanning = true }, close = close)
            Page.AddDevice -> AddDevicePage(radio, invites = invites(radio), invite = { pages.add(Page.Invite) }, scan = { scanning = true }, close = close)
            Page.Thanks -> Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                acknowledgments().forEach { Text(it, color = Palette.soft, fontSize = 14.sp) }
            }
        }
    }
    if (scanning) ScanSheet(radio) { scanning = false }
}

private fun title(radio: Radio, page: Page): String = when (page) {
    Page.List -> "Settings"
    is Page.Job -> page.job.title
    Page.Brief -> "Summary instructions"
    Page.Thanks -> "Acknowledgments"
    Page.Invite -> Words.join.pairNew
    Page.NewAgents -> radio.desk.newAgents().title
    is Page.ComputerAccounts -> page.name
    Page.Connection -> "Connection"
    Page.AddComputer -> Words.join.addComputer
    Page.AddDevice -> Words.join.add
}

/// He can invite a new device: one of his computers is paired here.
private fun invites(radio: Radio): Boolean = radio.view?.let { it.stations.isNotEmpty() && !it.demo } ?: false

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
    var forgetting by remember { mutableStateOf<DeskComputer?>(null) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(top = 8.dp, bottom = 32.dp)) {
        // one row for each job the core lists, opening the same picker the first run showed; what writes the
        // summaries sits last, right above how it is told to write them
        val jobs = settings?.jobs.orEmpty().let { all -> all.filter { it.job != ChoiceJob.READS } + all.filter { it.job == ChoiceJob.READS } }
        Group {
            jobs.forEachIndexed { i, j ->
                if (i > 0) Line()
                NavRow(j.job.title, j.chosen) { open(Page.Job(j.job)) }
            }
            if (jobs.isNotEmpty()) Line()
            NavRow("Summary instructions") { open(Page.Brief) }
        }
        Group {
            SwitchRow("Show whole messages", radio.showWhole) { radio.keepShowWhole(it) }
        }
        Footer("Messages read aloud stay short.")
        // what every coding agent airband starts gets, on all his computers
        Heading("Coding agents")
        Group {
            if (view.severalComputers) {
                MainComputer(radio, view.stations, view.mainComputer)
                Line()
            }
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { open(Page.NewAgents) }.padding(start = 18.dp, end = 12.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("New chats", color = Palette.ink, fontSize = 17.sp)
                    Text("Each tool's model, effort and mode", color = Palette.soft, fontSize = 13.sp)
                }
                Icon(Icons.Filled.ChevronRight, null, tint = Palette.soft, modifier = Modifier.size(22.dp))
            }
            ResumeSwitch(radio, if (view.demo) emptyList() else view.stations.map { it.id }) { Line() }
        }
        // each computer, a box of its own: its icon and name, the accounts its coding tools use there, and the way to
        // forget it
        if (view.paired && !view.demo) androidx.compose.runtime.LaunchedEffect(Unit) { radio.accounts.load(false) }
        view.stations.forEach { c ->
            ComputerBox(radio, c, main = view.severalComputers && view.mainComputer == c.id, demo = view.demo,
                openAccounts = { open(Page.ComputerAccounts(c.id, c.name)) }) { forgetting = c }
        }
        Group {
            // the ways to pair another computer (`airband pair`), on a page of their own
            ActionRow(Icons.Filled.Add, Words.join.addComputer) { open(Page.AddComputer) }
            if (view.demo) {
                Line()
                Text("Leave the demo", color = Red, fontSize = 17.sp, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable { radio.leaveDemo(); close() }.padding(horizontal = 18.dp, vertical = 14.dp))
            }
        }
        // his airband apps (this one, his phones, the Mac and PC apps), and the ways to add another
        Heading(Words.join.devices)
        Group {
            // every one, right here: nothing to open to see them
            if (view.paired && !view.demo) {
                ClientsPage(radio, inline = true)
                Line()
            }
            ActionRow(Icons.Filled.Add, Words.join.add) { open(Page.AddDevice) }
        }
        if (view.paired && !view.demo) Group { NavRow("Connection") { open(Page.Connection) } }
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
                Line()
                // off until he turns it on; on, each computer allows every request with Allow by itself
                SwitchRow("Approve everything", settings?.approveAll == true) { radio.desk.setApproveAll(it); radio.refresh() }
                Line()
                // off until he turns it on; on, each computer answers every question as his YOLO button does
                SwitchRow("YOLO every question", settings?.yourCallAll == true) { radio.desk.setYourCallAll(it); radio.refresh() }
                Line()
                // off until he turns it on; on, each computer switches accounts and resumes when a usage limit is hit
                SwitchRow(
                    "Auto-switch accounts",
                    settings?.autoSwitchAccounts == true,
                    note = "Switch accounts and resume when a usage limit is hit. Make sure you\u2019re logged into more than one account on each computer.",
                ) { radio.desk.setAutoSwitchAccounts(it); radio.refresh() }
            }
        }
        settings?.contact?.let { ways ->
            Heading("Support")
            Group {
                Row(Modifier.fillMaxWidth().padding(14.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    SupportButton(ways.text.label, Modifier.weight(1f)) { writeTo(context, ways.text) }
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
private fun SwitchRow(title: String, on: Boolean, note: String? = null, set: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { set(!on) }.padding(start = 18.dp, end = 14.dp, top = if (note == null) 6.dp else 12.dp, bottom = if (note == null) 6.dp else 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, color = Palette.ink, fontSize = 17.sp)
            if (note != null) Text(note, color = Palette.soft, fontSize = 13.sp, lineHeight = 17.sp)
        }
        Switch(on, set, colors = SwitchDefaults.colors(checkedTrackColor = Palette.signal, checkedThumbColor = Color.White, uncheckedTrackColor = Palette.raised, uncheckedThumbColor = Color.White, uncheckedBorderColor = Color.Transparent))
    }
}

@Composable
private fun SupportButton(label: String, modifier: Modifier, tap: () -> Unit) {
    Box(modifier.widthIn(min = 80.dp).heightIn(min = 46.dp).clip(CircleShape).background(Palette.signal.copy(alpha = 0.25f)).clickable(onClick = tap), contentAlignment = Alignment.Center) {
        Text(label, color = Palette.signal, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
    }
}

// The look of Settings, for the pages it opens that are drawn in files of their own.
internal val SettingsSheet = Sheet
internal val SettingsCard = Card
@Composable internal fun SettingsGroup(rows: @Composable ColumnScope.() -> Unit) = Group(rows)
@Composable internal fun SettingsLine() = Line()
@Composable internal fun SettingsHeading(text: String) = Heading(text)
@Composable internal fun SettingsFooter(text: String) = Footer(text)
@Composable internal fun SettingsSwitch(title: String, on: Boolean, set: (Boolean) -> Unit) = SwitchRow(title, on, set = set)
@Composable internal fun SettingsFooter(text: androidx.compose.ui.text.AnnotatedString) = Footer(text)
