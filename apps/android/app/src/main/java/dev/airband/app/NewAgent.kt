package dev.airband.app

// The New agent card (NewAgent.swift): which computer, which coding tool, the folder it works in, and its settings,
// each a row that slides to its choices. Opened from a team, everything starts as that team has it; nothing starts
// until he presses Start, and then the card stays, starting, until the new agent shows up and its chat opens.
// Every way in calls `Radio.askNewAgent`: a team's +, the New agent row in the list of agents, the + beside the chips,
// the team chip's menu, and the screen with no agents yet.

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.CodingTool
import uniffi.airband_radio.NoteLevel
import uniffi.airband_radio.ComputerPicture
import uniffi.airband_radio.DeskChatStart
import uniffi.airband_radio.DeskConfirm
import uniffi.airband_radio.DeskFolders
import uniffi.airband_radio.DeskRecent
import uniffi.airband_radio.DeskRecents
import uniffi.airband_radio.DeskRoom
import uniffi.airband_radio.DeskSetting
import uniffi.airband_radio.teamName

/// The New agent card is open, from this team (a room id) or from none.
data class NewAgentAsk(val room: String?, val helper: Boolean = false)

/// Where the agent is to work.
data class Place(
    val folder: String,
    val shown: String,
    /// The folder's own name, as the computer listed it; nothing when it was never listed inside another.
    val called: String? = null,
    /// A new folder is made inside it, called as the team is.
    val make: Boolean = false,
    /// A team works there already: the agent joins it, and its name is not his to change here.
    val team: Boolean = false,
    /// The team's name, as the computer has it or would give it there. Empty for a new folder: he names it.
    val name: String = "",
)

/// The pages the card slides to.
private sealed interface Step {
    data object Computer : Step
    data object Tool : Step
    data object Folder : Step
    data object Walk : Step
    data class Setting(val id: String) : Step
}

/// How many recent folders are offered.
private const val RECENT_SHOWN = 8
private val Red = Color(0xFFFF453A)

/// A core call that may wait on his computer, off the main thread: what it gave, or what went wrong, back on it.
internal fun <T> Radio.fetch(block: () -> T, done: (T?, String?) -> Unit) {
    var got: T? = null
    work({ got = block() }) { wrong -> done(if (wrong == null) got else null, wrong) }
}

