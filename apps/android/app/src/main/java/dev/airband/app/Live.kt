package dev.airband.app

// What his agents say and do as it comes in, on a frosted panel slid up over everything from the line that says
// who is at work (LivePanel.swift); and what one of them is doing now, typed out over its badge on that line
// (TeamTicker.swift). The core keeps the panel's lines (`DeskView.live`, the last 100) only while it is open.

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.text.DateFormat
import java.util.Date
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import uniffi.airband_radio.DeskWorker
import uniffi.airband_radio.LiveItem
import uniffi.airband_radio.LiveKind
import uniffi.airband_radio.workingWords

/// Shows what the agents at work are doing, one at a time: picks one, types its latest step out quickly, holds it
/// for a moment, takes it away, and moves on. Nothing here is kept or read aloud.
class Ticker {
    /// The agent whose step is showing, by id.
    var who by mutableStateOf<String?>(null)
        private set
    var shown by mutableStateOf("")
        private set
    private var turn = 0
    /// The last step shown for each agent, by id.
    private val told = mutableMapOf<String, String?>()

    suspend fun run(workers: () -> List<DeskWorker>) {
        while (kotlin.coroutines.coroutineContext.isActive) {
            // only what is new: a step a team is still on is shown once, not typed out again and again
            val busy = workers().filter { it.doing != null && told[it.id] != it.doing }
            if (busy.isEmpty()) { delay(700); continue }
            val pick = busy[turn % busy.size]
            turn += 1
            told[pick.id] = pick.doing
            shown = ""
            who = pick.id
            for (letter in pick.doing ?: "") {
                shown += letter
                delay(18)
            }
            delay(1700)
            who = null
            delay(900)
        }
    }
}

private val bubbleGround = Color(0.118f, 0.129f, 0.133f)
private val bubbleEdge = Color(0.18f, 0.192f, 0.2f)

