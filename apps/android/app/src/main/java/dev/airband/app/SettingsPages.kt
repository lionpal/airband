package dev.airband.app

// Pages Settings opens (NewAgentsSettings.swift, ConnectionPage.swift, Settings.swift `AddComputerPage` and
// `AddDevicePage`, PicturePicker.swift): what a new agent is set to, how each computer is reached, and the ways to
// add a computer or another device.

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material.icons.filled.UnfoldMore
import androidx.compose.material.icons.outlined.Cloud
import androidx.compose.material.icons.outlined.ContentPaste
import androidx.compose.material.icons.outlined.PersonAddAlt
import androidx.compose.material.icons.outlined.PhoneAndroid
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.ComputerPicture
import uniffi.airband_radio.DeskComputer
import uniffi.airband_radio.DeskPath
import uniffi.airband_radio.DeskReach
import uniffi.airband_radio.DeskWay
import uniffi.airband_radio.NoteLevel

private val Red = Color(0xFFFF453A)

/// Settings, New agents: what a new agent airband starts is set to, for each coding tool, on all his computers. Each
/// setting is a menu of the tool's choices and "the tool's own" (nothing passed). A choice that lets every new agent
/// do anything without asking is put to him first, once. Everything on the page is the core's (`Desk.newAgents`);
/// the page asks his computers again as it opens.
@Composable
fun NewAgentsSettings(radio: Radio) {
    var wrong by remember { mutableStateOf<String?>(null) }
    // read on each redraw: the core redraws as his computers answer
    val page = remember(radio.view) { radio.desk.newAgents() }
    LaunchedEffect(Unit) { radio.work({ radio.desk.loadNewAgents() }) {} }
    fun set(harness: String, setting: String, value: String?) {
        wrong = null
        radio.work({ radio.desk.setNewAgentDefault(harness, setting, value) }) { wrong = it }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 32.dp)) {
        SettingsGroup { Text(page.about, color = Palette.soft, fontSize = 15.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 14.dp)) }
        page.note?.let { SettingsGroup { Text(it, color = Palette.soft, fontSize = 16.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 14.dp)) } }
        page.tools.forEach { tool ->
            SettingsHeading(tool.name)
            SettingsGroup {
                tool.settings.forEachIndexed { i, s ->
                    if (i > 0) SettingsLine()
                    var open by remember { mutableStateOf(false) }
                    Box {
                        val now = s.value?.let { v -> s.choices.firstOrNull { it.id == v }?.name } ?: s.unset
                        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { open = true }.padding(start = 18.dp, end = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(s.name, color = Palette.ink, fontSize = 17.sp, modifier = Modifier.weight(1f))
                            Text(now, color = Palette.soft, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp))
                            Icon(Icons.Filled.UnfoldMore, null, tint = Palette.soft, modifier = Modifier.padding(start = 6.dp).size(18.dp))
                        }
                        DropdownMenu(open, { open = false }, containerColor = Palette.card) {
                            val pick = @Composable { label: String, chosen: Boolean, value: String? ->
                                DropdownMenuItem({ Text(label, color = Palette.ink) }, { open = false; if (!chosen) set(tool.harness, s.id, value) },
                                    leadingIcon = { Box(Modifier.width(18.dp)) { if (chosen) Icon(Icons.Filled.Check, null, tint = Palette.ink, modifier = Modifier.size(16.dp)) } })
                            }
                            pick(s.unset, s.value == null, null)
                            s.choices.forEach { c -> pick(c.name, s.value == c.id, c.id) }
                        }
                    }
                }
            }
        }
        wrong?.let { SettingsGroup { Text(it, color = Palette.ask, fontSize = 16.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 14.dp)) } }
    }
    page.asking?.let { asking ->
        val cancel = { radio.desk.cancelNewAgentDefault(); radio.refresh() }
        AlertDialog(cancel, { TextButton({ radio.desk.confirmNewAgentDefault(); radio.refresh() }) { Text(asking.question.yes, color = Red) } },
            dismissButton = { TextButton(cancel) { Text("Cancel", color = Palette.soft) } },
            title = { Text(asking.question.title) }, containerColor = Palette.card)
    }
}

