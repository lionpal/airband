package dev.airband.app

// The chat itself, as FeedView.swift scrolls it: each chat (everyone's, a team's, an agent's) opens where he left
// it, at its end unless he had scrolled back; at its end it stays at its end as things come in; scrolled back, what
// he reads stays put, a bubble says how many questions wait on him out of view, and a pill under the buttons takes
// him back to the latest. A message opened from a notification is brought into view and marked.

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material.icons.filled.PanTool
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.launch
import uniffi.airband_radio.DeskOpening
import uniffi.airband_radio.DeskView
import uniffi.airband_radio.OpeningState

/// Where he is in the chats: whether the end of the one on screen is in view, a count that goes up each time he
/// asks to be taken there, and where he was in each chat he scrolled back in (the message at the top of the
/// screen, and how far down it). A chat he left at its end has none, and opens at its end again.
class FeedPlace {
    var atEnd by mutableStateOf(true)
    var toEnd by mutableIntStateOf(0)
    val places = mutableMapOf<String, Pair<String, Int>>()
}

/// What he is looking at, as a chat of its own.
private fun chosen(view: DeskView): String = view.focus.agent?.let { "agent:$it" } ?: view.focus.room?.let { "team:$it" } ?: "all"

/// The chat, with the room the buttons take over its foot (`bar`) as a margin at its end.
@Composable
fun FeedList(radio: Radio, view: DeskView, place: FeedPlace, bar: Dp) {
    val ticker = remember { Ticker() }
    LaunchedEffect(ticker) { ticker.run { radio.view?.working ?: emptyList() } }
    val chosen = chosen(view)
    // a different team or agent, or back to everyone: a chat of its own, which opens where he left it
    key(chosen) { Chat(radio, view, place, bar, chosen, ticker) }
}

