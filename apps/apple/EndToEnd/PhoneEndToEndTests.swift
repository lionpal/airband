// The phone end to end: the app's own radio core (its Desk), in the simulator, against a tower and a relay that
// tools/e2e-phone.py starts on this Mac in a throwaway folder. Run by that script, which hands the test the
// address it answers on (AIRBAND_E2E_CONTROL): it makes a fresh pairing link, stops and starts the relay, and
// says what the stand-in agent was given. Nothing here reaches a tower, relay or pairing of his.
import UIKit
import UserNotifications
import XCTest
@testable import Airband

final class PhoneEndToEndTests: XCTestCase {
    /// Paired from a fresh link, the computer is shown by its name and picture at once; what he types to the agent
    /// reaches it once, and its answer is in the chat.
    func testPairsSeesTheComputerAndHasTheAgentsAnswer() throws {
        let tower = try Tower()
        let pairing = try tower.pair()
        let phone = Phone()
        defer { phone.unpair() }
        let paired = phone.desk.setLinks(links: [pairing.link])
        XCTAssertEqual(paired.links, [pairing.link])
        XCTAssertNil(paired.unread)
        // shown from the link alone, before the computer has answered
        let shown = try XCTUnwrap(phone.desk.view().stations.first)
        XCTAssertEqual(shown.name, pairing.name)
        XCTAssertEqual(shown.shape, pairing.shape)
        XCTAssertEqual(shown.picture, pairing.picture)
        XCTAssertNotNil(UIImage(systemName: RadioModel.symbol(shown.picture)))

        let agent = try phone.agentOnline()
        let computer = try XCTUnwrap(phone.desk.view().stations.first)
        XCTAssertEqual(computer.name, pairing.name, "the name it says is the name its link gave")
        XCTAssertEqual(computer.picture, pairing.picture)

        let words = "hello from the simulator " + UUID().uuidString.prefix(8)
        XCTAssertNil(phone.desk.send(text: words, re: nil, room: nil, agent: agent), "it had somewhere to go")
        let answer = try phone.answer(to: words, from: agent, tower: tower)
        XCTAssertEqual(try tower.heard().filter { $0.heard.contains(words) }.count, 1, "the agent was given it once")
        XCTAssertTrue(phone.desk.view().feed.contains { $0.his && $0.text == words }, "what he typed is in the chat")
        XCTAssertEqual(phone.desk.view().feed.filter { !$0.his && $0.text == answer }.count, 1)
    }

    /// Two sessions he starts in a terminal while the phone is following, in a team that had nobody in it, and one
    /// of them renamed by him: both are in the phone's list within a moment, the renamed one by its new name, as
    /// the tower has them. Nothing waits for a timer: the request the phone holds open ends when they arrive.
    func testAgentsStartedMeanwhileAreInTheListAtOnce() throws {
        let tower = try Tower()
        let pairing = try tower.pair()
        let phone = Phone()
        defer { phone.unpair() }
        XCTAssertEqual(phone.desk.setLinks(links: [pairing.link]).links, [pairing.link])
        let first = try phone.agentOnline()
        let (one, two) = ("new-" + UUID().uuidString.prefix(6), "new-" + UUID().uuidString.prefix(6))
        // they end when this does: the other checks have the stand-in agent alone
        defer { for id in [one, two] { try? tower.agent(id, folder: "arcady", gone: true) } }
        try tower.agent(one, folder: "arcady")
        try tower.agent(one, folder: "arcady", title: "biking two")
        try tower.agent(two, folder: "arcady")
        let room = try phone.until("both new agents are in the list, in their own team, the renamed one by its new name", seconds: 8) { view -> DeskRoom? in
            guard let room = view.rooms.first(where: { r in r.members.contains { $0.id == one } }) else { return nil }
            let ids = Set(room.members.map(\.id))
            let renamed = room.members.first { $0.id == one }?.callsign.hasSuffix("biking two") ?? false
            return ids == [one, two] && renamed ? room : nil
        }
        XCTAssertEqual(room.agents, 2)
        XCTAssertTrue(phone.desk.view().rooms.flatMap(\.members).contains { $0.id == first }, "the one that was there stays")
    }

