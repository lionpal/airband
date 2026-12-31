// Glue between the Rust core and the screen. The core's desk holds every paired computer as one and decides
// everything about the chat: what is waiting, what is done, where a message goes, who has the floor on a call.
// This file holds what the screens are drawn from (the desk's view and the phone's own state beside it) and
// keeps the pairing links in the Keychain. What he chooses is in +Choices, what he does with his agents in
// +Agents, the core's host calls (speaker, microphone, keys) in +Host, calling the core in +Calls, his computers
// in +Computers, the banners in +Banners, and what he attaches in AttachPrepare.
import AVFoundation
import Foundation
import SwiftUI
#if os(iOS)
import ActivityKit
import UIKit
#else
import AppKit
#endif

/// On the main thread: everything the screens draw from changes there. What the core calls from its own threads
/// (`RadioModel+Host.swift`) is marked `nonisolated` and reaches the screens' state through the main queue.
@MainActor final class RadioModel: ObservableObject, DeskHost {
    #if DEBUG
    /// When `devUnjudged`'s line was first there: its twenty seconds count from it.
    static var unjudgedFrom: Date?
    #endif
    static let shared = RadioModel()
    let queueActions = QueueActions()
    let answerActions = AnswerActions()

    /// What the screen shows, as the desk last gave it, for the room or agent he is looking at.
    /// He asked for his accounts on one computer, from a line whose failure is the account's: Settings opens there.
    @Published var accountsAsked: AccountsAsk?
    let view = Screen(DeskView(mic: .shut, calling: false, banners: [], latest: nil, paired: false, demo: false, online: false, connecting: false, noAgents: false, near: false, unreachable: .reached, feed: [], rooms: [], pinned: [], listed: [], unread: 0, waitingOnYou: [:], badge: nil, severalComputers: false, unreadElsewhere: 0, poked: [], quick: [], sending: [], takes: [], stations: [], colours: [:], mainComputer: nil, chooseMain: false, uploads: [], held: [], asking: nil, intents: [], commands: nil, mentions: nil, focus: DeskFocus(room: nil, agent: nil), opening: nil, stoppable: nil, stopping: nil, agentMenu: nil, teamMenu: nil, archived: [], hidden: [], links: [], workers: [], dormant: [], behind: [], poking: nil, agentsOpen: false, whole: [:], videos: [:], files: [:], working: [], live: [], newAgent: NewAgentDefaults(computer: nil, tool: nil), tools: [], cannotReach: "", update: [], noWayIn: nil, unstarted: [], composer: DeskComposer(picked: nil, agent: nil, to: nil, placeholder: "", line: nil, showsTo: false, commandsTitle: "", pasted: nil, paste: false, hint: nil, sendTo: nil, intoBox: nil, intoBoxWaiting: false), micReadying: nil, micOpens: true, settings: nil, tile: DeskTile(written: 0, shown: 0), context: nil, reach: nil, thread: nil, builder: nil))
    /// A project: show just its agents, and keep what he says among them. The desk keeps it ([`look`]).
    var room: String? { view.focus.room }
    /// An agent, by id: show just that agent.
    var only: String? { view.focus.agent }
    /// What the agent he is looking at is called now.
    var onlyName: String? { only.flatMap { member($0)?.agent.callsign } }
    /// The New agent card, while it is open: the team it was opened from, if any ([`askNewAgent`]).
    @Published var newAgentAsk: NewAgentAsk?
    /// A team's Org & comms sheet, while it is open.
    @Published var orgAsk: TeamOrgAsk?
    /// A named agent's Edit agent sheet, while it is open.
    @Published var editAgentAsk: EditAgentAsk?
    /// Last loaded agents-in-memory snapshot so Edit agent and Agents open instantly without waiting on network sync.
    var cachedDefinedAgents: DefinedAgents?
    /// The message or question he opened to read whole with what came before it. One for the whole app, shown
    /// by the screen itself and not by its row in the chat, which comes and goes under it as the chat changes.
    @Published var contextAsked: ContextAsk?
    /// The Hand off card, while it is open: the agent whose work is handed to a new session.
    @Published var handoffAsk: HandoffAsk?
    /// The page of a computer's agents not started since it restarted is open, and for which computer.
    @Published var unstartedAsk: UnstartedAsk?
    /// The lines he opened (true) or folded (false) himself, by id: his choice stands over how a line starts.
    @Published var chosenWhole: [String: Bool] = [:]
    /// The message a conversation between agents was opened from: it opens scrolled to that message (its turn has
    /// the same id).
    var threadFrom: String?
    /// He reads everything each agent wrote, not the short form, unless he closes one.
    @Published var showWhole = UserDefaults.standard.bool(forKey: "airband.show.whole") { didSet { UserDefaults.standard.set(showWhole, forKey: "airband.show.whole") } }
    /// Picture downloads by id, in an observable box of their own so thumbnails in the chat do not re-render on
    /// every `view`, `hearing`, or working-agent publish.
    let pictureStore = PictureFiles()
    var pictureFiles: [String: String] {
        get { pictureStore.byId }
        set { pictureStore.byId = newValue }
    }
    /// The message he picked to answer, by id, as the core keeps it: what he sends or says next answers it.
    var picked: String? { view.composer.picked }
    @Published var endingAgents = Set<String>()
    /// A newly launched Agent Builder or chat still booting on its computer, or ready to open after the sheet
    /// closed while the user looked at another chat.
    struct PendingLaunch: Equatable {
        let id: UUID
        let label: String
        var ready: String?
    }
    @Published var pendingLaunch: PendingLaunch?
    /// Something he must be told, and how to take it. It goes by itself after a few seconds; a tap takes it away
    /// sooner, and does its action.
    @Published var notice: Notice? {
        didSet {
            guard let shown = notice, shown != oldValue else { return }
            if shown.level == .error || shown.level == .warning {
                #if os(iOS)
                let reader = UIAccessibility.isVoiceOverRunning
                #else
                let reader = NSWorkspace.shared.isVoiceOverEnabled
                #endif
                if calling && !reader, let desk {
                    let voice = self.voice
                    warnings.async {
                        if !desk.announce(text: shown.spoken) {
                            DispatchQueue.main.async { if self.calling { voice.uhOh() } }
                        }
                    }
                } else if reader || shown.level == .error {
                    AccessibilityNotification.Announcement(shown.spoken).post()
                }
            }
            // one he must act on in Settings stays until he taps it, which takes him there
            if shown.action != .none { return }
            DispatchQueue.main.asyncAfter(deadline: .now() + 6) { [weak self] in if self?.notice == shown { self?.notice = nil } }
        }
    }
    // call mode
    /// He is on a call, as the core says: what arrives is read aloud.
    var calling: Bool { view.calling }
    @Published var status: RadioStatus = .idle
    @Published var hearing = "" // what he has said so far, while he is still speaking
    /// While he talks to a live listening service over a slow line: how many seconds of what he said have not
    /// reached it yet, as the core says. Nil once it has caught up.
    @Published var behind: UInt32?
    /// What the voice is saying now, when the voice service says when each word is spoken: the text, where each
    /// word starts in it, when each is said (seconds into the clip), and when the clip began to sound.
    @Published var caption: Caption?
    /// A question's keyboard button was tapped: the screen opens the text box for it.
    @Published var typeNow = false
    /// A question opened whole took what he had typed in the box under it into its own (counted): the box
    /// under it is emptied and lets go of the keyboard. He has one thing he is typing, wherever he types it.
    @Published var boxTaken = 0
    /// Words of his he took back before they went: the box takes them, to change and send again.
    @Published var backInBox: String?
    /// His Agents page is open.
    @Published var showAgentsPage = false
    /// He opened the microphone and has not sent or taken back what he said, as the core says.
    var micOpen: Bool { view.mic == .open }
    /// The microphone is open, as the core says: his own tap opened it, or on a call it opened by itself for his
    /// reply. A tap sends what he said.
    var listening: Bool { view.mic == .open || view.mic == .reply }
    /// What he is saying can still be taken back: while the microphone is open (his own turn or a call reply).
    var talkCancellable: Bool { listening }
    @Published var reading: String? // the message being read aloud from its full text, by id
    @Published var tray: [TrayItem] = [] // photos and videos he has attached and not yet sent
    /// What went with a message of his that has not left the phone yet: each that message's, kept here (not
    /// drawn) so the phone can finish making it ready and keep its file until the desk lets go of it.
    var sentFiles: [TrayItem] = []
    /// The attachments the screens have shown the desk holding, by id: one never seen there has not been sent.
    var heldSeen: Set<String> = []
    @Published var accounts: [StationAccounts] = [] // each computer's accounts, as last read
    /// A device being added from this one, or this one being added, as the core says it stands now (`Joining.swift`).
    @Published var join: JoinView?
    /// How many screens up now draw the adding themselves: while any is, the chat's own sheet for it stays away.
    @Published var joinHeld = 0
    /// The screens that can show an adding as a sheet (`joinSheet`), the top one last.
    @Published var joinTops: [UUID] = []
    /// An outstanding list or usage read, by computer. Switching retires its earlier read.
    @Published var accountReads: [String: UUID] = [:]
    @Published var accountReadProblems: [String: String] = [:]
    /// The account being switched to: on which computer, and which account.
    struct Switching: Equatable { let station: String; let account: String }
    @Published var switching: Switching?
    /// Why a switch of accounts did not happen, by computer: shown on that computer's accounts only.
    @Published var accountsProblem: [String: String] = [:]