/// One of his computers in Settings, a box of its own (ComputerSection.swift): first its icon and name, the icon
/// opening the grid to pick another and the name his to change (what he types is what this device calls it,
/// everywhere; emptied, its own again); then Accounts, with each coding tool's account in use as a small line beside
/// it, opening that computer's accounts; why it cannot be reached, said only when it cannot; and the way to forget it.
@Composable
fun ComputerBox(radio: Radio, c: DeskComputer, main: Boolean, demo: Boolean, openAccounts: () -> Unit, forget: () -> Unit) {
    var picking by remember { mutableStateOf(false) }
    var name by remember(c.name) { mutableStateOf(c.name) }
    val focus = androidx.compose.ui.platform.LocalFocusManager.current
    SettingsGroup {
        // first, its icon and name, both his to change: the box has no heading of its own
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 14.dp, end = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box {
                Box(Modifier.size(34.dp, 30.dp).clip(RoundedCornerShape(8.dp)).background(Palette.raised).clickable { picking = true }, contentAlignment = Alignment.Center) {
                    PictureIcon(c.picture, 18.dp, Palette.ink, "Icon")
                }
                if (picking) PictureGrid(c.picture, { picking = false }) { picking = false; radio.desk.setComputerPicture(c.id, it); radio.refresh() }
            }
            androidx.compose.foundation.text.BasicTextField(
                name, { name = it }, Modifier.weight(1f),
                singleLine = true,
                textStyle = androidx.compose.ui.text.TextStyle(color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, fontFamily = Inter),
                cursorBrush = androidx.compose.ui.graphics.SolidColor(Palette.signal),
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { radio.desk.renameComputer(c.id, name.trim()); radio.refresh(); focus.clearFocus() }),
            )
            // the computer new chats start on, when he has several
            if (main) Text("Default", color = Palette.signal, fontSize = 12.sp, fontWeight = FontWeight.SemiBold,
                modifier = Modifier.border(1.dp, Palette.signal, CircleShape).padding(horizontal = 7.dp, vertical = 1.dp))
        }
        if (!demo) {
            // its accounts in use, one small line each to the right: the account and the tool's mark
            val tools = uniffi.airband_radio.accountsByComputer(radio.accounts.accounts.filter { it.station == c.id }).firstOrNull()?.tools.orEmpty()
            val live = tools.filter { tool -> tool.rows.any { it.entry.live } }
            val count = tools.sumOf { it.rows.size }
            SettingsLine()
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClick = openAccounts).padding(start = 18.dp, end = 12.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Accounts", color = Palette.ink, fontSize = 17.sp, modifier = Modifier.weight(1f))
                if (live.isEmpty()) {
                    if (count > 0) Text("$count", color = Palette.soft, fontSize = 17.sp)
                } else Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    live.forEach { tool ->
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                            Text(tool.rows.firstOrNull { it.entry.live }?.shown ?: tool.name, color = Palette.soft, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.widthIn(max = 200.dp))
                            ToolMark(tool.harness, 13, Palette.soft)
                        }
                    }
                }
                Icon(Icons.Filled.ChevronRight, null, tint = Palette.soft, modifier = Modifier.size(22.dp))
            }
            // only when it cannot be reached, or cannot reach another of his, is it said, and why
            radio.view?.links?.firstOrNull { it.computer == c.id }?.let { link ->
                if (link.down) Text(link.line, color = Red, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 4.dp))
                link.toOthers.filter { it.down }.forEach { other ->
                    Text("To " + other.to + ": " + other.line, color = Red, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 4.dp))
                }
            }
            SettingsLine()
            Text("Forget this computer", color = Red, fontSize = 17.sp, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(onClick = forget).padding(horizontal = 18.dp, vertical = 14.dp))
        }
    }
}

/// "Bring back terminal chats after a restart", one switch for all his computers: on when every computer that says
/// has it on, and set on all of them at once. Each computer is asked as it appears; not shown when none of them is
/// new enough to say.
@Composable
fun ResumeSwitch(radio: Radio, computers: List<String>, line: @Composable () -> Unit) {
    /// What each computer that answered says, by its id.
    val said = remember { androidx.compose.runtime.mutableStateMapOf<String, Boolean>() }
    LaunchedEffect(computers) {
        computers.forEach { computer ->
            radio.fetch({ radio.desk.terminalChatsComeBack(computer, null) }) { now, _ -> if (now != null) said[computer] = now }
        }
    }
    if (said.isEmpty()) return
    line()
    SettingsSwitch("Bring back terminal chats after a restart", said.values.all { it }) { want ->
        said.keys.toList().forEach { computer ->
            said[computer] = want
            radio.fetch({ radio.desk.terminalChatsComeBack(computer, want) }) { now, wrong ->
                said[computer] = now ?: !want
                if (wrong != null) radio.tell(wrong, NoteLevel.WARNING)
            }
        }
    }
}

