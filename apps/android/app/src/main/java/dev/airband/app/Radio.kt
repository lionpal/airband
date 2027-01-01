package dev.airband.app

import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.asImageBitmap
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
    /// His messages, handed to the core off the main thread one at a time, in the order he sent them.
    private val sending = Executors.newSingleThreadExecutor()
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

    /// A device being added, as the core says it stands, or nothing (Joining.kt).
    var join by mutableStateOf<uniffi.airband_radio.JoinView?>(null)
        private set
    /// How many screens show the adding themselves (the scanner, Settings' code to show): none, and it is a page.
    var joinHeld by mutableStateOf(0)

    @Volatile private var front = false

    /// The lines he opened (true) or folded (false) himself, by id: his choice stands over how a line starts.
    val chosenWhole = androidx.compose.runtime.mutableStateMapOf<String, Boolean>()
    /// He reads everything each agent wrote, not the short form, unless he closes one.
    private val prefs = context.getSharedPreferences("airband", Context.MODE_PRIVATE)
    var showWhole by mutableStateOf(prefs.getBoolean("show.whole", false))
    /// His words still on their way to the listening service, as the core counts them: nothing when caught up.
    var behind by mutableStateOf<UInt?>(null)
        private set
    /// How many turns at the microphone he has spoken in with the hint up: after a few he knows it (Hints.swift).
    var micHintDue by mutableStateOf(prefs.getInt("hint.micTurns", 0) < 3)
        private set
    fun spokeWithMicHint() { val n = prefs.getInt("hint.micTurns", 0) + 1; prefs.edit().putInt("hint.micTurns", n).apply(); micHintDue = n < 3 }
    fun keepShowWhole(on: Boolean) { showWhole = on; prefs.edit().putBoolean("show.whole", on).apply() }
    /// What he has attached and not yet sent, in the order he picked it (Attach.kt).
    val tray = androidx.compose.runtime.mutableStateListOf<TrayItem>()
    /// The tray's files that went with a message, until the desk lets go of them.
    private val sentFiles = mutableListOf<TrayItem>()
    private val attachCache = AttachCache(File(context.cacheDir, "attach"))
    fun trayOrSent(key: String): TrayItem? = tray.firstOrNull { it.key == key } ?: sentFiles.firstOrNull { it.key == key }
    fun changeTrayOrSent(key: String, edit: (TrayItem) -> TrayItem) {
        val i = tray.indexOfFirst { it.key == key }
        if (i >= 0) { tray[i] = edit(tray[i]); return }
        val j = sentFiles.indexOfFirst { it.key == key }
        if (j >= 0) sentFiles[j] = edit(sentFiles[j])
    }
    fun trayChange(id: String, edit: (TrayItem) -> TrayItem) { tray.indexOfFirst { it.id == id }.takeIf { it >= 0 }?.let { tray[it] = edit(tray[it]) } }
    /// A computer is paired: the app asks to show notifications from then on (MainActivity).
    @Volatile var paired = false
        private set
    /// Run on the main thread.
    fun post(block: () -> Unit) { main.post(block) }

    init {
        val staleAttach = attachCache.staleOnStartup()
        if (staleAttach.isNotEmpty()) background { staleAttach.forEach { it.deleteRecursively() } }
        val dir = File(context.filesDir, "radio").apply { mkdirs() }
        // the newest catalogue of services and models this phone has kept, before anything is listed from it
        loadCatalog(dir.path)
        desk = Desk.open(dir.path, this)
        // what pushes bring is kept in this folder (Notices.kt), and the feed shows it the moment the app opens
        desk.useShared(Notices.folder(context))
        // a model's download waits for the network while there is none (Models.kt)
        NetworkWatch.start(context, desk)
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
            if (keep.isNotEmpty()) { Push.setUp(this); paired = true }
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
        desk.update().view?.let { view = it; letGoOfSent(it) }
        // an adding that went through: the links it gives are kept as a pairing's are
        val now = desk.joinView()
        if (now != join) join = now
        if (now?.keep == true) main.post { links(desk.joinKeep()) }
        val behindNow = desk.listeningBehind()
        if (behindNow != behind) behind = behindNow
    }

    /// What went with a message is that message's, as the desk says: it leaves the tray at once. Upload files are
    /// deleted once the desk stops holding them (`v.held`), while the `.still.jpg` preview stays until the message
    /// can no longer be taken back.
    private fun letGoOfSent(v: DeskView) {
        if (tray.isEmpty() && sentFiles.isEmpty() && v.uploads.isEmpty() && !attachCache.hasKeptStills()) return
        // one the desk never took stays in the tray, saying why
        val sent = tray.filter { item -> item.id != null && v.uploads.none { it.id == item.id } }
        if (sent.isNotEmpty()) { tray.removeAll(sent); sentFiles += sent }
        // Attachments restored into the tray by the core (for example after Take back).
        val restored = v.uploads.filter { u -> u.state == uniffi.airband_radio.UploadState.READY && tray.none { it.id == u.id } }
        if (restored.isNotEmpty()) {
            var nextNum = (tray.maxOfOrNull { it.number } ?: 0) + 1
            for (u in restored) {
                val look = u.look
                val thumb = look?.still?.let { path -> runCatching { PictureLoader.image(path, 192)?.asImageBitmap() }.getOrNull() }
                tray += TrayItem(
                    key = attachCache.keyFromStill(look?.still) ?: java.util.UUID.randomUUID().toString(),
                    id = u.id,
                    name = u.name.ifEmpty { "File" },
                    bytes = u.total.toLong(),
                    photo = look != null,
                    video = look?.video == true,
                    thumb = thumb,
                    number = nextNum++,
                    made = if (look != null && !look.video) look.still else null,
                    still = look?.still,
                )
            }
        }
        val toDelete = mutableListOf<File>()
        val done = sentFiles.filter { it.id !in v.held }
        if (done.isNotEmpty()) {
            sentFiles -= done.toSet()
            for (item in done) {
                toDelete += attachCache.releaseUploaded(item.key, item.id ?: "", item.still)
            }
        }
        if (attachCache.hasKeptStills()) {
            val snapshot = AttachCache.CleanupSnapshot(
                trayIds = tray.mapNotNull { it.id }.toSet(),
                trayStills = tray.mapNotNull { it.still }.toSet(),
                uploadIds = v.uploads.map { it.id }.toSet(),
                uploadStills = v.uploads.mapNotNull { it.look?.still }.toSet(),
                heldIds = v.held.toSet(),
                sendingStills = v.sending.flatMap { o -> o.pictures.mapNotNull { it.onPhone } }.toSet(),
                visibleMessages = (v.feed + v.behind).mapNotNull { m ->
                    val stills = m.pictures.mapNotNull { it.onPhone }
                    if (stills.isEmpty()) null else AttachCache.VisibleMessage(stills, m.queued, m.sending)
                },
                allAgentsView = v.focus.room == null && v.focus.agent == null,
            )
            toDelete += attachCache.sweep(snapshot)
        }
        if (toDelete.isEmpty()) return
        background { toDelete.forEach { it.deleteRecursively() } }
    }

    /// Picture id to the file the core fetched it into (Media.kt).
    val pictureFiles = androidx.compose.runtime.mutableStateMapOf<String, String>()
    private val fetchingPictures = mutableSetOf<String>()
    /// Fetch a picture, once. The core keeps the file, so after the first time this is immediate and works offline.
    fun loadPicture(m: ChatMessage, p: uniffi.airband_radio.ChatPicture) {
        if (pictureFiles.containsKey(p.id) || !fetchingPictures.add(p.id)) return
        background {
            val path = runCatching { desk.picture(m.id, p.id) }.getOrNull()
            main.post {
                // a failed fetch is tried again the next time it is on screen
                fetchingPictures.remove(p.id)
                if (path != null) pictureFiles[p.id] = path
            }
        }
    }

    /// The app came forward, or went away.
    fun setFront(on: Boolean) {
        if (front == on) return
        front = on
        if (on) {
            refresh()
            background { desk.wake() }
        }
    }

    fun look(room: String? = null, agent: String? = null) { desk.look(room, agent); refresh() }
    fun pick(message: String?) { desk.pick(message); refresh() }

    /// Send what he typed: to the message he picked if he picked one, else to whoever the desk works out from his
    /// words and where he is looking. Handed to the core off the main thread, in order; `done` has, on the main
    /// thread, his words back when nothing could take them yet.
    fun send(text: String, done: (String?) -> Unit = {}) {
        val focus = view?.focus
        val room = focus?.room
        val agent = focus?.agent
        sending.execute {
            val back = try { desk.send(text, null, room, agent) } catch (e: Exception) { Log.line("send ${e.javaClass.simpleName}"); text }
            main.post { refresh(); done(back) }
        }
    }

    /// The big button: open the microphone, or send what he said. What he says answers the message he picked, if
    /// he picked one; otherwise the tower works out who it is for. The core says whether the microphone opens or
    /// closes, and opens the phone's audio itself (`recordStart`). Nothing is sent because he stopped talking.
    fun talk(re: String? = null) {
        val v = view ?: return
        // not while the core says it stays shut: the listening model he chose is getting ready
        if (v.mic == uniffi.airband_radio.MicState.SHUT && !v.micOpens) return
        // `re`: he is looking at something of one agent's (a picture, say) and this is about that
        follow(desk.talk(re, v.focus.room, v.focus.agent))
    }

    /// What the core said of a tap: opened, the speaker stops; closed, the microphone stops here, which ends what he
    /// said and has it heard (the core waits for that, as the iPhone's closeMic).
    private fun follow(tap: uniffi.airband_radio.MicTap) {
        when (tap) {
            uniffi.airband_radio.MicTap.OPENED -> { hearing = ""; sound.stopPlaying() }
            uniffi.airband_radio.MicTap.CLOSED -> sound.recordStop()
            else -> {}
        }
        refresh()
    }

    /// He took back what he was saying: the microphone closes and nothing is sent.
    fun cancelTalk() {
        desk.cancelTalk()
        sound.recordStop()
        hearing = ""
        refresh()
    }

    /// He took the microphone's words to the keyboard: it closes, and what he said comes to the box once made out.
    fun recordToKeyboard() = follow(desk.recordToKeyboard())
    /// What he said is in the box: the core lets go of its recording.
    fun inBox(turn: ULong) = desk.inBox(turn)
    /// The box holds this, for this agent: the core decides the lists above it ("/" and "@").
    fun typing(text: String, agent: String?) { desk.typing(text, agent); refresh() }

    /// Open or close the list of his agents.
    fun showAgents(open: Boolean) { desk.showAgents(open); refresh() }
    /// Set going again everyone who has stopped without finishing: in the team he is looking at, or everywhere.
    fun poke() { desk.poke(view?.focus?.room); refresh() }
    /// Turn reading aloud on or off. Off: the core is told first, so it hands over no more sound, then what plays is cut.
    fun setCalling(on: Boolean) {
        val app = AirbandApp.instance
        val service = android.content.Intent(app, ListeningService::class.java)
        if (on) app.startForegroundService(service)
        else app.startService(service.setAction(ListeningService.STOP))
        desk.setCallMode(on)
        if (!on) sound.stopPlaying()
        refresh()
    }
    /// Let a question go without answering it.
    fun dismiss(m: ChatMessage) = call("It was not let go.") { desk.dismiss(m.id) }
    fun pickSeveral(m: ChatMessage, picks: List<UInt>) = call("It was not sent.") { desk.pickSeveral(m.id, picks) }
    /// His words could not be placed and he has said who they are for, or let them go.
    fun choose(agent: String?) { if (agent != null) desk.choose(agent) else desk.dropAsk(); refresh() }
    fun chooseAll() { desk.chooseAll(); refresh() }
    var returnedWords by mutableStateOf("")
    fun unsend(m: ChatMessage) = work({ desk.unsend(m.id) }) { problem ->
        if (problem != null) tell(problem, NoteLevel.ERROR)
        else if (m.text.isNotBlank()) returnedWords = listOf(returnedWords, m.text).filter { it.isNotBlank() }.joinToString(" ")
    }
    fun sendAgain(o: uniffi.airband_radio.DeskOutgoing) { desk.sendAgain(o.id); refresh() }
    fun discardUnsent(o: uniffi.airband_radio.DeskOutgoing): String? {
        val toDelete = attachCache.discardStills(o.pictures.mapNotNull { it.onPhone })
        if (toDelete.isNotEmpty()) background { toDelete.forEach { it.deleteRecursively() } }
        return desk.discardUnsent(o.id).also { refresh() }
    }
    /// Fetch what the agent actually wrote; the core keeps it (`view.whole`).
    fun loadFull(m: ChatMessage) {
        if (!m.long && m.marks.none { it is uniffi.airband_radio.LineMark.Unjudged }) return
        desk.openWhole(m.id)
        refresh()
    }
    /// The words of a message whole, once fetched; as it came until then.
    fun whole(m: ChatMessage): String = (view?.whole?.get(m.id) as? uniffi.airband_radio.DeskWhole.Here)?.text ?: m.text
    /// An agent, by its id, with the team it is in.
    fun member(id: String): Pair<uniffi.airband_radio.DeskMember, uniffi.airband_radio.DeskRoom>? {
        view?.rooms?.forEach { room -> room.members.firstOrNull { it.id == id }?.let { return it to room } }
        return null
    }
    fun hasAgent(id: String): Boolean = member(id) != null || view?.workers?.any { it.id == id } == true

    fun discardTake(id: String) { desk.discardTake(id); refresh() }
    fun takeAgain(id: String) { desk.takeAgain(id); refresh() }
    /// A question's keyboard button was tapped: the screen opens the text box for it.
    var typeNow by mutableStateOf(false)
    /// The box he types in is open in place of the buttons (App.kt's Bar); kept here so the chat's pill knows.
    var typingOpen by mutableStateOf(false)

    /// The New agent card, while it is open, with the team it was opened from (NewAgent.kt).
    var newAgentAsk by mutableStateOf<NewAgentAsk?>(null)
    /// Open the New agent card, filled from `room` (a team's room id) when he is in one.
    fun askNewAgent(room: String?) { newAgentAsk = NewAgentAsk(room) }
    /// A team's Org & comms sheet, while it is open.
    var orgAsk by mutableStateOf<uniffi.airband_radio.DeskRoom?>(null)
    /// A named agent's Edit agent dialog, while it is open (by defined agent name).
    var editAgentAsk by mutableStateOf<String?>(null)
    /// His accounts, as every computer last said them, and a switch under way (Accounts.kt).
    val accounts by lazy { AccountsModel(this) }
    /// The accounts of one computer, opened over the chat from a line whose failure is the account's, by its station.
    var accountsAsked by mutableStateOf<String?>(null)
    fun showAccounts(station: String) { accountsAsked = station }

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

    /// A core call off the main thread, then what went wrong, or null, handed back on it.
    fun work(block: () -> Unit, done: (String?) -> Unit) {
        work.execute {
            val wrong = try { block(); null } catch (e: RadioException) { errorWords(e) } catch (e: Exception) { Log.line("work ${e.javaClass.simpleName}"); "That did not work. Try again." }
            main.post { refresh(); done(wrong) }
        }
    }

    private fun background(block: () -> Unit) = work.execute { runCatching(block).onFailure { Log.line("in the background: $it") } }

    fun tell(text: String, level: NoteLevel) {
        val shown = text to level
        notice = shown
        main.postDelayed({ if (notice === shown) notice = null }, 6000)
    }

    /// The notice that the microphone is not allowed: a tap on it opens the phone's settings for airband.
    var micNotice: Pair<String, NoteLevel>? = null
        private set
    fun tellMicMissing() {
        tell("airband needs the microphone to hear you. Tap to turn it on in Settings.", NoteLevel.WARNING)
        micNotice = notice
    }

    /// What the voice is saying now, and when each word is said (the captions, Feed.kt); nothing when it is quiet.
    var caption by mutableStateOf<Caption?>(null)
        private set
    /// The live panel is up (Live.kt): the core keeps its lines only while it is.
    var liveOpen by mutableStateOf(false)
        private set
    fun showLive(open: Boolean) { desk.showLive(open); liveOpen = open; refresh() }
    /// Done with the message opened from a notification.
    fun closeOpening() { desk.closeOpening(); refresh() }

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
            if (status !is RadioStatus.Speaking) caption = null
            if (status !is RadioStatus.Listening && status !is RadioStatus.Sending) hearing = ""
        }
    }
    override fun note(text: String, level: NoteLevel) {
        val detail = sound.microphoneFailure.takeIf { text.startsWith("The microphone could not start") }
        main.post { tell(if (detail == null) text else "$text $detail.", level) }
    }
    override fun hearing(text: String) { main.post { hearing = text } }
    override fun words(text: String, starts: List<UInt>, atMs: List<UInt>) {
        if (text.isNotEmpty()) sound.clipBegins()
        main.post { caption = if (text.isEmpty()) caption?.let { Caption(it.text, it.starts + starts, it.atMs + atMs) } else Caption(text, starts, atMs) }
    }
    override fun watching(): Boolean = front

    override fun play(rate: UInt, pcm: ByteArray, last: Boolean): String? {
        if (Dev.on) Dev.spoken(rate, pcm, last)
        sound.play(rate.toInt(), pcm, last)
        return null
    }
    override fun recordStart(rate: UInt): Boolean {
        if (Dev.on) Dev.started()
        return sound.recordStart(rate.toInt())
    }
    override fun recordRead(): ByteArray = if (Dev.on) Dev.heard() ?: sound.recordRead() else sound.recordRead()
    override fun recordStop() = sound.recordStop()
    /// The core runs this phone's models itself (Models.kt): `device` names no engines, so this is never asked.
    override fun runModel(engine: String, folder: String, job: ChoiceJob, input: ByteArray): ByteArray? = null

    /// What the voice is saying, as the core gave it: the words, where each starts, and when each is said.
    class Caption(val text: String, val starts: List<UInt>, val atMs: List<UInt>)
    /// The part of the caption in view now, split at the end of the word being said: the core's.
    fun captionShown(c: Caption): uniffi.airband_radio.DeskCaption =
        uniffi.airband_radio.captionShown(c.text, c.starts, c.atMs, (sound.clipMs() ?: 0L).coerceIn(0L, UInt.MAX_VALUE.toLong()).toUInt())

    companion object {
        @Volatile private var shared: Radio? = null
        /// The radio if it is open: a push that comes while the app is running tells it.
        fun peek(): Radio? = shared
        /// Opened once, on the main thread, before the first screen.
        fun get(): Radio = shared ?: synchronized(this) { shared ?: Radio(AirbandApp.instance).also { shared = it } }
    }
}
