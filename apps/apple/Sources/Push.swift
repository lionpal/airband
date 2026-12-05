// Notifications, on the app's side: asking for them once he has paired, giving each computer the phone's address,
// and sending an answer he gives on a notification. What deserves a notification is the tower's decision, and
// what it says is opened by the notification extension (Notify/); nothing is decided here.
import SwiftUI
#if os(iOS)
import UIKit
#else
import AppKit
#endif
import UserNotifications

final class Push: NSObject, ObservableObject, UNUserNotificationCenterDelegate {
    static let shared = Push()
    /// He said no to notifications: the pairing page offers the way to the phone's settings.
    @Published var denied = false

    override init() {
        super.init()
        // he is looking at the chat: what the notifications said is in front of him
        #if os(iOS)
        let active = UIApplication.didBecomeActiveNotification
        #else
        let active = NSApplication.didBecomeActiveNotification
        #endif
        NotificationCenter.default.addObserver(forName: active, object: nil, queue: .main) { _ in
            UNUserNotificationCenter.current().removeAllDeliveredNotifications()
        }
    }

    /// Called at every launch once a computer is paired, and when one is added. Asks him the first time; after
    /// that only asks Apple for the phone's address, which can change.
    func setUp() {
        #if DEBUG
        // development only: `-airband.devNoPush YES` leaves the question about notifications unasked, for a screenshot
        if Dev.flag("devNoPush") { return }
        #endif
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        NoticeButtons.register()
        center.getNotificationSettings { settings in
            switch settings.authorizationStatus {
            case .notDetermined:
                center.requestAuthorization(options: Self.asked) { granted, _ in
                    DispatchQueue.main.async {
                        self.denied = !granted
                        if granted { Self.askAddress() }
                    }
                }
            case .denied: DispatchQueue.main.async { self.denied = true }
            default:
                // allowed before the icon badge was asked for: asked once more with it, which the system answers
                // without asking him again when it will not (he can turn badges on in Settings)
                if settings.badgeSetting == .notSupported { center.requestAuthorization(options: Self.asked) { _, _ in } }
                DispatchQueue.main.async {
                    self.denied = false
                    Self.askAddress()
                }
            }
        }
    }

    /// What notifications are asked to do: show, sound, and number the icon with the agents waiting on him.
    private static let asked: UNAuthorizationOptions = [.alert, .sound, .badge]

    /// The number on the app's icon: the agents waiting on him over all his computers, as the core counts them.
    static func setBadge(_ count: UInt32) {
        UNUserNotificationCenter.current().setBadgeCount(Int(count))
    }

    /// Ask Apple for the address the phone is woken at. A Mac app is not woken: it is running, or he opened it
    /// and it reads what is new then, so it asks for none, and is shown what it is told while it runs.
    private static func askAddress() {
        #if os(iOS)
        UIApplication.shared.registerForRemoteNotifications()
        #endif
    }

