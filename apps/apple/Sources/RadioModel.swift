// Glue between the Rust core and the screen. The core's desk holds every paired computer as one and decides
// everything about the chat: what is waiting, what is done, where a message goes, who has the floor on a call.
// This file holds what the screens are drawn from (the desk's view and the phone's own state beside it) and
// keeps the pairing links in the Keychain. What he chooses is in +Choices, what he does with his agents in
// +Agents, the core's host calls (speaker, microphone, keys) in +Host, calling the core in +Calls, his computers
// in +Computers, the banners in +Banners, and what he attaches in AttachPrepare.
import AVFoundation
import Foundation
import ActivityKit
import SwiftUI
import UIKit

/// On the main thread: everything the screens draw from changes there. What the core calls from its own threads
/// (`RadioModel+Host.swift`) is marked `nonisolated` and reaches the screens' state through the main queue.
@MainActor final class RadioModel: ObservableObject, DeskHost {
    static let shared = RadioModel()

    /// What the screen shows, as the desk last gave it, for the room or agent he is looking at.
    @Published var view = DeskView(mic: .shut, calling: false, banners: [], latest: nil, paired: false, demo: false, online: false, connecting: false, near: false, away: [], feed: [], rooms: [], unread: 0, severalComputers: false, unreadElsewhere: 0, poked: [], quick: [], sending: [], takes: [], stations: [], colours: [:], mainComputer: nil, chooseMain: false, uploads: [], asking: nil, intents: [], commands: nil, mentions: nil, focus: DeskFocus(room: nil, agent: nil), opening: nil, stoppable: [], working: [], afterFiles: nil, newAgent: NewAgentDefaults(computer: nil, tool: nil), tools: [], cannotReach: "", noWayIn: nil)
    /// A project: show just its agents, and keep what he says among them. The desk keeps it ([`look`]).
    var room: String? { view.focus.room }
    /// An agent, by id: show just that agent.
    var only: String? { view.focus.agent }
    /// What the agent he is looking at is called now.
    var onlyName: String? { only.flatMap { member($0)?.agent.callsign } }
    @Published var full: [String: String] = [:] // message id → exactly what the agent wrote
    /// He reads everything each agent wrote, not the short form, unless he closes one.
    @Published var showWhole = UserDefaults.standard.bool(forKey: "airband.show.whole") { didSet { UserDefaults.standard.set(showWhole, forKey: "airband.show.whole") } }
    @Published var pictureFiles: [String: String] = [:] // picture id → the file it was fetched into
    @Published var replyingTo: ChatMessage?
    /// Something he must be told. It goes by itself after a few seconds; a tap takes it away sooner.
    @Published var problem: String? {
        didSet {
            guard let shown = problem else { return }
            DispatchQueue.main.asyncAfter(deadline: .now() + 6) { [weak self] in if self?.problem == shown { self?.problem = nil } }
        }
    }
    // call mode
    /// He is on a call, as the core says: what arrives is read aloud.
    var calling: Bool { view.calling }
    @Published var status: RadioStatus = .idle
    @Published var hearing = "" // what he has said so far, while he is still speaking
    /// What the voice is saying now, when the voice service says when each word is spoken: the text, where each
    /// word starts in it, when each is said (seconds into the clip), and when the clip began to sound.
    @Published var caption: Caption?
    /// A question's keyboard button was tapped: the screen opens the text box for it.
    @Published var typeNow = false
    /// He opened the microphone and has not sent or taken back what he said, as the core says.
    var micOpen: Bool { view.mic == .open }
    /// The microphone is open, as the core says: his own tap opened it, or on a call it opened by itself for his
    /// reply. A tap sends what he said.
    var listening: Bool { view.mic == .open || view.mic == .reply }
    @Published var reading: String? // the message being read aloud from its full text, by id
    @Published var tray: [TrayItem] = [] // photos and videos he has attached and not yet sent
    @Published var accounts: [StationAccounts] = [] // each computer's accounts, as last read
    @Published var accountsLoading = false
    /// The account being switched to: on which computer, and which account.
    struct Switching: Equatable { let station: String; let account: String }
    @Published var switching: Switching?
    @Published var accountsProblem: String?

