import XCTest
@testable import Airband

@MainActor final class AnswerActionsTests: XCTestCase {
    func testOneAnswerInFlightPerQuestionAcrossButtons() {
        let actions = AnswerActions()
        XCTAssertTrue(actions.begin(.tapped(.allow), id: "q1"))
        XCTAssertTrue(actions.busy("q1"))
        XCTAssertEqual(actions.action("q1"), .tapped(.allow))
        // duplicate tap or tapping another button on the same question is ignored while sending
        XCTAssertFalse(actions.begin(.tapped(.allow), id: "q1"))
        XCTAssertFalse(actions.begin(.tapped(.deny), id: "q1"))
        XCTAssertFalse(actions.begin(.dismiss, id: "q1"))
        // a different question stays independent
        XCTAssertTrue(actions.begin(.several, id: "q2"))
        XCTAssertEqual(actions.action("q2"), .several)
        actions.finish("q1")
        XCTAssertFalse(actions.busy("q1"))
        XCTAssertNil(actions.action("q1"))
        XCTAssertTrue(actions.busy("q2"))
        XCTAssertTrue(actions.begin(.tapped(.deny), id: "q1"))
    }

    func testAskCardBlocksDuplicateSelection() {
        let actions = AnswerActions()
        XCTAssertTrue(actions.beginAsk(.agent("a1")))
        XCTAssertEqual(actions.asking, .agent("a1"))
        XCTAssertFalse(actions.beginAsk(.all))
        XCTAssertFalse(actions.beginAsk(.drop))
        actions.finishAsk()
        XCTAssertNil(actions.asking)
        XCTAssertTrue(actions.beginAsk(.all))
    }

    /// A demo of this test's own. Its lines have the same ids in every demo, so the last test's card, still drawn
    /// for a moment after it left, would be tapped in place of this one's.
    private static func newDemo(_ model: RadioModel) async throws {
        model.leaveDemo()
        for _ in 0..<250 where !model.view.feed.isEmpty { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertTrue(model.view.feed.isEmpty)
        model.tryDemo()
    }

    func testTappingQuestionDuringScrollClosesCardImmediatelyAndIgnoresDoubleTap() async throws {
        let model = RadioModel.shared
        try await Self.newDemo(model)
        defer {
            model.holdForScroll(false)
            model.holdForPull(false)
            model.leaveDemo()
        }
        for _ in 0..<150 where !model.view.feed.contains(where: { $0.open && $0.permission }) {
            try await Task.sleep(for: .milliseconds(20))
        }
        let question = try XCTUnwrap(model.view.feed.first(where: { $0.open && $0.permission }))
        model.holdForScroll(true)
        model.holdForPull(true)
        // first tap registers immediately and marks the question busy; an immediate second tap is rejected
        XCTAssertTrue(model.tap(question, .allow))
        XCTAssertEqual(model.answerActions.action(question.id), .tapped(.allow))
        XCTAssertFalse(model.tap(question, .allow))
        XCTAssertFalse(model.tap(question, .deny))
        // user-initiated refresh bypasses scroll hold, closes the question, and clears the spinner once drawn
        for _ in 0..<150 where model.view.feed.contains(where: { $0.id == question.id && $0.open }) || model.answerActions.busy(question.id) {
            try await Task.sleep(for: .milliseconds(20))
        }
        XCTAssertFalse(model.view.feed.contains(where: { $0.id == question.id && $0.open }))
        XCTAssertFalse(model.answerActions.busy(question.id))
        let allowCount = model.view.feed.filter { $0.his && $0.text == "Allow" }.count
        XCTAssertEqual(allowCount, 1)
    }

    func testDismissClosesQuestionImmediatelyWithoutWaitingForNetwork() async throws {
        let model = RadioModel.shared
        try await Self.newDemo(model)
        defer { model.leaveDemo() }
        for _ in 0..<150 where !model.view.feed.contains(where: { $0.open }) {
            try await Task.sleep(for: .milliseconds(20))
        }
        let question = try XCTUnwrap(model.view.feed.first(where: { $0.open }))
        model.dismiss(question)
        // Optimistically closed on the exact tap frame before any async desk reply returns.
        XCTAssertFalse(model.view.feed.contains(where: { $0.id == question.id && $0.open }))
        for _ in 0..<150 where model.answerActions.busy(question.id) {
            try await Task.sleep(for: .milliseconds(20))
        }
        XCTAssertFalse(model.view.feed.contains(where: { $0.id == question.id && $0.open }))
    }
}
