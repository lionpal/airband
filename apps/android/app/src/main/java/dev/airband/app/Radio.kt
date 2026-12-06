package dev.airband.app

import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.File
import java.util.concurrent.Executors
import uniffi.airband_radio.ChatMessage
import uniffi.airband_radio.ChoiceJob
import uniffi.airband_radio.Desk
import uniffi.airband_radio.DeskHost
import uniffi.airband_radio.DeskView
import uniffi.airband_radio.DeviceKind
import uniffi.airband_radio.HostDevice
import uniffi.airband_radio.KeptLinks
import uniffi.airband_radio.LinksFound
import uniffi.airband_radio.LinksNow
import uniffi.airband_radio.NoteLevel
import uniffi.airband_radio.RadioException
import uniffi.airband_radio.RadioStatus
import uniffi.airband_radio.Tapped
import uniffi.airband_radio.Vault
import uniffi.airband_radio.errorWords
import uniffi.airband_radio.keepPairingLinks
import uniffi.airband_radio.loadCatalog
import uniffi.airband_radio.pairingLinks

/// Glue between the Rust core and the screens, as RadioModel.swift is on the iPhone and Radio.cs on Windows. The
/// core's desk holds every paired computer as one and decides everything about the chat: what is waiting, what is
/// done, where a message goes. This holds what the screens draw from (the desk's view, as Compose state), answers
/// the core's host calls (on its own threads), and keeps nothing of its own but whether the app is in front of him.
class Radio private constructor(context: Context) : DeskHost {
    private val main = Handler(Looper.getMainLooper())
    /// Calls into the core that may wait on his computer: off the main thread, a few at a time.
    private val work = Executors.newFixedThreadPool(3)
    private val vault = KeystoreVault(context)
    val sound = Sound()
    val desk: Desk

    /// What the screens show, as the desk last gave it. Nothing until the first refresh.
    var view by mutableStateOf<DeskView?>(null)
        private set
    var status by mutableStateOf<RadioStatus>(RadioStatus.Idle)
        private set
    /// What he has said so far, while he is still speaking.
    var hearing by mutableStateOf("")
        private set
    /// Something he must be told, and how to take it; it goes by itself after a few seconds.
    var notice by mutableStateOf<Pair<String, NoteLevel>?>(null)

    @Volatile private var front = true

    init {
        val dir = File(context.filesDir, "radio").apply { mkdirs() }
        // the newest catalogue of services and models this phone has kept, before anything is listed from it
        loadCatalog(dir.path)
        desk = Desk.open(dir.path, this)
        links(desk.linksRead(kept(pairingLinks(vault))))
    }

    private fun kept(found: LinksFound): KeptLinks = when (found) {
        is LinksFound.Found -> KeptLinks.Found(found.links)
        is LinksFound.Nothing -> KeptLinks.Nothing
        else -> KeptLinks.Unread
    }

    /// Do what the core said after a change to the pairings: keep the links it gives, and tell him what it says.
    /// What he was told, or nothing.
    private fun links(now: LinksNow): String? {
        var wrong = now.told
        now.keep?.let { keep ->
            if (!keepPairingLinks(vault, keep)) wrong = now.notKept
            // paired: this is when the phone's push address is worth asking for and handing to the computers
            if (keep.isNotEmpty()) Push.setUp(this)
        }
        wrong?.let { tell(it, NoteLevel.ERROR) }
        refresh()
        return wrong
    }

    /// The link `airband pair` prints, opened or pasted. What was wrong, in words for him, or nothing.
    fun pair(link: String): String? = links(desk.pair(link.trim()))
    fun forget(computer: String) { links(desk.forget(computer)) }
    fun tryDemo() { desk.openDemo(); refresh() }
    fun leaveDemo() { desk.leaveDemo(); refresh() }

    /// Where this phone can be woken, as the push service gave it: every paired computer is told.
    fun pushAddress(service: uniffi.airband_core.PushService, token: String) = background { desk.setPush(service, token) }

    /// Ask the desk what changed, and draw it. On the main thread.
    fun refresh() {
        // what the screen shows is in front of him: read, before it is drawn
        if (front) desk.shown()
        desk.update().view?.let { view = it }
    }

