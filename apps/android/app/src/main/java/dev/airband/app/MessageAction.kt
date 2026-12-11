package dev.airband.app

import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.Person
import androidx.core.app.RemoteInput
import uniffi.airband_radio.*

class MessageAction : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val tag = intent.data?.lastPathSegment ?: return
        val manager = context.getSystemService(NotificationManager::class.java)
        if (intent.action == READ) {
            val message = noticeResponse(intent.getStringExtra(Notices.CARRY), null, null) as? NoticeResponse.Open ?: return
            Radio.get().desk.readNotice(message.station, message.message)
            manager.cancel(tag, 0)
            return
        }
        if (intent.action != REPLY) return
        val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(REPLY)?.toString()
        val carry = intent.getStringExtra(Notices.CARRY)
        val reply = noticeResponse(carry, noticeReplyId(), text) as? NoticeResponse.Answer ?: return
        val pending = goAsync()
        val radio = Radio.get()
        Thread {
            try {
                val result = radio.desk.answerNow(reply.station, reply.message, reply.text, reply.tapped)
                val problem = answerNotice(result, null, reply.text)
                if (problem == null) manager.cancel(tag, 0)
                else {
                    val open = Intent(context, MainActivity::class.java).setData(intent.data).putExtra(Notices.CARRY, carry)
                    manager.notify(tag, 0, NotificationCompat.Builder(context, "messages")
                        .setSmallIcon(R.drawable.notice).setContentTitle(problem.title).setContentText(problem.body)
                        .setAutoCancel(true).setContentIntent(PendingIntent.getActivity(context, 0, open,
                            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)).build())
                }
            } finally {
                pending.finish()
            }
        }.start()
    }

    companion object {
        private const val READ = "dev.airband.app.READ"
        private const val REPLY = "dev.airband.app.REPLY"

        fun extend(context: Context, builder: NotificationCompat.Builder, note: OpenedNotice) {
            fun action(name: String): PendingIntent {
                val intent = Intent(context, MessageAction::class.java).setAction(name)
                    .setData(Uri.Builder().scheme("airband-notice").authority("message").appendPath(note.tag).build())
                    .putExtra(Notices.CARRY, noticeCarry(noticeCarryOf(note)))
                val mutability = if (name == READ) PendingIntent.FLAG_IMMUTABLE
                    else if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
                return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT or mutability)
            }
            val sender = Person.Builder().setName(note.title).setKey(note.thread).build()
            builder.setStyle(NotificationCompat.MessagingStyle(Person.Builder().setName("You").build())
                .addMessage(note.body, System.currentTimeMillis(), sender))
            builder.addAction(NotificationCompat.Action.Builder(0, "Mark as read", action(READ))
                .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_MARK_AS_READ).setShowsUserInterface(false).build())
            builder.addAction(NotificationCompat.Action.Builder(0, "Reply", action(REPLY))
                .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_REPLY).setShowsUserInterface(false)
                .addRemoteInput(RemoteInput.Builder(REPLY).setLabel("Reply").build()).build())
        }
    }
}