@Composable
fun NewAgentCard(radio: Radio, room: String?, helper: Boolean = false) {
    val view = radio.view ?: return
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("airband", Context.MODE_PRIVATE) }
    val close = { radio.newAgentAsk = null }
    val path = remember { mutableStateListOf<Step>() }
    var computer by remember { mutableStateOf("") }
    var tool by remember { mutableStateOf("") }
    var recent by remember { mutableStateOf<List<DeskRecent>>(emptyList()) }
    /// The folder new projects are made in on that computer, whole and as he reads it; empty from an older one.
    var projects by remember { mutableStateOf("") }
    var projectsShown by remember { mutableStateOf("") }
    var loading by remember { mutableStateOf(false) }
    /// A folder he chose. Nothing, from a team on its own computer, is the team's own folder.
    var place by remember { mutableStateOf<Place?>(null) }
    var name by remember { mutableStateOf("") }
    /// The tool's settings for a new agent, with his defaults chosen, and what he changed of them (setting to choice).
    var settings by remember { mutableStateOf<List<DeskSetting>>(emptyList()) }
    val picks = remember { mutableStateMapOf<String, String>() }
    var asking by remember { mutableStateOf<Triple<String, String, DeskConfirm>?>(null) }
    var starting by remember { mutableStateOf(false) }
    /// Started: the team it was started in, and every agent there was before. The card stays until the new one shows.
    var waiting by remember { mutableStateOf<Pair<String, Set<String>>?>(null) }
    var wrong by remember { mutableStateOf<String?>(null) }
    var filled by remember { mutableStateOf(false) }

    var available by remember { mutableStateOf<List<CodingTool>>(emptyList()) }
    /// The coding tools a chat can start with on the computer picked, each with the account it uses there now,
    /// and the one picked ([`DeskChatStart.id`]). Empty from a computer too old to say: the tools as before.
    var starts by remember { mutableStateOf<List<DeskChatStart>>(emptyList()) }
    var startPicked by remember { mutableStateOf("") }
    var settingsReady by remember { mutableStateOf(false) }
    val tools = if (helper) available else view.tools
    val team: DeskRoom? = room?.let { id -> (view.listed + view.rooms).firstOrNull { it.id == id } }
    /// The computer the team is on: one of its agents', or his only one.
    val teamComputer: String? = team?.members?.firstNotNullOfOrNull { it.station } ?: if (team != null) view.newAgent.computer else null
    /// The agent joins the team where it works: opened from a team, on its computer, with no other folder chosen.
    val inTeam = team != null && place == null && computer == teamComputer
    val teamCalled = teamName(name)
    val ready = !starting && computer.isNotEmpty() && (tools.isEmpty() || tool.isNotEmpty()) && (if (helper) tool.isNotEmpty() && settingsReady else inTeam || (place != null && teamCalled.isNotEmpty()))
    val newInProjects = Place(projects, projectsShown, make = true)
    fun inProjects(p: Place) = p.make && projects.isNotEmpty() && p.folder == projects
    /// The tool he used last, when he still uses it; else the only one.
    fun firstTool(): String {
        val last = prefs.getString("newAgent.tool", "") ?: ""
        return if (tools.any { it.id == last }) last else view.newAgent.tool?.id ?: ""
    }

    fun load() {
        // with no computer picked there is nowhere to list folders from yet
        if (computer.isEmpty()) { recent = emptyList(); projects = ""; projectsShown = ""; loading = false; return }
        loading = true
        val asked = computer
        radio.fetch<DeskRecents>({ radio.desk.recentFolders(asked) }) { found, _ ->
            if (asked != computer) return@fetch
            loading = false
            // folders that cannot be read leave only the team's own and walking to one
            recent = found?.folders ?: emptyList(); projects = found?.projects ?: ""; projectsShown = found?.projectsShown ?: ""
            // nowhere he has worked yet, and no team to join: a new folder in the projects folder, which he names
            val stillInTeam = team != null && place == null && computer == teamComputer
            if (!helper && found != null && found.folders.isEmpty() && found.projects.isNotEmpty() && place == null && !stillInTeam) {
                place = Place(found.projects, found.projectsShown, make = true); name = ""
            }
        }
    }
    /// The tool's settings on that computer, with his defaults: changing the computer or the tool asks again.
    fun loadSettings() {
        settingsReady = false
        settings = emptyList()
        picks.clear()
        if (computer.isEmpty() || tool.isEmpty()) { settings = emptyList(); return }
        val asked = computer to tool
        radio.fetch({ radio.desk.agentDefaults(asked.first, asked.second) }) { found, problem ->
            if (asked == computer to tool) { settings = found.orEmpty(); settingsReady = problem == null; wrong = problem }
        }
    }
    /// From where he opened it: the team's computer, else his only one; the tool he used last.
    fun fill() {
        computer = teamComputer ?: (if (helper) view.mainComputer ?: view.stations.firstOrNull()?.id else null) ?: view.newAgent.computer ?: ""
        tool = firstTool()
        load()
        loadSettings()
    }
    LaunchedEffect(helper, computer) {
        if (helper && computer.isNotEmpty()) {
            val asked = computer
            available = emptyList()
            tool = ""
            settingsReady = false
            radio.fetch({ radio.desk.computerTools(asked) }) { found, problem ->
                if (asked == computer) {
                    available = found.orEmpty()
                    val last = prefs.getString("newAgent.tool", "")
                    tool = available.firstOrNull { it.id == last }?.id ?: available.firstOrNull { it.id == view.newAgent.tool?.id }?.id ?: available.firstOrNull()?.id.orEmpty()
                    wrong = problem ?: if (available.isEmpty()) "This computer has no coding agents available." else null
                    loadSettings()
                }
            }
        }
    }
    // a new chat: the computer's tools and the account each uses there; the one he picked last is chosen, else
    // the tool he used last, else the first with an account in use, else the first
    LaunchedEffect(helper, computer) {
        if (helper) return@LaunchedEffect
        starts = emptyList(); startPicked = ""
        if (computer.isEmpty()) return@LaunchedEffect
        val asked = computer
        radio.fetch({ radio.desk.chatStarts(asked) }) { found, _ ->
            if (asked != computer) return@fetch
            starts = found.orEmpty()
            val last = prefs.getString("newChat.start", "") ?: ""
            val first = starts.firstOrNull { it.id == last } ?: starts.firstOrNull { it.tool == tool && tool.isNotEmpty() } ?: starts.firstOrNull { it.live } ?: starts.firstOrNull()
            if (first != null) { startPicked = first.id; if (first.tool != tool) { tool = first.tool; loadSettings() } }
        }
    }
    LaunchedEffect(Unit) { if (!filled) { filled = true; fill() } }
    // the computers and tools can become known after the card opens: filled then, as on opening
    LaunchedEffect(view.stations) { if (filled && computer.isEmpty()) fill() }
    LaunchedEffect(view.tools) { if (filled && tool.isEmpty()) { tool = firstTool(); loadSettings() } }
    // the agent it started has shown up in its team: its chat opens, and the card closes
    LaunchedEffect(view.rooms, waiting) {
        val (r, before) = waiting ?: return@LaunchedEffect
        val room = view.rooms.firstOrNull { it.id == r && it.members.any { m -> m.id !in before } }
            ?: view.rooms.firstOrNull { team -> team.members.any { it.id !in before && it.station == computer } }
            ?: return@LaunchedEffect
        val agent = room.members.first { it.id !in before && (room.id == r || it.station == computer) }
        waiting = null
        // the drawer it may have been opened from closes too, whatever the view this effect started with said
        radio.showAgents(false)
        radio.look(room.id, agent.id)
        close()
    }

    LaunchedEffect(waiting) {
        if (waiting != null) {
            kotlinx.coroutines.delay(90_000)
            waiting = null
            close()
        }
    }

    fun start() {
        if (!ready) return
        starting = true; wrong = null
        if (tool.isNotEmpty()) prefs.edit().putString("newAgent.tool", tool).apply()
        val picked = tools.firstOrNull { it.id == tool } ?: view.newAgent.tool
        val before = view.rooms.flatMap { it.members }.map { it.id }.toSet()
        val chosen = picks.toMap()
        // as the account the tool picked uses there, or the one he picked
        val start = starts.firstOrNull { it.id == startPicked && it.tool == tool }
        if (start != null) prefs.edit().putString("newChat.start", start.id).apply()
        if (helper) {
            val on = computer
            val harness = tool
            val folder = place?.folder
            radio.fetch({ radio.desk.startNamedAgentChat(on, harness, folder, chosen) }) { chat, problem ->
                if (problem != null) { starting = false; wrong = problem }
                else {
                    close()
                    radio.showAgents(false)
                    radio.look(agent = chat)
                    if (chat == null) radio.tell("Open Agent Builder’s first message to continue.", NoteLevel.WARNING)
                }
            }
            return
        }
        // looked for from the tap on: a computer slow to answer (Antigravity takes twenty seconds or more to open its
        // session) lists the agent before the call returns, and its chat opens as soon as it is there
        waiting = (room ?: "") to before
        if (inTeam && room != null) {
            radio.work({ if (start != null) radio.desk.newChatOn(room, computer, start.tool, start.account, chosen) else radio.desk.newAgentSet(room, picked, chosen) }) { problem ->
                if (problem != null) { starting = false; wrong = problem; waiting = null }
            }
            return
        }
        val p = place ?: return
        val on = computer; val called = teamCalled; val with = tool.ifEmpty { null }
        radio.fetch({ radio.desk.newTeamAs(on, called, p.folder, p.make, with, start?.account, chosen) }) { made, problem ->
            if (made != null) {
                // a team just made: the desk already shows it, empty, until its first agent comes
                radio.pick(null)
                waiting = made to before
            } else { starting = false; wrong = problem; waiting = null }
        }
    }

    // back steps back a page of the card before closing it
    BackHandler { if (path.isNotEmpty()) path.removeAt(path.lastIndex) else close() }
    val step = path.lastOrNull()
    Column(Modifier.fillMaxSize().background(Palette.ground).systemBarsPadding().imePadding()) {
        Box(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 8.dp)) {
            if (step == null) Text("Cancel", color = Palette.soft, fontSize = 17.sp, modifier = Modifier.align(Alignment.CenterStart).clip(CircleShape).clickable(onClick = close).padding(horizontal = 12.dp, vertical = 9.dp))
            else Box(Modifier.align(Alignment.CenterStart).size(44.dp).clip(CircleShape).clickable { path.removeAt(path.lastIndex) }, contentAlignment = Alignment.Center) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back", tint = Palette.ink, modifier = Modifier.size(22.dp))
            }
            val title = when (step) {
                null -> if (helper) "New agent" else "New chat"
                Step.Computer -> "Computer"
                Step.Tool -> "Coding agent"
                Step.Folder -> "Folder"
                Step.Walk -> "Choose a folder"
                is Step.Setting -> settings.firstOrNull { it.id == step.id }?.name ?: ""
            }
            Text(title, color = Palette.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.align(Alignment.Center))
        }
        when (step) {
            null -> {
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 16.dp)) {
                    if (helper) {
                        Text("Agent Builder helps you hand off work that keeps going: a new session of your coding tool, with its permissions, on the computer below. Tell it what you'd like done; it suggests, checks it can work, and puts the new agent on a card for you to allow.", color = Palette.soft)
                        FormGroup {
                            CardRow("Folder", place?.shown, placeholder = "None (general)", loading = loading && place == null) { path.add(Step.Folder) }
                        }
                    }
                    // the computer and the coding tool are picked here, a tap each: cards two to a row, one chosen
                    Heading("Computer")
                    Tiles(view.stations.map { Choice(it.id, it.name, picture = it.picture) }, computer) { pick ->
                        if (pick != computer) { computer = pick; place = null; name = ""; load(); loadSettings() }
                    }
                    if (!helper && starts.isNotEmpty()) {
                        Heading("Coding agent")
                        Tiles(starts.map { Choice(it.id, it.toolName, tool = it.tool, detail = it.label.ifEmpty { "No account in use" }, maker = it.maker.ifEmpty { null }, dimDetail = it.label.isEmpty()) }, startPicked) { pick ->
                            val s = starts.first { it.id == pick }
                            startPicked = pick
                            if (s.tool != tool) { tool = s.tool; loadSettings() }
                        }
                    } else if (tools.isNotEmpty()) {
                        Heading("Coding agent")
                        Tiles(tools.map { Choice(it.id, it.name, tool = it.id) }, tool) { pick -> if (pick != tool) { tool = pick; loadSettings() } }
                    }
                    if (!helper) FormGroup {
                        val folderShown = place?.let { if (it.make) "New folder in ${it.shown}" else it.shown } ?: if (inTeam) team?.name else null
                        CardRow("Folder", folderShown, loading = loading && place == null && !inTeam) { path.add(Step.Folder) }
                        if (place?.team == false) {
                            FormLine()
                            Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
                                Text("Team", color = Palette.ink, fontSize = 17.sp)
                                Spacer(Modifier.width(12.dp))
                                Box(Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) {
                                    if (name.isEmpty()) Text("Name", color = Palette.quiet, fontSize = 17.sp)
                                    BasicTextField(name, { name = it }, singleLine = true, textStyle = TextStyle(color = Palette.soft, fontSize = 17.sp, fontFamily = Inter, textAlign = TextAlign.End), cursorBrush = SolidColor(Palette.signal), modifier = Modifier.fillMaxWidth())
                                }
                            }
                        }
                    }
                    // the core's defaults for a new agent of this tool on this computer; none are listed here
                    if (settings.isNotEmpty()) FormGroup {
                        settings.forEachIndexed { i, s ->
                            if (i > 0) FormLine()
                            val now = picks[s.id]?.let { p -> s.choices.firstOrNull { it.id == p }?.name } ?: s.now
                            CardRow(s.name, now) { path.add(Step.Setting(s.id)) }
                        }
                    }
                    wrong?.let { FormGroup { Text(it, color = Red, fontSize = 16.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 14.dp)) } }
                }
                // Start: it waits, starting, until the new agent is there
                Box(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp), contentAlignment = Alignment.Center) {
                    Box(
                        Modifier.widthIn(max = 520.dp).fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(18.dp))
                            .background(Palette.goFill(ready || starting)).clickable(enabled = ready, onClick = ::start),
                        contentAlignment = Alignment.Center,
                    ) { Text(if (starting) "Starting…" else if (helper) "Start Agent Builder" else "Start", color = Palette.goWords(ready || starting), fontSize = 18.sp, fontWeight = FontWeight.SemiBold) }
                }
            }
            Step.Computer -> Choices(view.stations.map { Choice(it.id, it.name, picture = it.picture) }, computer) { pick ->
                if (pick != computer) { computer = pick; place = null; name = ""; load(); loadSettings() }
                path.clear()
            }
            Step.Tool -> if (!helper && starts.isNotEmpty()) Choices(starts.map { Choice(it.id, called(it), tool = it.tool, detail = it.maker.ifEmpty { null }) }, startPicked) { pick ->
                val s = starts.first { it.id == pick }
                startPicked = pick
                if (s.tool != tool) { tool = s.tool; loadSettings() }
                path.clear()
            } else Choices(tools.map { Choice(it.id, it.name, tool = it.id) }, tool) { pick ->
                if (pick != tool) { tool = pick; loadSettings() }
                path.clear()
            }
            Step.Folder -> Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 16.dp)) {
                FormGroup {
                    var first = true
                    fun line() { first = false }
                    if (helper) {
                        FolderRow("None (general)", place == null) { place = null; name = ""; path.clear() }; line()
                    }
                    if (team != null && computer == teamComputer) {
                        if (!first) FormLine()
                        FolderRow(team.name, inTeam) { place = null; name = ""; path.clear() }; line()
                    }
                    if (!helper && projects.isNotEmpty()) {
                        if (!first) FormLine()
                        FolderRow("New folder in $projectsShown", place?.let(::inProjects) ?: false) { place = newInProjects; name = ""; path.clear() }; line()
                    }
                    recent.take(RECENT_SHOWN).forEach { r ->
                        if (!first) FormLine()
                        FolderRow(r.shown, place?.folder == r.folder && place?.make == false) { place = Place(r.folder, r.shown, team = r.team); name = r.name; path.clear() }; line()
                    }
                    if (loading && recent.isEmpty()) Box(Modifier.fillMaxWidth().heightIn(min = 52.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(Modifier.size(20.dp), color = Palette.quiet, strokeWidth = 2.dp) }
                }
                FormGroup {
                    Text("Choose another folder", color = Palette.ink, fontSize = 17.sp,
                        modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp).alpha(if (computer.isEmpty()) 0.4f else 1f)
                            .clickable(enabled = computer.isNotEmpty()) { path.add(Step.Walk) }.padding(horizontal = 18.dp, vertical = 15.dp))
                }
            }
            Step.Walk -> androidx.compose.runtime.key(computer) {
                FolderWalk(radio, computer, allowNew = !helper) { chosen ->
                    place = chosen
                    // a folder that is there gives the team its name; a new one is named by him
                    name = chosen.name
                    path.clear()
                }
            }
            is Step.Setting -> settings.firstOrNull { it.id == step.id }?.let { s ->
                val now = picks[s.id] ?: s.choices.firstOrNull { it.chosen }?.id ?: ""
                Choices(s.choices.map { Choice(it.id, it.name) }, now) { pick ->
                    val c = s.choices.firstOrNull { it.id == pick }
                    val ask = c?.asksFirst
                    if (ask != null && pick != now) asking = Triple(s.id, pick, ask) else { picks[s.id] = pick; path.clear() }
                }
            }
        }
    }
    // a choice that lets the agent do anything without asking is put to him first
    asking?.let { (setting, choice, ask) ->
        AlertDialog({ asking = null }, { TextButton({ asking = null; picks[setting] = choice; path.clear() }) { Text(ask.yes, color = Red) } },
            dismissButton = { TextButton({ asking = null }) { Text("Cancel", color = Palette.soft) } },
            title = { Text(ask.title) }, containerColor = Palette.card)
    }
}