    let voice = Voice()
    private let warnings = DispatchQueue(label: "dev.airband.warnings", qos: .userInitiated)
    /// Opened once, in `init`, before anything else can ask for it; the core's own object, safe on any thread.
    nonisolated(unsafe) private(set) var desk: Desk!
    var fetching: Set<String> = []
    /// Fetching full text and pictures: a few at a time on shared threads, not a thread each.
    let fetch = DispatchQueue(label: "dev.airband.fetch", qos: .userInitiated, attributes: .concurrent)
    /// Whether the app is in front of him, readable from any thread.
    let frontLock = NSLock()
    nonisolated(unsafe) var front = true

    var paired: Bool { view.paired }
    var online: Bool { view.online }
    var connecting: Bool { view.connecting }
    /// False until the core has delivered its first view on launch, so the unpaired "Scan code" screen never
    /// flashes while saved pairings and chats are still loading.
    @Published var loaded = false

    init() {
        Timings.mark("init")
        // when this run began, fixed now: a reply to his messages since then brings the speaker's hint
        _ = Hints.since
        let dir = Self.ownFolder.appendingPathComponent("radio")
        voiceDir = dir.path
        engines = ownListening.engines
        // the newest catalogue of services and models this phone has kept, before anything is listed from it
        loadCatalog(dir: dir.path)
        Self.protectTakes(dataDir: dir.path)
        desk = Desk.open(dataDir: dir.path, host: self)
        #if os(iOS)
        WatchBridge.shared.attach(to: self)
        #endif
        desk.restoreUnstartedClosed(kept: UserDefaults.standard.stringArray(forKey: "airband.unstarted.closed") ?? [])
        Timings.mark("desk-open")
        #if DEBUG
        // development only: `-airband.devTools '("<a tool id>")'` opens as someone who uses those coding tools, for a screenshot
        if let tools = Dev.list("devTools") { desk.setTools(tools: tools) }
        #endif
        // the desk keeps each team's colour and what the tile holds in the folder the extensions read
        if let folder = Together.folder { desk.useShared(folder: folder) }
        #if DEBUG
        // development only: `-airband.devForget YES` deletes what a trial kept in the Keychain (the pairing links
        // and his keys) before anything is read, and leaves the demo, so a script that paired a test link leaves
        // nothing behind
        if Dev.flag("devForget") {
            desk.leaveDemo()
            let gone = Keychain.delete("airband.links", in: .shared) && Keychain.delete("airband.keys", in: .appOnly)
            NSLog("airband dev: the Keychain items %@", gone ? "are gone" : "could not be deleted")
        }
        #endif
        var kept = Keychain.links()
        #if DEBUG
        // development only: `xcrun simctl launch <sim> dev.airband.app -airband.devLink <pairing link>` pairs without the
        // system's "Open in airband?" prompt, which a script cannot tap
        if let dev = Dev.text("devLink"), isPairingLink(link: dev.split(separator: " ").first.map(String.init) ?? "") {
            kept = .found(dev.split(separator: " ").map(String.init)) // several links, separated by spaces
        }
        #endif
        #if DEBUG
        // development only: `-airband.devDemo YES` opens the demo, as its button would, for a screenshot (the car's)
        if Dev.flag("devDemo") && !Dev.flag("devEmptyDemo") {
            if case .found(let links) = kept, !links.isEmpty {} else { DispatchQueue.main.async { self.tryDemo() } }
        }
        // `-airband.devJoin <stage>` opens the demo with pretend clients in Settings, Clients, and a pretend adding of
        // a device at that stage (`inviter-asking`, `joiner-checking`, `joiner-showing`...; any other word: none)
        if let stage = Dev.text("devJoin") {
            if case .found(let links) = kept, !links.isEmpty {} else { DispatchQueue.main.async { self.desk.demoJoin(stage: stage); self.refresh() } }
        }
        // `-airband.devTray YES`: a photo in the tray once the demo is open
        if Dev.flag("devTray") { DispatchQueue.main.async { self.attachDevPhoto() } }
        // `-airband.devEmptyDemo YES` opens the demo with no agents and nothing said: a paired computer with no agents
        if Dev.flag("devEmptyDemo") {
            if case .found(let links) = kept, !links.isEmpty {} else { DispatchQueue.main.async { self.desk.openEmptyDemo(); self.refresh() } }
        }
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
        #if os(iOS)
        // coming forward: what the notifications brought meanwhile is shown, and a request left open when the
        // app went away is dead by now, so the computers are asked again, at once, before the app is even active
        // each is told on the main queue: on the main actor, as the model is
        center.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                Timings.mark("foreground")
                self?.setFront(true)
                self?.clearGestureHolds()
                self?.showArrived()
                // before the screen is drawn: whatever the computers have answered by now is on it from the first frame
                self?.refresh()
                let desk = self?.desk
                DispatchQueue.global(qos: .userInitiated).async { desk?.wake() }
            }
        }
        center.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                Timings.mark("active")
                self?.setFront(true)
                self?.clearGestureHolds()
                // copied something while away: the paste button shows
                self?.checkClipboard()
                // also when it was only covered (Control Center, a call): the desk leaves a computer that answered lately
                let desk = self?.desk
                DispatchQueue.global(qos: .userInitiated).async { desk?.wake() }
            }
        }
        center.addObserver(forName: UIPasteboard.changedNotification, object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.checkClipboard() } }
        center.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.wentAway() } }
        center.addObserver(forName: UIApplication.willResignActiveNotification, object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.setFront(false) } }
        // links that could not be read before the phone was first unlocked are read once it is
        center.addObserver(forName: UIApplication.protectedDataDidBecomeAvailableNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.links(self.desk.linksRead(kept: Keychain.links().kept))
            }
        }
        #else
        // On a Mac the app is in front of him while it is the active app, and it goes on as it is when it is not:
        // nothing is put away, as with headphones on the phone. Coming forward is what it is on the phone:
        // what is new is shown, and the computers are asked again at once.
        center.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                Timings.mark("active")
                self?.setFront(true)
                self?.showArrived()
                self?.refresh()
                // copied something in another app meanwhile: the paste button shows. A Mac says no more of the
                // clipboard than its count of changes, so it is read as he comes back
                self?.checkClipboard()
                let desk = self?.desk
                DispatchQueue.global(qos: .userInitiated).async { desk?.wake() }
            }
        }
        center.addObserver(forName: NSApplication.didResignActiveNotification, object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.setFront(false) } }
        #endif
        links(desk.linksRead(kept: kept.kept))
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

    #if os(iOS)
    /// The app was put away. A call goes on, as a phone call does, wherever its sound goes: from the phone's own
    /// speaker too, with the screen off or another app in front. It ends when he ends it.
    private func wentAway() {
        Preparing.whileAway()
    }
    #endif

    /// The app's own folder: on the phone its Application Support. On a Mac, where that folder is shared by every
    /// app he has, a folder of its own in it, by the app's id.
    nonisolated static var ownFolder: URL {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        #if os(macOS)
        return support.appendingPathComponent(Bundle.main.bundleIdentifier ?? "dev.airband.app")
        #else
        return support
        #endif
    }

    private func setFront(_ on: Bool) {
        frontLock.lock()
        front = on
        frontLock.unlock()
    }

    /// The computer name carried in a pairing link (`airband://pair?...` or `https://airband.dev/pair#...`).
    static func computerName(inPairingLink link: String) -> String? {
        let trimmed = link.trimmingCharacters(in: .whitespacesAndNewlines)
        let query: String
        if let range = trimmed.range(of: "airband://pair?") {
            query = String(trimmed[range.upperBound...])
        } else if let hash = trimmed.firstIndex(of: "#") {
            query = String(trimmed[trimmed.index(after: hash)...])
        } else {
            return nil
        }
        var parts = URLComponents()
        parts.percentEncodedQuery = query
        let name = parts.queryItems?.first(where: { $0.name == "name" })?.value?
            .replacingOccurrences(of: "+", with: " ")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return name?.isEmpty == false ? name : nil
    }

    /// The link `airband pair` prints: opened from Messages or Mail, scanned, or pasted. Each computer has its
    /// own; pairing another adds it. What was wrong, in words for him, or nothing when it was taken.
    @discardableResult
    func pair(with link: String) -> String? {
        let isPair = isPairingLink(link: link)
        let wrong = links(desk.pair(link: link))
        if wrong == nil && isPair {
            let name = Self.computerName(inPairingLink: link)
            notice = .done(name.map { "Added \($0)" } ?? "Computer added")
            #if os(iOS)
            UINotificationFeedbackGenerator().notificationOccurred(.success)
            #endif
        }
        return wrong
    }

    func forgetAll() { links(desk.forgetAll()) }
    /// Forget one computer; the others stay paired.
    func forget(_ computer: String) { links(desk.forget(computer: computer)) }

    /// Do what the core said after a change to the pairings: keep the links it gives in the Keychain, and tell
    /// him what it says. What he was told, or nothing.
    @discardableResult
    private func links(_ now: LinksNow) -> String? {
        var wrong = now.told
        if let keep = now.keep {
            if !Keychain.keepLinks(keep) { wrong = now.notKept }
            // paired: this is when notifications are worth asking for, and when a new computer needs the phone's address
            if !keep.isEmpty { DispatchQueue.main.async { Push.shared.setUp() } }
        }
        if let wrong { notice = .error(wrong) }
        refresh()
        return wrong
    }

    /// The pairings a device added from another brought, kept as after `pair`. The core gives them once.
    func keepJoined() { links(desk.joinKeep()) }

    /// Try the app with the pretend computer the core has.
    func tryDemo() {
        cachedDefinedAgents = nil
        desk.openDemo()
        refresh()
    }
    func leaveDemo() {
        cachedDefinedAgents = nil
        desk.leaveDemo()
        refresh()
    }

    /// Where this phone can be woken, as Apple gave it: every paired computer is told.
    func pushAddress(_ token: String) { desk.setPush(provider: .apns, token: token) }

    /// An answer given on a notification. Blocks until the computer has it, or says why it does not.
    nonisolated func answerNow(station: String, message: String, text: String, tapped: Tapped?) -> AnswerOutcome { desk.answerNow(station: station, messageId: message, text: text, tapped: tapped) }
    nonisolated func answerWhoForNow(station: String, held: String, agent: String) -> AnswerOutcome { desk.answerWhoForNow(station: station, held: held, agent: agent) }

    /// Look at everyone, at one team, or at one agent. Runs `desk.look` and `desk.update` together atomically on
    /// the serial `deskQueue` so switching chats or swiping back never stalls the main thread, can never be blocked
    /// by a stuck scroll/pull hold, and never lets an older background poll flash the previous chat back on screen.
    func look(room: String? = nil, agent: String? = nil, then: (() -> Void)? = nil) {
        if let agent, pendingLaunch?.ready == agent { pendingLaunch = nil }
        // picked from the list of agents: the list has done its job and slides away in the frame of his tap,
        // as the core will say it has; the chat he picked comes under it a moment later
        if view.agentsOpen {
            agentsAsked = (false, Date())
            view.agentsOpen = false
        }
        // Navigating to a chat always clears any lingering gesture hold so switching chats can never get stuck.
        clearGestureHolds()
        lookGeneration += 1
        let gen = lookGeneration
        let core: Desk = desk
        Self.deskQueue.async {
            core.look(room: room, agent: agent)
            Self.askedCount += 1
            core.shown()
            let change = core.update()
            // Even if the core's `given` cache already matched, deliver the current view so the screen is never
            // left out of sync with the navigation the user just asked for.
            let fresh = change.view != nil ? change : DeskChange(view: core.view())
            let joinNow = core.joinView()
            let behindNow = core.listeningBehind()
            if let v = fresh.view { Self.warmProse(v) }
            let mine = Self.askedCount
            DispatchQueue.main.async { [weak self] in
                guard let self, self.lookGeneration == gen else {
                    then?()
                    return
                }
                self.drawn = max(self.drawn, mine)
                self.kept = nil
                self.draw(fresh, joinNow: joinNow, behindNow: behindNow)
                then?()
            }
        }
    }

    /// Pre-warm Prose caches off the main thread for newly arrived feed lines, expanded full replies, and open
    /// question context so main-thread rendering never freezes on Markdown parsing.
    private nonisolated static func warmProse(_ v: DeskView) {
        for m in v.feed where !m.his { Prose.warm(m.text, plain: true) }
        for whole in v.whole.values {
            if case .here(let text) = whole { Prose.warm(text, plain: false) }
        }
        if let context = v.context {
            for b in context { Prose.warm(b.text, plain: false) }
        }
    }

    /// Tell the core off the main thread which question context sheet is open (or nil when closed).
    func openContext(_ message: String?) {
        let core: Desk = desk
        Self.deskQueue.async {
            core.contextOpen(message: message)
            DispatchQueue.main.async { [weak self] in
                self?.refresh()
            }
        }
    }

    /// Tell the core off the main thread where he scrolled back to, so scrolling never waits on the core mutex.
    func readingBack(from message: String?) {
        let core: Desk = desk
        Self.deskQueue.async {
            core.readingBack(from: message)
        }
    }
    /// He picked who he talks with while the conversation is on (in the car, from the list under the voice
    /// screen): he looks at them, and what he is saying goes to them, the microphone as it is. The core's.
    func address(agent: String?, re: String?) {
        desk.address(agent: agent, re: re)
        refresh()
    }
    /// Open or close the live panel: the core collects steps even while it is closed.
    func showLive(_ open: Bool) {
        desk.showLive(open: open)
        refresh()
    }

    /// He tapped a notification: its message is shown on its agent and marked, in the notification's words
    /// (`from`, `words`) until the chat has been followed up to it (`view.opening` says where it stands).
    func openMessage(station: String, message: String, rev: UInt64, room: String, agent: String, from: String, words: String) {
        desk.openMessage(station: station, message: message, rev: rev, room: room, agent: agent, from: from, words: words)
        refresh()
    }
    /// Done with the message opened from a notification.
    func closeOpening() {
        desk.closeOpening()
        refresh()
    }

    /// The team each agent was last seen in, by the agent's id: an agent being taken over or restarted is on no
    /// roster for a few seconds, and its page stays in its team meanwhile.
    private(set) var teamSeen: [String: String] = [:]
    /// The team an agent is in, or was last seen in.
    func teamOf(_ id: String) -> DeskRoom? { member(id)?.team ?? room(teamSeen[id]) }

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
    /// An agent's picture in memory, by the agent's id: its name there and the picture's version. Nothing for one
    /// with no picture: its badge stands for it.
    func picture(of id: String) -> (name: String, version: String?)? {
        if let m = member(id)?.agent, let name = m.definedAs { return (name, m.avatar) }
        if let w = view.workers.first(where: { $0.id == id }), let name = w.agentCard.definedAs { return (name, w.agentCard.avatar) }
        return nil
    }
    /// An agent's card, its team's colour and its state, by the agent's id: a listed agent's, or a worker's.
    func card(of id: String) -> (card: DeskAgentCard, colour: UInt8?, state: AgentState)? {
        if let m = member(id) { return (m.agent.agentCard, m.team.colour, m.agent.state) }
        guard let w = view.workers.first(where: { $0.id == id }) else { return nil }
        let lead = w.under.flatMap { member($0) }
        return (w.agentCard, lead?.team.colour, w.state)
    }
    /// An agent's badge and its team's colour, by the agent's id.
    func badge(of agent: String) -> (String, UInt8?)? {
        member(agent).map { ($0.agent.badge, $0.team.colour) }
    }
    /// His computers, each with what it is called to him.
    var computers: [DeskComputer] { view.stations }
    /// What a computer is called to him, by its id.
    func computerName(_ id: String) -> String { view.stations.first { $0.id == id }?.name ?? "" }
    /// What he is told when a computer cannot be reached: which, when more than one could be meant.
    var cannotReach: String { view.cannotReach }
    /// A state as it is read out for someone who cannot see its dot.
    nonisolated static func spoken(state: AgentState) -> String { spokenState(state: state) }

    /// A message's words whole, once they have been fetched; as it came until then.
    /// All of what it wrote once the core has it; its opening until then.
    func whole(_ m: ChatMessage) -> String { if case .here(let text) = view.whole[m.id] { text } else { m.text } }

    /// While his finger pulls a chat back to everyone's, what changed on his computers is kept back and shown the
    /// moment he lets go. Every line in the chat reads the model: drawing them all again for each change, several
    /// times a second while agents work, held up the frames the pull moved in, and the chat stuttered under his
    /// finger. A pull lasts a moment; nothing is lost, only shown when it ends.
    private var pulled = false
    private var scrolling = false
    private var scrollHolds = 0
    /// A scroll has just stopped: what his computers changed waits a moment longer (`still`), counted so a new
    /// scroll starts the wait again. What he does himself is drawn at once all the same.
    private var settling = false
    private var settles = 0
    /// What his computers change is not drawn now: he scrolls or pulls, a scroll has just stopped, or the list of
    /// agents is sliding, or the keyboard is coming up.
    private var blocked: Bool { holding || settling || drawerSliding != 0 || keyboardRising != 0 }
    /// Askings of the core for the screens, counted; the one last drawn; and one answered while he scrolled, kept
    /// for when he is done.
    private var drawn = 0
    private var kept: (Int, DeskChange, JoinView?, UInt32?)?
    /// One asking for what his computers changed is under way, or waits its turn; more changed since it began.
    private var asking = false
    private var waitingTurn = false
    private var again = false
    /// Whether he just opened or closed the list of agents, and when: shown at once, before the core answers.
    var agentsAsked: (open: Bool, at: Date)?
    /// Incremented on every `look(...)` call so an older in-flight background poll never flashes the previous chat.
    private var lookGeneration = 0
    /// The asking that waits its turn is for something he did himself.
    private var againHis = false
    /// Run once the current user-initiated refresh finishes drawing.
    private var refreshDone: [() -> Void] = []
    /// Run once the next queued user-initiated refresh finishes drawing.
    private var nextRefreshDone: [() -> Void] = []
    private var askedAt = Date.distantPast
    private var keptBack = false
    private var drawerPulled = false
    private var drawerSliding = 0
    private var keyboardRising = 0
    private var holding: Bool { pulled || scrolling || drawerPulled }
    /// Clear any lingering scroll/pull/drawer gesture holds (used when explicitly navigating or opening the drawer).
    func clearGestureHolds() {
        pulled = false
        scrolling = false
        drawerPulled = false
        settling = false
        keptBack = false
    }
    /// The list of agents under his finger, pulled open or closed: what changes on his computers waits, as it
    /// does for a pull back, so each step of the finger moves the list and draws nothing again.
    func holdForDrawer(_ on: Bool) {
        #if DEBUG
        if Dev.flag("devNoHold") { return }
        #endif
        guard drawerPulled != on else { return }
        drawerPulled = on
        flushHeld()
    }
    /// He tapped the box he types in, and the keyboard is coming up. Until it is up (`keyboardIsUp`), and for
    /// most of a second at the longest, what his computers say changed waits: the chat drawn again just then
    /// kept the keyboard's first frame waiting, and the room made for it stood empty. What he does himself is
    /// drawn at once all the same.
    func holdWhileKeyboardRises() {
        #if DEBUG
        if Dev.flag("devNoHold") { return }
        #endif
        keyboardRising += 1
        let mine = keyboardRising
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { [weak self] in
            guard let self, self.keyboardRising == mine else { return }
            self.keyboardIsUp()
        }
    }
    /// The keyboard is up: what was kept back is drawn.
    func keyboardIsUp() {
        guard keyboardRising != 0 else { return }
        keyboardRising = 0
        flushHeld()
    }
    /// The list of agents has just been opened or closed and is sliding into place. For that third of a second
    /// what his computers say changed waits; what he does himself (a row tapped, the list closed again) is
    /// drawn at once.
    func holdWhileDrawerSlides() {
        #if DEBUG
        if Dev.flag("devNoHold") { return }
        #endif
        drawerSliding += 1
        let mine = drawerSliding
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
            guard let self, self.drawerSliding == mine else { return }
            self.drawerSliding = 0
            self.flushHeld()
        }
    }
    /// His computers say something changed: drawn now, or kept for the end of what is moving on screen.
    func changedElsewhere() {
        if blocked {
            keptBack = true
            return
        }
        updateLater()
    }
    func holdForPull(_ on: Bool) {
        #if DEBUG
        // development only: `-airband.devNoHold YES` draws every change during a pull, to measure it without the hold
        if Dev.flag("devNoHold") { return }
        #endif
        pulled = on
        flushHeld()
    }
    /// Hold desk refreshes while vertically scrolling a chat so background agent ticks never stutter a scroll.
    func holdForScroll(_ on: Bool) {
        #if DEBUG
        if Dev.flag("devNoHold") { return }
        #endif
        guard scrolling != on else {
            // a new scroll within the moment after the last: the wait for stillness is over, he scrolls again
            if on { settling = false }
            return
        }
        scrolling = on
        if on {
            settling = false
            scrollHolds += 1
            let mine = scrollHolds
            // Safety valve: if a scroll-end callback is ever dropped, never leave background updates blocked forever.
            DispatchQueue.main.asyncAfter(deadline: .now() + 6.0) { [weak self] in
                guard let self, self.scrolling, self.scrollHolds == mine else { return }
                self.holdForScroll(false)
            }
            return
        }
        // It stopped. What was kept back is drawn once the chat has been still for a moment: drawn at once, it
        // was under way just as he swiped again, and that swipe moved late.
        settling = true
        settles += 1
        let mine = settles
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.still) { [weak self] in
            guard let self, self.settling, self.settles == mine else { return }
            self.settling = false
            self.flushHeld()
        }
    }
    /// A local send gets one update even during a scroll. Background updates stay on hold.
    func flushHeld(afterSend: Bool = false) {
        guard keptBack && (afterSend || !holding) else { return }
        keptBack = false
        updateDesk()
    }

    #if DEBUG
    /// Development only: a change on his computers, as `refresh` takes one, for measuring the pull (`devSwipeBusy`).
    func devChanged() {
        if holding { keptBack = true } else { objectWillChange.send() }
    }
    #endif

    /// User-initiated and foreground refreshes always run immediately (background ticks use `changedElsewhere`).
    /// An optional `then` runs on the main thread right after the fresh view from this refresh has been drawn.
    func refresh(then: (() -> Void)? = nil) {
        keptBack = false
        updateDesk(then: then)
    }

    /// The box he types in holds `text`, for `agent`: told to the core off the main thread, each letter in its
    /// turn, so a letter never waits for the core while it works the screens out.
    func typing(_ text: String, for agent: String?) {
        let core: Desk = desk
        Self.typingQueue.async { core.typing(text: text, agent: agent) }
    }
    private nonisolated static let typingQueue = DispatchQueue(label: "dev.airband.typing", qos: .userInitiated)

    // MARK: What the screens show, asked of the core
    //
    // Always off the main thread, one asking at a time, and only the answer is brought back to be drawn: worked
    // out on the main thread, the screens stood in front of his finger. What he does himself (a tap, a send, a
    // chat opened) is asked for at once and drawn when it comes (`updateDesk`). What his computers say changed
    // is asked for a fifth of a second apart at most (`updateLater`), and is not drawn while he scrolls or
    // pulls, nor for a moment after a scroll stops, so the next swipe is not met by everything the last kept back.

    /// Every asking of the core for the screens, in order: one at a time, whichever thread asks.
    nonisolated static let deskQueue = DispatchQueue(label: "dev.airband.desk", qos: .userInitiated)
    /// How far apart two askings for what his computers changed are, at least.
    private static let apart: TimeInterval = 0.2
    /// How long the chat must be still after a scroll before what was kept back is drawn.
    private static let still: TimeInterval = 0.45

    /// Counted on `deskQueue` so a later number is always the newer answer, whichever thread asked.
    private nonisolated(unsafe) static var askedCount = 0

    /// What he did himself: asked for now, off the main thread, and drawn when it comes, scrolling or not. His
    /// finger never waits for the screens to be worked out. While another asking is out, his is the next one.
    private func updateDesk(then: (() -> Void)? = nil) {
        if asking {
            if let then { nextRefreshDone.append(then) }
            (again, againHis) = (true, true)
            return
        }
        if let then { refreshDone.append(then) }
        ask(his: true)
    }

    /// What his computers changed, asked for off the main thread and drawn when it comes: one asking at a time,
    /// the next not sooner than `apart` after the last began. Changes that come meanwhile are one more asking.
    private func updateLater() {
        if asking || waitingTurn {
            again = true
            return
        }
        let since = Date().timeIntervalSince(askedAt)
        if since < Self.apart {
            waitingTurn = true
            DispatchQueue.main.asyncAfter(deadline: .now() + (Self.apart - since)) { [weak self] in
                guard let self else { return }
                (self.waitingTurn, self.again) = (false, false)
                if self.blocked { self.keptBack = true } else { self.updateLater() }
            }
            return
        }
        ask(his: false)
    }

    /// One asking of the core, off the main thread on the serial `deskQueue`; its answer is drawn on the main thread.
    /// `his`: for what he did himself, drawn even while he scrolls.
    private func ask(his: Bool) {
        #if os(iOS)
        // A desk update can hold the widget folder's lock while it saves. Give it time to release
        // that lock before suspension, including when a call keeps refreshing with the screen off.
        let application = UIApplication.shared
        let task = application.beginBackgroundTask(withName: "Update shared radio state", expirationHandler: nil)
        guard task != .invalid else {
            if his, !refreshDone.isEmpty {
                let callbacks = refreshDone
                refreshDone.removeAll()
                for done in callbacks { done() }
            }
            return
        }
        #endif
        (asking, askedAt) = (true, Date())
        let startedGen = lookGeneration
        let core: Desk = self.desk
        Self.deskQueue.async {
            Self.askedCount += 1
            core.shown()
            let change = core.update()
            let joinNow = core.joinView()
            let behindNow = core.listeningBehind()
            if let v = change.view { Self.warmProse(v) }
            let mine = Self.askedCount
            DispatchQueue.main.async { [weak self] in
                #if os(iOS)
                application.endBackgroundTask(task)
                #endif
                guard let self else { return }
                self.asking = false
                // Discard poll results that began before a newer user-initiated `look(...)` navigation.
                if startedGen == self.lookGeneration {
                    let held = self.blocked && !his
                    if change.view != nil, mine > self.drawn {
                        if held {
                            // he began to scroll while it was worked out: kept, and drawn when he is done
                            self.kept = (mine, change, joinNow, behindNow)
                            self.keptBack = true
                        } else {
                            self.drawn = mine
                            self.kept = nil
                            self.draw(change, joinNow: joinNow, behindNow: behindNow)
                        }
                    } else if change.view == nil, !held {
                        if let older = self.kept, older.0 > self.drawn {
                            // nothing changed since what was kept back while he scrolled: that is the newest there is
                            self.drawn = older.0
                            self.kept = nil
                            self.draw(older.1, joinNow: older.2, behindNow: older.3)
                        } else {
                            // the screens are the same; what is beside them (a device being added, the banners) is looked at
                            self.draw(change, joinNow: joinNow, behindNow: behindNow)
                        }
                    }
                }
                if his, !self.refreshDone.isEmpty {
                    let callbacks = self.refreshDone
                    self.refreshDone.removeAll()
                    for done in callbacks { done() }
                }
                if self.againHis {
                    (self.again, self.againHis) = (false, false)
                    if !self.nextRefreshDone.isEmpty {
                        self.refreshDone.append(contentsOf: self.nextRefreshDone)
                        self.nextRefreshDone.removeAll()
                    }
                    self.ask(his: true)
                } else if self.again {
                    self.again = false
                    if self.blocked { self.keptBack = true } else { self.updateLater() }
                }
            }
        }
    }

    /// Draw what the core said the screens show, when it said they changed, and look at what is beside them.
    private func draw(_ change: DeskChange, joinNow: JoinView?, behindNow: UInt32?) {
        if var now = change.view {
            // the list of agents he just opened or closed stays as he put it until the core's answer says the same:
            // an answer worked out a moment before his tap would slide it back and out again
            if let asked = agentsAsked {
                if now.agentsOpen == asked.open || Date().timeIntervalSince(asked.at) > 2 { agentsAsked = nil } else { now.agentsOpen = asked.open }
            }
            if Timings.on, let newest = now.feed.last?.id, newest != view.feed.last?.id { Timings.mark("newest \(newest)") }
            // the desk wrote the tile's file again: it is given its protection; what it shows changed: drawn again
            if now.tile.written != view.tile.written, let folder = Together.folder { Board.protect(folder.tilePath()) }
            if now.tile.shown != view.tile.shown { Board.redraw() }
            #if os(iOS)
            // the icon's number: the agents waiting on him, whenever the core's count of them changes
            if now.badge != view.badge, let badge = now.badge { Push.setBadge(badge) }
            WatchBridge.shared.pushSnapshot()
            #endif
            #if DEBUG
            var now = now
            // development only: `-airband.devPicture upright|wide|two|four` gives what he says in the demo pictures of
            // that shape, made ready as one he attached would be, for a screenshot and the UI test
            if let shape = Dev.text("devPicture"), now.demo { now.feed = now.feed.map { Self.pictured($0, shape) } }
            // `-airband.devAgentPicture <agent id>`: that agent's newest line comes with a screenshot it sent
            if let agent = Dev.text("devAgentPicture"), now.demo {
                let (feed, files) = Self.agentPictured(now.feed, agent)
                now.feed = feed
                for (id, path) in files where pictureFiles[id] == nil { pictureFiles[id] = path }
            }
            // `-airband.devPeerLine YES` gives the demo a second computer and makes one of its lines a message
            // between agents on the two, so both kinds of header show in a screenshot
            if Dev.flag("devPeerLine"), now.demo { Self.peered(&now) }
            if Dev.flag("devEmptyChat"), now.demo, now.focus.agent != nil { now.feed = [] }
            // `-airband.devLongChat YES` puts a dozen older reports before the demo's lines, so its questions can
            // be scrolled away (the bubble that says what waits on him); `-airband.devLongCount 80` that many, as
            // full as a chat gets, to see how smoothly it moves
            if Dev.flag("devLongChat"), now.demo, let first = now.feed.first(where: { !$0.his && !$0.needsYou }) {
                let older = (1...max(12, Dev.number("devLongCount"))).map { i -> ChatMessage in
                    var m = first
                    m.id = "dev-older-\(i)"
                    // short lines of the phone's own making: the core has nothing more of them to fetch
                    (m.long, m.marks) = (false, [])
                    m.text = "An older report, number \(i), so the chat runs longer than the screen."
                    m.at = first.at > UInt64(i) * 60_000 ? first.at - UInt64(i) * 60_000 : 0
                    return m
                }
                now.feed = older.reversed() + now.feed
            }
            // `-airband.devLongCommand YES` makes the demo's request for leave a command of four lines, open and
            // answered, as an agent's cleanup script is
            if Dev.flag("devLongCommand"), now.demo {
                for i in now.feed.indices where now.feed[i].text.contains("`rm -r build/old-photos`") {
                    now.feed[i].text = now.feed[i].text.replacingOccurrences(of: "`rm -r build/old-photos`", with: "`cd ~/site && du -sh build/old-photos\nrm -r build/old-photos build/thumbs-cache\nfind build -name '*.tmp' -type f -delete\ndf -h . | tail -1`")
                    if !now.feed[i].open { now.feed[i].long = true }
                }
            }
            // `-airband.devUnjudged YES` shows the demo's signup report as written, long and with no summary, for
            // its first twenty seconds, as a line waiting on a slow model is; then its summary takes its place
            // (twenty seconds from when the line is first there, however long the app took to show it)
            if Dev.flag("devUnjudged"), now.demo, let at = now.feed.firstIndex(where: { $0.id == "demo-line-signup" }),
               Date().timeIntervalSince(Self.unjudgedFrom ?? { Self.unjudgedFrom = Date(); return Self.unjudgedFrom! }()) < 20 {
                let summed = now.feed[at]
                now.feed[at].marks = [.unjudged]
                now.feed[at].long = true
                now.feed[at].text = "The signup page loads in 1.1 seconds now, down from 3.4.\n\nWhat I changed:\n- The hero photo is a quarter of its old size.\n- The fonts load after the first paint.\n- The analytics script waits until the page is idle.\n\nNext I'm shrinking the rest of its photos, then the pricing page."
                // the summary comes: put in place directly, as nothing in the core changed to redraw it
                DispatchQueue.main.asyncAfter(deadline: .now() + max(0.5, 20.5 - Date().timeIntervalSince(Self.unjudgedFrom ?? Date()))) { [weak self] in
                    guard let self, let i = self.view.feed.firstIndex(where: { $0.id == summed.id }) else { return }
                    self.view.feed[i] = summed
                }
            }
            // `-airband.devUsageLimit YES` makes the demo's tax report a turn that hit its usage limit, as the core
            // marks one: the way to his accounts under it
            if Dev.flag("devUsageLimit"), now.demo, let at = now.feed.firstIndex(where: { $0.id == "demo-line-tax" }) {
                now.feed[at].text = "It hit its usage limit. It resets at 3pm."
                now.feed[at].account = .usageLimit
            }
            // `-airband.devAnswerApart YES` makes the demo's question one its agent takes only in its own session, as
            // the core marks it when the tower does not run that agent (the demo runs them all)
            if Dev.flag("devAnswerApart"), now.demo {
                now.feed = now.feed.map { m in
                    guard m.open, m.needsYou, !m.permission else { return m }
                    var m = m
                    (m.ownSession, m.answerApart) = (true, true)
                    return m
                }
            }
            #endif
            for room in now.rooms { for m in room.members { teamSeen[m.id] = room.id } }
            // Keep optimistically dismissed questions closed while the background dismiss request is in flight so
            // an older poll never flashes the card back open.
            for i in now.feed.indices where now.feed[i].open && answerActions.action(now.feed[i].id) == .dismiss {
                now.feed[i].open = false
            }
            if answerActions.asking == .drop { now.asking = nil }
            // only the screens that read a part of it that changed are told (Screen.swift)
            view.put(now)
            if !loaded { loaded = true }
            #if os(macOS)
            // what the phone is told by its notifications and its icon, a Mac says itself (Mac/Notices.swift)
            syncNotices()
            followOnMac(now)
            #endif
        }
        // a device being added: drawn as the core says it stands; the pairings it brought kept once they are here
        if joinNow != join { join = joinNow }
        if joinNow?.keep == true { DispatchQueue.main.async { self.keepJoined() } }
        letGoOfSent()
        if behindNow != behind { behind = behindNow }
        #if DEBUG
        // development only: `-airband.devReadying talking` shows the microphone open while it gets ready
        if Dev.text("devReadying") == "talking" { view.mic = .open }
        #endif
        syncBanners()
    }

    /// The listening model he chose is getting ready, and how far it has got, as the core says: the ring around
    /// the microphone and the line above it. Nil once it is ready. The core says again each time it moves on.
    var micReadying: Readying? {
        #if DEBUG
        // development only: `-airband.devReadying download|compiling|talking` shows the microphone at that step, for a screenshot
        if let dev = Dev.text("devReadying") { return readyingShown(step: dev == "download" ? .downloading(got: 141_000_000, of: 345_000_000) : .preparing(done: 1, of: 3), device: .here) }
        #endif
        return view.micReadying
    }

    /// A tap on the shut microphone opens it, as the core says: false while the listening model gets ready and
    /// no backup can hear him meanwhile.
    var micOpens: Bool {
        #if DEBUG
        // development only: the readying screenshot shows the microphone shut, as with no backup
        if Dev.text("devReadying") != nil { return false }
        #endif
        return view.micOpens
    }

    /// Open the microphone for him to talk, unless it is open already; with a question, about that question.
    func openMic(about question: ChatMessage? = nil) {
        Task { @MainActor in if self.view.mic == .shut { await self.talk(about: question) } }
    }

    /// Open a specific agent and optionally expand a long message when handed off from Apple Watch.
    func openFromWatch(agentId: String, messageId: String?) {
        if !agentId.isEmpty {
            let room = member(agentId)?.room.id
            look(room: room, agent: agentId)
        }
        if let messageId, !messageId.isEmpty {
            chosenWhole[messageId] = true
            let core: Desk = desk
            Self.deskQueue.async { core.openWhole(messageId: messageId) }
        }
    }

    /// An address the app was opened with: a pairing link, or what the Talk tile and a banner open it with.
    func open(_ url: URL) {
        switch OpenWith.route(url) {
        case .talk:
            desk.pick(message: nil)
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
    func answer(_ id: String, fromCar: Bool = false) {
        Task { @MainActor in
            guard await self.micAllowed() else { return }
            self.stopReading()
            // what is being read, for the screens; the core reads it, and says what came of the microphone after
            let question = self.member(id)?.agent.questionId
            self.reading = question?.isEmpty == false ? question : nil
            DispatchQueue.global(qos: .userInitiated).async {
                let tap = self.desk.answerAloud(agent: id)
                DispatchQueue.main.async {
                    if self.reading == question { self.reading = nil }
                    self.follow(tap, fromCar: fromCar)
                }
            }
        }
    }

    #if os(iOS)
    /// The banners up now, by the agent each is for (`RadioModel+Banners.swift`). A Mac has no lock screen: its
    /// banners are notifications (Mac/Notices.swift).
    var banners: [String: Activity<NeedsYouAttributes>] = [:]
    #endif

    /// The coding tools he uses, by id, as the core says while Settings or the first run is open. The core keeps
    /// them: what can write his summaries follows from them.
    var tools: [String] {
        get { view.settings?.tools ?? [] }
        set {
            desk.setTools(tools: newValue)
            refresh()
        }
    }
    /// Whose sign-in writes his summaries, among his coding tools, and whether he is to be asked which.
    var summaryTool: SummaryTool? { view.settings?.summaryTool }
    func setSummaryTool(_ id: String) {
        desk.setSummaryTool(tool: id)
        refresh()
    }


    /// The app's own folder: the core keeps what he chose there, and the models that run on this phone.
    let voiceDir: String

    /// The clip being played to let him hear a voice before choosing it, and which voice it is.
    @Published var previewing: String?
    /// The recording of something he said that is playing, by its id (`RadioModel+Takes.swift`).
    @Published var playingTake: String?

    /// The engines this app runs models with itself, by the name a model's row in the catalogue gives. The
    /// core offers a model for one of these only on a system its row allows, and asks for it by this name.
    /// Set once in `init`, before the core is opened and can ask from its own threads.
    nonisolated(unsafe) private(set) var engines: [String: (String, ChoiceJob, Data) -> Data?] = [:]

    /// The listening model this app runs itself. On a Mac it is let go after two minutes unused.
    #if os(macOS)
    let ownListening = NeuralEngineListening(options: NeuralEngineListening.onPhone, keepFor: Dev.number("devKeepFor") > 0 ? TimeInterval(Dev.number("devKeepFor")) : 120) { folder, done, of in modelSteps(folder: folder, done: UInt32(done), of: UInt32(of)) }
    #else
    let ownListening = NeuralEngineListening(options: NeuralEngineListening.onPhone) { folder, done, of in modelSteps(folder: folder, done: UInt32(done), of: UInt32(of)) }
    #endif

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

extension KeychainRead<[String]> {
    /// What the Keychain gave, for the core to decide what comes of it.
    var kept: KeptLinks {
        switch self {
        case .found(let links): .found(links: links)
        case .none: .nothing
        case .failed: .unread
        }
    }
}
