// What the notification extension does with a notification, in one place the app's tests can run too: open it
// with the pairing that sealed it (the Rust core does), fill in who it is from, what it says, the agent's
// badge and the buttons, and say how it is to be shown, for the shared folder's record (`keep`). What cannot be
// opened is shown as the push service delivered it, in the same few words for every notification, and why is
// said beside it. Something is always shown for a message; a count alone, or what an older computer sends when a
// line is no longer news, shows nothing, and no notification already shown is ever taken down: they are his
// history. Each one says how many agents wait on him on its computer: the icon badge is set to that added to the
// last count of each of his other computers, before it is handed over.
import Intents
import UserNotifications

enum Opening {
    /// Open `request` and hand over what to show, once, with how it is shown.
    static func open(_ request: UNNotificationRequest, show handOver: @escaping (UNNotificationContent, NoticeHow) -> Void) {
        let sealed = request.content.userInfo["sealed"] as? String
        let opening: NoticeOpening
        switch Keychain.links() {
        case .failed(let status): opening = .plain(why: .keysUnreadable(status: status))
        case .none: opening = openNotice(links: [], sealed: sealed, colours: [:])
        case .found(let links): opening = openNotice(links: links, sealed: sealed, colours: Together.teamColours())
        }
        // the tile learns of it here too, when the app may not be running
        Opening.tile(opening)
        // and the chat: what it says is on screen the moment the app opens, before the computer is asked
        _ = Together.folder?.keepArrived(opening: opening, at: UInt64(Date().timeIntervalSince1970 * 1000))
        // and the icon badge: the agents waiting on him over all his computers, set before it is handed over, as
        // the extension may be stopped once it is. Left as it is when the notification says no count
        let badge = Together.folder?.keepAskingHeard(opening: opening)
        let hand: (UNNotificationContent, NoticeHow) -> Void = { content, how in
            guard let badge else { return handOver(content, how) }
            UNUserNotificationCenter.current().setBadgeCount(Int(badge)) { _ in handOver(content, how) }
        }
        let note: OpenedNotice
        switch opening {
        case .plain(let why): return hand(request.content, .plain(why: why))
        case .withdrawn(let message, _, let why, _):
            // an older computer says the message is no longer news: what was shown for it stays, and nothing is shown
            return hand(UNNotificationContent(), .withdrawn(message: message, why: why))
        case .counted:
            return hand(UNNotificationContent(), .counted)
        case .opened(let opened): note = opened
        }
        guard note.replacing else { return show(request, note, hand) }
        // newer words for one already shown: in its place, quietly, and nothing at all once he has put it away
        UNUserNotificationCenter.current().getDeliveredNotifications { delivered in
            guard delivered.contains(where: { $0.request.identifier == note.tag }) else { return hand(UNNotificationContent(), .notReplaced(message: note.message)) }
            show(request, note, hand)
        }
    }

    /// Show an opened notification: its sender, words, badge and buttons, at the level the core gave it.
    private static func show(_ request: UNNotificationRequest, _ note: OpenedNotice, _ hand: @escaping (UNNotificationContent, NoticeHow) -> Void) {
        // a notification's content copies as one that can be changed; were it ever not to, it is shown as it came,
        // and the core is told it was not opened
        guard let content = request.content.mutableCopy() as? UNMutableNotificationContent else {
            return hand(request.content, .plain(why: .notChangeable))
        }
        let opened = NoticeHow.opened(message: note.message, buttons: note.buttons, permission: note.permission)
        dress(content, note) { shown, registered in hand(shown, registered ? opened : .answersNotRegistered(message: note.message)) }
    }

