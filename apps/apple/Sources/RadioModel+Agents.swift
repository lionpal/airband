// What he does with his agents and their messages: answering, sending, stopping and starting agents, teams,
// accounts, and the full text and pictures of a message.
import AVFoundation
import Foundation
import SwiftUI
#if os(iOS)
import UIKit
#endif

/// A stop can release several messages together. Keep one action per queue across redraws
/// and changes of chat. Only its own completion releases it.
@MainActor @Observable final class QueueActions {
    enum Action { case sendNow, takeBack }
    private var pending: [String: (action: Action, agents: Set<String>)] = [:]

    func busy(_ id: String, agents: [String]) -> Bool {
        pending[id] != nil || pending.values.contains { !$0.agents.isDisjoint(with: agents) }
    }

    func begin(_ action: Action, id: String, agents: [String]) -> Bool {
        guard !busy(id, agents: agents) else { return false }
        pending[id] = (action, Set(agents))
        return true
    }

    func finish(_ id: String) { pending[id] = nil }
    func action(_ id: String) -> Action? { pending[id]?.action }
}

/// One answer or dismissal in flight per open question, plus the "Who is this for?" card.
/// Kept across redraws so tapping a button shows immediate feedback, blocks duplicate taps across the card
/// (feed, full-question sheet, or Mac grid), and clears once the refreshed view lands or immediately on error.
@MainActor @Observable final class AnswerActions {
    enum Action: Equatable {
        case tapped(Tapped)
        case several
        case dismiss
        case takeOver(Tapped)
    }

    enum AskAction: Equatable {
        case all
        case agent(String)
        case drop
    }

    private var pending: [String: Action] = [:]
    private(set) var asking: AskAction?

    func action(_ id: String) -> Action? { pending[id] }
    func busy(_ id: String) -> Bool { pending[id] != nil }

    func begin(_ action: Action, id: String) -> Bool {
        guard pending[id] == nil else { return false }
        pending[id] = action
        return true
    }

    func finish(_ id: String) { pending[id] = nil }

    func beginAsk(_ action: AskAction) -> Bool {
        guard asking == nil else { return false }
        asking = action
        return true
    }

    func finishAsk() { asking = nil }
}

extension RadioModel {
    /// The folders inside one of his on a computer. Calls back with them, or with what is wrong.
    func folders(on computer: String, under: String, done: @escaping (DeskFolders?, String?) -> Void) {
        ask("Couldn\u{2019}t read the folders.", { try self.desk.folders(computer: computer, under: under) }, then: done)
    }

    /// The folders the coding tools on a computer have had sessions in, newest first, and the folder new
    /// projects are made in. Calls back with them, or with what is wrong.
    func recentFolders(on computer: String, done: @escaping (DeskRecents?, String?) -> Void) {
        ask("Couldn\u{2019}t read the folders.", { try self.desk.recentFolders(computer: computer) }, then: done)
    }

    /// Start an agent in a folder on a computer: in the team that works there, or a new one of this name.
    /// Calls back with the team's room id ([`DeskRoom.id`]), or with what is wrong.
    func newTeam(_ name: String, on computer: String, folder: String, make: Bool, tool: String?, settings: [String: String] = [:], done: @escaping (String?, String?) -> Void) {
        ask("The chat did not start.", { try self.desk.newTeamSet(computer: computer, name: name, folder: folder, make: make, tool: tool, settings: settings) }, then: done)
    }

    /// The ways a new chat can start on a computer: each of its accounts, grouped by tool, then each tool it has no
    /// account for.
    func chatStarts(on computer: String, done: @escaping ([DeskChatStart]?, String?) -> Void) {
        ask("Couldn\u{2019}t read this computer\u{2019}s accounts.", { try self.desk.chatStarts(computer: computer) }, then: done)
    }

    /// Start a chat in the folder or team he picked. The core waits for that computer to list its agent.
    func startChat(in room: String?, folder: DeskCardFolder?, on computer: String, start: DeskChatStart, settings: [String: String], done: @escaping (String?, String?) -> Void) {
        ask("The chat did not start.", { try self.desk.startChatAndWait(computer: computer, room: room, folder: folder, start: start, settings: settings) }) { agent, wrong in done(agent ?? nil, wrong) }
    }

    /// He picked a message to answer, by id, or let go of the one he picked (nil). The core keeps it through his
    /// sends, so he can send its agent several in a row, until he taps it off, picks another, looks elsewhere or
    /// its agent ends or is put away.
    func pick(_ message: String?) {
        let core: Desk = desk
        Self.deskQueue.async {
            core.pick(message: message)
            DispatchQueue.main.async { [weak self] in self?.refresh() }
        }
    }

    /// One tap on an answer button: it goes as what the button stood for, showing immediate feedback and
    /// blocking duplicate taps on the same question until the refreshed view lands.
    @discardableResult func tap(_ m: ChatMessage, _ tapped: Tapped) -> Bool {
        guard answerActions.begin(.tapped(tapped), id: m.id) else { return false }
        Haptics.tap()
        ask("It was not sent.", { try self.desk.tap(messageId: m.id, tapped: tapped) }) { _, wrong in
            if let wrong {
                self.answerActions.finish(m.id)
                self.notice = .error(wrong)
            } else {
                self.refresh { self.answerActions.finish(m.id) }
            }
        }
        return true
    }
    /// The answers he marked of a question that takes several, sent together, by their places.
    @discardableResult func pickSeveral(_ m: ChatMessage, _ picks: [UInt32]) -> Bool {
        guard !picks.isEmpty, answerActions.begin(.several, id: m.id) else { return false }
        Haptics.tap()
        ask("It was not sent.", { try self.desk.pickSeveral(messageId: m.id, picks: picks) }) { _, wrong in
            if let wrong {
                self.answerActions.finish(m.id)
                self.notice = .error(wrong)
            } else {
                self.refresh { self.answerActions.finish(m.id) }
            }
        }
        return true
    }
    /// Words sent as the answer to that message.
    func answer(_ m: ChatMessage, _ words: String) {
        tell("It was not sent.", { try self.desk.answer(messageId: m.id, text: words) }) {
            self.refresh()
        }
    }

