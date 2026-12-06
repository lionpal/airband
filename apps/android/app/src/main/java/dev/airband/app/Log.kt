package dev.airband.app

/// The app's own lines in the system log, under one tag: `adb logcat -s airband`.
object Log {
    fun line(text: String) {
        android.util.Log.i("airband", text)
    }
}
