// What the phone is told by a notification from his computer, a Mac is told by the core as it runs: nothing wakes
// a Mac app (it has no address to be woken at), and it is running whenever it could show one. So the core says,
// from the chat as the Mac has it, which lines to show and which to take down (`Desk.notices`), each as the phone
// would open it from its push, and it is shown the way the phone's extension shows one (Shared/Opening.swift):
// the same words, buttons, thread and level, and an answer given on it goes the same way (Sources/Push.swift).
// While he is on a call, each agent waiting on him also has a notification of its own with Answer, in place of
// the phone's lock screen banner. The Dock's number, and the Mac kept awake during a call, are here too.
import AppKit
import UserNotifications

extension RadioModel {
    /// After the desk's view changed: what the core says to show, and to take down, as notifications.
    func syncNotices() {
        let now = desk.notices(inFront: watching())
        let center = UNUserNotificationCenter.current()
        if !now.takeDown.isEmpty { center.removeDeliveredNotifications(withIdentifiers: now.takeDown) }
        for note in now.show { MacNotices.show(note) }
    }

    /// While he is on a call, each agent waiting on him has a notification that answers it aloud; each comes down
    /// when the agent has its answer or the call ends. Who is waiting, and what each says, is the core's.
    func syncBanners() {
        let waiting = view.banners
        let center = UNUserNotificationCenter.current()
        let gone = MacNotices.waiting.filter { id in !waiting.contains { $0.agent == id } }
        if !gone.isEmpty {
            center.removeDeliveredNotifications(withIdentifiers: gone.map(MacNotices.waitingId))
            MacNotices.waiting.subtract(gone)
        }
        for agent in waiting where !MacNotices.waiting.contains(agent.agent) {
            MacNotices.waiting.insert(agent.agent)
            let content = UNMutableNotificationContent()
            content.title = Words.needsYou(agent.callsign)
            content.body = agent.line
            content.sound = .default
            content.interruptionLevel = .timeSensitive
            content.categoryIdentifier = NoticeButtons.waiting
            content.userInfo = [noticeCarryKey(): noticeCarry(carry: .waiting(agent: agent.agent))]
            MacNotices.attachBadge(agent.badge, colour: member(agent.agent)?.team.colour, to: content)
            center.add(UNNotificationRequest(identifier: MacNotices.waitingId(agent.agent), content: content, trigger: nil))
        }
    }

    /// The Mac's share of a view that changed: the Dock's number and staying awake during a call.
    func followOnMac(_ now: DeskView) {
        // the agents waiting on him over all his computers, as the core counts them; none, no number
        let count = now.badge ?? 0
        MacNotices.dockLabel = count > 0 ? String(count) : nil
        MacNotices.stayAwake(now.calling)
    }
}

enum MacNotices {
    /// The Dock's number. Kept, and put on the Dock once the app has one: the first view comes before that.
    @MainActor static var dockLabel: String? {
        didSet { putOnDock() }
    }
    @MainActor static func putOnDock() {
        guard let app = NSApp, app.dockTile.badgeLabel != dockLabel else { return }
        app.dockTile.badgeLabel = dockLabel
    }
    /// The agents with a notification up for the call, by id.
    @MainActor static var waiting: Set<String> = []
    static func waitingId(_ agent: String) -> String { "waiting." + agent }

    /// Held while a call is on: what arrives is read aloud, so the Mac does not go to sleep under him.
    @MainActor private static var awake: NSObjectProtocol?
    @MainActor static func stayAwake(_ on: Bool) {
        if on, awake == nil {
            awake = ProcessInfo.processInfo.beginActivity(options: [.idleSystemSleepDisabled], reason: "A call is on")
        } else if !on, let held = awake {
            ProcessInfo.processInfo.endActivity(held)
            awake = nil
        }
    }

    /// Show one the core said to: dressed as the phone's extension dresses one, with the agent's badge beside it.
    /// Newer words for one already shown go in its place, and nowhere once he has put it away.
    static func show(_ note: OpenedNotice) {
        let center = UNUserNotificationCenter.current()
        let post = {
            let content = UNMutableNotificationContent()
            content.sound = .default
            attachBadge(note.badge, colour: note.colour, to: content)
            Opening.dress(content, note) { shown, _ in
                center.add(UNNotificationRequest(identifier: note.tag, content: shown, trigger: nil))
            }
        }
        guard note.replacing else { return post() }
        center.getDeliveredNotifications { delivered in
            if delivered.contains(where: { $0.request.identifier == note.tag }) { post() }
        }
    }

    /// The agent's badge as the picture beside a notification: its two characters on its team's colour. The
    /// system takes the file it is given; none when it cannot be made.
    static func attachBadge(_ badge: String, colour: UInt8?, to content: UNMutableNotificationContent) {
        guard !badge.isEmpty, let png = badgeImage(badge, colour: colour) else { return }
        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".png")
        guard (try? png.write(to: file)) != nil, let picture = try? UNNotificationAttachment(identifier: "badge", url: file) else { return }
        content.attachments = [picture]
    }
}
