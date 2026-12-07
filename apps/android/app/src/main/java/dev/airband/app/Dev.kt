package dev.airband.app

import java.io.File

/// Development builds only: what the voice says is kept, and a recording put on the phone stands in for the
/// microphone, so listening is tried end to end where there is no one to talk (an emulator).
///   adb shell run-as dev.airband.app cat cache/spoken.pcm > spoken.pcm      what it last said
///   adb push hear.pcm /data/local/tmp/ && adb shell run-as dev.airband.app cp /data/local/tmp/hear.pcm files/
/// hear.pcm is 16-bit little-endian mono PCM at 16 kHz; it is heard once, then taken away.
object Dev {
    val on = BuildConfig.DEBUG
    private val app get() = AirbandApp.instance
    private var fresh = true

    fun spoken(rate: UInt, pcm: ByteArray, last: Boolean) {
        val file = File(app.cacheDir, "spoken.pcm")
        if (fresh) { file.delete(); Log.line("speaking at $rate Hz") }
        file.appendBytes(pcm)
        fresh = last
        if (last) Log.line("spoke ${file.length() / 2} samples")
    }

    private var playing: ByteArray? = null
    private var at = 0

    /// The microphone opens: a recording put there since is heard from its start.
    fun started() { playing = null }

    /// The next tenth of a second of the recording standing in for the microphone, or nothing when there is none.
    fun heard(): ByteArray? {
        if (playing == null) {
            val file = File(app.filesDir, "hear.pcm")
            if (!file.exists()) return null
            playing = file.readBytes(); at = 0
            file.delete()
            Log.line("hearing a recording of ${playing!!.size / 2} samples")
        }
        val all = playing!!
        if (at >= all.size) { Thread.sleep(100); return ByteArray(3200) }
        val piece = all.copyOfRange(at, minOf(all.size, at + 3200))
        at += 3200
        Thread.sleep(100)
        return piece
    }
}