    /// An opened notification's sender, words, badge, buttons and level, put on `content`, then handed over with
    /// whether its buttons are registered. The phone's extension does this to what a push brought; a Mac, which
    /// has no push, to a notification of its own (`Desk.notices`, Mac/Notices.swift).
    static func dress(_ content: UNMutableNotificationContent, _ note: OpenedNotice, then done: @escaping (UNNotificationContent, Bool) -> Void) {
        content.title = note.title
        content.subtitle = note.subtitle
        content.body = note.body
        content.threadIdentifier = note.thread
        // added to what came, not in place of it: the system needs its own part of a notification left alone.
        // What it carries for when he acts on it is the core's, as one versioned text under one name
        content.userInfo.merge([noticeCarryKey(): noticeCarry(carry: noticeCarryOf(notice: note))]) { _, mine in mine }
        content.categoryIdentifier = NoticeButtons.name(for: note.buttons, options: note.options)
        // how hard it breaks in on him, as the core decided from what the notification is
        switch note.level {
        case .timeSensitive: content.interruptionLevel = .timeSensitive
        case .active: content.interruptionLevel = .active
        // in place of one he was woken for already: no sound, no banner, screen left dark
        case .passive:
            content.interruptionLevel = .passive
            content.sound = nil
        }
        let picture = badgeImage(note.badge, colour: note.colour)
        // a question's own answers have to be registered as buttons before it is shown. Where they could not
        // be, it carries the reply box alone: no button there stands for an answer it does not give
        guard note.buttons == .answers else { return done(fromAgent(content, note, picture) ?? content, true) }
        NoticeButtons.register(adding: note.options) { registered in
            if !registered { content.categoryIdentifier = NoticeButtons.reply }
            done(fromAgent(content, note, picture) ?? content, registered)
        }
    }

    /// What came to the app in the background (a count of the agents waiting on him, or what an older computer
    /// sends when a line is no longer news): the tile, the chat kept for the app and the icon badge take it, and
    /// nothing is shown. False when it carried nothing this phone opens, or nothing of that kind.
    static func heardInBackground(_ userInfo: [AnyHashable: Any], done: @escaping (Bool) -> Void) {
        guard case .found(let links) = Keychain.links() else { return done(false) }
        let opening = openNotice(links: links, sealed: userInfo["sealed"] as? String, colours: [:])
        switch opening {
        case .counted, .withdrawn: break
        case .opened, .plain: return done(false)
        }
        Opening.tile(opening)
        _ = Together.folder?.keepArrived(opening: opening, at: UInt64(Date().timeIntervalSince1970 * 1000))
        guard let badge = Together.folder?.keepAskingHeard(opening: opening) else { return done(true) }
        UNUserNotificationCenter.current().setBadgeCount(Int(badge)) { _ in done(true) }
    }

    /// What an opened notification changes on the tile (the core decides), drawn again when what it shows changed.
    static func tile(_ opening: NoticeOpening) {
        guard let folder = Together.folder else { return }
        let redraw = folder.tileHeard(opening: opening)
        Board.protect(folder.tilePath())
        if redraw { Board.redraw() }
    }

    /// How a notification was shown, kept for the connection record once it has been handed to the system.
    static func keep(_ how: NoticeHow) {
        _ = Together.folder?.keepNotice(shown: NoticeShown(at: UInt64(Date().timeIntervalSince1970 * 1000), how: how))
    }

    /// As a message from a person: the agent's name as the sender and its badge where a contact's picture goes.
    /// Needs Apple's Communication Notifications capability; without it this gives nothing and the name stands alone.
    private static func fromAgent(_ content: UNMutableNotificationContent, _ note: OpenedNotice, _ picture: Data?) -> UNNotificationContent? {
        guard Bundle.main.object(forInfoDictionaryKey: "AirbandCommunication") as? String == "YES", let picture else { return nil }
        let who = note.thread
        let name = note.subtitle.isEmpty ? note.title : note.title + " · " + note.subtitle
        let sender = INPerson(personHandle: INPersonHandle(value: who, type: .unknown), nameComponents: nil, displayName: name, image: INImage(imageData: picture), contactIdentifier: nil, customIdentifier: who)
        let intent = INSendMessageIntent(recipients: nil, outgoingMessageType: .outgoingMessageText, content: note.body, speakableGroupName: nil, conversationIdentifier: who, serviceName: nil, sender: sender, attachments: nil)
        let interaction = INInteraction(intent: intent, response: nil)
        interaction.direction = .incoming
        interaction.donate(completion: nil)
        guard let shown = try? content.updating(from: intent) else { return nil }
        return shown
    }
}