    /// Send what he typed: to the message he picked if he picked one, else to whoever the desk and the tower
    /// work out from his words and where he is looking.
    /// The core works out who it is for and sends it off the main thread, in the order he sent: with files it can
    /// take a moment, and the screen never waits for it. His words, when nothing could take them yet, are told to
    /// `back` on the main thread, to put back where he typed them.
    func send(_ text: String, back: @escaping @MainActor (String) -> Void = { _ in }) {
        // with nothing typed there is still something to send when files are attached: the core sends the files
        // alone, to the message he picked when he picked one
        let (desk, room, agent): (Desk, String?, String?) = (desk, room, only)
        Self.sending.async {
            let returned = desk.send(text: text, re: nil, room: room, agent: agent)
            DispatchQueue.main.async {
                if let returned { back(returned) }
                // The local outbox already has the line: draw it inline right away without waiting on a scroll
                // settle or tower confirmation.
                self.refresh()
            }
        }
    }
    /// Where what he sends is handed to the core: one at a time, so two lines go in the order he sent them.
    private static let sending = DispatchQueue(label: "airband.send", qos: .userInitiated)

    /// Try the computers again, now.
    func reconnect() {
        DispatchQueue.global(qos: .userInitiated).async { self.desk.reconnect() }
    }

    /// Stop what an agent is doing, now. What he said to it meanwhile it then reads together.
    func stopAgent(_ id: String) {
        tell("It did not stop.") { try self.desk.stopAgent(agent: id) }
    }

    /// Start a chat airband runs again, with its conversation: it picks up an update of its tool and its
    /// settings as they are now. Asked first; what it was doing is interrupted.
    func restartAgent(_ id: String) {
        Haptics.tap()
        tell("It did not restart.") { try self.desk.restartAgent(agent: id) }
    }
    /// He closed the card for a computer's agents not started, or chose which to start: the rest are put away,
    /// here and for the next time the app opens.
    func putAwayUnstarted(_ computer: String) {
        UserDefaults.standard.set(desk.closeUnstarted(computer: computer), forKey: "airband.unstarted.closed")
        refresh()
    }
    /// Start the agents he chose of those a computer has not started since it restarted, one after another, so
    /// his computer is never asked to start them all at once.
    func startUnstarted(_ ids: [String]) {
        guard !ids.isEmpty else { return }
        Haptics.tap()
        tell("Some did not start.") {
            var failed: Error?
            for id in ids {
                do { try self.desk.restartAgent(agent: id) } catch { failed = error }
            }
            if let failed { throw failed }
        }
    }
    /// Open or close the list of his agents.
    /// It slides at once, in the frame of his tap: the screen is told here, and the core after (it works out the
    /// list's order, which comes a moment later).
    func showAgents(_ open: Bool) {
        if view.agentsOpen != open {
            agentsAsked = (open, Date())
            view.agentsOpen = open
        }
        if open {
            clearGestureHolds()
        } else {
            holdForDrawer(false)
        }
        let core: Desk = desk
        Self.deskQueue.async {
            core.showAgents(open: open)
            DispatchQueue.main.async { [weak self] in
                self?.refresh()
            }
        }
    }

    /// Change one of an agent's settings, now: `confirmed` once he said yes to the question the menu put first.
    func setSetting(_ agent: String, _ setting: String, _ value: String, confirmed: Bool) {
        tell("It was not changed.") { try self.desk.setSetting(agent: agent, setting: setting, value: value, confirmed: confirmed) }
    }
    /// Pin an agent to the top of the view of everyone, or unpin it. Kept on the phone.
    /// Delete a line from his chat on this phone. His computers keep it.
    func deleteLine(_ id: String) {
        if picked == id { pick(nil) }
        desk.deleteLine(id: id)
    }
    func pin(_ agent: String, _ pinned: Bool) {
        if pinned { desk.pin(agent: agent) } else { desk.unpin(agent: agent) }
    }
    /// Reorder a pinned agent by moving it to another pinned agent's slot.
    func movePin(_ agent: String, to target: String) {
        desk.movePin(agent: agent, to: target)
        refresh()
    }
    /// Put an agent away, or bring it back.
    func archive(_ agent: String, _ archived: Bool) {
        tell(archived ? "It was not archived." : "It was not brought back.") { try self.desk.archiveAgent(agent: agent, archived: archived) }
    }
    /// Forget agents he put away or hid, for good: they leave his lists, and one his computer runs is ended.
    /// Looking at one of them, he is taken back to everyone.
    func remove(_ agents: [String]) {
        if let only, agents.contains(only) { look() }
        tell("It was not removed.") { try self.desk.removeAgents(agents: agents) }
    }
    /// Forget every agent in the archived list, or the hidden one.
    func removeAll(hidden: Bool) {
        if let only, (hidden ? view.hidden : view.archived).contains(where: { $0.id == only }) { look() }
        tell("They were not removed.") { try self.desk.removeAllPutAway(hidden: hidden) }
    }
    /// Stop following an agent, or follow it again. It is never ended: it runs on, and what it asks stays at its own
    /// keyboard.
    func hide(_ agent: String, _ hidden: Bool) {
        tell(hidden ? "It was not hidden." : "It was not shown again.") { try self.desk.hideAgent(agent: agent, hidden: hidden) }
    }

    /// End an agent its computer runs: it finishes and leaves the radio.
    /// Give an agent its computer runs back to a terminal of his: with what carries it on there, to copy.
    /// Start Agent Builder from this agent's chat, and open it. Idempotent: if one is already open or starting for
    /// this chat, opens it (or keeps waiting) without starting a second one.
    func createAgent(from agent: String) {
        if let existing = view.builder {
            if existing.ready, let id = existing.agent { look(agent: id) }
            return
        }
        ask("Agent Builder did not start.", { try self.desk.createAgentFrom(agent: agent) }) { chat, wrong in
            if let wrong { self.notice = .error(wrong); return }
            if let open = chat ?? nil { self.look(agent: open) }
        }
    }

    func giveBack(_ agent: DeskMember, then: @escaping (DeskGivenBack) -> Void) {
        ask("It was not given back.", { try self.desk.giveBack(agent: agent.id) }) { given, wrong in
            if let wrong { self.notice = .error(wrong) } else if let given { then(given) }
        }
    }