    /// With the relay gone what he types waits on the phone, still being tried; once the relay is back it goes,
    /// reaches the agent once, and the answer comes back.
    func testWhatHeTypesWithTheRelayGoneWaitsAndGoesWhenItIsBack() throws {
        let tower = try Tower()
        let pairing = try tower.pair()
        let phone = Phone()
        defer { phone.unpair() }
        XCTAssertEqual(phone.desk.setLinks(links: [pairing.link]).links, [pairing.link])
        let agent = try phone.agentOnline()

        XCTAssertFalse(try tower.relay("stop"), "the relay has stopped")
        let words = "said with the relay gone " + UUID().uuidString.prefix(8)
        XCTAssertNil(phone.desk.send(text: words, re: nil, room: nil, agent: agent), "it had somewhere to go")
        // tried, and still being tried: the phone says how the tries are going once they have gone on a while
        let waiting = try phone.until("it waits on the phone, being tried", seconds: 90) { view in
            view.sending.first { $0.shown == words && $0.trying != nil }
        }
        XCTAssertEqual(waiting.stage, .trying)
        XCTAssertNil(waiting.notDelivered)
        XCTAssertTrue(try tower.heard().allSatisfy { !$0.heard.contains(words) }, "the agent has not had it")

        XCTAssertTrue(try tower.relay("start"), "the relay is back")
        let answer = try phone.answer(to: words, from: agent, tower: tower)
        XCTAssertEqual(try tower.heard().filter { $0.heard.contains(words) }.count, 1, "the agent was given it once")
        XCTAssertEqual(phone.desk.view().feed.filter { !$0.his && $0.text == answer }.count, 1)
        _ = try phone.until("nothing is left waiting", seconds: 30) { view in view.sending.isEmpty ? true : nil }
    }
}

