package dev.airband.app

// The phone's own models, around what the core does with them. On Android the core runs them itself: the voice
// (ptts) and the listening model (ONNX Runtime) are both linked into its library, so the host names no engines
// of its own and `runModel` has nothing to run (Radio.kt). The core also fetches a model's files over its own
// connections while the app runs, and gets the model ready when it has come. What is left to the app is said here:
// whether there is a network (Transfers.swift), hearing a voice before choosing it, and hearing the voice chosen
// (RadioModel+Choices.swift).

import android.content.Context
import android.media.AudioAttributes
import android.media.MediaDataSource
import android.media.MediaPlayer
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.airband_radio.Desk
import uniffi.airband_radio.DeviceKind
import uniffi.airband_radio.NoteLevel
import uniffi.airband_radio.RadioException
import uniffi.airband_radio.RadioStatus
import uniffi.airband_radio.VoiceChoice
import uniffi.airband_radio.errorWords
import uniffi.airband_radio.settingsWords

/// Whether the phone has a network it can use, told to the desk each time the system says it changed: a model's
/// download card says it is waiting for the network while there is none, and goes on by itself once there is.
object NetworkWatch {
    fun start(context: Context, desk: Desk) {
        val manager = context.getSystemService(ConnectivityManager::class.java) ?: return
        val now = manager.activeNetwork?.let { manager.getNetworkCapabilities(it) }
        desk.networkUsable(now?.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) == true)
        runCatching {
            manager.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
                override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                    desk.networkUsable(caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET))
                }
                override fun onLost(network: Network) { desk.networkUsable(false) }
            })
        }.onFailure { Log.line("the network cannot be followed: ${it.javaClass.simpleName}") }
    }
}

/// A short clip of a voice, played before he chooses it. The core fetches it from where the model is kept, so it
/// plays before the model is on the phone or any key is given. A second tap on the same one stops it.
object VoiceClips {
    /// The voice whose clip is being fetched or played, by name: its tile shows a stop button meanwhile.
    var previewing by mutableStateOf<String?>(null)
        private set
    private var player: MediaPlayer? = null

    fun preview(radio: Radio, voice: VoiceChoice) {
        if (previewing == voice.name) { stop(); return }
        stop()
        previewing = voice.name
        // fetched by the core, the one way to the network
        Thread {
            val got = try { Result.success(radio.desk.voicePreview(voice.preview)) } catch (e: RadioException) { Result.failure(Exception(errorWords(e))) } catch (e: Exception) { Result.failure(Exception("The sample could not be fetched.")) }
            radio.post {
                if (previewing != voice.name) return@post
                val clip = got.getOrElse { previewing = null; radio.tell(it.message ?: unplayable, NoteLevel.ERROR); return@post }
                // the microphone has the audio while he talks
                if (radio.status == RadioStatus.Listening) { previewing = null; radio.tell("Close the microphone to hear the sample.", NoteLevel.WARNING); return@post }
                play(radio, voice.name, clip)
            }
        }.start()
    }

    /// Stop the clip playing, if one is.
    fun stop() {
        player?.let { runCatching { it.stop() }; it.release() }
        player = null
        previewing = null
    }

    private val unplayable get() = settingsWords(DeviceKind.PHONE).sampleUnplayable

    private fun play(radio: Radio, name: String, clip: ByteArray) {
        val p = MediaPlayer()
        player = p
        fun over(failed: Boolean) {
            if (player !== p) return
            p.release(); player = null; previewing = null
            if (failed) radio.tell(unplayable, NoteLevel.ERROR)
        }
        try {
            p.setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
            p.setDataSource(Bytes(clip))
            p.setOnPreparedListener { if (player === p && previewing == name) it.start() }
            p.setOnCompletionListener { over(false) }
            p.setOnErrorListener { _, _, _ -> over(true); true }
            p.prepareAsync()
        } catch (e: Exception) {
            Log.line("a voice's sample did not play: ${e.javaClass.simpleName}")
            over(true)
        }
    }

    /// A clip held in memory, as the player reads a file.
    private class Bytes(private val data: ByteArray) : MediaDataSource() {
        override fun readAt(position: Long, buffer: ByteArray, offset: Int, size: Int): Int {
            if (position >= data.size) return -1
            val n = minOf(size.toLong(), data.size - position).toInt()
            System.arraycopy(data, position.toInt(), buffer, offset, n)
            return n
        }
        override fun getSize(): Long = data.size.toLong()
        override fun close() {}
    }
}

/// Say a sentence in the voice as it is now set, so he hears what he picked. What went wrong, or null, handed back
/// on the main thread.
fun Radio.sampleVoice(done: (String?) -> Unit) {
    VoiceClips.stop()
    work({
        val sample = desk.ownVoiceSample()
        sound.play(sample.rate.toInt(), sample.pcm, true)
    }, done)
}
