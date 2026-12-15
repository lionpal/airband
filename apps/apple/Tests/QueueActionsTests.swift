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
