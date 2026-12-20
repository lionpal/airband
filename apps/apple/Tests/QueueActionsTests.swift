import XCTest
@testable import Airband

@MainActor final class QueueActionsTests: XCTestCase {
    func testOneStopForTheQueueEvenIfHeTapsAnotherLine() {
        let actions = QueueActions()
        XCTAssertTrue(actions.begin(.sendNow, id: "first", agents: ["a"]))
        XCTAssertEqual(actions.action("first"), .sendNow)
        XCTAssertFalse(actions.begin(.sendNow, id: "first", agents: ["a"]))
        XCTAssertFalse(actions.begin(.sendNow, id: "second", agents: ["a"]))
        XCTAssertFalse(actions.begin(.takeBack, id: "second", agents: ["a", "b"]))
        XCTAssertNil(actions.action("second"))
        XCTAssertTrue(actions.begin(.sendNow, id: "other", agents: ["b"]))
        actions.finish("first")
        XCTAssertNil(actions.action("first"))
        XCTAssertEqual(actions.action("other"), .sendNow)
        XCTAssertTrue(actions.begin(.sendNow, id: "first", agents: ["a"]))
    }

    func testTakeBackAndSendCannotRace() {
        let actions = QueueActions()
        XCTAssertTrue(actions.begin(.takeBack, id: "first", agents: ["a", "b"]))
        XCTAssertFalse(actions.begin(.sendNow, id: "second", agents: ["b"]))
        XCTAssertEqual(actions.action("first"), .takeBack)
        actions.finish("first")
        XCTAssertTrue(actions.begin(.sendNow, id: "second", agents: ["b"]))
    }
}

extension QueueActionsTests {
    func testSendingDuringScrollMovesTheDraftAndItsPendingPhotoIntoChat() async throws {
        let model = RadioModel.shared
        model.tryDemo()
        defer {
            model.holdForScroll(false)
            model.holdForPull(false)
            model.leaveDemo()
        }
        for _ in 0..<150 where model.agents.isEmpty { try await Task.sleep(for: .milliseconds(20)) }
        let agent = try XCTUnwrap(model.agents.first?.id)
        model.look(agent: agent)
        var photo = TrayItem(video: false, number: 1)
        model.reserve(&photo)
        let attachment = try XCTUnwrap(photo.attachment)
        model.tray.append(photo)
        model.refresh()
        // the screens are worked out off the main thread and drawn when the answer comes
        for _ in 0..<150 where model.view.uploads.first?.id != attachment { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertEqual(model.view.uploads.first?.id, attachment)
        XCTAssertTrue(model.trayReady)
        model.holdForScroll(true)
        model.holdForPull(true)
        let words = UUID().uuidString
        model.send(words)
        for _ in 0..<150 where !model.view.feed.contains(where: { $0.text == words }) || !model.tray.isEmpty {
            try await Task.sleep(for: .milliseconds(20))
        }
        let sent = model.view.feed.filter { $0.text == words }
        XCTAssertTrue(model.tray.isEmpty)
        XCTAssertEqual(sent.count, 1)
        XCTAssertEqual(sent.first?.toAgents, [agent])
        XCTAssertEqual(sent.first?.sending, true)
        XCTAssertTrue(model.view.held.contains(attachment))
        model.holdForScroll(false)
        model.holdForPull(false)
        XCTAssertEqual(model.view.feed.filter { $0.text == words }.count, 1)
    }
}
