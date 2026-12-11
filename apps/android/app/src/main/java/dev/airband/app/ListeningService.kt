package dev.airband.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.os.IBinder
import androidx.core.app.NotificationCompat

/** Keep the user's hands-free call running while another app is in front. */
class ListeningService : Service() {
    companion object { const val STOP = "dev.airband.app.STOP_CALL" }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(NotificationChannel("call", "Hands-free call", NotificationManager.IMPORTANCE_LOW))
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val end = PendingIntent.getService(this, 0, Intent(this, ListeningService::class.java).setAction("end"), PendingIntent.FLAG_IMMUTABLE)
        startForeground(41, NotificationCompat.Builder(this, "call").setSmallIcon(R.drawable.notice)
            .setContentTitle("Airband is reading aloud").setContentIntent(open).setOngoing(true)
            .addAction(0, "End call", end).build())
        if (intent?.action == "end") Radio.get().setCalling(false)
        if (intent?.action == STOP) stopSelf(startId)
        return START_NOT_STICKY
    }
}