    /// Move an agent to another of his computers, its session whole and its work too when `workspace`. The
    /// computer it goes to answers once it has asked; "Moved here from …", or why it stayed, then comes in the
    /// agent's chat.
    func moveToComputer(_ agent: DeskMember, _ computer: DeskComputer, workspace: Bool) {
        tell("It did not move.") { try self.desk.moveToComputer(agent: agent.id, computer: computer.id, workspace: workspace) }
    }

    func end(_ id: String, mode: DeskEndMode) {
        guard endingAgents.insert(id).inserted else { return }
        notice = .info(mode == .direct ? "Ending session…" : "Requesting takeover…")
        ask("It did not end.", { try self.desk.endSession(agent: id, mode: mode) }) { _, wrong in
            self.endingAgents.remove(id)
            if let wrong { self.notice = .error(wrong); return }
            self.notice = .info(mode == .direct ? "End request accepted." : "Airband will end the session after takeover.")
            if mode == .direct && self.only == id { self.look(room: self.room) }
        }
    }

    /// Record an in-flight New agent / New chat launch so it remains visible if the user closes the sheet.
    func beginLaunch(id: UUID, label: String) {
        pendingLaunch = PendingLaunch(id: id, label: label, ready: nil)
    }

    /// Resolve a tracked launch. Opens the new chat right away when the sheet is still open or the user did
    /// not move into a different agent; otherwise switches the banner to a tappable Open link.
    func completeLaunch(id: UUID, agent: String?, error: String?, sheetOpen: Bool, startedOnly: String?) {
        let isCurrent = pendingLaunch?.id == id
        let label = isCurrent ? (pendingLaunch?.label ?? "new chat") : "new chat"
        if isCurrent { pendingLaunch = nil }
        if let error {
            if !sheetOpen && isCurrent { notice = .error(error) }
            return
        }
        if let agent {
            if sheetOpen || (isCurrent && (only == nil || only == startedOnly)) {
                showAgentsPage = false
                look(agent: agent)
            } else if isCurrent {
                pendingLaunch = PendingLaunch(id: id, label: label, ready: agent)
            }
            return
        }
        if !sheetOpen && isCurrent {
            let title = label.prefix(1).uppercased() + label.dropFirst()
            notice = .warning("\(title) did not appear in time. Check the agent list or try again.")
        }
    }

    /// Wake or open a top-level named agent defined in memory (starting a fresh session on its home computer
    /// if none is currently running) and navigate straight to its chat once ready.
    func startDefinedAgent(_ agent: DefinedAgent) {
        Haptics.tap()
        if let live = agent.agent, member(live) != nil {
            showAgentsPage = false
            editAgentAsk = nil
            look(agent: live)
            return
        }
        let launchId = UUID()
        let startedOnly = only
        beginLaunch(id: launchId, label: agent.name)
        let core: Desk = desk
        ask("Could not start \(agent.name).", { try core.startDefinedAgent(name: agent.name, prompt: nil) }) { id, wrong in
            self.refresh()
            self.completeLaunch(id: launchId, agent: id ?? nil, error: wrong, sheetOpen: false, startedOnly: startedOnly)
        }
    }

    /// Open the New agent card, filled from `room` (a team's [`DeskRoom.id`]) when he is in one.
    func askNewAgent(in room: String?) {
        newAgentAsk = NewAgentAsk(room: room)
    }

    /// The settings a new agent of `tool` on `computer` starts with, his defaults chosen, in the shape the
    /// agent's own menu has them ([`DeskSetting`]). Calls back on the main thread.
    func agentDefaults(on computer: String, tool: String, done: @escaping ([DeskSetting]) -> Void) {
        ask("", { try self.desk.agentDefaults(computer: computer, tool: tool) }) { found, _ in done(found ?? []) }
    }

    /// Start a new agent in a team. It appears in the list at once, with nothing to do until he speaks to it.
    /// `tool` is one of the coding tools he uses; nothing is the one he uses when there is only one. Calls back
    /// with what is wrong, or nothing once it was sent.
    /// `settings` is what he chose on the card, by setting id, in place of his defaults (a choice's id, or empty
    /// to pass nothing); a setting left out has his default.
    func startAgent(in room: String, on computer: String, tool: CodingTool?, settings: [String: String] = [:], done: @escaping (String?) -> Void) {
        let tool = tool ?? onlyTool
        ask("The chat did not start.", { try self.desk.newAgentSetOn(room: room, computer: computer, tool: tool, settings: settings) }) { _, wrong in done(wrong) }
    }

    /// The coding tools he uses, as the catalogue describes them, the one he uses most first.
    var usedTools: [CodingTool] { view.tools }
    /// The coding tool he uses, when he uses just one: then it is never asked which.
    var onlyTool: CodingTool? { view.newAgent.tool }
    /// His computer, by its id, when he has just one: then it is never asked which.
    var onlyComputer: String? { view.newAgent.computer }

    /// Let a question go without answering it: collapses the card immediately on tap while notifying the
    /// computer in the background, restoring the card only if the computer refuses.
    func dismiss(_ m: ChatMessage) {
        guard answerActions.begin(.dismiss, id: m.id) else { return }
        Haptics.tap()
        if let idx = view.feed.firstIndex(where: { $0.id == m.id && $0.open }) {
            var updated = view.feed
            updated[idx].open = false
            view.feed = updated
        }
        ask("It was not let go.", { try self.desk.dismiss(messageId: m.id) }) { _, wrong in
            if let wrong {
                self.answerActions.finish(m.id)
                self.refresh()
                self.notice = .error(wrong)
            } else {
                self.refresh { self.answerActions.finish(m.id) }
            }
        }
    }