/// One of a few things to pick, with its mark.
private data class Choice(val id: String, val name: String, val picture: ComputerPicture? = null, val tool: String? = null, val detail: String? = null, val maker: String? = null, val dimDetail: Boolean = false)

/// A coding tool as the card says it: "Claude Code · you@example.com", or its name alone with no account in use.
private fun called(s: DeskChatStart): String = if (s.label.isEmpty()) s.toolName else "${s.toolName} \u00B7 ${s.label}"

/// A page of choices, the chosen one checked: a tap picks it.
@Composable
private fun ColumnScope.Choices(all: List<Choice>, chosen: String, pick: (String) -> Unit) {
    Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 16.dp)) {
        FormGroup {
            all.forEachIndexed { i, c ->
                if (i > 0) FormLine()
                Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable { pick(c.id) }.padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    c.picture?.let { Box(Modifier.width(22.dp), contentAlignment = Alignment.Center) { PictureIcon(it, 20.dp, Palette.ink) } }
                    c.tool?.let { ToolMark(it, 20) }
                    Column(Modifier.weight(1f).padding(vertical = if (c.detail != null) 8.dp else 0.dp)) {
                        Text(c.name, color = Palette.ink, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        c.detail?.let { Text(it, color = Palette.quiet, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    }
                    if (c.id == chosen) Icon(Icons.Filled.Check, "Chosen", tint = Palette.signal, modifier = Modifier.size(18.dp))
                }
            }
        }
    }
}

/// A row that slides to its choices: what it is, and what is chosen.
@Composable
private fun CardRow(title: String, value: String?, placeholder: String = "Choose", loading: Boolean = false, tap: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(onClick = tap).padding(start = 18.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, color = Palette.ink, fontSize = 17.sp, maxLines = 1)
        Spacer(Modifier.width(12.dp))
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) {
            if (loading) CircularProgressIndicator(Modifier.size(16.dp), color = Palette.quiet, strokeWidth = 2.dp)
            else Text(value ?: placeholder, color = if (value == null) Palette.quiet else Palette.soft, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.StartEllipsis)
        }
        Icon(Icons.Filled.ChevronRight, null, tint = Palette.dim, modifier = Modifier.padding(start = 6.dp).size(20.dp))
    }
}