    /// The app came forward, or went away.
    fun setFront(on: Boolean) {
        if (front == on) return
        front = on
        if (on) {
            refresh()
            background { desk.wake() }
        } else {
            // from the phone's own speaker the reading stops when he puts the phone away; through headphones or a
            // car it goes on (the core decides, from where the sound goes)
            if (desk.putAway(Audio.handsFree(AirbandApp.instance))) { sound.stopPlaying(); refresh() }
        }
    }

    fun look(room: String? = null, agent: String? = null) { desk.look(room, agent); refresh() }
    fun pick(message: String?) { desk.pick(message); refresh() }

    /// Send what he typed: to the message he picked if he picked one, else to whoever the desk works out from his
    /// words and where he is looking. His words back when nothing could take them yet.
    fun send(text: String): String? {
        val focus = view?.focus
        val back = desk.send(text, null, focus?.room, focus?.agent)
        refresh()
        return back
    }

    /// The big button: open the microphone, or send what he said. What he says answers the message he picked, if
    /// he picked one; otherwise the tower works out who it is for. The core says whether the microphone opens or
    /// closes, and opens the phone's audio itself (`recordStart`). Nothing is sent because he stopped talking.
    fun talk() {
        val v = view ?: return
        // not while the core says it stays shut: the listening model he chose is getting ready
        if (v.mic == uniffi.airband_radio.MicState.SHUT && !v.micOpens) return
        val tap = desk.talk(null, v.focus.room, v.focus.agent)
        if (tap == uniffi.airband_radio.MicTap.OPENED) { hearing = ""; sound.stopPlaying() }
        refresh()
    }

    /// He took back what he was saying: the microphone closes and nothing is sent.
    fun cancelTalk() {
        desk.cancelTalk()
        hearing = ""
        refresh()
    }

    fun tap(m: ChatMessage, tapped: Tapped) = call("It was not sent.") { desk.tap(m.id, tapped) }
    fun openWhole(m: ChatMessage) { desk.openWhole(m.id); refresh() }
    fun reconnect() = background { desk.reconnect() }

    /// One of the core's calls that may wait on his computer: off the main thread, and what went wrong told in the
    /// core's words.
    fun call(fallback: String, block: () -> Unit) {
        work.execute {
            val wrong = try { block(); null } catch (e: RadioException) { errorWords(e) } catch (e: Exception) { Log.line("$fallback ${e.javaClass.simpleName}"); fallback }
            main.post {
                wrong?.let { tell(it, NoteLevel.ERROR) }
                refresh()
            }
        }
    }

    private fun background(block: () -> Unit) = work.execute { runCatching(block).onFailure { Log.line("in the background: $it") } }

    fun tell(text: String, level: NoteLevel) {
        val shown = text to level
        notice = shown
        main.postDelayed({ if (notice === shown) notice = null }, 6000)
    }

    // DeskHost: called by the core, on its own threads

    override fun vault(): Vault = vault

    override fun device(): HostDevice = HostDevice(
        engines = emptyList(),
        os = "android",
        osVersion = Build.VERSION.SDK_INT.toUInt(),
        arch = "",
        osBuild = Build.DISPLAY ?: "",
        teamColours = uniffi.airband_radio.colours().teams.size.toUByte(),
        kind = DeviceKind.PHONE,
    )

    override fun changed() { main.post { refresh() } }
    override fun status(status: RadioStatus) {
        main.post {
            this.status = status
            if (status !is RadioStatus.Listening && status !is RadioStatus.Sending) hearing = ""
        }
    }
    override fun note(text: String, level: NoteLevel) { main.post { tell(text, level) } }
    override fun hearing(text: String) { main.post { hearing = text } }
    override fun words(text: String, starts: List<UInt>, atMs: List<UInt>) {}
    override fun watching(): Boolean = front

    override fun play(rate: UInt, pcm: ByteArray, last: Boolean) = sound.play(rate.toInt(), pcm, last)
    override fun recordStart(rate: UInt): Boolean = sound.recordStart(rate.toInt())
    override fun recordRead(): ByteArray = sound.recordRead()
    override fun recordStop() = sound.recordStop()
    override fun runModel(engine: String, folder: String, job: ChoiceJob, input: ByteArray): ByteArray? = null

    companion object {
        @Volatile private var shared: Radio? = null
        /// Opened once, on the main thread, before the first screen.
        fun get(): Radio = shared ?: synchronized(this) { shared ?: Radio(AirbandApp.instance).also { shared = it } }
    }
}
