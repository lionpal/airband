// The phone end to end: the app's own radio core (its Desk), in the simulator, against a tower and a relay that
// tools/e2e-phone.py starts on this Mac in a throwaway folder. Run by that script, which hands the test the
// address it answers on (AIRBAND_E2E_CONTROL): it makes a fresh pairing link, stops and starts the relay, and
// says what the stand-in agent was given, at the routes control.json lists (Computer.swift). Nothing here
// reaches a tower, relay or pairing of his.
import UIKit
import UserNotifications
import XCTest
@testable import Airband


/// Open a notification as the extension does, and wait for what it hands over: it sets the icon badge first, so
/// what it shows comes a moment later, not at once.
func openedNotice(_ request: UNNotificationRequest, then: ((UNNotificationContent, NoticeHow) -> Void)? = nil) throws -> (UNNotificationContent, NoticeHow) {
    var opened: (UNNotificationContent, NoticeHow)?
    let done = XCTestExpectation(description: "handed over")
    Opening.open(request) { content, how in
        then?(content, how)
        opened = (content, how)
        done.fulfill()
    }
    _ = XCTWaiter.wait(for: [done], timeout: 20)
    return try XCTUnwrap(opened, "the extension handed it over")
}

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
        XCTAssertEqual(try tower.heard().filter { $0.line == words }.count, 1, "the agent was given it once")
        XCTAssertTrue(phone.desk.view().feed.contains { $0.his && $0.text == words }, "what he typed is in the chat")
        XCTAssertEqual(phone.desk.view().feed.filter { !$0.his && $0.text == answer }.count, 1)
    }

    /// A file of any kind (a PDF) goes through the relay in parts, reaches his computer, and goes with his words:
    /// the agent is told it is a file, by the name it is kept under, where it is and how large; his line shows it
    /// by its name and size, with no picture.
    func testAFileOfAnyKindReachesTheAgentByItsNameAndShowsInHisLine() throws {
        let tower = try Tower()
        let pairing = try tower.pair()
        let phone = Phone()
        defer { phone.unpair() }
        XCTAssertEqual(phone.desk.setLinks(links: [pairing.link]).links, [pairing.link])
        let agent = try phone.agentOnline()
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("airband-e2e-file-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appendingPathComponent("Q3 report.pdf")
        let bytes = Data("%PDF-1.7\n1 0 obj << >> endobj\n%%EOF\n".utf8)
        try bytes.write(to: file)
        let id = try phone.desk.attach(filePath: file.path, name: file.lastPathComponent, look: nil, re: nil, room: nil, agent: agent)
        _ = try phone.until("the file reached his computer", seconds: 60) { view in view.uploads.first { $0.id == id }?.state == .ready ? true : nil }
        let words = "the report " + UUID().uuidString.prefix(8)
        XCTAssertNil(phone.desk.send(text: words, re: nil, room: nil, agent: agent), "it had somewhere to go")
        let given = try phone.until("the agent was given his words and the file", seconds: 120) { _ in (try? tower.heard())?.first { $0.heard.contains(words) } }
        XCTAssertTrue(given.heard.contains("The user attached a file, saved on this computer:"), given.heard)
        XCTAssertTrue(given.heard.contains("/Q3-report.pdf (a file, 1 KB)"), given.heard)
        let line = try phone.until("his line has the file by its name and size", seconds: 60) { view in view.feed.first { $0.his && $0.text == words && !$0.files.isEmpty } }
        XCTAssertEqual(line.files.map(\.bytes), [UInt64(bytes.count)])
        XCTAssertTrue(["Q3 report.pdf", "Q3-report.pdf"].contains(line.files[0].name), line.files[0].name)
        XCTAssertTrue(line.pictures.isEmpty, "a file with no picture shows none")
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
            // what tells it from the others of its team is the name he gave it
            let renamed = room.members.first { $0.id == one }?.number == "biking two"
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
        XCTAssertTrue(try tower.heard().allSatisfy { $0.line != words }, "the agent has not had it")

        XCTAssertTrue(try tower.relay("start"), "the relay is back")
        let answer = try phone.answer(to: words, from: agent, tower: tower)
        XCTAssertEqual(try tower.heard().filter { $0.line == words }.count, 1, "the agent was given it once")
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
        func ask(_ kind: String, asking: Bool = true) throws -> (push: Tower.Push, plain: UNNotificationContent, content: UNNotificationContent, how: NoticeHow, line: ChatMessage) {
            let (pushes, added) = (try tower.pushes().count, shown.added.count)
            if asking { try tower.ask(kind) }
            // the next that shows a line on this phone: a count of those waiting may come before it
            let push = try XCTUnwrap(tower.next(after: pushes, to: address, within: 60, shown) { if case .opened = opening($0, pairing) { true } else { false } }, "the tower woke the phone for the \(kind)")
            let plain = try XCTUnwrap(shown.plain(of: push, within: 30), "the simulator showed the push for the \(kind)")
            let (content, how) = try openedNotice(UNNotificationRequest(identifier: UUID().uuidString, content: push.came(), trigger: nil)) { content, how in
                Opening.keep(how)
                center.add(UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil))
            }
            XCTAssertTrue(shown.until(30) { shown.added.count > added }, "what the extension made of the \(kind) is shown")
            XCTAssertEqual(folder.notices().dropFirst(kept).last?.how, how, "and how is kept for the connection record")
            XCTAssertEqual(shown.added.dropFirst(added).first?.categoryIdentifier, content.categoryIdentifier)
            // with no extension run, the simulator shows the few words Apple was handed, and no more
            XCTAssertEqual([plain.title, plain.body], [push.payload.aps.alert?.title, push.payload.aps.alert?.body], kind)
            // opened, it is the chat's line: by whom, under its id
            let line = try phone.line(try XCTUnwrap(carried(content.userInfo)?.message, kind))
            XCTAssertEqual(content.title, line.from, kind)
            return (push, plain, content, how, line)
        }

        let report = try ask("report")
        XCTAssertEqual(report.content.body, try tower.words("report"), "what the agent said")
        XCTAssertEqual(report.line.text, report.content.body, "as the chat has it")
        XCTAssertEqual(report.content.categoryIdentifier, NoticeButtons.reply)
        XCTAssertEqual(report.how, .opened(message: carried(report.content.userInfo)?.message ?? "", buttons: .reply, permission: false))

        let question = try ask("question")
        XCTAssertNotEqual(question.plain.body, report.plain.body, "a question is told apart from a report even unopened")
        XCTAssertEqual(question.content.body, try tower.words("question"))
        XCTAssertEqual(question.line.text, question.content.body)
        XCTAssertEqual(question.content.categoryIdentifier, NoticeButtons.reply)
        // neither holds an agent up: shown as the system usually shows one
        XCTAssertEqual([report.content.interruptionLevel, question.content.interruptionLevel], [.active, .active])

        let card = try ask("permission")
        XCTAssertEqual(card.plain.body, question.plain.body, "unopened, one that needs him says so, as a question does")
        XCTAssertEqual(card.content.body, card.line.text, "the request as the chat has it")
        XCTAssertEqual(card.content.categoryIdentifier, NoticeButtons.permit)
        XCTAssertEqual(card.content.interruptionLevel, .timeSensitive, "a request that holds an agent comes through a focus")
        guard case .opened(let message, .permit, true) = card.how else { return XCTFail("\(card.how)") }
        XCTAssertEqual(carried(card.content.userInfo)?.message, message, "an answer from it goes to the request it shows")
        let categories = try categoriesNow(center)
        XCTAssertEqual(categories[NoticeButtons.permit], [noticeAllowId(), noticeDenyId(), NoticeButtons.typed])

        let long = try ask("long-permission")
        XCTAssertEqual(long.content.categoryIdentifier, NoticeButtons.permitAfterReading, "too long to allow unread: no Allow under part of it")
        XCTAssertTrue(long.line.text.count > long.content.body.count, "the notification has only its opening; the chat has all of it")
        guard case .opened(_, .permitAfterReading, true) = long.how else { return XCTFail("\(long.how)") }
        XCTAssertEqual(categories[NoticeButtons.permitAfterReading], [noticeDenyId(), NoticeButtons.typed])

        // a request whose tool gives it 8 seconds: when they are up its line is no longer news, and its
        // notification stays where it is, in his history: nothing is sent to take it down
        let brief = try ask("brief-permission")
        XCTAssertEqual(brief.content.interruptionLevel, .timeSensitive)
        guard case .opened(let briefLine, .permit, true) = brief.how else { return XCTFail("\(brief.how)") }
        let briefTag = try XCTUnwrap(carried(brief.content.userInfo)?.tag)
        XCTAssertEqual(brief.push.collapse, briefTag, "kept under its line's tag, for newer words to take its place")
        XCTAssertNotEqual(brief.push.collapse, briefLine, "never its line's id")
        _ = try phone.until("the brief request is over", seconds: 60) { view in view.feed.first { $0.id == briefLine && $0.options.isEmpty } }
        // what the computer would send for it comes within moments of its end: none comes
        XCTAssertFalse(shown.until(10) { ((try? tower.pushes()) ?? []).dropFirst(start).contains { if case .withdrawn = opening($0, pairing) { true } else { false } } }, "nothing takes a notification down")

        // what reached the push service, as Apple is handed it: an alert, at once, for this app, that the
        // phone may change, carrying nothing readable but the same few words; or a count of those waiting on him,
        // to the app in the background, carrying nothing readable at all and never shown
        // each is handed to the simulator after the push service took it: the last may still be on its way
        XCTAssertTrue(shown.until(60) { ((try? tower.pushes()) ?? []).dropFirst(start).allSatisfy { $0.to != address || $0.delivered } }, "every push reached the simulator")
        let pushes = try tower.pushes().dropFirst(start).filter { $0.to == address }
        let shows = pushes.filter { if case .opened = opening($0, pairing) { true } else { false } }
        XCTAssertEqual(shows.count, 5, "one each")
        // unopened, the report in its few words, and each of the four that need him in the same other few
        XCTAssertEqual(shows.map(\.payload.aps.alert?.body), [report.push.payload.aps.alert?.body] + Array(repeating: question.push.payload.aps.alert?.body, count: 4))
        XCTAssertTrue(shows.allSatisfy { $0.payload.aps.sound != nil && $0.payload.aps.interruptionLevel == nil }, "each one shown is heard")
        // the report the question took the place of, and the brief request once over, keep their notifications
        XCTAssertFalse(pushes.contains { if case .withdrawn = opening($0, pairing) { true } else { false } }, "nothing is taken down")
        for push in shows {
            XCTAssertEqual([push.to, push.pushType, push.priority, push.topic], [address, "alert", "10", "dev.airband.app"])
            XCTAssertTrue(push.delivered)
            XCTAssertEqual(push.payload.aps.mutableContent, 1)
            XCTAssertEqual(push.payload.aps.alert?.title, report.push.payload.aps.alert?.title, "the same few words above each")
            XCTAssertNotNil(push.collapse, "every one is kept under its line's tag")
        }
        for push in pushes where push.pushType != "alert" {
            guard case .counted = opening(push, pairing) else { return XCTFail("only a count goes unshown: \(opening(push, pairing))") }
            XCTAssertEqual([push.to, push.pushType, push.priority, push.topic], [address, "background", "5", "dev.airband.app"])
            XCTAssertNil(push.payload.aps.alert, "no words of the relay's to show")
            XCTAssertNil(push.payload.aps.sound)
            XCTAssertEqual(push.payload.aps.contentAvailable, 1)
            XCTAssertNil(push.collapse, "about no line")
            // were the extension ever handed one, it shows nothing
            let (nothing, how) = try openedNotice(UNNotificationRequest(identifier: UUID().uuidString, content: push.came(), trigger: nil))
            XCTAssertEqual([nothing.title, nothing.body], ["", ""])
            XCTAssertEqual(how, .counted)
        }

        // one no pairing here opens is still shown, in the push service's few words, and why is kept
        let unopenable = UNMutableNotificationContent()
        (unopenable.title, unopenable.body, unopenable.userInfo) = ("airband", "An agent needs you", ["sealed": "c2VhbGVkIGJ5IG5vYm9keQ=="])
        let (content, how) = try openedNotice(UNNotificationRequest(identifier: UUID().uuidString, content: unopenable, trigger: nil)) { _, how in Opening.keep(how) }
        XCTAssertEqual([content.title, content.body], [unopenable.title, unopenable.body], "as it came")
        XCTAssertEqual(how, .plain(why: .noPairingOpensIt))
        XCTAssertEqual(folder.notices().last?.how, .plain(why: .noPairingOpensIt), "and why, for the connection record")
    }

    /// A notification's life: a report wakes the phone; a question from the same agent takes its place in the
    /// reading queue, and the report's notification stays on the phone, in his history. Opened from the
    /// question's notification, the app follows the chat to it and shows it, in the words the notification had;
    /// turned on, reading aloud reads those words, with only who said it in front, and never the report it took
    /// the place of. A question heard and not answered is read again as a reminder in its notification's words,
    /// and read before he answers it in them too.
    func testWhatANotificationSaysIsTheChatsLineAndItStaysInHisHistory() throws {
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
            let (content, how) = try openedNotice(UNNotificationRequest(identifier: push.collapse ?? UUID().uuidString, content: push.came(), trigger: nil))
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
        let (asked, _) = try deliver(question)
        XCTAssertTrue(delivered().contains(question.collapse ?? ""))
        // the report is no longer news: what the computer would send for it comes within moments, and none comes
        XCTAssertFalse(shown.until(10) { ((try? tower.pushes()) ?? []).dropFirst(start).contains { $0.to == address && $0.collapse == report.collapse && $0.payload.sealed != report.payload.sealed } }, "nothing more is sent under the report's tag")
        XCTAssertTrue(delivered().contains(report.collapse ?? ""), "the report's notification is still on the phone")

        // he taps the question's notification: the chat is followed to it, then it is there, in its words
        let info = try XCTUnwrap(carried(asked.userInfo))
        let message = info.message
        phone.desk.openMessage(station: info.station, message: message, rev: info.rev, room: info.room, agent: info.agent, from: "", words: "")
        let view = try phone.until("the message opened from its notification is in the chat", seconds: 60) { $0.opening?.state == .here ? $0 : nil }
        XCTAssertEqual(view.opening?.message, message)
        let line = try XCTUnwrap(view.feed.first { $0.id == message }, "it is in the feed shown")
        XCTAssertEqual(line.text, asked.body, "the chat says what the notification said")
        XCTAssertEqual(asked.body, try tower.words("news-question"), "what the agent asked")
        XCTAssertEqual(line.from, asked.title)

        // reading aloud turned on: what is still waiting is read, the question in the notification's words with
        // only who said it in front, and the report it took the place of never
        let handed = try tower.aloud(line: message)
        let read = try XCTUnwrap(handed.last)
        XCTAssertEqual(read.id, message)
        XCTAssertFalse(handed.contains { $0.id == reportLine }, "nothing superseded is read")
        XCTAssertEqual(read.agent, line.agent, "read as the agent's")
        // the callsign is the agent's name as it is said ("shop five" for "shop 5"); the words read are the chat's
        XCTAssertEqual(read.words, asked.body, "read in the notification's words")

        // a question asked while reading aloud is on, heard and not answered: its notification, its line in the
        // chat, the reminder it is read again as, and the reading of it before he answers all say the same
        // words, the readings with only who said it in front
        let pushedBefore = try tower.pushes().count
        let reminded = try tower.reminded("remind-question")
        XCTAssertEqual(reminded.again.id, reminded.first.id)
        let woke = try XCTUnwrap(tower.next(after: pushedBefore, to: address, within: 60, shown) { if case .opened(let n) = opening($0, pairing) { n.message == reminded.first.id } else { false } }, "the question woke the phone")
        let (remindShown, _) = try deliver(woke)
        let to = try XCTUnwrap(carried(remindShown.userInfo))
        XCTAssertEqual(to.message, reminded.first.id)
        phone.desk.openMessage(station: to.station, message: to.message, rev: to.rev, room: to.room, agent: to.agent, from: "", words: "")
        let remindView = try phone.until("the question is in the chat", seconds: 60) { v in v.opening?.message == reminded.first.id && v.opening?.state == .here ? v : nil }
        let remindLine = try XCTUnwrap(remindView.feed.first { $0.id == reminded.first.id })
        XCTAssertEqual(remindLine.text, remindShown.body, "the chat says what the notification said")
        XCTAssertEqual(remindShown.body, try tower.words("remind-question"))
        XCTAssertEqual(reminded.first.words, remindShown.body, "read in the notification's words")
        XCTAssertEqual(reminded.again.say, reminded.first.say, "the reminder in the very same words")
        XCTAssertEqual(reminded.asked.asked.words, reminded.first.words, "read before he answers it in the very same words")
        XCTAssertEqual(reminded.asked.asked.from, reminded.first.callsign, "by the same name")
        XCTAssertEqual(reminded.asked.text, reminded.first.say, "and read out whole the same")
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

/// What a notification carries, as the core reads it, when it is one of an agent's messages.
private func carried(_ info: [AnyHashable: Any]) -> (station: String, message: String, rev: UInt64, room: String, agent: String, tag: String)? {
    guard case .message(let station, let message, let rev, let room, let agent, _, _, _, let tag) = noticeCarried(carry: info[noticeCarryKey()] as? String) else { return nil }
    return (station, message, rev, room, agent, tag)
}
