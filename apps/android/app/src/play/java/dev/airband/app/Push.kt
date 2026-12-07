package dev.airband.app

import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import uniffi.airband_core.PushService
import kotlin.concurrent.thread

/// What wakes the phone in the Play Store's build: Google's push service (Firebase Cloud Messaging). The phone's
/// address with it is handed to the computers through the core, which gives it to the relay with each message.
object Push {
    /// Set Firebase up, from the options the build was given, and hand the phone's address to the computers.
    /// A build made without them has no push.
    fun setUp(radio: Radio) {
        if (!started()) return
        FirebaseMessaging.getInstance().token.addOnSuccessListener { token -> hand(radio, token) }
    }

    /// The address Google gave, to the computers: off the main thread, as the core may write it out.
    fun hand(radio: Radio, token: String) {
        // a debug build says it, to send a push to the phone by hand when trying it
        if (BuildConfig.DEBUG) android.util.Log.i("airband", "push address: $token")
        thread(name = "push address") { radio.desk.setPush(PushService.FCM, token) }
    }

    /// Firebase set up by hand (there is no google-services.json in the repository): false when this build has none.
    fun started(): Boolean {
        if (BuildConfig.FIREBASE_APPID.isEmpty()) return false
        if (FirebaseApp.getApps(AirbandApp.instance).isEmpty()) {
            val options = FirebaseOptions.Builder()
                .setApiKey(BuildConfig.FIREBASE_APIKEY)
                .setApplicationId(BuildConfig.FIREBASE_APPID)
                .setProjectId(BuildConfig.FIREBASE_PROJECTID)
                .setGcmSenderId(BuildConfig.FIREBASE_SENDERID)
                .build()
            FirebaseApp.initializeApp(AirbandApp.instance, options)
        }
        return true
    }
}

/// Google hands each push here, the app running or not: the sealed notification inside is opened and shown
/// (Notices.kt). A new address goes to the computers.
class Messaging : FirebaseMessagingService() {
    override fun onCreate() {
        Push.started()
        super.onCreate()
    }

    override fun onMessageReceived(message: RemoteMessage) {
        val data = message.data
        Notices.heard(this, data["sealed"], data["kind"] == "question")
    }

    override fun onNewToken(token: String) {
        Radio.peek()?.let { Push.hand(it, token) }
    }
}
