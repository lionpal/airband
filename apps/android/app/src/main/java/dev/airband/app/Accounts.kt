package dev.airband.app

// The accounts his agents run under, by computer and in it by coding tool (AccountsView.swift): how much of each is
// used, and a tap to move every session on that computer to another one. Signing in to a new account is done at the
// computer. With one computer its tools are listed at once; with several, each computer opens its own page. The same
// pages open from Settings, and over the chat from a line whose failure is the account's (`Radio.showAccounts`).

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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.AccountEntry
import uniffi.airband_radio.AccountLimit
import uniffi.airband_radio.AccountRow
import uniffi.airband_radio.ComputerAccounts
import uniffi.airband_radio.StationAccounts
import uniffi.airband_radio.accountsByComputer

private val Red = Color(0xFFFF453A)

/// Every computer's accounts as they last answered, and a switch under way.
class AccountsModel(private val radio: Radio) {
    var accounts by mutableStateOf<List<StationAccounts>>(emptyList())
        private set
    var loading by mutableStateOf(false)
        private set
    /// Why a switch of accounts did not happen, by computer: shown on that computer's accounts only.
    val problems = androidx.compose.runtime.mutableStateMapOf<String, String>()
    /// The account being switched to, by station and account id.
    var switching by mutableStateOf<Pair<String, String>?>(null)
        private set

    private val switched = mutableSetOf<String>()

    /// Read every computer's accounts. `fresh` asks each computer to check the allowances again now.
    fun load(fresh: Boolean) {
        val view = radio.view ?: return
        if (!view.paired || loading || switching != null) return
        accounts = view.stations.map { station ->
            accounts.find { it.station == station.id }
                ?: StationAccounts(station.id, station.name, emptyList(), null, 0uL)
        }
        switched.clear()
        var remaining = accounts.size
        loading = remaining > 0
        val delays = listOf(2000L, 5000L, 10000L, 15000L)
        fun read(station: String, namesOnly: Boolean, attempt: Int) {
            radio.fetch({ radio.desk.computerAccounts(station, namesOnly, fresh && !namesOnly) }) { got, error ->
                if (station in switched || radio.view?.stations?.none { it.id == station } != false) {
                    remaining--
                    loading = remaining > 0
                    return@fetch
                }
                accounts = accounts.map { previous ->
                    if (previous.station != station) previous
                    else if (got == null) previous.copy(note = error)
                    else if (got.checkedAt == 0uL && got.accounts.isEmpty()) previous.copy(note = got.note)
                    else got
                }
                if (got != null && namesOnly && attempt == 0 && (fresh || got.checkedAt == 0uL)) {
                    read(station, false, 0)
                } else if (got != null && got.checkedAt == 0uL && attempt < delays.size) {
                    android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({
                        read(station, true, attempt + 1)
                    }, delays[attempt])
                } else {
                    if (got?.checkedAt == 0uL && attempt == delays.size) {
                        accounts = accounts.map { if (it.station == station) it.copy(note = got.note ?: "Usage did not arrive. You can refresh to try again.") else it }
                    }
                    remaining--
                    loading = remaining > 0
                }
            }
        }
        accounts.forEach { read(it.station, true, 0) }
    }

    /// Move one computer's sessions to another of its accounts. Everything about how is the computer's business.
    fun use(station: String, a: AccountEntry) {
        if (switching != null || a.live) return
        switched.add(station)
        switching = station to a.id
        problems.remove(station)
        radio.fetch({ radio.desk.useAccount(station, a.harness, a.id) }) { now, wrong ->
            switching = null
            if (wrong != null) problems[station] = wrong
            if (now != null) accounts = accounts.map { if (it.station == station) now else it }
        }
    }
}

/// The first of its windows with nothing left, by how much of it is used.
private val AccountEntry.usedUp: AccountLimit? get() = limits.firstOrNull { it.used >= 1.0 }

/// When an allowance starts again: the day and the time, as this phone writes them.
private fun resets(ms: ULong): String {
    val pattern = android.text.format.DateFormat.getBestDateTimePattern(java.util.Locale.getDefault(), "EEEjmm")
    return java.text.SimpleDateFormat(pattern, java.util.Locale.getDefault()).format(java.util.Date(ms.toLong()))
}