    /// With the app in front the chat already shows it: the core says which are worth a banner there.
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) {
        done(noticeInFront(carry: Self.carry(notification.request.content.userInfo)) ? [.banner, .sound] : [])
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void) {
        let carry = Self.carry(response.notification.request.content.userInfo)
        // a tap on the notification itself has no button; what to do is the core's
        let action = response.actionIdentifier == UNNotificationDefaultActionIdentifier ? nil : response.actionIdentifier
        // the system calls this on the main thread
        let model = MainActor.assumeIsolated { RadioModel.shared }
        let todo = noticeResponse(carry: carry, action: action, typed: (response as? UNTextInputNotificationResponse)?.userText)
        // he came from a notification: the list of his agents has no part in it, so it is closed
        if case .nothing = todo {} else { MainActor.assumeIsolated { model.showAgents(false) } }
        switch todo {
        case .open(let station, let message, let rev, let room, let agent, let from, let words):
            // open on that message, once the chat has caught up to it, in the notification's words until then
            DispatchQueue.main.async {
                model.openMessage(station: station, message: message, rev: rev, room: room, agent: agent, from: from, words: words)
                done()
            }
            return
        case .look(let room, let agent):
            DispatchQueue.main.async {
                model.look(room: room, agent: agent)
                done()
            }
            return
        case .answerAloud(let agent):
            DispatchQueue.main.async {
                model.answer(agent)
                done()
            }
            return
        case .nothing: return done()
        case .answer, .whoFor: break
        }
        // what is sent, and what the app says of it: his answer to a question, or his pick of who his words are for
        let (room, agent, text, notice): (String, String, String, String)
        let send: () -> AnswerOutcome
        switch todo {
        case .answer(let station, let message, let inRoom, let of, let words, let tapped, let under):
            (room, agent, text, notice) = (inRoom, of, words, under)
            send = { model.answerNow(station: station, message: message, text: words, tapped: tapped) }
        case .whoFor(let station, let held, let picked, let under):
            let member = MainActor.assumeIsolated { model.member(picked) }
            (room, agent, text, notice) = (member?.team.id ?? "", picked, "", under)
            send = { model.answerWhoForNow(station: station, held: held, agent: picked) }
        default: return done()
        }
        // what the agent is called now: the notification carries only its id
        let called = MainActor.assumeIsolated { model.member(agent)?.agent.callsign }
        // the system allows some seconds for this with the app behind the lock screen. When they run out
        // before the core has an answer, he is told it is still on its way, and the work is let go
        let finish = Once()
        #if os(iOS)
        var task = UIBackgroundTaskIdentifier.invalid
        let end = {
            finish.run {
                done()
                UIApplication.shared.endBackgroundTask(task)
            }
        }
        // one notice for this answer (`notice`): what is said later replaces what was said before it
        task = UIApplication.shared.beginBackgroundTask(withName: "answer") {
            Self.say(notice, answerNotice(outcome: nil, callsign: called, text: text), room: room, agent: agent)
            end()
        }
        #else
        // a Mac app is not stopped behind a lock screen: it waits as long as the core takes
        let end = { finish.run { done() } }
        #endif
        DispatchQueue.global(qos: .userInitiated).async {
            // what became of it, with the words he is told, comes from the core
            let outcome = send()
            if let told = answerNotice(outcome: outcome, callsign: called, text: text) {
                Self.say(notice, told, room: room, agent: agent)
            } else {
                // it went: a "still sending" said meanwhile is taken back
                UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: [notice])
            }
            DispatchQueue.main.async { end() }
        }
    }

    /// What a notification carries, as text for the core: its record, or, for one shown before the record had a
    /// version, everything kept with it as one JSON object, which the core reads as version 0.
    static func carry(_ info: [AnyHashable: Any]) -> String? {
        if let carry = info[noticeCarryKey()] as? String { return carry }
        let plain = info.reduce(into: [String: Any]()) { all, kept in
            if let name = kept.key as? String, JSONSerialization.isValidJSONObject([kept.value]) { all[name] = kept.value }
        }
        return (try? JSONSerialization.data(withJSONObject: plain)).flatMap { String(data: $0, encoding: .utf8) }
    }

    /// Something done once, whichever thread asks first.
    private final class Once: @unchecked Sendable {
        private let lock = NSLock()
        private var done = false
        func run(_ work: () -> Void) {
            lock.lock()
            let first = !done
            done = true
            lock.unlock()
            if first { work() }
        }
    }

    /// Tell him, where he gave the answer, what became of it. A tap opens the app on that agent.
    /// `notice` names it: a later one of the same name takes its place.
    private static func say(_ notice: String, _ told: AnswerNotice?, room: String, agent: String) {
        guard let told else { return }
        let content = UNMutableNotificationContent()
        content.title = told.title
        content.body = told.body
        content.sound = .default
        content.categoryIdentifier = NoticeButtons.failed
        content.userInfo = [noticeCarryKey(): noticeCarry(carry: .told(room: room, agent: agent))]
        UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: notice, content: content, trigger: nil))
    }
}
