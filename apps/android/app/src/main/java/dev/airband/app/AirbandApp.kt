package dev.airband.app

import android.app.Application

/// The app process. The radio is opened on first use, from the main thread, as on the other hosts.
class AirbandApp : Application() {
    override fun onCreate() {
        super.onCreate()
        instance = this
    }

    companion object {
        lateinit var instance: AirbandApp
            private set
    }
}
