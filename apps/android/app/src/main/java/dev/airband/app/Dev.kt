package dev.airband.app

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import java.io.File

/// Development builds only: what the voice says is kept, and a recording put on the phone stands in for the
/// microphone, so listening is tried end to end where there is no one to talk (an emulator).
///   adb shell run-as dev.airband.app cat cache/spoken.pcm > spoken.pcm      what it last said
///   adb push hear.pcm /data/local/tmp/ && adb shell run-as dev.airband.app cp /data/local/tmp/hear.pcm files/
/// hear.pcm is 16-bit little-endian mono PCM at 16 kHz; it is heard once, then taken away.
object Dev {
    val on = BuildConfig.DEBUG
    /// `adb shell am start -n dev.airband.app/.MainActivity --ez devProse true`: a message with one of everything
    /// in it, for a screenshot (the iPhone's `-airband.devProse YES`).
    /// `--ez devMicHint true`: the hint over the microphone as if it were open, for a screenshot (the iPhone's
    /// `-airband.devMicHint YES`).
    var micHint by androidx.compose.runtime.mutableStateOf(false)
    var proseSample by androidx.compose.runtime.mutableStateOf(false)
    const val PROSE = """## Duplicate charges

The bug is fixed in `payments/webhook.ts`. **14 customers** were charged twice, and *none* ~~three~~ twice over.

### What I did

- Found the retry that ran without checking the charge id
- Added the check, with two tests
  - one for a retry inside a minute
  - one for a retry a day later
    - and the clock set back
- [x] All 63 payment tests pass
- [ ] Refunds not sent yet

### Next, in order

9. Refund the second charge
10. Email each customer

| Day | Customers | Amount | Where it came from |
|:--|--:|--:|:--|
| 12 Nov | 9 | ${'$'}801.00 | `webhook` retried by the processor |
| 13 Nov | 5 | ${'$'}445.00 | the same, after the first deploy |

> Refunds over ${'$'}500 in a day need a second approver.

```sh
npm test -- payments --reporter=dot --run-in-band --coverage --watch=false
63 passed
```

---

Send the refunds now, or show you the list first? [See the run](https://example.com/run/1)
"""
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