/// A row of Settings with a symbol before its words, in green: a way to do something rather than a page.
@Composable
fun ActionRow(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, tap: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClick = tap).padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        Icon(icon, null, tint = Palette.signal, modifier = Modifier.size(24.dp))
        Text(label, color = Palette.signal, fontSize = 17.sp, fontWeight = FontWeight.Medium)
    }
}

/// Pair from what is copied: a pairing link, or an invitation, which opens the adding where the scanner would. What
/// went wrong shows under it.
@Composable
private fun PasteRow(radio: Radio, label: String, scan: () -> Unit, close: () -> Unit) {
    val clipboard = LocalClipboardManager.current
    ActionRow(Icons.Outlined.ContentPaste, label) {
        val link = clipboard.getText()?.text
        if (link.isNullOrBlank()) radio.tell("Copy the link first.", NoteLevel.WARNING)
        else if (radio.pair(link) == null) { if (radio.join != null) scan() else close() }
    }
    radio.notice?.let { (text, level) ->
        SettingsLine()
        Text(text, color = if (level == NoteLevel.ERROR) Red else Palette.soft, fontSize = 15.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 12.dp))
    }
}

/// Settings, Add a computer: a computer `airband pair` was run on. The phone scans the code it shows, or takes the
/// link it prints. `scan` opens the camera; `close` closes Settings once paired.
@Composable
fun AddComputerPage(radio: Radio, scan: () -> Unit, close: () -> Unit) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 32.dp)) {
        SettingsGroup {
            ActionRow(Icons.Filled.QrCodeScanner, Words.join.scan, scan)
            SettingsLine()
            PasteRow(radio, Words.join.paste, scan, close)
        }
        SettingsFooter(Words.howToPair())
    }
}

/// Settings, Add a device: another of his airband apps. From here, an invitation for the new one (when one of his
/// computers is paired here); on the new one, the phone scans the code the other shows, or takes an invitation pasted.
@Composable
fun AddDevicePage(radio: Radio, invites: Boolean, invite: () -> Unit, scan: () -> Unit, close: () -> Unit) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 32.dp)) {
        if (invites) SettingsGroup { ActionRow(Icons.Outlined.PersonAddAlt, Words.join.pairNew, invite) }
        SettingsGroup {
            // the code a new device shows: this phone adds it to every computer it has
            ActionRow(Icons.Filled.QrCodeScanner, Words.join.scan, scan)
            SettingsLine()
            PasteRow(radio, Words.join.pasteInvite, scan, close)
        }
    }
}