@Composable
private fun Chat(radio: Radio, view: DeskView, place: FeedPlace, bar: Dp, chosen: String, ticker: Ticker) {
    val member = view.focus.agent?.let(radio::member)
    val header = if (member == null) 0 else 1
    val saved = remember { place.places[chosen]?.let { (id, offset) -> view.feed.indexOfFirst { it.id == id }.takeIf { it >= 0 }?.let { it to offset } } }
    // from the first frame where it opens: where he was, or the foot of the chat
    val list = rememberLazyListState(header + (saved?.first ?: (view.feed.size + view.sending.size + view.takes.size)), saved?.second ?: 0)
    val scope = rememberCoroutineScope()
    val last = { maxOf(0, list.layoutInfo.totalItemsCount - 1) }
    LaunchedEffect(Unit) {
        place.atEnd = saved == null
        if (saved == null) list.scrollToItem(last())
    }
    // where he is is settled when a scroll comes to rest: the chat changing size under him never decides he has
    // left the end
    LaunchedEffect(list) {
        snapshotFlow { list.isScrollInProgress }.drop(1).filter { !it }.collect {
            place.atEnd = !list.canScrollForward
            val top = list.layoutInfo.visibleItemsInfo.firstOrNull()
            if (place.atEnd || top == null || top.key !is String || (radio.view ?: view).feed.none { it.id == top.key }) place.places.remove(chosen)
            else place.places[chosen] = (top.key as String) to list.firstVisibleItemScrollOffset
        }
    }
    // at the end, and something below grew over it (a message in, the buttons taller, a line opened): back to it
    // (only a change of size counts, never a scroll of his: what he scrolls is settled above)
    LaunchedEffect(list) {
        var was: List<Int>? = null
        snapshotFlow { list.layoutInfo.let { i -> listOf(i.totalItemsCount, i.viewportSize.height) + i.visibleItemsInfo.map { it.size } } to list.isScrollInProgress }.collect { (sizes, moving) ->
            val grew = was != null && was != sizes
            was = sizes
            if (grew && !moving && place.atEnd && list.canScrollForward) list.scrollToItem(last())
        }
    }
    // the bar under the chat grew or shrank (the box opened, the keyboard went): at the end, the end stays in view
    LaunchedEffect(bar) {
        if (place.atEnd) list.scrollToItem(last(), Int.MAX_VALUE)
    }
    // what he says himself takes him to the end, wherever he was; so does a take of his that was not sent
    LaunchedEffect(view.latest?.message) {
        if (view.latest?.sending == true) { place.atEnd = true; list.animateScrollToItem(last()) }
    }
    var takes by remember { mutableIntStateOf(view.takes.size) }
    LaunchedEffect(view.takes.size) {
        if (view.takes.size > takes) { place.atEnd = true; list.animateScrollToItem(last()) }
        takes = view.takes.size
    }
    var asked by remember { mutableIntStateOf(place.toEnd) }
    LaunchedEffect(place.toEnd) {
        if (place.toEnd != asked) { place.atEnd = true; list.animateScrollToItem(last()) }
        asked = place.toEnd
    }
    // opened from a notification: once the chat has it, that message is brought into view
    val opening = view.opening
    LaunchedEffect(opening, header) {
        if (opening?.state !is OpeningState.Here) return@LaunchedEffect
        val at = view.feed.indexOfFirst { it.id == opening.message }
        if (at >= 0) list.animateScrollToItem(at + header, -list.layoutInfo.viewportSize.height / 3)
    }
    // his messages that follow another of his to the same agents within a few minutes: drawn close under it
    val following = remember(view.feed) {
        view.feed.zipWithNext().filter { (b, m) -> b.his && m.his && m.to.isNotEmpty() && m.to == b.to && m.at >= b.at && m.at - b.at < 600_000u }.map { it.second.id }.toSet()
    }
    Box(Modifier.fillMaxSize()) {
        LazyColumn(
            Modifier.fillMaxSize(), state = list,
            contentPadding = PaddingValues(start = 8.dp, end = 8.dp, top = 6.dp, bottom = bar + 10.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            if (member != null) item(key = "agent-card") {
                val agent = member.first
                val doing = if (agent.state == uniffi.airband_radio.AgentState.WORKING) agent.takingOverLine ?: agent.doing else null
                AgentCard(radio, agent.agentCard, member.second.colour, doing = doing)
            }
            items(view.feed, key = { it.id }) { m ->
                // the message he opened from its notification
                val marked = opening?.message == m.id && opening.state is OpeningState.Here
                Box(if (marked) Modifier.background(Palette.ink.copy(alpha = 0.08f), RoundedCornerShape(18.dp)) else Modifier) {
                    when {
                        m.his -> Mine(radio, m, m.id in following)
                        // a question once answered is a line like any other
                        m.needsYou && m.open -> Question(radio, m)
                        else -> Report(radio, m)
                    }
                }
            }
            if (opening != null && opening.state !is OpeningState.Here) item(key = "opening") { OpeningLine(radio, opening) }
            items(view.sending, key = { "o:" + it.id }) { Unsent(radio, it) }
            items(view.takes, key = { "t:" + it.id }) { TakeBanner(radio, it) }
            // who is at work, where a chat shows who is typing; a tap slides up the live panel
            item(key = "working") { WorkingFoot(view.working, ticker) { radio.showLive(true) } }
        }
        NeedsYouAway(view, list, header, Modifier.align(Alignment.TopCenter).padding(top = 8.dp)) { at -> scope.launch { list.animateScrollToItem(at, -list.layoutInfo.viewportSize.height / 3) } }
    }
}

/// The bubble when anything that waits on him (a question, a request for leave) is scrolled away, and nothing
/// otherwise: how many, and each tap brings the nearest of them into view, those above what he is looking at
/// before those below it.
@Composable
private fun NeedsYouAway(view: DeskView, list: LazyListState, header: Int, modifier: Modifier, go: (Int) -> Unit) {
    val waiting = remember(view.feed, header) { view.feed.indices.filter { view.feed[it].needsYou && view.feed[it].open }.map { it + header } }
    val away by remember(list, waiting, view.feed.size) {
        derivedStateOf {
            if (waiting.isEmpty()) emptyList()
            else {
                val visible = list.layoutInfo.visibleItemsInfo
                val top = visible.firstOrNull()?.index
                val bottom = visible.lastOrNull()?.index
                if (top == null || bottom == null || top >= view.feed.size + header) emptyList()
                else waiting.filter { it < top }.asReversed() + waiting.filter { it > bottom }
            }
        }
    }
    AnimatedVisibility(away.isNotEmpty(), modifier, enter = fadeIn(), exit = fadeOut()) {
        val count = away.size
        Row(
            Modifier.shadow(8.dp, CircleShape).height(30.dp).background(Palette.card.copy(alpha = 0.92f), CircleShape).border(1.5.dp, Palette.ask, CircleShape)
                .clickable { away.firstOrNull()?.let(go) }.padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Icon(Icons.Filled.PanTool, null, tint = Palette.ask, modifier = Modifier.size(12.dp))
            Text("$count need${if (count == 1) "s" else ""} you", color = Palette.ask, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
        }
    }
}

/// Opened from a notification, while the message is not in front of him: the chat is catching up to it, or it is
/// not there and why. A tap lets it go.
@Composable
private fun OpeningLine(radio: Radio, opening: DeskOpening) {
    when (val state = opening.state) {
        is OpeningState.CatchingUp -> Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically) {
            CircularProgressIndicator(Modifier.size(14.dp), color = Palette.quiet, strokeWidth = 2.dp)
            Text("Catching up", color = Palette.quiet, fontSize = 13.sp)
        }
        is OpeningState.Gone -> Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            Text(state.said, color = Palette.quiet, fontSize = 13.sp, modifier = Modifier.clickable { radio.closeOpening() }.padding(vertical = 4.dp))
        }
        else -> {}
    }
}

/// Scrolled back: a thin pill at the very bottom takes him to the latest again. Its words stay small; a tap anywhere
/// around them, down to the foot of the screen, takes it.
@Composable
fun LatestPill(place: FeedPlace, shown: Boolean, modifier: Modifier = Modifier) {
    AnimatedVisibility(shown && !place.atEnd, modifier, enter = fadeIn(), exit = fadeOut()) {
        Box(
            Modifier.clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null) { place.toEnd += 1 }
                .padding(start = 24.dp, end = 24.dp, top = 8.dp),
        ) {
            Row(
                Modifier.offset(y = 6.dp).height(24.dp).frosted(CircleShape, 0.8f).padding(horizontal = 14.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Icon(Icons.Filled.ArrowDownward, "Go to the latest message", tint = Palette.soft, modifier = Modifier.size(12.dp))
                Text("latest", color = Palette.soft, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}