    /// Try again a message that was not sent.
    func sendAgain(_ o: DeskOutgoing) { desk.sendAgain(id: o.id) }
    /// Ask again who a message that went to no one is for: the "Who is this for?" card comes back for it.
    func pickFor(_ o: DeskOutgoing) { desk.pickFor(id: o.id) }
    /// Take over the agent a message did not reach, then send it there once. The agent shows it is being
    /// taken over at once; the core sends the message when it has been.
    func takeOverAndSend(_ o: DeskOutgoing) {
        Haptics.tap()
        tell("It was not taken over.") { try self.desk.takeOverAndSend(id: o.id) }
    }
    /// Take over the agent that asked, then give it the answer he tapped.
    @discardableResult func takeOverAndAnswer(_ m: ChatMessage, _ tapped: Tapped) -> Bool {
        guard answerActions.begin(.takeOver(tapped), id: m.id) else { return false }
        Haptics.tap()
        ask("It was not taken over.", { try self.desk.takeOverAndAnswer(messageId: m.id, tapped: tapped) }) { _, wrong in
            if let wrong {
                self.answerActions.finish(m.id)
                self.notice = .error(wrong)
            } else {
                self.refresh { self.answerActions.finish(m.id) }
            }
        }
        return true
    }
    /// Let go of a message that was not sent. Its words come back, for a screen that puts them back where he
    /// types; Delete drops them.
    @discardableResult func discardUnsent(_ o: DeskOutgoing) -> String? { desk.discardUnsent(id: o.id) }
    /// The record of failed requests and recent app/audio/CarPlay events, for him to copy. Made here and sent nowhere.
    func diagnostics() -> String {
        let base = desk.diagnostics(notices: Together.folder)
        let lines = AppLog.recent()
        guard !lines.isEmpty else { return base }
        return "\(base)\n\n--- Recent app logs (last \(lines.count)) ---\n\(lines.joined(separator: "\n"))"
    }

