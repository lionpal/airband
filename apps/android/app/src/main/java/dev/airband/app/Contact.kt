package dev.airband.app

// Writing to the person who makes airband, from the end of every list he picks from (Contact.swift). Who and what the
// message starts with are the core's; this opens a new text message with them in the phone's messages app.

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.airband_radio.ContactNote

/// A row that opens a new text message to the person who makes airband: the one the core says for the list it ends,
/// or nothing when this build names no one.
@Composable
fun ContactRow(note: ContactNote?) {
    note ?: return
    val context = LocalContext.current
    Text(
        note.label, color = Palette.quiet, fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
        modifier = Modifier.fillMaxWidth().heightIn(min = 36.dp).clickable { writeTo(context, note) }.padding(horizontal = 2.dp, vertical = 8.dp),
    )
}

/// A text to the person who makes airband, in the phone's messages app, written already.
fun writeTo(context: android.content.Context, note: ContactNote) {
    val send = Intent(Intent.ACTION_SENDTO, Uri.parse("smsto:" + Uri.encode(note.to))).putExtra("sms_body", note.body)
    runCatching { context.startActivity(send) }
}
