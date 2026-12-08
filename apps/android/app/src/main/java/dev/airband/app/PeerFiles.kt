package dev.airband.app

// Files between his agents, and the way to his accounts from a failure that is the account's (PeerFiles.swift).
// Under a line between two agents: who sent what to whom, each file by name and size, and of a secret transfer only
// how many, marked. On a request for leave that is a card for a secret transfer: each file with its size and
// fingerprint, then who sends them, where they go and why, with when the card is over; Allow and Deny are the
// request's own (Answers). The records and all their words are the core's; nothing here decides anything.

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Reply
import androidx.compose.material.icons.automirrored.outlined.Send
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.HowToReg
import androidx.compose.material.icons.outlined.Image
import androidx.compose.material.icons.outlined.Movie
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.text.DateFormat
import java.util.Date
import uniffi.airband_core.FileKind
import uniffi.airband_radio.ChatMessage
import uniffi.airband_radio.DeskSecretSend
import uniffi.airband_radio.DeskTransfer
import uniffi.airband_radio.accountFix

/// The files this line between agents carried, when it carried any.
fun ChatMessage.transfer(radio: Radio): DeskTransfer? = if (peer != null) runCatching { radio.desk.transfer(id) }.getOrNull() else null

/// What the card for a secret transfer names, when this request for leave is one.
fun ChatMessage.secretSend(radio: Radio): DeskSecretSend? = if (permission) runCatching { radio.desk.secretSend(id) }.getOrNull() else null

/// Under a line between agents: who sent what to whom, and each file, or of a secret transfer only the mark.
@Composable
fun TransferLine(t: DeskTransfer) {
    Column(Modifier.padding(top = 2.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Icon(if (t.answer) Icons.AutoMirrored.Outlined.Reply else Icons.AutoMirrored.Outlined.Send, null, tint = Palette.quiet, modifier = Modifier.padding(top = 3.dp).size(12.dp))
            Text(t.line, color = Palette.soft.copy(alpha = 0.85f), fontSize = 13.sp)
        }
        if (t.secret) {
            Row(
                Modifier.background(Palette.ask.copy(alpha = 0.14f), RoundedCornerShape(8.dp)).padding(horizontal = 8.dp, vertical = 3.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Icon(Icons.Filled.Lock, null, tint = Palette.ask, modifier = Modifier.size(11.dp))
                Text(t.mark, color = Palette.ask, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            }
        } else t.files.forEach { f ->
            Row(
                Modifier.widthIn(max = 300.dp).heightIn(min = 48.dp).background(Palette.raised, RoundedCornerShape(14.dp)).padding(horizontal = 12.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                val icon = when (f.kind) { FileKind.PICTURE -> Icons.Outlined.Image; FileKind.VIDEO -> Icons.Outlined.Movie; else -> Icons.Outlined.Description }
                Box(Modifier.width(22.dp), contentAlignment = Alignment.Center) { Icon(icon, f.spoken, tint = Palette.soft, modifier = Modifier.size(18.dp)) }
                Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
                    Text(f.name, color = Palette.ink, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                    Text(f.size, color = Palette.ink.copy(alpha = 0.6f), fontSize = 12.sp)
                }
            }
        }
    }
}

/// On a request for leave that would send secret files: what it sends, from whom, to whom and why, and when it is
/// over.
@Composable
fun SecretSendCard(s: DeskSecretSend) {
    val shape = RoundedCornerShape(16.dp)
    Column(
        Modifier.fillMaxWidth().background(Palette.ask.copy(alpha = 0.06f), shape).border(1.dp, Palette.ask.copy(alpha = 0.35f), shape).padding(horizontal = 14.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(Icons.Filled.Lock, null, tint = Palette.ask, modifier = Modifier.size(15.dp))
            Text(s.title, color = Palette.ask, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
        }
        // each file: only this card names them, so he knows what he allows
        s.files.forEach { f ->
            Row(
                Modifier.fillMaxWidth().background(Palette.raised, RoundedCornerShape(10.dp)).padding(horizontal = 10.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                    Text(f.name, color = Palette.ink, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                    Text(f.size, color = Palette.ink.copy(alpha = 0.6f), fontSize = 12.sp)
                }
                // read character by character, so set in a typeface that keeps them apart
                Text(f.fingerprint, color = Palette.soft, fontSize = 12.sp, fontFamily = FontFamily.Monospace)
            }
        }
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            s.rows.forEach { row ->
                Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    Text(row.label, color = Palette.quiet, fontSize = 13.sp, modifier = Modifier.widthIn(min = 44.dp))
                    Text(row.value, color = Palette.ink, fontSize = 14.sp)
                }
            }
        }
        val over = DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(s.expires.toLong()))
        Text("${s.note} ${s.overAt} $over.", color = Palette.soft.copy(alpha = 0.85f), fontSize = 13.sp)
    }
}

/// Under a line that tells him of a failure that is the account's: his accounts on the computer it came from, a tap
/// away, since switching to another account is what fixes it.
@Composable
fun AccountLink(m: ChatMessage) {
    val problem = m.account ?: return
    val fix = remember(problem) { accountFix(problem) }
    Row(
        Modifier.heightIn(min = 32.dp).clickable { Lines.accountsAsked = m.station ?: "" },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(Icons.Outlined.HowToReg, fix.help, tint = Palette.signal, modifier = Modifier.size(17.dp))
        Text(fix.label, color = Palette.signal, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
    }
}