@Composable
private fun FolderRow(title: String, chosen: Boolean, tap: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(onClick = tap).padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Icon(Icons.Outlined.Folder, null, tint = Palette.quiet, modifier = Modifier.size(20.dp))
        Text(title, color = Palette.ink, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.StartEllipsis, modifier = Modifier.weight(1f))
        if (chosen) Icon(Icons.Filled.Check, "Chosen", tint = Palette.signal, modifier = Modifier.size(18.dp))
    }
}

/// What a part of the card picks, over its cards.
@Composable
private fun Heading(text: String) =
    Text(text, color = Palette.quiet, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(start = 6.dp, top = 22.dp, bottom = 8.dp))

/// Choices as cards two to a row, the chosen one ringed: a tap picks it, with no page to go to.
@Composable
private fun Tiles(all: List<Choice>, chosen: String, pick: (String) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        all.chunked(2).forEach { pair ->
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                pair.forEach { c ->
                    val on = c.id == chosen
                    val shape = RoundedCornerShape(14.dp)
                    Column(
                        Modifier.weight(1f).heightIn(min = 72.dp).clip(shape).background(Palette.card)
                            .then(if (on) Modifier.border(2.dp, Palette.signal, shape) else Modifier)
                            .clickable { pick(c.id) }.padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        c.picture?.let { PictureIcon(it, 24.dp, Palette.ink) }
                        c.tool?.let { ToolMark(it, 24) }
                        Spacer(Modifier.height(2.dp))
                        Text(c.name, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        c.detail?.let { Text(it, color = if (c.dimDetail) Palette.quiet else Palette.soft, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                        c.maker?.let { Text(it, color = Palette.quiet, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    }
                }
                if (pair.size == 1) Spacer(Modifier.weight(1f))
            }
        }
    }
}

/// Rows on one rounded card, as the iPhone's grouped form draws them on the card.
@Composable
private fun FormGroup(rows: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.padding(top = 20.dp).fillMaxWidth().clip(RoundedCornerShape(26.dp)).background(Palette.card), content = rows)
}

@Composable
private fun FormLine() = HorizontalDivider(Modifier.padding(start = 18.dp), thickness = 0.5.dp, color = Palette.raised)

/// Walk a computer's folders to the one an agent should work in (NewAgent.swift `FolderWalk`). It starts at his home
/// folder and goes up from there to the top of the disk, and into other disks.
@Composable
private fun ColumnScope.FolderWalk(radio: Radio, computer: String, allowNew: Boolean = true, use: (Place) -> Unit) {
    var here by remember { mutableStateOf<DeskFolders?>(null) }
    /// Each folder's own name by its path, as the listings it was inside gave it.
    val named = remember { mutableStateMapOf<String, String>() }
    var makeNew by remember { mutableStateOf(false) }
    var loading by remember { mutableStateOf(false) }
    var wrong by remember { mutableStateOf<String?>(null) }
    fun open(path: String) {
        loading = true; wrong = null
        radio.fetch({ radio.desk.folders(computer, path) }) { found, problem ->
            loading = false
            if (found != null) { here = found; found.folders.forEach { named[it.path] = it.name } } else wrong = problem ?: "Couldn’t read the folders."
        }
    }
    LaunchedEffect(Unit) { if (here == null) open("") }
    Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(top = 8.dp, bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Text(here?.shown ?: " ", color = Palette.soft, fontSize = 15.sp, maxLines = 2, overflow = TextOverflow.StartEllipsis)
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(Palette.card)) {
            val h = here
            if (h != null) {
                var first = true
                h.up?.let { up -> WalkLine(null, "Up", dim = true) { open(up) }; first = false }
                h.folders.forEach { f ->
                    if (!first) Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.raised))
                    WalkLine(Icons.Outlined.Folder, f.name, dim = false) { open(f.path) }
                    first = false
                }
                if (h.folders.isEmpty()) {
                    if (!first) Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.raised))
                    Text("No folders inside this one", color = Palette.quiet, fontSize = 15.sp, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(horizontal = 14.dp, vertical = 14.dp))
                }
            } else if (loading) Box(Modifier.fillMaxWidth().heightIn(min = 96.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(Modifier.size(22.dp), color = Palette.quiet, strokeWidth = 2.dp) }
        }
        if (allowNew) {
            Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(RoundedCornerShape(14.dp)).background(Palette.card).clickable { makeNew = !makeNew }.padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Make a new folder here", color = Palette.ink, fontSize = 16.sp, modifier = Modifier.weight(1f))
                Switch(makeNew, { makeNew = it }, colors = SwitchDefaults.colors(checkedTrackColor = Palette.signal, checkedThumbColor = Color.White, uncheckedTrackColor = Palette.raised, uncheckedThumbColor = Color.White, uncheckedBorderColor = Color.Transparent))
            }
        }
        wrong?.let { Text(it, color = Red, fontSize = 14.sp) }
    }
    val h = here
    Box(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp), contentAlignment = Alignment.Center) {
        Box(
            Modifier.widthIn(max = 520.dp).fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(18.dp)).background(Palette.goFill(h != null))
                .clickable(enabled = h != null) {
                    if (h != null) use(Place(h.path, h.shown, called = named[h.path], make = makeNew, team = h.hasTeam && !makeNew, name = if (makeNew) "" else h.team))
                }.padding(horizontal = 16.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(if (makeNew) "New folder in ${h?.shown ?: ""}" else "Use ${h?.shown ?: ""}", color = Palette.goWords(h != null), fontSize = 18.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.StartEllipsis)
        }
    }
}