    /// Send now and Take back act on the same queue. Refresh before releasing the buttons
    /// when the computer's feed arrived ahead of its reply.
    func actOnQueue(_ m: ChatMessage, _ action: QueueActions.Action) {
        guard queueActions.begin(action, id: m.id, agents: m.toAgents) else { return }
        if action == .sendNow { Haptics.tap() }
        ask(action == .sendNow ? "It did not stop." : "It was not taken back.", {
            if action == .sendNow {
                guard m.toAgents.count == 1, let agent = m.toAgents.first else { return }
                try self.desk.sendQueuedNow(agent: agent, messageId: m.id)
            } else {
                try self.desk.unsend(messageId: m.id)
            }
        }) { _, wrong in
            self.refresh()
            self.queueActions.finish(m.id)
            if let wrong { self.notice = .error(wrong); return }
            guard action == .takeBack else { return }
            if !m.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                self.backInBox = m.text
                self.typeNow = true
            }
        }
    }

    /// Have its computer take over an agent he started in a terminal, so his words reach it as his own.
    func takeOver(_ agent: DeskMember) {
        Haptics.tap()
        tell("It was not taken over.") { try self.desk.takeOver(agent: agent.id) }
    }

    /// Send the words of one of his messages again, to another agent.
    func resend(_ m: ChatMessage, to agent: DeskMember) {
        tell("It was not sent.") { try self.desk.resend(messageId: m.id, agentId: agent.id) }
    }

    /// Something he attached, by its id, in the tray or gone with a message he sent while it was made ready.
    private func attached(_ item: UUID) -> TrayItem? {
        tray.first { $0.id == item } ?? sentFiles.first { $0.id == item }
    }
    /// Change something he attached, wherever it is now.
    private func change(_ item: UUID, _ edit: (inout TrayItem) -> Void) {
        if let i = tray.firstIndex(where: { $0.id == item }) { edit(&tray[i]) } else if let i = sentFiles.firstIndex(where: { $0.id == item }) { edit(&sentFiles[i]) }
    }

    /// The phone has made a picked photo or video ready (or could not): hand it to the desk under the id it gave
    /// it when he picked it. It goes with the message he sent it with, or, still in the tray, with his next one.
    /// `making` is which making-ready this was ([`TrayItem.making`]): one a newer trim has replaced is thrown away.
    @MainActor func prepared(_ item: UUID, _ made: Prepare.Made, source: URL?, making: UUID) {
        let file = try? made.get().0
        guard let now = attached(item) else {
            // he took it off while it was being made, or let go of the message it went with
            if let file { try? FileManager.default.removeItem(at: file) }
            if let source { try? FileManager.default.removeItem(at: source) }
            return
        }
        guard now.making == making else {
            // trimmed again meanwhile: the newer clip is the one that goes, and the source stays for it
            if let file { try? FileManager.default.removeItem(at: file) }
            return
        }
        change(item) { $0.source = source }
        let result = made
        let made: (URL, String, UIImage?)
        switch result {
        case .success(let got): made = got
        case .failure(let unmade):
            change(item) { $0.why = unmade.why }
            // the message it went with says why it was not delivered
            if let id = now.attachment { desk.attachUnmade(id: id, why: unmade.why) }
            return
        }
        change(item) { now in
            now.thumb = made.2
            now.photo = now.video || now.file != nil ? nil : made.0
        }
        let video = now.video
        Task { @MainActor in
            let look = await Self.look(of: made.0, thumb: made.2, video: video)
            // taken off, or trimmed again, while its look was made; one the desk never took says why in the tray
            guard let now = attached(item), now.making == making, let id = now.attachment else { return }
            do {
                try desk.attachMade(id: id, filePath: made.0.path, name: made.1, look: look)
            } catch {
                change(item) { $0.why = Self.words(for: error, else: "It was not sent.") }
            }
        }
    }

    /// How a file made ready to send looks: a picture of it kept beside it (the photo, or a video's first
    /// frame), its shape, and for a video how long it is. His line shows it so from the moment he sends it.
    /// Nothing when the phone has no picture of it.
    static func look(of file: URL, thumb: UIImage?, video: Bool) async -> DeskLook? {
        guard let thumb else { return nil }
        // a photo: the photo itself, as large as it was sent. The tray's small picture, kept here before, was all
        // the viewer had of one he sent, and showed it blurred
        if !video { return photoLook(of: file) }
        guard let data = thumb.jpegData(compressionQuality: 0.8) else { return nil }
        let still = file.appendingPathExtension("still.jpg")
        guard (try? data.write(to: still)) != nil else { return nil }
        let (width, height) = (thumb.size.width * thumb.scale, thumb.size.height * thumb.scale)
        let seconds = video ? (try? await AVURLAsset(url: file).load(.duration)).map(CMTimeGetSeconds) : nil
        return DeskLook(still: still.path, width: UInt32(width), height: UInt32(height), seconds: seconds.flatMap { $0.isFinite ? $0 : nil }, video: video)
    }

    /// A photo made ready to send, as his line and the viewer show it: the same photo, kept beside it under a name
    /// of its own (the file sent may be let go of once it is on his computer), and its size in pixels.
    nonisolated static func photoLook(of file: URL) -> DeskLook? {
        let still = file.appendingPathExtension("still.jpg")
        try? FileManager.default.removeItem(at: still)
        // a second name for the same file where the disk allows it, so nothing is copied; a copy where not
        guard (try? FileManager.default.linkItem(at: file, to: still)) != nil || (try? FileManager.default.copyItem(at: file, to: still)) != nil,
              let size = PictureLoader.pixels(still.path) else { return nil }
        return DeskLook(still: still.path, width: UInt32(size.width), height: UInt32(size.height), seconds: nil, video: false)
    }

    #if DEBUG
    /// Development only (`-airband.devPeerLine`): the demo as if he had two computers, its agents on the first,
    /// and the signup report written to an agent on the second.
    static func peered(_ view: inout DeskView) {
        guard var first = view.stations.first else { return }
        first.picture = .mini
        let pc = DeskComputer(id: "dev-pc", name: "PC", shape: first.shape, picture: .pc)
        view.stations = [first, pc]
        view.feed = view.feed.map { m in
            var m = m
            guard !m.his else { return m }
            m.writer.computer = first.id
            if m.id == "demo-line-signup" {
                m.reader = ChatWho(agent: nil, name: "web one", team: "web", badge: "W1", colour: 3, computer: pc.id)
                m.peer = ChatPeer(thread: "dev-thread", agents: [], writer: m.agent)
            }
            return m
        }
        // last, so it is on screen with the questions above it
        if let at = view.feed.firstIndex(where: { $0.peer != nil }) { view.feed.append(view.feed.remove(at: at)) }
    }
    /// Development only: pictures of this shape (`upright` a phone screenshot, `wide` the same on its side, `two`
    /// two screenshots) on what he says, made ready as he would attach them, so his line takes its shape as it
    /// would from his phone.
    static func pictured(_ m: ChatMessage, _ shape: String) -> ChatMessage {
        guard m.his, m.pictures.isEmpty, !m.text.isEmpty else { return m }
        var m = m
        m.pictures = (devPictures[shape] ?? []).enumerated().map { i, look in
            ChatPicture(id: "\(m.id)-picture-\(i)", width: look.width, height: look.height, onPhone: look.still, seconds: nil, sent: nil, video: nil)
        }
        return m
    }
    private static let devPictures: [String: [DeskLook]] = {
        func made(_ width: CGFloat, _ height: CGFloat, _ color: UIColor = .systemTeal) -> DeskLook? {
            let format = UIGraphicsImageRendererFormat.default()
            format.scale = 1
            let drawn = UIGraphicsImageRenderer(size: CGSize(width: width, height: height), format: format).image { c in
                color.setFill()
                c.fill(CGRect(x: 0, y: 0, width: width, height: height))
                UIColor.white.setFill()
                c.fill(CGRect(x: width * 0.1, y: height * 0.1, width: width * 0.8, height: height * 0.12))
            }
            guard let data = drawn.pngData(), let photo = Prepare.photo(data, number: 1) else { return nil }
            return photoLook(of: photo.0)
        }
        let upright = made(739, 1600), wide = made(1600, 739)
        // four, each its own color, as an agent sends a few screenshots at once: to swipe from one to the next
        let four = [UIColor.systemTeal, .systemOrange, .systemPurple, .systemGreen].compactMap { made(739, 1600, $0) }
        // a phone's screenshot at its full size, as an agent sends one
        let screenshot = made(1179, 2556, .systemIndigo)
        return ["upright": [upright].compactMap { $0 }, "wide": [wide].compactMap { $0 }, "two": [upright, upright].compactMap { $0 }, "four": four, "screenshot": [screenshot].compactMap { $0 }]
    }()
    /// Development only (`-airband.devAgentPicture <agent id>`): the newest line of that agent in the demo comes
    /// with a screenshot, as one an agent sent: fetched from his computer (`pictureFiles`), none of it his phone's.
    static func agentPictured(_ feed: [ChatMessage], _ agent: String) -> ([ChatMessage], [String: String]) {
        guard let at = feed.lastIndex(where: { !$0.his && $0.agent == agent }), feed[at].pictures.isEmpty, let shot = devPictures["screenshot"]?.first else { return (feed, [:]) }
        var feed = feed
        let id = "\(feed[at].id)-picture-0"
        feed[at].pictures = [ChatPicture(id: id, width: shot.width, height: shot.height, onPhone: nil, seconds: nil, sent: nil, video: nil)]
        return (feed, [id: shot.still])
    }
    #endif

    /// Stop sending something that is on its way, without taking it out of the tray.
    func dropUpload(_ id: String) { desk.detach(id: id) }

    /// Take one off again before it is sent.
    func detach(_ item: TrayItem) {
        if let id = item.attachment { desk.detach(id: id) }
        if let source = item.source { try? FileManager.default.removeItem(at: source) }
        if let copy = item.copy { try? FileManager.default.removeItem(at: copy.deletingLastPathComponent()) }
        tray.removeAll { $0.id == item.id }
    }

    /// One tap on a quick message: the feed shows its label and the agent gets the whole instruction. It goes to
    /// the message he picked, or to whoever the tower works out.
    func quick(_ q: QuickMessage) {
        desk.quick(label: q.label, text: q.text, re: nil, room: room, agent: only)
    }

    /// Set going again everyone who has stopped without finishing: in the team he is looking at, or everywhere.
    func poke() {
        Haptics.tap()
        let (core, r): (Desk, String?) = (desk, room)
        Self.deskQueue.async { core.poke(room: r) }
    }

    /// Fetch what the agent actually wrote. The core keeps it, and says while it is on its way and why when it
    /// could not be had (`view.whole`); asked again only after a failure.
    func loadFull(_ m: ChatMessage) {
        // one no model read is shown on one line: all of it, as it was laid out, is fetched too
        guard m.long || m.marks.contains(.unjudged) else { return }
        let (core, id): (Desk, String) = (desk, m.id)
        Self.deskQueue.async { core.openWhole(messageId: id) }
    }

    /// Open the whole conversation a message between agents on two of his computers is part of. The core
    /// fetches it and keeps it current while it is open (`view.thread`).
    func openThread(_ m: ChatMessage) {
        guard let peer = m.peer else { return }
        threadFrom = m.id
        openThread(id: peer.thread)
    }

    /// The same by the conversation's id: asked again after it could not be had.
    func openThread(id: String) {
        let core: Desk = desk
        Self.deskQueue.async { core.openThread(thread: id) }
    }

    func closeThread() {
        let core: Desk = desk
        Self.deskQueue.async { core.closeThread() }
    }

    /// Read one message aloud, by its id, as a call reads it: who said it, then its line in the chat's words.
    /// Whatever was being read is left off.
    func readAloud(_ message: String) {
        stopReading()
        reading = message
        DispatchQueue.global(qos: .userInitiated).async {
            let gone = Result { try self.desk.readQuestion(messageId: message) }
            DispatchQueue.main.async {
                if self.reading == message { self.reading = nil }
                if case .failure(let error) = gone { self.notice = .error(Self.words(for: error, else: "It was not read.")) }
            }
        }
    }

    func stopReading() {
        guard reading != nil else { return }
        reading = nil
        desk.stopReading()
        voice.hush(abandon: true)
    }

    /// The paired computers are known before a request leaves the phone.
    var accountStations: [StationAccounts] {
        #if DEBUG
        if Dev.number("devAccounts") > 0 { return Self.devAccounts(Dev.number("devAccounts")) }
        #endif
        return computers.map { c in
            accounts.first { $0.station == c.id } ?? StationAccounts(station: c.id, name: c.name, accounts: [], note: nil, checkedAt: 0)
        }
    }

    func storeAccounts(_ got: StationAccounts) {
        if let i = accounts.firstIndex(where: { $0.station == got.station }) {
            accounts[i] = got
        } else {
            accounts.append(got)
        }
    }

    /// Draw the computer's own list, then gather its usage. An older tower returns both together.
    func loadAccounts(station: String, fresh: Bool) {
        #if DEBUG
        if Dev.number("devAccounts") > 0 { return }
        #endif
        guard paired, accountReads[station] == nil, switching?.station != station else { return }
        accountReadProblems[station] = nil
        // A full read may return local names while the tower finishes gathering usage.
        // Read its cache afterwards without starting another provider check: often at first, since a tower
        // from 0.9.120 on gives each tool's usage as that tool answers, and the list fills in as they come.
        let cacheDelays = [1, 2, 2, 3, 5, 8, 13]
        // A read that fails is asked again twice before he is told: a busy computer or a relay that turned one
        // request away usually answers the next.
        var failed = 0
        func fetchAccounts(namesOnly: Bool, cacheAttempt: Int = 0) {
            let read = UUID()
            accountReads[station] = read
            // A computer on an old tower, or a lost connection, may answer after the
            // screen has given up. Only this phase of this request may change the list.
            let deadline = Task { @MainActor [weak self] in
                try? await Task.sleep(for: .seconds(namesOnly ? 12 : 15))
                guard !Task.isCancelled, let self, self.accountReads[station] == read else { return }
                self.accountReadProblems[station] = namesOnly && cacheAttempt == 0
                    ? "The computer didn’t answer. Check its connection and try again."
                    : "Usage didn’t arrive. Refresh to try again."
                self.accountReads[station] = nil
            }
            ask("This computer’s accounts could not be read.", {
                try self.desk.computerAccounts(station: station, namesOnly: namesOnly, fresh: fresh && !namesOnly)
            }) { got, wrong in
                deadline.cancel()
                guard self.accountReads[station] == read else { return }
                if let got {
                    let waitingForUsage = (!namesOnly || cacheAttempt > 0) && got.checkedAt == 0
                    if !waitingForUsage || !got.accounts.isEmpty {
                        self.storeAccounts(got)
                    }
                    if waitingForUsage {
                        if cacheAttempt < cacheDelays.count {
                            Task { @MainActor [weak self] in
                                try? await Task.sleep(for: .seconds(cacheDelays[cacheAttempt]))
                                guard self?.accountReads[station] == read else { return }
                                fetchAccounts(namesOnly: true, cacheAttempt: cacheAttempt + 1)
                            }
                            return
                        }
                        self.accountReadProblems[station] = got.note ?? "Usage didn’t arrive. Refresh to try again."
                    } else if namesOnly && cacheAttempt == 0 && (got.checkedAt == 0 || fresh) {
                        fetchAccounts(namesOnly: false)
                        return
                    }
                } else if failed < 2 {
                    failed += 1
                    Task { @MainActor [weak self] in
                        try? await Task.sleep(for: .seconds(3))
                        guard self?.accountReads[station] == read else { return }
                        fetchAccounts(namesOnly: namesOnly, cacheAttempt: cacheAttempt)
                    }
                    return
                } else {
                    self.accountReadProblems[station] = wrong
                }
                self.accountReads[station] = nil
            }
        }
        fetchAccounts(namesOnly: true)
    }

    /// Move one computer's sessions to another of its accounts. Everything about how is the tower's business.
    func useAccount(_ station: String, _ a: AccountEntry) {
        guard switching == nil, !a.live else { return }
        accountReads[station] = nil
        accountReadProblems[station] = nil
        switching = Switching(station: station, account: a.id)
        accountsProblem[station] = nil
        ask("It did not switch.", { try self.desk.useAccount(station: station, harness: a.harness, id: a.id) }) { now, wrong in
            self.switching = nil
            self.accountsProblem[station] = wrong
            if let now { self.storeAccounts(now) } else { self.loadAccounts(station: station, fresh: false) }
        }
    }

    /// Rename a team, by its room. Its room stays the same, so whoever was looking at it still is.
    func renameTeam(_ room: DeskRoom, to name: String) {
        // what the computer will call it, by the core's rule: the one place a team's name is cleaned
        let name = teamName(written: name)
        guard !name.isEmpty, name != room.name else { return }
        ask("It was not renamed.", { try self.desk.renameTeam(room: room.id, to: name) }) { _, wrong in
            if let wrong { self.notice = .error(wrong) }
        }
    }

    /// Draw a team, by its room, in another of the team colours: kept on this device, for everything drawn in it.
    func recolourTeam(_ room: String, _ colour: UInt8) {
        tell("Its color did not change.") { try self.desk.recolourTeam(room: room, colour: colour) }
    }

    /// Read a team's org structure, roles, and allowed channels, along with its live agents.
    func teamOrg(room: String, done: @escaping (DeskTeamOrg?, String?) -> Void) {
        ask("Couldn\u{2019}t read this team\u{2019}s org.", { try self.desk.teamOrg(room: room) }, then: done)
    }

    /// Save a team's org structure, roles, and allowed channels.
    func saveTeamOrg(room: String, org: DeskTeamOrg, done: @escaping (String?) -> Void) {
        ask("It was not saved.", { try self.desk.saveTeamOrg(room: room, org: org) }) { _, wrong in done(wrong) }
    }

    /// Give an agent a name of its own. Nothing typed, or the name it has, changes nothing; what its computer
    /// says against the name goes to the line at the foot of the chat.
    func renameAgent(_ agent: String, to typed: String, was: String) {
        let name = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty, name != was else { return }
        ask("It was not renamed.", { try self.desk.renameAgent(agent: agent, to: name) }) { _, wrong in
            if let wrong { self.notice = .error(wrong) }
        }
    }

    /// Put an agent in another team: a room on screen, or a new team of the name he typed.
    /// Move an agent to another team. What stopped it, in the core's words, goes to `refused` when given (the
    /// list of agents says it where he dragged), else to the line at the foot of the chat.
    func moveAgent(_ agent: DeskMember, to pick: DeskTeamPick, refused: ((String) -> Void)? = nil) {
        if case .new(let name) = pick, teamName(written: name).isEmpty { return }
        ask("It did not move.", { try self.desk.moveAgent(agent: agent.id, to: pick) }) { _, wrong in
            guard let wrong else { return }
            if let refused { refused(wrong) } else { self.notice = .error(wrong) }
        }
    }

    /// Play a video: the core says where it plays from, the phone or his computer, and how fetching it stands
    /// (`view.videos`); asked again only after a failure.
    func openVideo(_ m: ChatMessage, _ video: ChatVideo) {
        let (core, id): (Desk, String) = (desk, m.id)
        Self.deskQueue.async { core.openVideo(messageId: id, video: video) }
    }

    /// Check off the main thread whether a video is already cached on disk (also marks it ready in `view.videos`
    /// so Save/Share sees it immediately).
    func cachedVideo(_ m: ChatMessage, _ video: ChatVideo, done: @escaping @MainActor (String?) -> Void) {
        let (core, id): (Desk, String) = (desk, m.id)
        Self.deskQueue.async {
            let path = core.videoCached(messageId: id, video: video)
            DispatchQueue.main.async { done(path) }
        }
    }

    /// Build a streaming `VideoStreamLoader` backed by `Desk::video_slice` so `AVPlayer` starts playing
    /// fast-start videos after the first few 120 KiB chunks while caching the file to disk as it plays.
    func makeVideoStream(
        _ m: ChatMessage,
        _ video: ChatVideo,
        onCached: @escaping @MainActor (String) -> Void = { _ in },
        onError: @escaping @MainActor (String) -> Void
    ) -> VideoStreamLoader {
        let (core, messageId): (Desk, String) = (desk, m.id)
        return VideoStreamLoader(
            videoId: video.id,
            fetch: { offset, length in
                let slice = try core.videoSlice(messageId: messageId, video: video, offset: offset, length: length)
                return VideoRangeChunk(data: slice.data, total: slice.total, cachedPath: slice.cachedPath)
            },
            onCancel: {
                core.cancelVideoStream(videoId: video.id)
            },
            onCached: onCached,
            onError: onError
        )
    }

    /// Open a file an agent sent him: the core fetches it from his computer and keeps it, saying how that stands
    /// (`view.files`); asked again only after a failure.
    func openFile(_ m: ChatMessage, _ file: ChatFile) {
        let (core, id): (Desk, String) = (desk, m.id)
        Self.deskQueue.async { core.openFile(messageId: id, file: file) }
    }

    /// Fetch a picture, once. The core keeps the file, so after the first time this is immediate and works offline.
    func loadPicture(_ m: ChatMessage, _ p: ChatPicture) {
        guard pictureFiles[p.id] == nil, !fetching.contains(p.id) else { return }
        fetching.insert(p.id)
        fetch.async {
            let path = try? self.desk.picture(messageId: m.id, pictureId: p.id)
            DispatchQueue.main.async {
                self.fetching.remove(p.id) // a failed fetch is tried again the next time it is on screen
                if let path { self.pictureFiles[p.id] = path }
            }
        }
    }

    @MainActor func setCalling(_ on: Bool) async {
        if on, let missing = await voice.authorize() {
            notice = Notice(text: missing, level: .warning, action: .openMicrophoneSettings)
            return
        }
        applyCalling(on)
    }

    /// After microphone permission, change the call before the scene can disconnect.
    @MainActor func applyCalling(_ on: Bool) {
        guard calling != on else { return }
        if on { voice.goOnDuty() }
        // off: the core is told first, so it hands over no more sound, and then what is playing is cut
        desk.setCallMode(on: on)
        if !on { voice.goOffDuty() }
        refresh()
    }

    /// The big button: he wants to say something now. It is the answer to the message he picked, if he picked one;
    /// otherwise the tower works out who it is for, in the room he is looking at or among everyone.
    /// The microphone stays open until he taps again, however long he pauses: that second tap sends what he
    /// said. Nothing is ever sent because he stopped talking.
    @MainActor func talk(about message: ChatMessage? = nil) async {
        await talk(re: message?.id)
    }
    /// The same, about a message known by its id: what he says answers it. The core says whether the
    /// microphone opens or closes; the phone's audio follows it. Returns what the core said, nothing when it
    /// was not asked: the screen hears of it a moment later, so a caller that must know now goes by this.
    @MainActor @discardableResult func talk(re message: String?, fromCar: Bool = false) async -> MicTap? {
        // Not while the core says it stays shut: the listening model he chose is getting ready and no backup can
        // hear him meanwhile. Closing it is always let through.
        if view.mic == .shut, !micOpens { explainMicWait(); return nil }
        if view.mic == .shut {
            guard await micAllowed(), !Task.isCancelled, view.mic == .shut else { return nil }
        }
        #if os(iOS)
        // The core can start recording before talk returns.
        if view.mic == .shut { voice.prepareForMicTap() }
        #endif
        // `message`: he is looking at something of one agent's (a picture, say) and this is about that
        // the message he picked, when he names none: the core's
        let (core, r, a): (Desk, String?, String?) = (desk, room, only)
        let tap = await Task.detached(priority: .userInitiated) { core.talk(re: message, room: r, agent: a) }.value
        follow(tap, fromCar: fromCar)
        return tap
    }

    func explainMicWait() {
        notice = .warning(micReadying?.line ?? "The listening model is getting ready. Try the microphone again shortly.")
    }

    /// The phone's own leave to use the microphone, which only the system gives: asked for before the first
    /// time. When it is not given he is told, and nothing opens.
    @MainActor func micAllowed() async -> Bool {
        guard AVAudioApplication.shared.recordPermission != .granted, let missing = await voice.authorize() else { return true }
        notice = Notice(text: missing, level: .warning, action: .openMicrophoneSettings)
        return false
    }

    /// The phone's audio follows what the core said of the microphone.
    @MainActor func follow(_ tap: MicTap, fromCar: Bool = false) {
        switch tap {
        case .opened:
            // capturing at once, on its own queue: the screen does not wait for it. With the app in front of him
            // the phone is in his hand, and its own microphone is the one used
            hearing = ""
            #if os(iOS)
            voice.openMic(onScreen: !fromCar && UIApplication.shared.applicationState == .active)
            #else
            // he pressed it at the Mac (the window, the menu bar or Option-Space from another app): he is at it,
            // so its own microphone, as the phone in his hand
            voice.openMic(onScreen: true)
            // the listening model, let go after a quiet while, is loading again as he starts to speak
            ownListening.warm()
            #endif
            stopReading()
        case .closed:
            hearing = ""
            voice.closeMic()
        case .nothing:
            break
        }
        clearGestureHolds()
        refresh()
    }

    /// He took back what he was saying: the microphone closes and nothing is sent. Returns what had been heard,
    /// for when he wants to finish it by hand.
    /// The keyboard while he talks: the microphone closes, and what he said comes to the box once it is made
    /// out (`view.composer.intoBox`). Nothing is sent, and his words show where they will go meanwhile.
    @MainActor func recordToKeyboard() {
        follow(desk.recordToKeyboard())
    }
    /// What he said is in the box: the core lets go of its recording.
    func inBox(_ words: DeskIntoBox) {
        desk.inBox(turn: words.turn)
    }

    @discardableResult func cancelTalk() -> String {
        let heard = hearing
        voice.closeMic()
        hearing = ""
        if view.mic != .shut { view.mic = .shut }
        clearGestureHolds()
        let core: Desk = desk
        Self.deskQueue.async {
            core.cancelTalk()
            DispatchQueue.main.async { [weak self] in self?.refresh() }
        }
        return heard
    }

    /// His words could not be placed and he has said who they are for, or let them go.
    func choose(_ choice: DeskChoice?) {
        let action: AnswerActions.AskAction = choice.map { .agent($0.id) } ?? .drop
        guard answerActions.beginAsk(action) else { return }
        Haptics.tap()
        if choice == nil { view.asking = nil }
        let core: Desk = desk
        fetch.async {
            if let choice { core.choose(agent: choice.id) } else { core.dropAsk() }
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.refresh { self.answerActions.finishAsk() }
            }
        }
    }

    /// His held words go to every agent his computer read them as for (`DeskAsk.all`).
    func chooseAll() {
        guard answerActions.beginAsk(.all) else { return }
        Haptics.tap()
        let core: Desk = desk
        fetch.async {
            core.chooseAll()
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.refresh { self.answerActions.finishAsk() }
            }
        }
    }
}

