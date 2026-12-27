package dev.airband.app

// Org & comms editor for one team (TeamOrgSheet.swift): leads & specialists with 1-line roles, shared groups
// with a designated manager for questions/approvals and allowed peer channels, and individual agent overrides.

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.DeskOrgAgent
import uniffi.airband_radio.DeskOrgCandidate
import uniffi.airband_radio.DeskOrgGroup
import uniffi.airband_radio.DeskRoom
import uniffi.airband_radio.DeskTeamOrg

@Composable
fun TeamOrgSheet(radio: Radio, room: DeskRoom, close: () -> Unit) {
    BackHandler { close() }

    var loading by remember(room.id) { mutableStateOf(true) }
    var saving by remember(room.id) { mutableStateOf(false) }
    var problem by remember(room.id) { mutableStateOf<String?>(null) }
    var defaultGroup by remember(room.id) { mutableStateOf<String?>(null) }
    val groups = remember(room.id) { mutableStateListOf<DeskOrgGroup>() }
    val agents = remember(room.id) { mutableStateListOf<DeskOrgAgent>() }
    val known = remember(room.id) { mutableStateListOf<DeskOrgCandidate>() }
    var newLead by remember(room.id) { mutableStateOf("") }
    var newGroup by remember(room.id) { mutableStateOf("") }
    var newOverride by remember(room.id) { mutableStateOf("") }

    fun load() {
        loading = true
        problem = null
        radio.fetch({ radio.desk.teamOrg(room.id) }) { got, wrong ->
            loading = false
            if (wrong != null) {
                problem = wrong
                return@fetch
            }
            if (got != null) {
                defaultGroup = got.defaultGroup
                groups.clear(); groups.addAll(got.groups)
                agents.clear(); agents.addAll(got.agents)
                known.clear(); known.addAll(got.knownAgents)
            }
        }
    }

    LaunchedEffect(room.id) { load() }

    fun isTopLevel(a: DeskOrgAgent) = a.reportsTo == null && a.group == null && a.canPingUser != false

    fun managerChoices(): List<String> {
        val out = mutableListOf<String>()
        agents.filter(::isTopLevel).forEach { a ->
            val n = a.name.trim()
            if (n.isNotEmpty() && out.none { it.equals(n, ignoreCase = true) }) out += n
        }
        known.forEach { k ->
            val n = k.name.trim()
            if (n.isNotEmpty() && out.none { it.equals(n, ignoreCase = true) }) out += n
        }
        return out
    }

    fun channelChoices(): List<String> {
        val out = managerChoices().toMutableList()
        groups.forEach { g ->
            val n = g.name.trim()
            if (n.isNotEmpty() && out.none { it.equals(n, ignoreCase = true) }) out += n
        }
        agents.forEach { a ->
            val n = a.name.trim()
            if (n.isNotEmpty() && out.none { it.equals(n, ignoreCase = true) }) out += n
        }
        return out
    }

    fun addTopLevel(raw: String) {
        val n = raw.trim()
        if (n.isEmpty()) return
        val idx = agents.indexOfFirst { it.name.equals(n, ignoreCase = true) }
        if (idx >= 0) {
            agents[idx] = agents[idx].copy(group = null, reportsTo = null, canPingUser = true)
        } else {
            agents += DeskOrgAgent(name = n, role = "", group = null, reportsTo = null, canTalkTo = emptyList(), canPingUser = true)
        }
        newLead = ""
    }

    fun save() {
        saving = true
        problem = null
        val payload = DeskTeamOrg(
            team = room.name,
            defaultGroup = defaultGroup,
            groups = groups.filter { it.name.isNotBlank() },
            agents = agents.filter { it.name.isNotBlank() },
            knownAgents = emptyList(),
        )
        radio.work({ radio.desk.saveTeamOrg(room.id, payload) }) { wrong ->
            saving = false
            if (wrong != null) problem = wrong else close()
        }
    }

    Column(Modifier.fillMaxSize().background(Palette.ground).systemBarsPadding()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TextButton(onClick = close) { Text("Cancel", color = Palette.soft) }
            Spacer(Modifier.weight(1f))
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text("Org & comms", color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                Text(room.name, color = Palette.quiet, fontSize = 12.sp)
            }
            Spacer(Modifier.weight(1f))
            if (saving) {
                CircularProgressIndicator(Modifier.size(18.dp), color = Palette.ink, strokeWidth = 2.dp)
            } else {
                TextButton(onClick = ::save, enabled = !loading) { Text("Save", color = Palette.ink, fontWeight = FontWeight.SemiBold) }
            }
        }

        if (loading) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = Palette.quiet)
            }
            return@Column
        }

        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(18.dp),
        ) {
            problem?.let { err ->
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Palette.card).padding(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(err, color = Palette.ask, fontSize = 14.sp, modifier = Modifier.weight(1f))
                    TextButton(onClick = ::load) { Text("Retry", color = Palette.ink) }
                }
            }

            // 1. Top-level leads & specialists
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Leads & specialists", color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                Text("Direct to you. Can answer worker questions, approve worker tools, and edit this team’s org.", color = Palette.quiet, fontSize = 13.sp)
                agents.forEachIndexed { idx, a ->
                    if (isTopLevel(a)) {
                        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(Palette.card).padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(a.name, color = Palette.ink, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                                Icon(Icons.Filled.Close, "Remove", tint = Palette.quiet, modifier = Modifier.size(18.dp).clickable { agents.removeAt(idx) })
                            }
                            OutlinedTextField(
                                value = a.role,
                                onValueChange = { agents[idx] = a.copy(role = it) },
                                placeholder = { Text("Role (1 line)", color = Palette.quiet, fontSize = 13.sp) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                }
                val unpicked = known.filter { k -> agents.none { isTopLevel(it) && it.name.equals(k.name, ignoreCase = true) } }
                if (unpicked.isNotEmpty()) {
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        unpicked.forEach { k ->
                            Row(
                                Modifier.clip(CircleShape).background(Palette.field).clickable { addTopLevel(k.name) }.padding(horizontal = 10.dp, vertical = 6.dp),
                                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
                            ) {
                                Icon(Icons.Filled.Add, null, tint = Palette.ink, modifier = Modifier.size(14.dp))
                                Text(k.name, color = Palette.ink, fontSize = 13.sp)
                            }
                        }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = newLead,
                        onValueChange = { newLead = it },
                        placeholder = { Text("Add lead or specialist", color = Palette.quiet, fontSize = 13.sp) },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(onClick = { addTopLevel(newLead) }, enabled = newLead.isNotBlank()) { Text("Add", color = Palette.ink) }
                }
            }

            // 2. Groups
            val managers = managerChoices()
            val channels = channelChoices()
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Groups", color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                Text("Workers in a group send reports, questions, and approvals to their manager, and can only message who you allow.", color = Palette.quiet, fontSize = 13.sp)
                groups.forEachIndexed { idx, g ->
                    val isDef = defaultGroup?.equals(g.name, ignoreCase = true) == true
                    var pickMgr by remember(g.name) { mutableStateOf(false) }
                    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(Palette.card).padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(g.name, color = Palette.ink, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                            Icon(Icons.Outlined.Delete, "Delete", tint = Palette.quiet, modifier = Modifier.size(18.dp).clickable {
                                if (isDef) defaultGroup = null
                                groups.removeAt(idx)
                            })
                        }
                        OutlinedTextField(
                            value = g.role,
                            onValueChange = { groups[idx] = g.copy(role = it) },
                            placeholder = { Text("Role (1 line)", color = Palette.quiet, fontSize = 13.sp) },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Text("Default for unassigned chats", color = Palette.soft, fontSize = 14.sp, modifier = Modifier.weight(1f))
                            Switch(checked = isDef, onCheckedChange = { on -> defaultGroup = if (on) g.name else if (isDef) null else defaultGroup })
                        }
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Text("Manager", color = Palette.soft, fontSize = 14.sp, modifier = Modifier.weight(1f))
                            Box {
                                Text(
                                    g.reportsTo ?: "None (you)",
                                    color = Palette.ink,
                                    fontSize = 14.sp,
                                    fontWeight = FontWeight.Medium,
                                    modifier = Modifier.clip(RoundedCornerShape(8.dp)).background(Palette.field).clickable { pickMgr = true }.padding(horizontal = 10.dp, vertical = 6.dp),
                                )
                                DropdownMenu(pickMgr, { pickMgr = false }, containerColor = Palette.raised) {
                                    DropdownMenuItem({ Text("None (you)", color = Palette.ink) }, { pickMgr = false; groups[idx] = g.copy(reportsTo = null) })
                                    managers.forEach { m ->
                                        DropdownMenuItem({ Text(m, color = Palette.ink) }, {
                                            pickMgr = false
                                            val had = g.reportsTo != null
                                            groups[idx] = g.copy(reportsTo = m, canPingUser = if (!had) false else g.canPingUser)
                                        })
                                    }
                                }
                            }
                        }
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Text("Can ping you directly", color = Palette.soft, fontSize = 14.sp, modifier = Modifier.weight(1f))
                            Switch(checked = g.canPingUser, onCheckedChange = { groups[idx] = g.copy(canPingUser = it) })
                        }
                        Text("Can message", color = Palette.quiet, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            g.reportsTo?.takeIf { it.isNotBlank() }?.let { mgr ->
                                Text(
                                    "$mgr (manager)",
                                    color = Palette.signal,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    modifier = Modifier.clip(CircleShape).background(Palette.signal.copy(alpha = 0.2f)).padding(horizontal = 10.dp, vertical = 6.dp),
                                )
                            }
                            channels.filter { !it.equals(g.name, ignoreCase = true) && !it.equals(g.reportsTo, ignoreCase = true) }.forEach { target ->
                                val on = g.canTalkTo.any { it.equals(target, ignoreCase = true) }
                                Text(
                                    target,
                                    color = if (on) Palette.ground else Palette.ink,
                                    fontSize = 12.sp,
                                    fontWeight = if (on) FontWeight.SemiBold else FontWeight.Medium,
                                    modifier = Modifier.clip(CircleShape).background(if (on) Palette.ink else Palette.field).clickable {
                                        val next = g.canTalkTo.toMutableList()
                                        val at = next.indexOfFirst { it.equals(target, ignoreCase = true) }
                                        if (at >= 0) next.removeAt(at) else next += target
                                        groups[idx] = g.copy(canTalkTo = next)
                                    }.padding(horizontal = 10.dp, vertical = 6.dp),
                                )
                            }
                        }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = newGroup,
                        onValueChange = { newGroup = it },
                        placeholder = { Text("New group (e.g. worlds)", color = Palette.quiet, fontSize = 13.sp) },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(onClick = {
                        val n = newGroup.trim()
                        if (n.isNotEmpty() && groups.none { it.name.equals(n, ignoreCase = true) }) {
                            val lead = managers.firstOrNull()
                            groups += DeskOrgGroup(name = n, role = "", reportsTo = lead, canTalkTo = emptyList(), canPingUser = lead == null)
                            newGroup = ""
                        }
                    }, enabled = newGroup.isNotBlank()) { Text("Add group", color = Palette.ink) }
                }
            }

            // 3. Individual overrides
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Individual rules", color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                Text("Place a specific agent into a group or override its manager.", color = Palette.quiet, fontSize = 13.sp)
                agents.forEachIndexed { idx, a ->
                    if (!isTopLevel(a)) {
                        var pickGroup by remember(a.name) { mutableStateOf(false) }
                        var pickMgr by remember(a.name) { mutableStateOf(false) }
                        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(Palette.card).padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(a.name, color = Palette.ink, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                                Icon(Icons.Filled.Close, "Remove", tint = Palette.quiet, modifier = Modifier.size(18.dp).clickable { agents.removeAt(idx) })
                            }
                            OutlinedTextField(
                                value = a.role,
                                onValueChange = { agents[idx] = a.copy(role = it) },
                                placeholder = { Text("Role (1 line)", color = Palette.quiet, fontSize = 13.sp) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            if (groups.isNotEmpty()) {
                                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                    Text("Group", color = Palette.soft, fontSize = 14.sp, modifier = Modifier.weight(1f))
                                    Box {
                                        Text(
                                            a.group ?: "None",
                                            color = Palette.ink,
                                            fontSize = 14.sp,
                                            modifier = Modifier.clip(RoundedCornerShape(8.dp)).background(Palette.field).clickable { pickGroup = true }.padding(horizontal = 10.dp, vertical = 6.dp),
                                        )
                                        DropdownMenu(pickGroup, { pickGroup = false }, containerColor = Palette.raised) {
                                            DropdownMenuItem({ Text("None", color = Palette.ink) }, { pickGroup = false; agents[idx] = a.copy(group = null) })
                                            groups.forEach { g ->
                                                DropdownMenuItem({ Text(g.name, color = Palette.ink) }, { pickGroup = false; agents[idx] = a.copy(group = g.name) })
                                            }
                                        }
                                    }
                                }
                            }
                            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                Text("Manager", color = Palette.soft, fontSize = 14.sp, modifier = Modifier.weight(1f))
                                Box {
                                    Text(
                                        a.reportsTo ?: "From group / none",
                                        color = Palette.ink,
                                        fontSize = 14.sp,
                                        modifier = Modifier.clip(RoundedCornerShape(8.dp)).background(Palette.field).clickable { pickMgr = true }.padding(horizontal = 10.dp, vertical = 6.dp),
                                    )
                                    DropdownMenu(pickMgr, { pickMgr = false }, containerColor = Palette.raised) {
                                        DropdownMenuItem({ Text("From group / none", color = Palette.ink) }, { pickMgr = false; agents[idx] = a.copy(reportsTo = null) })
                                        managers.forEach { m ->
                                            DropdownMenuItem({ Text(m, color = Palette.ink) }, { pickMgr = false; agents[idx] = a.copy(reportsTo = m) })
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = newOverride,
                        onValueChange = { newOverride = it },
                        placeholder = { Text("Add agent rule by name", color = Palette.quiet, fontSize = 13.sp) },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(onClick = {
                        val n = newOverride.trim()
                        if (n.isNotEmpty() && agents.none { it.name.equals(n, ignoreCase = true) }) {
                            val grp = groups.firstOrNull()?.name
                            agents += DeskOrgAgent(name = n, role = "", group = grp, reportsTo = if (grp == null) managers.firstOrNull() else null, canTalkTo = emptyList(), canPingUser = false)
                            newOverride = ""
                        }
                    }, enabled = newOverride.isNotBlank()) { Text("Add", color = Palette.ink) }
                }
            }

            Spacer(Modifier.height(24.dp))
        }
    }
}
