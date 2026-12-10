package dev.airband.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import uniffi.airband_radio.LinksFound
import uniffi.airband_radio.NoticeHow
import uniffi.airband_radio.NoticeLevel
import uniffi.airband_radio.NoticeOpening
import uniffi.airband_radio.NoticeShown
import uniffi.airband_radio.NoticeTrouble
import uniffi.airband_radio.OpenedNotice
import uniffi.airband_radio.SharedFolder
import uniffi.airband_radio.noticeCarry
import uniffi.airband_radio.noticeCarryOf
import uniffi.airband_radio.openNotice
import uniffi.airband_radio.pairingLinks
import java.io.File

/// What the app does with a push, as Opening.swift does on the iPhone: open it with the pairing that sealed it (the
/// core does), and show who it is from and what it says, at the level the core gave it. What cannot be opened is
/// shown in the few fixed words every notification has, so a message is never missed; a count alone, or what an
/// older computer sends when a line is no longer news, shows nothing. Each push service's own code hands it here.
object Notices {
    /// What a tapped notification carries for the core, in the intent it starts the app with: the core says
    /// what the tap opens (`noticeResponse`), as on the iPhone.
    const val CARRY = "airband.carry"
    private const val ASKS = "asks"
    private const val MESSAGES = "messages"

    /// The folder the app keeps what pushes brought in, which the desk reads (`Desk.useShared`).
    fun folder(context: Context): SharedFolder = SharedFolder(File(context.filesDir, "shared").apply { mkdirs() }.path)

    /// Open a push's sealed notification and show it. `question` is what the relay said of it, for the fixed words
    /// shown when it cannot be opened. Runs off the main thread: opening is the core's work.
    fun heard(context: Context, sealed: String?, question: Boolean) {
        val folder = folder(context)
        val opening = when (val found = pairingLinks(KeystoreVault(context))) {
            is LinksFound.Found -> openNotice(found.links, sealed, folder.colours())
            is LinksFound.Nothing -> openNotice(emptyList(), sealed, emptyMap())
            else -> NoticeOpening.Plain(NoticeTrouble.KeysUnreadable(0))
        }
        // the chat takes it too: what it says is on screen the moment the app opens, before the computer is asked
        folder.keepArrived(opening, System.currentTimeMillis().toULong())
        val how = when (opening) {
            is NoticeOpening.Plain -> { plain(context, question); NoticeHow.Plain(opening.why) }
            is NoticeOpening.Opened -> show(context, opening.notice)
            // nothing shown: what was shown for it stays, as his history
            is NoticeOpening.Withdrawn -> NoticeHow.Withdrawn(opening.message, opening.why)
            is NoticeOpening.Counted -> NoticeHow.Counted
        }
        // kept for the connection record
        folder.keepNotice(NoticeShown(System.currentTimeMillis().toULong(), how))
        // the app open: the feed takes what arrived
        Radio.peek()?.let { radio -> radio.post { radio.refresh() } }
    }

    /// An opened notification: the agent's name, the computer's, what it says, and a tap opens that agent. Newer
    /// words for one already shown go in its place quietly, and nowhere once he has put it away.
    internal fun show(context: Context, note: OpenedNotice): NoticeHow {
        val manager = context.getSystemService(NotificationManager::class.java)
        if (note.replacing && manager.activeNotifications.none { it.tag == note.tag }) return NoticeHow.NotReplaced(note.message)
        channels(context)
        val quiet = note.level == NoticeLevel.PASSIVE
        val built = NotificationCompat.Builder(context, if (note.question) ASKS else MESSAGES)
            .setSmallIcon(R.drawable.notice)
            .setContentTitle(note.title)
            .setSubText(note.subtitle.ifEmpty { null })
            .setContentText(note.body)
            .apply {
                if (note.permission || note.whoFor != null || note.station.isEmpty() || note.agent.isEmpty() || note.message.isEmpty()) {
                    setStyle(NotificationCompat.BigTextStyle().bigText(note.body))
                } else {
                    MessageAction.extend(context, this, note)
                }
            }
            .setGroup(note.thread)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setPriority(if (quiet) NotificationCompat.PRIORITY_LOW else NotificationCompat.PRIORITY_HIGH)
            .setSilent(quiet)
            .setOnlyAlertOnce(note.replacing)
            .setAutoCancel(true)
            .setContentIntent(opens(context, noticeCarry(noticeCarryOf(note)), note.tag.hashCode()))
            .build()
        manager.notify(note.tag, 0, built)
        return NoticeHow.Opened(note.message, note.buttons, note.permission)
    }

    /// What cannot be opened, in the relay's fixed words.
    private fun plain(context: Context, question: Boolean) {
        channels(context)
        val built = NotificationCompat.Builder(context, if (question) ASKS else MESSAGES)
            .setSmallIcon(R.drawable.notice)
            .setContentTitle("airband")
            .setContentText(if (question) "An agent needs you" else "New message")
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setAutoCancel(true)
            .setContentIntent(opens(context, null, 0))
            .build()
        context.getSystemService(NotificationManager::class.java).notify("plain", System.currentTimeMillis().toInt(), built)
    }

    private fun opens(context: Context, carry: String?, code: Int): PendingIntent {
        val intent = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        carry?.let { intent.putExtra(CARRY, it) }
        return PendingIntent.getActivity(context, code, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    }

    /// Two channels he can set apart in the phone's settings: an agent asking him, and its reports.
    private fun channels(context: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(NotificationChannel(ASKS, "Agents asking you", NotificationManager.IMPORTANCE_HIGH))
        manager.createNotificationChannel(NotificationChannel(MESSAGES, "Messages", NotificationManager.IMPORTANCE_HIGH))
    }
}
