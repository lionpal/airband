package dev.airband.app

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import uniffi.airband_radio.isPairingLink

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
    }

    override fun onPause() {
        radio.setFront(false)
        super.onPause()
    }

    private fun opened(intent: Intent?) {
        if (Dev.on && intent?.getBooleanExtra("devProse", false) == true) Dev.proseSample = true
        if (Dev.on && intent?.getBooleanExtra("devMicHint", false) == true) Dev.micHint = true
        // `--es devJoin inviter-asking` (or joiner-checking, joiner-showing...): the demo's pretend adding at that stage
        if (Dev.on) intent?.getStringExtra("devJoin")?.let { radio.desk.demoJoin(it); radio.refresh() }
        val link = intent?.dataString ?: return
        if (isPairingLink(link)) radio.pair(link)
    }
}