/// Notifications, as the phone shows them. tools/e2e-phone.py hands this simulator each push exactly as the relay
/// handed it to the push service; the simulator shows it as Apple's own few words, since it does not run a
/// notification extension for a push it is handed. The same payload is then opened here by the extension's own
/// code (`Opening`, which the extension runs on a phone) and shown as it would show it, with the buttons it
/// carries and how it was shown kept in the shared folder for the connection record.
final class PhonePushTests: XCTestCase {
    /// What the system presents while the app is in front, in order: what came as a push, and what was added
    /// here. The system asks on the main thread, which the test runs on: waiting runs the main loop, so it can.
    final class Shown: NSObject, UNUserNotificationCenterDelegate {
        private(set) var pushed: [UNNotificationContent] = []
        private(set) var added: [UNNotificationContent] = []
        func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) {
            if notification.request.trigger is UNPushNotificationTrigger { pushed.append(notification.request.content) } else { added.append(notification.request.content) }
            done([.list])
        }
        /// What the simulator showed for this push, as Apple's own few words: found by what it carried.
        func plain(of push: Tower.Push, within seconds: Double) -> UNNotificationContent? {
            var found: UNNotificationContent?
            _ = until(seconds) {
                found = pushed.first { ($0.userInfo["sealed"] as? String) == push.payload.sealed }
                return found != nil
            }
            return found
        }
        /// Run the main loop until `fact` holds, up to `seconds`.
        func until(_ seconds: Double, _ fact: () -> Bool) -> Bool {
            let end = Date().addingTimeInterval(seconds)
            while !fact() && Date() < end {
                RunLoop.current.run(mode: .default, before: Date().addingTimeInterval(0.1))
            }
            return fact()
        }
    }

    func testEachKindOfNotificationIsShownWithItsWordsAndButtons() throws {
        let tower = try Tower()
        let pairing = try tower.pair()
        // the extension finds the pairing where the app keeps it: in the Keychain group the two share
        let before = Keychain.links()
        XCTAssertTrue(Keychain.keepLinks([pairing.link]), "the pairing is kept where the extension can read it")
        defer { if case .found(let links) = before { Keychain.keepLinks(links) } else { Keychain.keepLinks([]) } }
        let folder = try XCTUnwrap(Together.folder, "the app has the folder it shares with the extension")
        let center = UNUserNotificationCenter.current()
        let shown = Shown()
        center.delegate = shown
        let allowed = expectation(description: "notifications allowed")
        // quietly, so no question about them is put up on the simulator's screen
        center.requestAuthorization(options: [.provisional, .alert, .sound]) { _, _ in allowed.fulfill() }
        wait(for: [allowed], timeout: 20)
        let registered = expectation(description: "buttons registered")
        NoticeButtons.register { _ in registered.fulfill() }
        wait(for: [registered], timeout: 20)

        // the phone is following the chat with it out of sight, as with the phone in his pocket
        let phone = Phone(front: false)
        defer { phone.unpair() }
        XCTAssertEqual(phone.desk.setLinks(links: [pairing.link]).links, [pairing.link])
        _ = try phone.agentOnline()
        let address = String(repeating: "ab", count: 32)
        phone.desk.setPush(provider: .apns, token: address)
        _ = try phone.until("the computer can wake the phone", seconds: 60) { _ in (try? tower.wakeable()) == true ? true : nil }

        let kept = folder.notices().count
        let start = try tower.pushes().count
        /// Ask for one kind: what the relay handed the push service for it, what the simulator showed of that
        /// push, and what the extension's code showed of it and kept.
        /// With `asking` false nothing is asked: it is the next push that is taken, as one the tower sends itself.
        func ask(_ kind: String, asking: Bool = true) throws -> (push: Tower.Push, plain: UNNotificationContent, content: UNNotificationContent, how: NoticeHow) {
            let (pushes, added) = (try tower.pushes().count, shown.added.count)
            if asking { try tower.ask(kind) }
            // the next that shows a line on this phone: one taking another down may come before it
            let push = try XCTUnwrap(tower.next(after: pushes, to: address, within: 60, shown) { if case .opened = opening($0, pairing) { true } else { false } }, "the tower woke the phone for the \(kind)")
            let plain = try XCTUnwrap(shown.plain(of: push, within: 30), "the simulator showed the push for the \(kind)")
            var opened: (UNNotificationContent, NoticeHow)?
            Opening.open(UNNotificationRequest(identifier: UUID().uuidString, content: push.came(), trigger: nil)) { content, how in
                Opening.keep(how)
                opened = (content, how)
                center.add(UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil))
            }
            XCTAssertTrue(shown.until(30) { shown.added.count > added }, "what the extension made of the \(kind) is shown")
            let (content, how) = try XCTUnwrap(opened)
            XCTAssertEqual(folder.notices().dropFirst(kept).last?.how, how, "and how is kept for the connection record")
            XCTAssertEqual(shown.added.dropFirst(added).first?.categoryIdentifier, content.categoryIdentifier)
            return (push, plain, content, how)
        }

        let report = try ask("report")
        XCTAssertEqual([report.plain.title, report.plain.body], ["airband", "New message"], "with no extension run, Apple's own words")
        XCTAssertEqual([report.content.title, report.content.body], ["shop 1", "The checker passes on all twelve units."])
        XCTAssertEqual(report.content.categoryIdentifier, NoticeButtons.reply)
        XCTAssertEqual(report.how, .opened(message: carried(report.content.userInfo)?.message ?? "", buttons: .reply, permission: false))

        let question = try ask("question")
        XCTAssertEqual([question.plain.title, question.plain.body], ["airband", "An agent needs you"])
        XCTAssertEqual(question.content.body, "Rewrite the two easy questions, or leave them?")
        XCTAssertEqual(question.content.categoryIdentifier, NoticeButtons.reply)
        // neither holds an agent up: shown as the system usually shows one
        XCTAssertEqual([report.content.interruptionLevel, question.content.interruptionLevel], [.active, .active])

        let card = try ask("permission")
        XCTAssertEqual([card.plain.title, card.plain.body], ["airband", "An agent needs you"])
        XCTAssertEqual(card.content.body, "Wants to run `npm run deploy`. Allow?")
        XCTAssertEqual(card.content.categoryIdentifier, NoticeButtons.permit)
        XCTAssertEqual(card.content.interruptionLevel, .timeSensitive, "a request that holds an agent comes through a focus")
        guard case .opened(let message, .permit, true) = card.how else { return XCTFail("\(card.how)") }
        XCTAssertEqual(carried(card.content.userInfo)?.message, message, "an answer from it goes to the request it shows")
        let categories = try categoriesNow(center)
        XCTAssertEqual(categories[NoticeButtons.permit], [noticeAllowId(), noticeDenyId(), NoticeButtons.typed])

        let long = try ask("long-permission")
        XCTAssertEqual(long.content.categoryIdentifier, NoticeButtons.permitAfterReading, "too long to allow unread: no Allow under part of it")
        XCTAssertTrue(long.content.body.hasPrefix("Wants to run `cd /tmp/shop && echo step 1"), long.content.body)
        guard case .opened(_, .permitAfterReading, true) = long.how else { return XCTFail("\(long.how)") }
        XCTAssertEqual(categories[NoticeButtons.permitAfterReading], [noticeDenyId(), NoticeButtons.typed])

        // a request whose tool gives it 8 seconds: when they are up its line is no longer news, and a quiet
        // notification under the same tag takes it down, showing nothing
        let brief = try ask("brief-permission")
        XCTAssertEqual(brief.content.interruptionLevel, .timeSensitive)
        guard case .opened(let briefLine, .permit, true) = brief.how else { return XCTFail("\(brief.how)") }
        let briefTag = try XCTUnwrap(carried(brief.content.userInfo)?.tag)
        XCTAssertEqual(brief.push.collapse, briefTag, "kept under its line's tag, for what follows to take its place")
        XCTAssertNotEqual(brief.push.collapse, briefLine, "never its line's id")
        let over = try XCTUnwrap(tower.next(after: start, to: address, within: 60, shown) { if case .withdrawn(briefLine, _, _) = opening($0, pairing) { true } else { false } })
        XCTAssertEqual(over.collapse, briefTag)
        XCTAssertNil(over.payload.aps.sound, "Apple is asked for no sound")
        XCTAssertEqual(over.payload.aps.alert.body, "An earlier message is out of date")
        var taken: (UNNotificationContent, NoticeHow)?
        Opening.open(UNNotificationRequest(identifier: UUID().uuidString, content: over.came(), trigger: nil)) { content, how in taken = (content, how) }
        let (nothing, takenHow) = try XCTUnwrap(taken)
        XCTAssertEqual([nothing.title, nothing.body], ["", ""], "nothing is shown in its place")
        XCTAssertEqual(takenHow, .withdrawn(message: briefLine, why: .notRead(reason: .permissionEnded)))

        // what reached the push service, as Apple is handed it: an alert, at once, for this app, that the
        // phone may change, carrying nothing readable but the same few words
        // each is handed to the simulator after the push service took it: the last may still be on its way
        XCTAssertTrue(shown.until(60) { ((try? tower.pushes()) ?? []).dropFirst(start).allSatisfy { $0.to != address || $0.delivered } }, "every push reached the simulator")
        let pushes = try tower.pushes().dropFirst(start).filter { $0.to == address }
        let shows = pushes.filter { if case .opened = opening($0, pairing) { true } else { false } }
        XCTAssertEqual(shows.map(\.payload.aps.alert.body), ["New message", "An agent needs you", "An agent needs you", "An agent needs you", "An agent needs you"], "one each")
        // the report, which the question from its agent took the place of, and the brief request, once over
        let downs = pushes.compactMap { if case .withdrawn(let line, _, let why) = opening($0, pairing) { (line, why) } else { nil } }
        XCTAssertEqual(downs.map(\.1), [.notRead(reason: .superseded), .notRead(reason: .permissionEnded)])
        XCTAssertEqual(downs.first?.0, carried(report.content.userInfo)?.message)
        for push in pushes {
            XCTAssertEqual([push.to, push.pushType, push.priority, push.topic], [address, "alert", "10", "dev.airband.app"])
            XCTAssertTrue(push.delivered)
            XCTAssertEqual(push.payload.aps.mutableContent, 1)
            XCTAssertEqual(push.payload.aps.alert.title, "airband")
            XCTAssertNotNil(push.collapse, "every one is kept under its line's tag")
        }

        // one no pairing here opens is still shown, in the push service's few words, and why is kept
        let unopenable = UNMutableNotificationContent()
        (unopenable.title, unopenable.body, unopenable.userInfo) = ("airband", "An agent needs you", ["sealed": "c2VhbGVkIGJ5IG5vYm9keQ=="])
        var plain: (UNNotificationContent, NoticeHow)?
        Opening.open(UNNotificationRequest(identifier: UUID().uuidString, content: unopenable, trigger: nil)) { content, how in
            Opening.keep(how)
            plain = (content, how)
        }
        let (content, how) = try XCTUnwrap(plain)
        XCTAssertEqual([content.title, content.body], ["airband", "An agent needs you"])
        XCTAssertEqual(how, .plain(why: .noPairingOpensIt))
        XCTAssertEqual(folder.notices().last?.how, .plain(why: .noPairingOpensIt))
        XCTAssertTrue(phone.desk.diagnostics(notices: folder).contains("shown without its words: none of the computers paired here sent it"))
    }

    /// A notification's life: a report wakes the phone; a question from the same agent takes its place, and the
    /// report's notification is taken down under the tag it was shown under, with nothing in its place. Opened
    /// from the question's notification, the app follows the chat to it and shows it, in the words the
    /// notification had; turned on, reading aloud reads those words, with only who said it in front, and never
    /// the report it took the place of. A question heard and not answered is read again as a reminder in its
    /// notification's words, and read before he answers it in them too.
    func testWhatANotificationSaysIsTheChatsLineUntilItIsTakenDown() throws {
        let tower = try Tower()
        let pairing = try tower.pair()
        let before = Keychain.links()
        XCTAssertTrue(Keychain.keepLinks([pairing.link]))
        defer { if case .found(let links) = before { Keychain.keepLinks(links) } else { Keychain.keepLinks([]) } }
        let center = UNUserNotificationCenter.current()
        let shown = Shown()
        center.delegate = shown
        let allowed = expectation(description: "notifications allowed")
        center.requestAuthorization(options: [.provisional, .alert, .sound]) { _, _ in allowed.fulfill() }
        wait(for: [allowed], timeout: 20)

        // in his pocket: following the chat, not showing it
        let phone = Phone(front: false)
        defer { phone.unpair() }
        XCTAssertEqual(phone.desk.setLinks(links: [pairing.link]).links, [pairing.link])
        _ = try phone.until("the computer answers", seconds: 60) { $0.online ? true : nil }
        let address = String(repeating: "cd", count: 32)
        phone.desk.setPush(provider: .apns, token: address)
        _ = try phone.until("the computer can wake the phone", seconds: 60) { _ in (try? tower.wakeable()) == true ? true : nil }
        let start = try tower.pushes().count
        /// Open a push as the extension does, and put what it shows where the system keeps it: under the tag it
        /// came with, as the system keeps a notification that has one.
        func deliver(_ push: Tower.Push) throws -> (UNNotificationContent, NoticeHow) {
            var opened: (UNNotificationContent, NoticeHow)?
            Opening.open(UNNotificationRequest(identifier: push.collapse ?? UUID().uuidString, content: push.came(), trigger: nil)) { content, how in opened = (content, how) }
            let (content, how) = try XCTUnwrap(opened)
            if case .opened = how {
                let added = expectation(description: "shown")
                center.add(UNNotificationRequest(identifier: try XCTUnwrap(push.collapse), content: content, trigger: nil)) { _ in added.fulfill() }
                wait(for: [added], timeout: 20)
            }
            return (content, how)
        }
        func delivered() -> [String] {
            var ids: [String] = []
            let read = expectation(description: "delivered read")
            center.getDeliveredNotifications { all in ids = all.map(\.request.identifier); read.fulfill() }
            wait(for: [read], timeout: 20)
            return ids
        }

        try tower.ask("news-report")
        let report = try XCTUnwrap(tower.next(after: start, to: address, within: 60, shown) { if case .opened = opening($0, pairing) { true } else { false } }, "the report woke the phone")
        let (reportShown, _) = try deliver(report)
        let reportLine = try XCTUnwrap(carried(reportShown.userInfo)?.message)
        XCTAssertTrue(shown.until(20) { delivered().contains(report.collapse ?? "") }, "kept under its tag")

        try tower.ask("news-question")
        let question = try XCTUnwrap(tower.next(after: start, to: address, within: 60, shown) { if case .opened(let n) = opening($0, pairing) { n.message != reportLine } else { false } }, "the question woke the phone")
        let down = try XCTUnwrap(tower.next(after: start, to: address, within: 60, shown) { if case .withdrawn(reportLine, _, _) = opening($0, pairing) { true } else { false } }, "the report it took the place of is taken down")
        XCTAssertEqual(down.collapse, report.collapse, "under the tag it was shown under")
        XCTAssertNil(down.payload.aps.sound)
        let (nothing, how) = try deliver(down)
        XCTAssertEqual([nothing.title, nothing.body], ["", ""], "nothing in its place")
        XCTAssertEqual(how, .withdrawn(message: reportLine, why: .notRead(reason: .superseded)))
        XCTAssertTrue(shown.until(20) { !delivered().contains(report.collapse ?? "") }, "it is no longer on the phone")
        let (asked, _) = try deliver(question)
        XCTAssertTrue(delivered().contains(question.collapse ?? ""))

        // he taps the question's notification: the chat is followed to it, then it is there, in its words
        let info = try XCTUnwrap(carried(asked.userInfo))
        let message = info.message
        phone.desk.openMessage(station: info.station, message: message, rev: info.rev, room: info.room, agent: info.agent, from: "", words: "")
        let view = try phone.until("the message opened from its notification is in the chat", seconds: 60) { $0.opening?.state == .here ? $0 : nil }
        XCTAssertEqual(view.opening?.message, message)
        let line = try XCTUnwrap(view.feed.first { $0.id == message }, "it is in the feed shown")
        XCTAssertEqual(line.text, asked.body, "the chat says what the notification said")
        XCTAssertEqual(line.from, asked.title)

        // reading aloud turned on: what is still waiting is read, the question in the notification's words with
        // only who said it in front, and the report it took the place of never
        let handed = try tower.aloud(line: message)
        let read = try XCTUnwrap(handed.last)
        XCTAssertEqual(read.id, message)
        XCTAssertFalse(handed.contains { $0.id == reportLine }, "nothing superseded is read")
        // the callsign is the agent's name as it is said ("shop five" for "shop 5"); the words after it are the chat's
        XCTAssertEqual(read.say, read.callsign.prefix(1).uppercased() + read.callsign.dropFirst() + ". " + asked.body)

        // a question asked while reading aloud is on, heard and not answered: its notification, its line in the
        // chat, the reminder it is read again as, and the reading of it before he answers all say the same
        // words, the readings with only who said it in front
        let pushedBefore = try tower.pushes().count
        let reminded = try tower.reminded("remind-question")
        XCTAssertEqual(reminded.again.id, reminded.first.id)
        let woke = try XCTUnwrap(tower.next(after: pushedBefore, to: address, within: 60, shown) { if case .opened(let n) = opening($0, pairing) { n.message == reminded.first.id } else { false } }, "the question woke the phone")
        let (remindShown, _) = try deliver(woke)
        let to = remindShown.userInfo
        phone.desk.openMessage(station: try XCTUnwrap(to["station"] as? String), message: reminded.first.id, rev: try XCTUnwrap((to["rev"] as? NSNumber)?.uint64Value), room: to["room"] as? String ?? "", agent: to["agent"] as? String ?? "", from: "", words: "")
        let remindView = try phone.until("the question is in the chat", seconds: 60) { v in v.opening?.message == reminded.first.id && v.opening?.state == .here ? v : nil }
        let remindLine = try XCTUnwrap(remindView.feed.first { $0.id == reminded.first.id })
        XCTAssertEqual(remindLine.text, remindShown.body, "the chat says what the notification said")
        let callsign = reminded.first.callsign.prefix(1).uppercased() + reminded.first.callsign.dropFirst() + ". "
        XCTAssertEqual(reminded.first.say, callsign + remindShown.body)
        XCTAssertEqual(reminded.again.say, reminded.first.say, "the reminder in the very same words")
        XCTAssertEqual(reminded.asked, reminded.first.say, "read before he answers it in the very same words")
    }

    /// Each registered set of buttons, by its name: the ids of its buttons in order.
    private func categoriesNow(_ center: UNUserNotificationCenter) throws -> [String: [String]] {
        var have: [String: [String]] = [:]
        let read = expectation(description: "categories read")
        center.getNotificationCategories { all in
            have = Dictionary(uniqueKeysWithValues: all.map { ($0.identifier, $0.actions.map(\.identifier)) })
            read.fulfill()
        }
        wait(for: [read], timeout: 20)
        return have
    }
}

