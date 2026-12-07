package dev.airband.app

// What an agent's row in the list of agents carries besides its name (AgentsMenu.swift, Marks.swift): how far along
// its task list is, with the list a tap away; the coding tool it is and the computer it is on; the line a take-over
// shows; and the hold that drags it onto another team.

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Contrast
import androidx.compose.material.icons.outlined.Circle
import androidx.compose.material.icons.outlined.Terminal
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.AgentTask
import uniffi.airband_radio.DeskMember
import uniffi.airband_radio.DeskTakeOver
import uniffi.airband_radio.DeskView
import uniffi.airband_radio.TaskStatus

/// The width each small mark on an agent's row takes: the same for all, so the rows line up.
private val Slot = 20.dp
/// The coding tools `ToolMark` has a picture for; any other is drawn as a terminal.
private val marked = setOf("claude-code", "codex", "opencode", "antigravity-cli")

/// The line its row shows while a take-over he asked for is under way, or why it failed (TakeOver.swift).
val DeskMember.takingOverLine: String?
    get() = when (val t = takingOver) {
        is DeskTakeOver.Taking -> "Taking over…"
        is DeskTakeOver.Failed -> t.why
        null -> null
    }
/// A take-over he asked for is under way: it is not asked for again meanwhile.
val DeskMember.beingTakenOver: Boolean get() = takingOver is DeskTakeOver.Taking

/// How much room an agent's row keeps at its end for the marks laid over it, so its name stops short of them.
fun DeskMember.marksWidth() = (if (station == null) 24.dp else 46.dp) + (if (tasks.isEmpty()) 0.dp else 24.dp) + 24.dp

/// Two small pictures for an agent: the coding tool it is, and the computer it is on when he has several (the core
/// names its computer only then).
@Composable
fun AgentMarks(view: DeskView, agent: DeskMember) {
    Row(horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(Slot), contentAlignment = Alignment.Center) {
            if (agent.harness in marked) ToolMark(agent.harness, 13, Palette.quiet)
            else Icon(Icons.Outlined.Terminal, agent.toolName, tint = Palette.quiet, modifier = Modifier.size(14.dp))
        }
        agent.station?.let { s -> view.stations.firstOrNull { it.id == s } }?.let { c ->
            Box(Modifier.width(Slot), contentAlignment = Alignment.Center) { PictureIcon(c.picture, 14.dp, Palette.quiet, c.name) }
        }
    }
}

/// How far along an agent's task list is: a small ring, filled by the share of its tasks that are done.
@Composable
fun TasksDonut(tasks: List<AgentTask>, side: androidx.compose.ui.unit.Dp = 16.dp) {
    val share = if (tasks.isEmpty()) 0f else tasks.count { it.status == TaskStatus.DONE }.toFloat() / tasks.size
    Canvas(Modifier.size(side)) {
        val w = 2.5.dp.toPx()
        val box = androidx.compose.ui.geometry.Size(size.width - w, size.height - w)
        val at = Offset(w / 2, w / 2)
        drawArc(Palette.dim.copy(alpha = 0.6f), 0f, 360f, false, at, box, style = Stroke(w))
        drawArc(Palette.signal, -90f, share * 360f, false, at, box, style = Stroke(w, cap = StrokeCap.Round))
    }
}

/// An agent's ring, as a button that opens its task list: each task with whether it is done, being done, or still to
/// do. Nothing when it keeps no list.
@Composable
fun TasksButton(tasks: List<AgentTask>) {
    if (tasks.isEmpty()) return
    var open by remember { mutableStateOf(false) }
    Box {
        // a tap target the height of the row, the ring small inside it
        Box(Modifier.size(Slot + 4.dp, 44.dp).clickable { open = true }, contentAlignment = Alignment.Center) { TasksDonut(tasks) }
        DropdownMenu(open, { open = false }, containerColor = Palette.card, shape = RoundedCornerShape(16.dp), modifier = Modifier.heightIn(max = 420.dp)) {
            Column(Modifier.widthIn(max = 300.dp).padding(horizontal = 18.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                tasks.forEach { task ->
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        when (task.status) {
                            TaskStatus.DONE -> Icon(Icons.Filled.CheckCircle, "done", tint = Palette.signal, modifier = Modifier.size(18.dp))
                            TaskStatus.ACTIVE -> Icon(Icons.Filled.Contrast, "in progress", tint = Palette.ink, modifier = Modifier.size(18.dp))
                            TaskStatus.TODO -> Icon(Icons.Outlined.Circle, "to do", tint = Palette.dim, modifier = Modifier.size(18.dp))
                        }
                        Text(task.title, color = if (task.status == TaskStatus.DONE) Palette.quiet else Palette.ink, fontSize = 15.sp)
                    }
                }
            }
        }
    }
}

