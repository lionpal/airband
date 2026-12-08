package dev.airband.app

import android.annotation.SuppressLint
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

/// The phone's speaker and microphone, for the core: 16-bit little-endian mono PCM both ways. The core calls
/// these on its own threads, one computer at a time; `play` and `recordRead` may block.
class Sound {
    private val lock = Object()
    private var track: AudioTrack? = null
    private var trackRate = 0
    /// Frames written to the track since it was made: how far it must get before everything queued is heard.
    private var written = 0L
    /// The frame on the track where the clip being said began: how far into it the sound is, for the captions.
    private var clipStart = 0L

    /// Queue `pcm` after what is playing. With `last`, wait until all of it has been heard.
    fun play(rate: Int, pcm: ByteArray, last: Boolean) {
        val t = synchronized(lock) {
            if (track == null || trackRate != rate) {
                track?.release()
                val min = AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT)
                track = AudioTrack.Builder()
                    .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                    .setAudioFormat(AudioFormat.Builder().setSampleRate(rate).setEncoding(AudioFormat.ENCODING_PCM_16BIT).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                    .setBufferSizeInBytes(maxOf(min, rate)) // half a second
                    .setTransferMode(AudioTrack.MODE_STREAM)
                    .build()
                trackRate = rate
                written = 0
                clipStart = 0
                track!!.play()
            }
            track!!
        }
        if (pcm.isNotEmpty()) {
            t.write(pcm, 0, pcm.size)
            synchronized(lock) { written += pcm.size / 2 }
        }
        if (!last) return
        // heard to the end: the track's head reaches the last frame written, or it was let go meanwhile
        val end = synchronized(lock) { written }
        while (synchronized(lock) { track === t } && t.playbackHeadPosition.toLong() and 0xffffffffL < end) Thread.sleep(20)
    }

    /// A clip is about to start (the core gives its words before its sound): it begins after what is queued now.
    fun clipBegins() = synchronized(lock) { clipStart = if (track == null) 0 else written }

    /// How far into the clip the speaker has got, in milliseconds, by the track's own clock. Nothing when nothing
    /// plays.
    fun clipMs(): Long? = synchronized(lock) {
        val t = track ?: return null
        val head = t.playbackHeadPosition.toLong() and 0xffffffffL
        maxOf(0L, head - clipStart) * 1000 / maxOf(1, trackRate)
    }

    /// Stop what is playing now and let go of the speaker.
    fun stopPlaying() = synchronized(lock) {
        track?.let { it.pause(); it.flush(); it.release() }
        track = null
    }

    private var record: AudioRecord? = null
    private var reader: Thread? = null
    private val heard = LinkedBlockingQueue<ByteArray>()
    @Volatile private var recording = false

    /// Start the microphone at `rate`. False when it cannot be opened (no permission, or another app has it).
    @SuppressLint("MissingPermission") // asked for before the core is told it may talk (MainActivity)
    fun recordStart(rate: Int): Boolean = synchronized(lock) {
        recordStopLocked()
        val min = AudioRecord.getMinBufferSize(rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        if (min <= 0) return false
        val r = try {
            AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, maxOf(min, rate))
        } catch (e: Exception) {
            Log.line("the microphone could not be opened: ${e.javaClass.simpleName}")
            return false
        }
        if (r.state != AudioRecord.STATE_INITIALIZED) { r.release(); return false }
        heard.clear()
        r.startRecording()
        record = r
        recording = true
        // a tenth of a second at a time
        val piece = rate / 10 * 2
        reader = Thread {
            val buf = ByteArray(piece)
            while (recording) {
                val n = r.read(buf, 0, buf.size)
                if (n > 0) heard.put(buf.copyOf(n)) else if (n < 0) break
            }
            heard.put(ByteArray(0))
        }.apply { name = "airband-mic"; start() }
        true
    }

    /// The next captured audio: blocks until there is some; empty once the microphone has been stopped.
    fun recordRead(): ByteArray {
        while (true) {
            heard.poll(200, TimeUnit.MILLISECONDS)?.let { return it }
            if (!recording && heard.isEmpty()) return ByteArray(0)
        }
    }

    fun recordStop() = synchronized(lock) { recordStopLocked() }

    private fun recordStopLocked() {
        recording = false
        reader?.join(500)
        reader = null
        record?.let { runCatching { it.stop() }; it.release() }
        record = null
    }
}