/// What a push does, opened with this pairing as the extension opens it.
func opening(_ push: Tower.Push, _ pairing: Tower.Pairing) -> NoticeOpening {
    openNotice(links: [pairing.link], sealed: push.payload.sealed, colours: [:])
}

/// The computer's side, as tools/e2e-phone.py serves it.
struct Tower {
    struct Pairing {
        let link: String
        let name: String
        let shape: MachineShape
        var picture: ComputerPicture { Tower.picture[shape]! }
    }
    struct Heard: Decodable {
        let heard: String
        let said: String
    }
    /// The catalogue's shapes by their names in its rows.
    static let shapes: [String: MachineShape] = ["laptop": .laptop, "mini": .mini, "studio": .studio, "imac": .imac, "pro": .pro, "": .unknown]
    /// The picture a computer he has not picked one for is drawn with: its shape's, and a plain one when its shape
    /// is not known.
    static let picture: [MachineShape: ComputerPicture] = [.laptop: .laptop, .mini: .mini, .studio: .studio, .imac: .imac, .pro: .pro, .unknown: .plain]

    let control: URL
    struct NoTower: Error, CustomStringConvertible {
        var description: String { "no AIRBAND_E2E_CONTROL: these are run by tools/e2e-phone.py, which starts the tower and relay they need" }
    }