/// An agent being dragged onto another team, and where the rows it can be dropped on are.
class AgentDrag {
    /// The agent held and dragged, with its team's colour, while it is.
    var agent by mutableStateOf<Pair<DeskMember, UByte?>?>(null)
    /// Where the finger is, on the screen.
    var at by mutableStateOf(Offset.Zero)
    /// Each team's row and its agents' rows, by row, with the team they belong to: where a drop lands.
    private val targets = mutableMapOf<String, Pair<String, Rect>>()
    fun place(key: String, room: String, bounds: Rect) { targets[key] = room to bounds }
    fun leave(key: String) { targets.remove(key) }
    /// The team under the finger, while an agent is dragged.
    val over: String? get() = if (agent == null) null else targets.values.firstOrNull { it.second.contains(at) }?.first
}

/// A row an agent can be dropped on: it joins `room`.
fun Modifier.dropOn(drag: AgentDrag, key: String, room: String): Modifier = composed {
    DisposableEffect(key) { onDispose { drag.leave(key) } }
    onGloballyPositioned { drag.place(key, room, it.boundsInRoot()) }
}

/// Hold an agent's row for what can be done with it; hold and move to drag it onto a team. A tap passes on to the row;
/// a move before the hold is the list scrolling.
fun Modifier.holdOrDrag(onHold: () -> Unit, onDragStart: (Offset) -> Unit, onDrag: (Offset) -> Unit, onDrop: () -> Unit, onCancel: () -> Unit): Modifier = composed {
    val haptic = LocalHapticFeedback.current
    val where = remember { arrayOfNulls<LayoutCoordinates>(1) }
    // the row can be drawn for another agent later: what it does is always the newest
    val hold by rememberUpdatedState(onHold)
    val start by rememberUpdatedState(onDragStart)
    val move by rememberUpdatedState(onDrag)
    val drop by rememberUpdatedState(onDrop)
    val cancel by rememberUpdatedState(onCancel)
    onGloballyPositioned { where[0] = it }.pointerInput(Unit) {
        val slop = viewConfiguration.touchSlop
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            // up, moved or taken before the hold: not this
            val early = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
                var gone = false
                while (!gone) {
                    val c = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == down.id }
                    gone = c == null || !c.pressed || c.isConsumed || (c.position - down.position).getDistance() > slop
                }
                true
            }
            if (early != null) return@awaitEachGesture
            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
            hold()
            var dragging = false
            while (true) {
                val c = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == down.id }
                if (c == null) { if (dragging) cancel(); break }
                // the row's own tap does not fire after a hold
                c.consume()
                if (!c.pressed) { if (dragging) drop(); break }
                val root = where[0]?.takeIf { it.isAttached }?.localToRoot(c.position) ?: run { if (dragging) cancel(); null } ?: break
                if (!dragging && (c.position - down.position).getDistance() > slop) { dragging = true; start(root) }
                if (dragging) move(root)
            }
        }
    }
}

/// The agent being dragged, under the finger: its badge and its name.
@Composable
fun DragChip(drag: AgentDrag, origin: Offset) {
    val (agent, colour) = drag.agent ?: return
    val density = LocalDensity.current
    val lift = with(density) { 28.dp.toPx() }
    Row(
        Modifier.offset { IntOffset((drag.at.x - origin.x - lift).toInt(), (drag.at.y - origin.y - lift * 1.6f).toInt()) }
            .background(Palette.raised, RoundedCornerShape(12.dp)).padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Badge(agent.badge, colour)
        Text(agent.callsign, color = Palette.ink, fontSize = 16.sp, fontWeight = FontWeight.Medium)
    }
}

/// The ring a team's row wears while an agent is held over it.
fun Modifier.dropRing(on: Boolean, colour: UByte?): Modifier =
    if (on) border(2.dp, Palette.team(colour), RoundedCornerShape(14.dp)) else this