/// The Accounts page: every computer as a row that opens its own page when he has several, else the one computer's
/// tools. `open` opens a computer's page.
@Composable
fun AccountsList(radio: Radio, open: (ComputerAccounts) -> Unit) {
    val model = radio.accounts
    val computers = accountsByComputer(model.accounts)
    LaunchedEffect(Unit) { model.load(false) }
    AccountsScroll(radio, computers.singleOrNull()?.station) {
        if (computers.size > 1) {
            SettingsGroup {
                computers.forEachIndexed { i, c ->
                    if (i > 0) SettingsLine()
                    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { open(c) }.padding(start = 18.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                        // drawn as everywhere else a computer is, at one width so the names line up
                        Box(Modifier.width(30.dp), contentAlignment = Alignment.Center) {
                            radio.view?.stations?.firstOrNull { it.id == c.station }?.let { PictureIcon(it.picture, 20.dp, Palette.signal) }
                        }
                        Text(c.name, color = Palette.ink, fontSize = 17.sp, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Icon(Icons.Filled.ChevronRight, null, tint = Palette.soft, modifier = Modifier.size(22.dp))
                    }
                }
            }
        } else computers.firstOrNull()?.let { ComputerSections(radio, it) }
    }
}

/// One computer's accounts, on a page of its own: when he has several. Read again each time, so a switch shows at once.
@Composable
fun ComputerAccountsPage(radio: Radio, station: String) {
    LaunchedEffect(Unit) { radio.accounts.load(false) }
    AccountsScroll(radio, station) {
        accountsByComputer(radio.accounts.accounts).firstOrNull { it.station == station }?.let { ComputerSections(radio, it) }
    }
}

/// The page's scroll, with the way to ask every computer again at its top, what went wrong with the last switch on
/// the computer it shows (`station`), and the wait for the first answer.
@Composable
private fun AccountsScroll(radio: Radio, station: String?, content: @Composable ColumnScope.() -> Unit) {
    val model = radio.accounts
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 32.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Spacer(Modifier.weight(1f))
            Box(Modifier.size(44.dp).clip(CircleShape).clickable(enabled = !model.loading) { model.load(true) }, contentAlignment = Alignment.Center) {
                if (model.loading) CircularProgressIndicator(Modifier.size(20.dp), color = Palette.soft, strokeWidth = 2.dp)
                else Icon(Icons.Filled.Refresh, "Check again", tint = Palette.signal, modifier = Modifier.size(24.dp))
            }
        }
        station?.let { model.problems[it] }?.let { SettingsGroup { Text(it, color = Red, fontSize = 16.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 14.dp)) } }
        if (model.accounts.isEmpty() && model.loading) SettingsGroup { Text("Checking…", color = Palette.soft, fontSize = 16.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 14.dp)) }
        content()
    }
}

/// One computer's tools, each a group under its name with its accounts in it, the one in use first; then the way to
/// add one.
@Composable
private fun ComputerSections(radio: Radio, computer: ComputerAccounts) {
    val model = radio.accounts
    /// The account he tapped, with its tool's name, while he confirms the switch.
    var asking by remember { mutableStateOf<Pair<AccountRow, String>?>(null) }
    computer.tools.forEach { tool ->
        Text(tool.name, color = Palette.ink, fontSize = 20.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(start = 18.dp, top = 22.dp))
        SettingsGroup {
            val rows = tool.rows.filter { it.entry.live } + tool.rows.filter { !it.entry.live }
            rows.forEachIndexed { i, r ->
                if (i > 0) SettingsLine()
                Box(Modifier.fillMaxWidth().clickable(enabled = !r.entry.live && model.switching == null) { asking = r to tool.name }) { AccountLine(radio, r) }
            }
        }
    }
    computer.note?.let { SettingsGroup { Text(it, color = Palette.soft, fontSize = 15.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 14.dp)) } }
    if (!(model.accounts.isEmpty() && model.loading)) AddAccount()
    // a switch moves every session on the computer at once: asked first, and warned when the account has nothing left
    // in one of its windows
    asking?.let { (r, tool) ->
        val limit = r.entry.usedUp
        AlertDialog({ asking = null }, {
            TextButton({ asking = null; model.use(r.station, r.entry) }) { Text("Switch", color = if (limit == null) Palette.ink else Red) }
        }, dismissButton = { TextButton({ asking = null }) { Text("Cancel", color = Palette.soft) } },
            title = { Text("Switch ${computer.name}’s $tool to ${r.shown}?") },
            text = limit?.let { l -> { Text(l.resetsAt?.let { "Its ${l.name} is used up until ${resets(it)}." } ?: "Its ${l.name} is used up.") } },
            containerColor = Palette.card)
    }
}