    init() throws {
        guard let at = ProcessInfo.processInfo.environment["AIRBAND_E2E_CONTROL"], let url = URL(string: at) else {
            throw NoTower()
        }
        control = url
    }

    /// A new pairing, which the tower already serves through the relay.
    func pair() throws -> Pairing {
        struct Made: Decodable {
            let link, name, model, shape: String
            let carried: [String: String]
        }
        let made = try JSONDecoder().decode(Made.self, from: call("POST", "pair"))
        XCTAssertEqual(made.carried["name"], made.name, "the link carries the computer's name")
        XCTAssertEqual(made.carried["model"], made.model, "and its model, as its system gives it")
        XCTAssertFalse(made.model.isEmpty)
        return Pairing(link: made.link, name: made.name, shape: try XCTUnwrap(Tower.shapes[made.shape]))
    }

    /// Stop or start the relay. Whether it is listening once that is done.
    func relay(_ what: String) throws -> Bool {
        struct Done: Decodable { let listening: Bool }
        return try JSONDecoder().decode(Done.self, from: call("POST", "relay/" + what)).listening
    }

    /// An agent of his checks in, in this folder of the run's (each folder a team), with the name he gave its
    /// session when there is one.
    func agent(_ id: String, folder: String, title: String? = nil, gone: Bool = false) throws {
        var at = URLComponents()
        at.path = "agent"
        at.queryItems = [URLQueryItem(name: "id", value: id), URLQueryItem(name: "folder", value: folder)] + (title.map { [URLQueryItem(name: "title", value: $0)] } ?? []) + (gone ? [URLQueryItem(name: "gone", value: "1")] : [])
        _ = try call("POST", at.string!)
    }

