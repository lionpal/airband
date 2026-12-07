package dev.airband.app

// What he copied (Paste.swift): a small paste button over the attach button while the clipboard holds something he
// has not pasted, and the chip of what he pasted by the box until it goes with his next message. The core says when
// each shows and joins what he pasted to his words. The core is told what the clipboard holds without it being read
// (when it was copied, and whether it is text or a link); it is read only when he taps paste, so the phone does not
// say the app read his clipboard.

import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.outlined.ContentPaste
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material.icons.outlined.VisibilityOff
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.DeskPasted

object Clipboard {
    private fun board(context: Context) = context.getSystemService(ClipboardManager::class.java)

    /// Which copy the clipboard holds: when it was copied, as the system says without the clipboard being read.
    /// The same copy says the same, however often it is asked.
    private fun change(context: Context): Long = runCatching { board(context)?.primaryClipDescription?.timestamp }.getOrNull() ?: 0L

    /// Tell the core what the clipboard holds, without reading it: which copy it is, and whether it holds text or a
    /// link. The phone answers only while the app has his attention: as it comes forward, and when he copies.
    fun check(radio: Radio, context: Context) {
        val description = runCatching { board(context)?.primaryClipDescription }.getOrNull()
        val text = description != null && (description.hasMimeType("text/*") || description.hasMimeType(ClipDescription.MIMETYPE_TEXT_URILIST))
        radio.desk.clipboard(change(context), text)
        radio.refresh()
    }

    /// He tapped paste: what the clipboard held goes with his next message. Text, or a link copied on its own (some
    /// apps put only the link on the clipboard).
    fun paste(radio: Radio, context: Context) {
        val clip = runCatching { board(context)?.primaryClip }.getOrNull() ?: return
        val parts = (0 until clip.itemCount).mapNotNull { i ->
            val item = clip.getItemAt(i)
            item.text?.toString()?.takeIf { it.isNotEmpty() } ?: item.uri?.toString()?.takeIf { it.isNotEmpty() }
        }
        if (parts.isEmpty()) return
        radio.desk.paste(parts.joinToString("\n"), change(context))
        radio.refresh()
    }

    /// He put what the clipboard holds aside: the paste button goes until it changes.
    fun putAside(radio: Radio, context: Context) {
        radio.desk.putPasteAside(change(context))
        radio.refresh()
    }
}

/// Keeps the core told what the clipboard holds while the chat is on screen: as the window gets his attention (he
/// copied something while away) and whenever he copies.
@Composable
fun ClipboardWatch(radio: Radio) {
    val context = LocalContext.current
    val focused = LocalWindowInfo.current.isWindowFocused
    LaunchedEffect(focused) { if (focused) Clipboard.check(radio, context) }
    DisposableEffect(Unit) {
        val board = context.getSystemService(ClipboardManager::class.java)
        val changed = ClipboardManager.OnPrimaryClipChangedListener { Clipboard.check(radio, context) }
        board?.addPrimaryClipChangedListener(changed)
        onDispose { board?.removePrimaryClipChangedListener(changed) }
    }
}

/// The paste button, small and round, over the corner of the attach button. A long press puts it aside.
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun PasteOffer(radio: Radio, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    var menu by remember { mutableStateOf(false) }
    Box(modifier) {
        Box(
            Modifier.size(40.dp).clip(CircleShape).background(Palette.raised)
                .combinedClickable(onClickLabel = "Adds what you copied to your next message", onLongClick = { menu = true }) { Clipboard.paste(radio, context) },
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Outlined.ContentPaste, "Paste", tint = Palette.ink, modifier = Modifier.size(18.dp)) }
        DropdownMenu(menu, { menu = false }, containerColor = Palette.raised) {
            DropdownMenuItem(
                { Text("Hide", color = Palette.ink) }, { menu = false; Clipboard.putAside(radio, context) },
                leadingIcon = { Icon(Icons.Outlined.VisibilityOff, null, tint = Palette.ink) },
            )
        }
    }
}

/// What he pasted, by the box: its host or first line, and a cross to take it off. Alone, an arrow sends it as the
/// message (`sends`: hidden while the microphone or the text box sends it along).
@Composable
fun PastedChip(radio: Radio, pasted: DeskPasted, sends: Boolean) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(
            Modifier.height(44.dp).widthIn(max = 300.dp).frosted(CircleShape, 0.8f).padding(start = 14.dp, end = 2.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(if (pasted.link) Icons.Outlined.Link else Icons.Outlined.ContentPaste, if (pasted.link) "Link" else "Pasted text", tint = Palette.soft, modifier = Modifier.size(16.dp))
            Text(pasted.shown, color = Palette.ink, fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f, fill = false))
            // a finger's worth to hit
            Box(Modifier.size(36.dp).clip(CircleShape).clickable { radio.desk.unpaste(); radio.refresh() }, contentAlignment = Alignment.Center) {
                RoundIcon(Icons.Filled.Close, 22.dp, 10.dp, description = "Remove")
            }
        }
        Spacer(Modifier.weight(1f))
        if (sends) Box(Modifier.size(46.dp).clip(CircleShape).background(Palette.ink).clickable { radio.send("") }, contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.ArrowUpward, "Send what you pasted", tint = Palette.ground, modifier = Modifier.size(22.dp))
        }
    }
}