/// The bubble itself: small, with a tail down to the badge it comes out of and a caret after the last letter.
@Composable
fun DoingBubble(text: String, modifier: Modifier = Modifier) {
    val caret by androidx.compose.animation.core.rememberInfiniteTransition(label = "caret").animateFloat(
        1f, 0f, androidx.compose.animation.core.infiniteRepeatable(androidx.compose.animation.core.tween(700, easing = androidx.compose.animation.core.Easing { if (it < 0.5f) 0f else 1f }), androidx.compose.animation.core.RepeatMode.Restart), label = "blink",
    )
    Box(modifier.widthIn(max = 300.dp)) {
        // the tail, a small square turned on its corner under the bubble's left end
        Box(Modifier.align(Alignment.BottomStart).offset(x = 8.dp, y = 3.5.dp).size(7.dp).rotate(45f).background(bubbleGround))
        Row(
            Modifier.background(bubbleGround, RoundedCornerShape(9.dp)).border(1.dp, bubbleEdge, RoundedCornerShape(9.dp)).padding(horizontal = 9.dp, vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(text, color = Palette.soft, fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
            Box(Modifier.width(1.5.dp).height(12.dp).alpha(caret).background(Palette.signal))
        }
    }
}

/// The live panel over everything, and the chat dimmed behind it: a tap there, a pull down, or back closes it.
@Composable
fun LiveOverlay(radio: Radio) {
    val open = radio.liveOpen
    val focus = LocalFocusManager.current
    // opened, it takes the keyboard's place: the keyboard goes down (what he typed stays in the box)
    LaunchedEffect(open) { if (open) focus.clearFocus() }
    BackHandler(enabled = open) { radio.showLive(false) }
    val dim by animateFloatAsState(if (open) 0.4f else 0f, label = "dim")
    Box(Modifier.fillMaxSize()) {
        if (dim > 0f) Box(
            Modifier.fillMaxSize().background(Color.Black.copy(alpha = dim))
                .clickable(remember { MutableInteractionSource() }, indication = null) { radio.showLive(false) },
        )
        AnimatedVisibility(open, Modifier.align(Alignment.BottomCenter), enter = slideInVertically { it } + fadeIn(), exit = slideOutVertically { it } + fadeOut()) {
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                LivePanel(radio, Modifier.fillMaxWidth().height(maxHeight * 0.62f)) { radio.showLive(false) }
            }
        }
    }
}

@Composable
private fun LivePanel(radio: Radio, modifier: Modifier, close: () -> Unit) {
    val view = radio.view ?: return
    val density = LocalDensity.current
    /// How far his finger has pulled the panel down, on its way to closing it.
    var pull by remember { mutableFloatStateOf(0f) }
    val settle by animateFloatAsState(pull, label = "pull")
    val shape = RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp)
    Column(
        modifier.offset { IntOffset(0, settle.roundToInt()) }
            // solid: Compose cannot blur what is behind it, and the chat showing through the lines made them unreadable
            .clip(shape).background(Palette.field).background(Palette.raised.copy(alpha = 0.55f)).border(1.dp, Palette.raised, shape)
            // a tap on the panel itself is not a tap on the dimmed chat behind it
            .clickable(remember { MutableInteractionSource() }, indication = null) {},
    ) {
        // the grabber and who is at work: pulled down, the panel goes
        Column(
            Modifier.fillMaxWidth().padding(vertical = 8.dp).pointerInput(Unit) {
                var moved = 0f
                detectVerticalDragGestures(
                    onDragStart = { moved = 0f },
                    onDragEnd = { if (moved > with(density) { 90.dp.toPx() }) close(); pull = 0f },
                    onDragCancel = { pull = 0f },
                ) { _, dy -> moved += dy; pull = maxOf(0f, moved) }
            },
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(Modifier.size(36.dp, 5.dp).background(Palette.dim, CircleShape))
            Text(workingWords(view.working.map { it.callsign }, view.working.fold(0u) { a, w -> a + w.subagents }), color = Palette.soft, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
        LiveLines(radio, view.live, close)
    }
}

/// The lines, newest at the bottom. At the end, a new one scrolls into view; scrolled back, it waits under a pill.
@Composable
private fun LiveLines(radio: Radio, items: List<LiveItem>, close: () -> Unit) {
    val list = rememberLazyListState(initialFirstVisibleItemIndex = maxOf(0, items.size))
    val scope = rememberCoroutineScope()
    var atEnd by remember { mutableStateOf(true) }
    var unseen by remember { mutableStateOf(false) }
    // where he is is settled when a scroll comes to rest: a line coming in never decides he has left the end
    LaunchedEffect(list) {
        snapshotFlow { list.isScrollInProgress to list.canScrollForward }.collect { (moving, more) ->
            if (!more) unseen = false
            if (!moving) atEnd = !more
        }
    }
    LaunchedEffect(items.lastOrNull()?.id) {
        if (atEnd) list.animateScrollToItem(items.size) else unseen = true
    }
    Box(Modifier.fillMaxSize().clipToBounds()) {
        LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(horizontal = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            items(items, key = { it.id }) { item ->
                LiveRow(item) {
                    radio.look(agent = item.agent)
                    close()
                }
            }
            // the room under the last line is part of the end, so going to the end shows all of it
            item(key = "end") { Box(Modifier.height(30.dp)) }
        }
        AnimatedVisibility(unseen, Modifier.align(Alignment.BottomCenter).padding(bottom = 40.dp), enter = fadeIn(), exit = fadeOut()) {
            Row(
                Modifier.heightIn(min = 30.dp).background(Palette.signal, CircleShape).clickable {
                    unseen = false
                    atEnd = true
                    scope.launch { list.animateScrollToItem(items.size) }
                }.padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Icon(Icons.Filled.ArrowDownward, null, tint = Palette.ground, modifier = Modifier.size(14.dp))
                Text("New", color = Palette.ground, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

/// One line: the agent's badge, its name, what it said or is doing, and when. A tap goes to its agent.
@Composable
private fun LiveRow(item: LiveItem, open: () -> Unit) {
    val colour = when (item.kind) {
        LiveKind.DOING -> Palette.quiet
        LiveKind.NOTE -> Palette.soft.copy(alpha = 0.75f)
        LiveKind.SAID -> Palette.ink
        LiveKind.NEEDS_YOU -> Palette.ask
    }
    Row(Modifier.fillMaxWidth().clickable(onClick = open).padding(horizontal = 6.dp, vertical = 7.dp), verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        Badge(item.badge, item.colour, 22.dp)
        // wrapped, up to eight lines: enough to read what it is doing, never a wall
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(color = Palette.soft, fontWeight = FontWeight.SemiBold)) { append(item.callsign) }
                append("  ")
                withStyle(SpanStyle(color = colour)) { append(item.text) }
            },
            fontSize = 14.sp, lineHeight = 19.sp, maxLines = 8, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(top = 1.dp),
        )
        Text(DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(item.at.toLong())), color = Palette.dim, fontSize = 11.sp, modifier = Modifier.padding(top = 3.dp))
    }
}