    /// Have the stand-in agent report, ask, or ask for leave (`kind` as the script names them).
    func ask(_ kind: String) throws { _ = try call("POST", "ask/" + kind) }

    /// Can the tower wake the phone: its log says the phone gave it an address.
    func wakeable() throws -> Bool {
        struct Said: Decodable { let wakeable: Bool }
        return try JSONDecoder().decode(Said.self, from: call("GET", "wakeable")).wakeable
    }

    /// The first push after the first `after` to this address that `match` takes, waiting up to `seconds` (with
    /// the main loop running, for what the system shows meanwhile).
    func next(after: Int, to address: String, within seconds: Double, _ shown: PhonePushTests.Shown, where match: (Push) -> Bool) throws -> Push? {
        var found: Push?
        _ = shown.until(seconds) {
            found = ((try? pushes()) ?? []).dropFirst(after).first { $0.to == address && match($0) }
            return found != nil
        }
        return found
    }

    /// One transmission the reading-aloud queue handed a radio.
    struct Transmitted: Decodable {
        let id, callsign, say: String
    }
    /// Turn reading aloud on, on a radio of the computer's own, and take what it reads out in order until this
    /// line, each heard; then off again. What was handed, in order.
    func aloud(line: String) throws -> [Transmitted] {
        try JSONDecoder().decode([Transmitted].self, from: call("GET", "aloud?line=" + line))
    }

