package dev.airband.app

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import uniffi.airband_radio.NoticeResponse
import uniffi.airband_radio.isPairingLink
import uniffi.airband_radio.noticeResponse

/// The one window: the chat, or the first run until a computer is paired. A pairing link it is opened with is
/// taken as `airband pair` printed it.
class MainActivity : ComponentActivity() {
    private val radio by lazy { Radio.get() }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // the app is dark whatever the phone is set to: the clock and battery above it are drawn light
        val bars = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
        opened(intent)
        setContent { App(radio) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        opened(intent)
    }

    override fun onResume() {
        super.onResume()
        radio.setFront(true)
        askToNotify()
    }

    override fun onPause() {
        radio.setFront(false)
        super.onPause()
    }

    /// Once a computer is paired, ask to show notifications (Android 13 on asks), once each time the app starts:
    /// a message from an agent is what they are for.
    private fun askToNotify() {
        if (asked || !radio.paired || android.os.Build.VERSION.SDK_INT < 33) return
        asked = true
        val permission = android.Manifest.permission.POST_NOTIFICATIONS
        if (checkSelfPermission(permission) != android.content.pm.PackageManager.PERMISSION_GRANTED) requestPermissions(arrayOf(permission), 0)
    }
    private var asked = false

    private fun opened(intent: Intent?) {
        if (Dev.on && intent?.getBooleanExtra("devProse", false) == true) Dev.proseSample = true
        if (Dev.on && intent?.getBooleanExtra("devMicHint", false) == true) Dev.micHint = true
        // `--es devJoin inviter-asking` (or joiner-checking, joiner-showing...): the demo's pretend adding at that stage
        if (Dev.on) intent?.getStringExtra("devJoin")?.let { radio.desk.demoJoin(it); radio.refresh() }
        // a notification tapped: the core says what it opens. A report or question opens on its message, in its
        // agent's team, and the list of his agents is closed: it has no part in it
        intent?.getStringExtra(Notices.CARRY)?.let { carry ->
            when (val todo = noticeResponse(carry, null, null)) {
                is NoticeResponse.Open -> { radio.desk.showAgents(false); radio.desk.openMessage(todo.station, todo.message, todo.rev, todo.room, todo.agent, todo.from, todo.words) }
                is NoticeResponse.Look -> { radio.desk.showAgents(false); radio.desk.look(todo.room, todo.agent) }
                else -> {}
            }
            radio.refresh()
            intent.removeExtra(Notices.CARRY)
        }
        val link = intent?.dataString ?: return
        if (isPairingLink(link)) radio.pair(link)
    }
}