#if DEBUG
extension RadioModel {
    /// Development only: pretend accounts on the demo's computers, for a screenshot of the accounts page.
    static func devAccounts(_ count: Int) -> [StationAccounts] {
        let computers = Array([("demo-mini", "Mac mini"), ("demo-laptop", "MacBook Air")].prefix(count))
        let soon = UInt64(Date().addingTimeInterval(3 * 3600).timeIntervalSince1970 * 1000)
        let later = UInt64(Date().addingTimeInterval(4 * 86400).timeIntervalSince1970 * 1000)
        func limits(_ day: Double, _ week: Double) -> [AccountLimit] {
            [AccountLimit(name: "5 hours", used: day, resetsAt: soon), AccountLimit(name: "week", used: week, resetsAt: later)]
        }
        func entry(_ id: String, _ harness: String, _ label: String, live: Bool, _ l: [AccountLimit]) -> AccountEntry {
            AccountEntry(id: id, harness: harness, label: label, who: .known, live: live, limits: l, problem: nil, limitsFrom: nil)
        }
        return computers.enumerated().map { i, c in
            StationAccounts(station: c.0, name: c.1, accounts: [
                entry("work", "claude-code", "work@example.com", live: i == 0, limits(0.42, 0.81)),
                entry("home", "claude-code", "home@example.com", live: i != 0, limits(0.08, 1)),
                entry("codex", "codex", "home@example.com", live: true, limits(0.15, 0.3)),
            ], note: nil, checkedAt: 0)
        }
    }
}
#endif

/// What opened the New agent card: the team it was opened from, by its room id, or nothing.
struct NewAgentAsk: Identifiable {
    let id = UUID()
    let room: String?
    /// It is Agent Builder's card (New agent), not New chat's.
    var helper = false
}

/// What opened a team's Org & comms sheet.
struct TeamOrgAsk: Identifiable {
    let id = UUID()
    let room: DeskRoom
}

/// What opened a named agent's Edit agent sheet.
struct EditAgentAsk: Identifiable {
    let id = UUID()
    let name: String
    let sessionId: String?
    var definedId: String? = nil
}