    /// A question asked while a radio of the computer's own reads aloud: the transmission it was first handed,
    /// the reminder it was read again as once heard and not answered, and the question as it is read to him
    /// before he answers it.
    struct Reminded: Decodable {
        let first, again: Transmitted
        let asked: String
    }
    func reminded(_ kind: String) throws -> Reminded {
        try JSONDecoder().decode(Reminded.self, from: call("GET", "reminded/" + kind))
    }

    /// What the relay handed the push service, in order.
    struct Push: Decodable {
        struct Payload: Decodable {
            struct Aps: Decodable {
                struct Alert: Decodable { let title, body: String }
                let alert: Alert
                let mutableContent: Int
                let sound: String?
                enum CodingKeys: String, CodingKey {
                    case alert, sound
                    case mutableContent = "mutable-content"
                }
            }
            let aps: Aps
            let sealed: String
        }
        let to, pushType, priority, topic: String
        /// The id it is kept under, for a later one to take its place.
        let collapse: String?
        let payload: Payload
        let delivered: Bool
        /// As the extension is handed it: Apple's few words, and what it carried.
        func came() -> UNMutableNotificationContent {
            let content = UNMutableNotificationContent()
            (content.title, content.body, content.userInfo) = (payload.aps.alert.title, payload.aps.alert.body, ["sealed": payload.sealed])
            return content
        }
        enum CodingKeys: String, CodingKey {
            case to, priority, topic, payload, delivered, collapse
            case pushType = "push_type"
        }
    }
    func pushes() throws -> [Push] {
        try JSONDecoder().decode([Push].self, from: call("GET", "pushes"))
    }

    /// Everything the stand-in agent has been given, and what it answered each.
    func heard() throws -> [Heard] {
        try JSONDecoder().decode([Heard].self, from: call("GET", "heard"))
    }

    /// What each listening service's stand-in was given, by provider: seconds of sound, how many unfinished
    /// answers it gave, whether it gave its final words, and anything wrong with what it was sent.
    struct Listened: Decodable {
        let seconds: Double
        let partials: Int
        let final: Bool
        let wrong: [String]
    }
    func listening() throws -> [String: Listened] {
        try JSONDecoder().decode([String: Listened].self, from: call("GET", "listening"))
    }

    /// The script could not do what it was asked, and what it said.
    struct Refused: Error, CustomStringConvertible {
        let path: String
        let body: String
        var description: String { "\(path): \(body)" }
    }

    private func call(_ method: String, _ path: String) throws -> Data {
        var request = URLRequest(url: URL(string: path, relativeTo: control)!.absoluteURL, timeoutInterval: 60)
        request.httpMethod = method
        var answer: Result<Data, Error> = .failure(URLError(.timedOut))
        let done = DispatchSemaphore(value: 0)
        URLSession.shared.dataTask(with: request) { data, response, error in
            if let error { answer = .failure(error) } else if (response as? HTTPURLResponse)?.statusCode == 200, let data { answer = .success(data) } else { answer = .failure(Refused(path: path, body: String(decoding: data ?? Data(), as: UTF8.self))) }
            done.signal()
        }.resume()
        done.wait()
        return try answer.get()
    }
}