/// How each computer can be reached, drawn: his phone, the relay and the computer, with a line for each way between
/// them, green when it works, red and crossed when it failed, grey and dashed when it was not tried or this pairing has
/// no relay. And the record to copy when something is wrong. All of it is what this phone saw itself and kept.
@Composable
fun ConnectionPage(radio: Radio) {
    val clipboard = LocalClipboardManager.current
    var copied by remember { mutableStateOf(false) }
    DisposableEffect(Unit) {
        radio.desk.connectionOpen(true); radio.refresh()
        onDispose { radio.desk.connectionOpen(false); radio.refresh() }
    }
    val reach = radio.view?.reach.orEmpty()
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 32.dp)) {
        reach.forEach { r ->
            val picture = radio.view?.stations?.firstOrNull { it.id == r.id }?.picture
            Row(Modifier.padding(start = 18.dp, top = 22.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                picture?.let { PictureIcon(it, 18.dp, Palette.soft) }
                Text(r.computerName, color = Palette.soft, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            }
            SettingsGroup {
                WaysDiagram(r, picture?.let { pictureMark(it) } ?: rememberVectorPainter(Icons.Outlined.PhoneAndroid))
                listOf(r.relay, r.near).filterIsInstance<DeskPath.Failed>().forEach {
                    Text(it.why, color = Palette.soft, fontSize = 13.sp, modifier = Modifier.padding(start = 18.dp, end = 18.dp, bottom = 10.dp))
                }
            }
        }
        SettingsGroup {
            Text(if (copied) "Copied" else "Copy the connection record", color = Palette.signal, fontSize = 17.sp,
                modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { clipboard.setText(AnnotatedString(radio.desk.diagnostics(null))); copied = true }.padding(horizontal = 18.dp, vertical = 16.dp))
        }
        SettingsFooter("Failed requests and sends, with times. None of your messages are in it, and it stays on this phone.")
    }
}

private val failedRed = Color(0.96f, 0.38f, 0.36f)

/// One computer's two ways, drawn: the phone on the left, the computer on the right with the straight way between
/// them, and the relay above, with the way through it.
@Composable
private fun WaysDiagram(reach: DeskReach, computer: Painter) {
    val phase by rememberInfiniteTransition(label = "ways").animateFloat(0f, -32f, infiniteRepeatable(tween(1200, easing = LinearEasing), RepeatMode.Restart), label = "phase")
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp).height(134.dp)) {
        val w = maxWidth
        val phone = Offset(26f, 104f); val relay = Offset(w.value / 2, 26f); val mac = Offset(w.value - 26, 104f)
        Canvas(Modifier.fillMaxSize()) {
            val k = density
            fun p(o: Offset) = Offset(o.x * k, o.y * k)
            fun way(parts: List<List<Offset>>, path: DeskPath, inUse: Boolean) {
                val colour = when (path) { is DeskPath.Working -> Palette.signal; is DeskPath.Failed -> failedRed; else -> Palette.dim }
                // grey ways are dashed: not tried, being tried, or not there
                val dashed = path !is DeskPath.Working && path !is DeskPath.Failed
                val moving = path is DeskPath.Trying || inUse
                parts.forEach { pts ->
                    val line = Path().apply { moveTo(p(pts[0]).x, p(pts[0]).y); pts.drop(1).forEach { lineTo(p(it).x, p(it).y) } }
                    drawPath(line, colour.copy(alpha = if (path is DeskPath.Working && !inUse) 0.55f else 1f), style = Stroke(
                        (if (inUse) 3f else 2f) * k, cap = StrokeCap.Round, join = StrokeJoin.Round,
                        pathEffect = if (dashed) PathEffect.dashPathEffect(floatArrayOf(5 * k, 6 * k), if (moving) phase * k else 0f) else null))
                    // what is in use: a brighter run along it, going towards the computer
                    if (inUse && path is DeskPath.Working) drawPath(line, Color.White.copy(alpha = 0.55f), style = Stroke(1.5f * k, cap = StrokeCap.Round, pathEffect = PathEffect.dashPathEffect(floatArrayOf(2 * k, 14 * k), phase * k)))
                }
                if (path is DeskPath.Failed) {
                    val first = parts[0]; val a = first[first.size - 2]; val b = first[first.size - 1]
                    val at = p(Offset((a.x + b.x) / 2, (a.y + b.y) / 2))
                    drawCircle(failedRed, 10 * k, at)
                    val d = 3.5f * k
                    drawLine(Palette.ground, Offset(at.x - d, at.y - d), Offset(at.x + d, at.y + d), 2.2f * k, StrokeCap.Round)
                    drawLine(Palette.ground, Offset(at.x - d, at.y + d), Offset(at.x + d, at.y - d), 2.2f * k, StrokeCap.Round)
                }
            }
            // through the relay: up from the phone, across to the relay, across and down to the computer
            way(listOf(
                listOf(Offset(phone.x, phone.y - 26), Offset(phone.x, relay.y), Offset(relay.x - 26, relay.y)),
                listOf(Offset(relay.x + 26, relay.y), Offset(mac.x, relay.y), Offset(mac.x, mac.y - 26)),
            ), reach.relay, reach.now == DeskWay.RELAY)
            // straight: across from the phone to the computer
            way(listOf(listOf(Offset(phone.x + 30, phone.y), Offset(mac.x - 30, mac.y))), reach.near, reach.now == DeskWay.NEAR)
        }
        Node(rememberVectorPainter(Icons.Outlined.PhoneAndroid), true, phone)
        Node(rememberVectorPainter(Icons.Outlined.Cloud), reach.relay !is DeskPath.Off, relay)
        Node(computer, true, mac)
    }
}

/// A place a way starts, passes or ends at: the phone, the relay or the computer, as a symbol on a raised tile. Off
/// when this pairing does not use it: the relay, paired without one.
@Composable
private fun Node(symbol: Painter, lit: Boolean, centre: Offset) {
    val shape = RoundedCornerShape(14.dp)
    Box(
        Modifier.offset((centre.x - 26).dp, (centre.y - 26).dp).size(52.dp).clip(shape).background(if (lit) Palette.raised else Palette.field)
            .then(if (lit) Modifier else Modifier.border(1.dp, Palette.dim, shape)),
        contentAlignment = Alignment.Center,
    ) { Icon(symbol, null, tint = if (lit) Palette.ink else Palette.dim, modifier = Modifier.size(24.dp)) }
}