@Composable
private fun WalkLine(icon: androidx.compose.ui.graphics.vector.ImageVector?, text: String, dim: Boolean, tap: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(onClick = tap).padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Icon(icon ?: Icons.Filled.ArrowUpward, null, tint = if (dim) Palette.soft else Palette.quiet, modifier = Modifier.size(20.dp))
        Text(text, color = if (dim) Palette.soft else Palette.ink, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (!dim) Icon(Icons.Filled.ChevronRight, null, tint = Palette.dim, modifier = Modifier.size(18.dp))
    }
}

/// Paired, every computer heard from, and no agent anywhere, on the chat of everyone: one line and the button that
/// starts an agent (FeedView+Top.swift `zeroAgents`). The microphone below stays: what he says can start one too.
@Composable
fun ZeroAgents(radio: Radio) {
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(18.dp)) {
        androidx.compose.foundation.Image(androidx.compose.ui.res.painterResource(R.drawable.mark), null, Modifier.size(64.dp).clip(RoundedCornerShape(15.dp)))
        Text(Words.feed.noAgents, color = Palette.ink, fontSize = 19.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
        Row(
            Modifier.heightIn(min = 52.dp).clip(RoundedCornerShape(16.dp)).background(Palette.ink).clickable { radio.askNewAgent(radio.view?.focus?.room) }.padding(horizontal = 24.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(Icons.Filled.Add, null, tint = Palette.ground, modifier = Modifier.size(20.dp))
            Text("New chat", color = Palette.ground, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
        }
    }
}

/// What the chat says with nothing in it, his computers reached (FeedView+Top.swift `blank`): the way to start an
/// agent when there are none; a wait while a computer has answered and another not yet; or that nothing came yet.
@Composable
fun OnlineBlank(radio: Radio, view: uniffi.airband_radio.DeskView) {
    val none = view.noAgents && view.focus.room == null && view.focus.agent == null && view.sending.isEmpty() && view.takes.isEmpty() && view.opening == null
    when {
        none -> ZeroAgents(radio)
        // its agents may be on their way, so nothing is said until every one has answered
        view.rooms.isEmpty() && !view.noAgents -> CircularProgressIndicator(color = Palette.quiet)
        else -> Text("No messages yet", color = Palette.quiet, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
    }
}