/// One account: its name, a check on the one in use, and under it each allowance and how much of it is used.
@Composable
private fun AccountLine(radio: Radio, r: AccountRow) {
    val a = r.entry
    Column(Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(r.shown, color = Palette.ink, fontSize = 17.sp, fontWeight = if (a.live) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f))
            if (radio.accounts.switching == (r.station to a.id)) CircularProgressIndicator(Modifier.size(18.dp), color = Palette.soft, strokeWidth = 2.dp)
            else if (a.live) Icon(Icons.Filled.Check, "In use", tint = Palette.signal, modifier = Modifier.size(20.dp))
        }
        a.problem?.let { Text(it, color = Palette.ask, fontSize = 13.sp) }
        a.limits.forEach { limit ->
            Column(Modifier.padding(start = 14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                // green with room, amber when most of it is gone, red when nearly all
                val colour = if (limit.used >= 0.9) Red else if (limit.used >= 0.75) Palette.ask else Palette.signal
                androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxWidth().height(5.dp).clip(CircleShape).background(Palette.raised)) {
                    Box(Modifier.width(maxOf(6.dp, maxWidth * limit.used.toFloat().coerceIn(0f, 1f))).height(5.dp).clip(CircleShape).background(colour))
                }
                val pct = "${limit.name} ${Math.round(limit.used * 100)}%"
                Text(limit.resetsAt?.let { "$pct · resets ${resets(it)}" } ?: pct, color = Palette.soft, fontSize = 13.sp)
            }
        }
    }
}

/// How he adds an account: the command to run on his computer, which he can copy.
@Composable
private fun AddAccount() {
    val clipboard = LocalClipboardManager.current
    var copied by remember { mutableStateOf(false) }
    val command = "airband accounts add"
    SettingsHeading("Add an account")
    SettingsGroup {
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { clipboard.setText(AnnotatedString(command)); copied = true }.padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(command, color = Palette.ink, fontSize = 16.sp, fontFamily = FontFamily.Monospace, modifier = Modifier.weight(1f))
            Icon(if (copied) Icons.Filled.Check else Icons.Outlined.ContentCopy, if (copied) "Copied" else "Copy $command", tint = Palette.soft, modifier = Modifier.size(20.dp))
        }
    }
    SettingsFooter("Run it on your computer.")
}

/// His accounts on one computer, over the chat, from a line whose failure is the account's. With several computers
/// it opens on that one's page, and back goes to the list of them; with one, the list is that computer's.
@Composable
fun AccountsSheet(radio: Radio, station: String) {
    val close = { radio.accountsAsked = null }
    // the computer's page is open over the list
    val pages = remember { mutableStateListOf<ComputerAccounts>() }
    var wentOnce by remember { mutableStateOf(false) }
    val computers = accountsByComputer(radio.accounts.accounts)
    LaunchedEffect(computers.map { it.station }) {
        if (!wentOnce && computers.size > 1) computers.firstOrNull { it.station == station }?.let { pages.add(it); wentOnce = true }
    }
    BackHandler { if (pages.isNotEmpty()) pages.removeAt(pages.lastIndex) else close() }
    val page = pages.lastOrNull()
    Column(Modifier.fillMaxSize().background(SettingsSheet).systemBarsPadding()) {
        Box(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 8.dp)) {
            if (page != null) Box(Modifier.align(Alignment.CenterStart).size(44.dp).clip(CircleShape).clickable { pages.removeAt(pages.lastIndex) }, contentAlignment = Alignment.Center) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back", tint = Palette.ink, modifier = Modifier.size(22.dp))
            } else Text("Done", color = Palette.signal, fontSize = 17.sp, fontWeight = FontWeight.SemiBold,
                modifier = Modifier.align(Alignment.CenterStart).clip(CircleShape).background(SettingsCard).clickable(onClick = close).padding(horizontal = 18.dp, vertical = 9.dp))
            Text(page?.name ?: "Accounts", color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.align(Alignment.Center))
        }
        if (page != null) ComputerAccountsPage(radio, page.station) else AccountsList(radio) { pages.add(it) }
    }
}