    let voice = Voice()
    /// Opened once, in `init`, before anything else can ask for it; the core's own object, safe on any thread.
    nonisolated(unsafe) private(set) var desk: Desk!
    private var links: [String] = []
    /// Whether the kept pairing links have been read. Until they are, nothing is written over them.
    private var linksRead = false
    var fetching: Set<String> = []
    /// Fetching full text and pictures: a few at a time on shared threads, not a thread each.
    let fetch = DispatchQueue(label: "dev.airband.fetch", qos: .userInitiated, attributes: .concurrent)
    /// Whether the app is in front of him, readable from any thread.
    let frontLock = NSLock()
    nonisolated(unsafe) var front = true

    var paired: Bool { view.paired }
    var online: Bool { view.online }
    var connecting: Bool { view.connecting }

    init() {
        Timings.mark("init")
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("radio")
        voiceDir = dir.path
        engines = [NeuralEngineListening.name: { [ownListening] folder, job, input in job == .ears ? ownListening.hear(folder: folder, pcm: input) : nil }]
        // the newest catalogue of services and models this phone has kept, before anything is listed from it
        loadCatalog(dir: dir.path)
        Self.protectTakes(dataDir: dir.path)
        desk = Desk.open(dataDir: dir.path, host: self)
        Timings.mark("desk-open")
        #if DEBUG
        // development only: `-airband.devTools '("<a tool id>")'` opens as someone who uses those coding tools, for a screenshot
        if let tools = Dev.list("devTools") { desk.setTools(tools: tools) }
        #endif
        var links: [String]? = readLinks()
        #if DEBUG
        // development only: `xcrun simctl launch <sim> dev.airband.app -airband.devLink <pairing link>` pairs without the
        // system's "Open in airband?" prompt, which a script cannot tap
        if let dev = Dev.text("devLink"), isPairingLink(link: dev.split(separator: " ").first.map(String.init) ?? "") {
            links = dev.split(separator: " ").map(String.init) // several links, separated by spaces
        }
        #endif
        #if DEBUG
        // development only: `-airband.devDemo YES` opens the demo, as its button would, for a screenshot (the car's)
        if Dev.flag("devDemo") && links?.isEmpty != false { DispatchQueue.main.async { self.tryDemo() } }
        #endif
        #if DEBUG
        // development only: `-airband.devMic YES` opens the microphone a few seconds after launch, as a tap on
        // the big button would, for a run nobody is there to tap
        // the models he chose are fetched first, the microphone is open for eight seconds, and what it heard is sent
        if Dev.flag("devMic") {
            DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [weak self] in
                self?.finishChoices { problem in
                    NSLog("airband dev: models fetched: \(problem ?? "ok")")
                    Task { await self?.talk() }
                    DispatchQueue.main.asyncAfter(deadline: .now() + 8) { Task { NSLog("airband dev: closing the microphone"); await self?.talk() } }
                }
            }
        }
        #endif
        let center = NotificationCenter.default
        // coming forward: what the notifications brought meanwhile is shown, and a request left open when the
        // app went away is dead by now, so the computers are asked again, at once, before the app is even active
        center.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { [weak self] _ in
            Timings.mark("foreground")
            self?.setFront(true)
            self?.showArrived()
            // before the screen is drawn: whatever the computers have answered by now is on it from the first frame
            self?.refresh()
            DispatchQueue.global(qos: .userInitiated).async { self?.desk.wake() }
        }
        center.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            Timings.mark("active")
            self?.setFront(true)
            // also when it was only covered (Control Center, a call): the desk leaves a computer that answered lately
            DispatchQueue.global(qos: .userInitiated).async { self?.desk.wake() }
        }
        center.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in self?.wentAway() }
        center.addObserver(forName: UIApplication.willResignActiveNotification, object: nil, queue: .main) { [weak self] _ in self?.setFront(false) }
        // links that could not be read before the phone was first unlocked are read once it is
        center.addObserver(forName: UIApplication.protectedDataDidBecomeAvailableNotification, object: nil, queue: .main) { [weak self] _ in
            guard let self, !self.linksRead, let links = self.readLinks() else { return }
            self.connect(links)
        }
        if let links { connect(links) }
        showArrived()
        Timings.mark("linked")
        // a model's files come with the system's own transfers, which go on while the app is in the background:
        // set up once the computers are being asked, as nothing on the first screen waits on it
        ModelTransfers.shared.model = self
        ModelTransfers.shared.open()
        desk.useTransfers(transfers: ModelTransfers.shared)
        Timings.mark("transfers")
    }

    /// What the notifications that arrived while the app was away said, as the extension kept it: in the chat at
    /// once, in their words, until each computer's chat has the message.
    private func showArrived() {
        guard let folder = Together.folder else { return }
        desk.arrived(arrived: folder.arrived())
    }

    /// The kept pairing links, or nil when the Keychain could not be read: then nothing is connected and nothing
    /// is written, and he is told.
    private func readLinks() -> [String]? {
        switch Keychain.links() {
        case .found(let links): linksRead = true; return links
        case .none: linksRead = true; return []
        case .failed: problem = RadioModel.linksUnread; return nil
        }
    }
    nonisolated static let linksUnread = "Can\u{2019}t read your pairings yet. Unlock your phone."
    nonisolated static let notALink = "That is not a pairing link. Run airband pair on your computer."
    nonisolated static let keysUnread = "Can\u{2019}t read your keys yet. Unlock your phone and try again."
    nonisolated static let keyNotKept = "Couldn\u{2019}t keep your key on this phone. Try again."

    /// The app was put away. Reading messages aloud goes on only where that is wanted with the screen off:
    /// through headphones or a car. From the phone's own speaker it stops.
    private func wentAway() {
        Preparing.whileAway()
        // where the sound goes now is the system's to say; whether the call goes on is the core's
        let onPhone: [AVAudioSession.Port] = [.builtInSpeaker, .builtInReceiver]
        let handsFree = AVAudioSession.sharedInstance().currentRoute.outputs.contains(where: { !onPhone.contains($0.portType) })
        if desk.putAway(handsFree: handsFree) {
            voice.goOffDuty()
            refresh()
        }
    }

    private func setFront(_ on: Bool) {
        frontLock.lock()
        front = on
        frontLock.unlock()
    }

    /// The link `airband pair` prints: opened from Messages or Mail, or pasted. Each computer has its own; pairing
    /// another adds it.
    /// What was wrong with this link, in words for him, or nothing when it was taken.
    @discardableResult
    func pair(with link: String) -> String? {
        let link = link.trimmed
        let wrong: String?
        if !isPairingLink(link: link) {
            wrong = RadioModel.notALink
        } else if !linksRead {
            wrong = RadioModel.linksUnread
        } else {
            wrong = links.contains(link) ? nil : connect(links + [link])
        }
        if let wrong { problem = wrong }
        return wrong
    }

    func forgetAll() {
        guard linksRead else { problem = RadioModel.linksUnread; return }
        connect([])
    }

    /// Try the app with the pretend computer the core has.
    func tryDemo() {
        desk.openDemo()
        refresh()
    }
    func leaveDemo() {
        desk.leaveDemo()
        refresh()
    }

    /// Where this phone can be woken, as Apple gave it: every paired computer is told.
    func pushAddress(_ token: String) { desk.setPush(provider: .apns, token: token) }

    /// An answer given on a notification. Blocks until the computer has it, or says why it does not.
    nonisolated func answerNow(station: String, message: String, text: String, tapped: Tapped?) -> AnswerOutcome { desk.answerNow(station: station, messageId: message, text: text, tapped: tapped) }

    /// Look at everyone, at one team, or at one agent. Whatever he was answering is let go: it may no longer be
    /// in view. The desk keeps what he is looking at, and lets go of a team that has gone.
    func look(room: String? = nil, agent: String? = nil) {
        replyingTo = nil
        desk.look(room: room, agent: agent)
        refresh()
    }
    /// A team he has just made: the desk already shows it, empty, until its first agent comes.
    func openMade() {
        replyingTo = nil
        refresh()
    }

    /// He tapped a notification: its message is shown on its agent and marked, in the notification's words
    /// (`from`, `words`) until the chat has been followed up to it (`view.opening` says where it stands).
    func openMessage(station: String, message: String, rev: UInt64, room: String, agent: String, from: String, words: String) {
        replyingTo = nil
        desk.openMessage(station: station, message: message, rev: rev, room: room, agent: agent, from: from, words: words)
        refresh()
    }
    /// Done with the message opened from a notification.
    func closeOpening() {
        desk.closeOpening()
        refresh()
    }

    /// A team on his screen, by its room id.
    func room(_ id: String?) -> DeskRoom? { id.flatMap { id in view.rooms.first { $0.id == id } } }

    /// Every agent on the radio, in the order the teams are shown.
    var agents: [DeskMember] { view.rooms.flatMap(\.members) }
    /// An agent, by its id, with the team it is in: the one way the screens find which team an agent is in.
    func member(_ id: String) -> (agent: DeskMember, team: DeskRoom)? {
        for room in view.rooms {
            if let member = room.members.first(where: { $0.id == id }) { return (member, room) }
        }
        return nil
    }
    /// An agent's badge and its team's colour, by the agent's id.
    func badge(of agent: String) -> (String, UInt8?)? {
        member(agent).map { ($0.agent.badge, $0.team.colour) }
    }
    /// His computers, each with what it is called to him.
    var computers: [DeskComputer] { view.stations }
    /// What a computer is called to him, by its id.
    func computerName(_ id: String) -> String { view.stations.first { $0.id == id }?.name ?? "" }
    /// Who a message is from, and on which computer when he has several.
    func fromAndComputer(_ m: ChatMessage) -> String { [m.from, m.computer].filter { !$0.isEmpty }.joined(separator: " · ") }
    /// What he is told when a computer cannot be reached: which, when more than one could be meant.
    var cannotReach: String { view.cannotReach }
    /// A state as it is read out for someone who cannot see its dot.
    nonisolated static func spoken(state: AgentState) -> String { spokenState(state: state) }

    /// A message's words whole, once they have been fetched; as it came until then.
    func whole(_ m: ChatMessage) -> String { full[m.id] ?? m.text }

    /// Pair exactly these links. What went wrong, in words for him, or nothing.
    @discardableResult
    private func connect(_ wanted: [String]) -> String? {
        let paired = desk.setLinks(links: wanted)
        links = paired.links
        var wrong: String? = paired.unread
        if linksRead && !Keychain.keepLinks(links) { wrong = "Couldn\u{2019}t save your pairings on this phone." }
        if let wrong { problem = wrong }
        refresh()
        // paired: this is when notifications are worth asking for, and when a new computer needs the phone's address
        if !links.isEmpty { DispatchQueue.main.async { Push.shared.setUp() } }
        return wrong
    }

    func refresh() {
        // what the screen shows is in front of him: read, before it is drawn
        desk.shown()
        // the core says which parts changed: only those are drawn again, and the chat is not laid out for nothing
        let change = desk.update()
        if let now = change.view {
            if Timings.on, let newest = now.feed.last?.id, newest != view.feed.last?.id { Timings.mark("newest \(newest)") }
            // a team given its colour just now: the notification extension shows it the same
            if now.colours != view.colours { Together.keepTeamColours(now.colours) }
            view = now
        }
        letGoOfSent()
        // opened long ago: fetched again if he looks again. What is in the chat now stays, so a long message
        // on screen never falls back to its opening
        if full.count > (showWhole ? 400 : 60) {
            let shown = Set(view.feed.map(\.id))
            full = full.filter { shown.contains($0.key) }
        }
        if let now = change.choices { choices = Dictionary(uniqueKeysWithValues: now.map { ($0.job, $0.choices) }) }
        refreshReadying()
        syncBanners()
        if let facts = change.tile { keepTile(facts) }
    }

    /// Ask the core again how far the listening model has got. Cheap; asked a few times a second while it is
    /// getting ready.
    func refreshReadying() {
        #if DEBUG
        // development only: `-airband.devReadying download|compiling|talking` shows the microphone at that step
        // (talking: opened at it), for a screenshot
        if let dev = Dev.text("devReadying") {
            micReadying = readyingShown(step: dev == "download" ? .downloading(got: 141_000_000, of: 345_000_000) : .preparing(done: 1, of: 3))
            if dev == "talking" { view.mic = .open }
            return
        }
        #endif
        let now = desk.micReadying()
        if now != micReadying { micReadying = now }
    }

    /// Open the microphone for him to talk, unless it is open already; with a question, about that question.
    func openMic(about question: ChatMessage? = nil) {
        Task { @MainActor in if self.view.mic == .shut { await self.talk(about: question) } }
    }

    /// An address the app was opened with: a pairing link, or what the Talk tile and a banner open it with.
    func open(_ url: URL) {
        switch OpenWith.route(url) {
        case .talk:
            replyingTo = nil
            openMic()
        case .answer(let agent?):
            answer(agent)
        case .answer(nil):
            openMic()
        case nil:
            pair(with: url.absoluteString)
        }
    }

    /// Answer an agent that is waiting on him, hands free: its question is read out again, with the answers
    /// it offers, and then the microphone opens. What he says is the answer to that question, in whatever
    /// words he uses.
    func answer(_ id: String) {
        Task { @MainActor in
            guard await self.micAllowed() else { return }
            self.stopReading()
            self.replyingTo = nil
            // what is being read, for the screens; the core reads it, and says what came of the microphone after
            let question = self.member(id)?.agent.questionId
            self.reading = question?.isEmpty == false ? question : nil
            DispatchQueue.global(qos: .userInitiated).async {
                let tap = self.desk.answerAloud(agent: id)
                DispatchQueue.main.async {
                    if self.reading == question { self.reading = nil }
                    self.follow(tap)
                }
            }
        }
    }

    /// The banners up now, by the agent each is for (`RadioModel+Banners.swift`).
    var banners: [String: Activity<NeedsYouAttributes>] = [:]
    /// What the tile was last given from the chat (`keepTile`).
    var keptTile: TileFacts?

    /// The coding tools he uses, by id. The core keeps them: what can write his summaries follows from them.
    var tools: [String] {
        get { desk.tools() }
        set {
            objectWillChange.send()
            desk.setTools(tools: newValue)
            refresh()
        }
    }
    /// Whose sign-in writes his summaries, among his coding tools, and whether he is to be asked which.
    var summaryTool: SummaryTool { desk.summaryTool() }
    func setSummaryTool(_ id: String) {
        objectWillChange.send()
        desk.setSummaryTool(tool: id)
        refresh()
    }


    /// Goes up when a newer catalogue of services and models has been taken: what the choosers list is read again.
    @Published var catalogRev = 0
    var catalogAsked = Date.distantPast

    /// What he can choose for each job (what writes his summaries, what listens, what speaks) and how each
    /// choice stands, as the core last said. The core decides all of it; the screens draw this.
    @Published var choices: [ChoiceJob: [Choice]] = [:]


    /// The app's own folder: the core keeps what he chose there, and the models that run on this phone.
    let voiceDir: String

    let keysLock = NSLock()

    /// The clip being played to let him hear a voice before choosing it, and which voice it is.
    @Published var previewing: String?
    /// The recording of something he said that is playing, by its id (`RadioModel+Takes.swift`).
    @Published var playingTake: String?

    /// The engines this app runs models with itself, by the name a model's row in the catalogue gives. The
    /// core offers a model for one of these only on a system its row allows, and asks for it by this name.
    /// Set once in `init`, before the core is opened and can ask from its own threads.
    nonisolated(unsafe) private(set) var engines: [String: (String, ChoiceJob, Data) -> Data?] = [:]

    /// The listening model this app runs itself.
    let ownListening = NeuralEngineListening(options: NeuralEngineListening.onPhone) { folder, done, of in modelSteps(folder: folder, done: UInt32(done), of: UInt32(of)) }

    /// The listening model he chose is getting ready, and how far it has got, as the core last said: the ring
    /// around the microphone and the line above it. Nil once it is ready.
    @Published var micReadying: Readying?

}

/// Words being spoken, with their timings.
struct Caption {
    let text: String
    var marks: [(at: Int, time: Double)]

    /// How far into `text` the voice has got `t` seconds into the clip, in characters: the end of the word being said.
    func reached(_ t: Double) -> Int {
        guard let i = marks.lastIndex(where: { $0.time <= t }) else { return 0 }
        return i + 1 < marks.count ? marks[i + 1].at : text.count
    }
}

/// Told by a player when its clip has finished, or could not be played.
final class PlayerEnd: NSObject, AVAudioPlayerDelegate {
    var ended: () -> Void = {}
    func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) { DispatchQueue.main.async { self.ended() } }
    func audioPlayerDecodeErrorDidOccur(_ player: AVAudioPlayer, error: Error?) { DispatchQueue.main.async { self.ended() } }
}