/// The phone: a Desk of its own in a throwaway folder, with a host that has no sound and keeps no keys.
final class Phone {
    let desk: Desk
    /// Until the host is told something changed, or until then; and what he was told.
    private let wait: (Date) -> Void
    private let told: () -> [String]

    /// `front`: whether the app says the chat is in front of him.
    convenience init(front: Bool = true) {
        let host = Host(front: front)
        self.init(host: host, wait: { host.wait(until: $0) }, told: { host.told() })
    }
    /// With a host that speaks and listens.
    convenience init(host: Speaking) {
        self.init(host: host, wait: { host.wait(until: $0) }, told: { host.told() })
    }
    private init(host: DeskHost, wait: @escaping (Date) -> Void, told: @escaping () -> [String]) {
        self.wait = wait
        self.told = told
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("airband-e2e-" + UUID().uuidString)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        desk = Desk.open(dataDir: dir.path, host: host)
    }

    func unpair() { _ = desk.setLinks(links: []) }

    /// Wait until what the desk shows gives an answer, each time it says it has changed (and at least each
    /// second), up to `seconds`.
    func until<T>(_ what: String, seconds: Double, _ found: (DeskView) -> T?) throws -> T {
        let end = Date().addingTimeInterval(seconds)
        while true {
            if let it = found(desk.view()) { return it }
            if Date() >= end { break }
            wait(min(end, Date().addingTimeInterval(1)))
        }
        throw Failed(what: what, seconds: seconds, notes: told())
    }

    /// The computer answers, and the stand-in agent is on it: its id.
    func agentOnline() throws -> String {
        try until("the computer answers with its agent", seconds: 60) { view in
            let members = view.rooms.flatMap(\.members)
            return view.online && members.count == 1 ? members[0].id : nil
        }
    }

    /// The agent's answer to these words, once it is in the chat: what it said.
    func answer(to words: String, from agent: String, tower: Tower) throws -> String {
        try until("the agent's answer is in the chat", seconds: 120) { view in
            guard let said = (try? tower.heard())?.first(where: { $0.heard.contains(words) })?.said else { return nil }
            return view.feed.contains { !$0.his && $0.agent == agent && $0.text == said } ? said : nil
        }
    }

    struct Failed: Error, CustomStringConvertible {
        let what: String
        let seconds: Double
        let notes: [String]
        var description: String { "not within \(Int(seconds)) s: \(what). Told: \(notes)" }
    }
}

final class Host: DeskHost, @unchecked Sendable {
    private let front: Bool
    init(front: Bool) { self.front = front }
    private let lock = NSCondition()
    private var notes: [String] = []
    private var changes = 0

    func told() -> [String] { lock.lock(); defer { lock.unlock() }; return notes }
    /// Until the desk says something changed, or until then.
    func wait(until: Date) {
        lock.lock()
        defer { lock.unlock() }
        let seen = changes
        while changes == seen && lock.wait(until: until) {}
    }

    func play(rate: UInt32, pcm: Data, last: Bool) {}
    func recordStart(rate: UInt32) -> Bool { false }
    func recordRead() -> Data { Data() }
    func recordStop() {}
    func changed() { lock.lock(); changes += 1; lock.broadcast(); lock.unlock() }
    func status(status: RadioStatus) {}
    func note(text: String) { lock.lock(); notes.append(text); changes += 1; lock.broadcast(); lock.unlock() }
    func hearing(text: String) {}
    func words(text: String, starts: [UInt32], atMs: [UInt32]) {}
    func watching() -> Bool { front }
    func device() -> HostDevice {
        HostDevice(engines: [], os: "ios", osVersion: UInt32(ProcessInfo.processInfo.operatingSystemVersion.majorVersion), osBuild: NeuralEngineListening.systemBuild, teamColours: UInt8(TeamColours.rgb.count))
    }
    func runModel(engine: String, folder: String, job: ChoiceJob, input: Data) -> Data? { nil }
    func secret(name: String) -> String? { nil }
    func keepSecret(name: String, value: String?) {}
}

/// What a notification carries, as the core reads it, when it is one of an agent's messages.
private func carried(_ info: [AnyHashable: Any]) -> (station: String, message: String, rev: UInt64, room: String, agent: String, tag: String)? {
    guard case .message(let station, let message, let rev, let room, let agent, _, _, _, let tag) = noticeCarried(carry: info[noticeCarryKey()] as? String) else { return nil }
    return (station, message, rev, room, agent, tag)
}
