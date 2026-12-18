import XCTest
@testable import Airband

@MainActor final class ChatTransitionTests: XCTestCase {
    func testReleaseUsesDirectionAndRespectsCancellation() {
        func commits(_ distance: CGFloat, _ flung: CGFloat, cancelled: Bool = false) -> Bool {
            SwipeBack.commits(distance: distance, width: 400, flung: flung, cancelled: cancelled)
        }
        XCTAssertFalse(commits(80, 0))
        XCTAssertTrue(commits(80, 200))
        XCTAssertTrue(commits(180, 0))
        XCTAssertFalse(commits(250, -210))
        XCTAssertFalse(commits(350, 200, cancelled: true))
    }

    func testAnotherChatInvalidatesTheReturnInFlight() {
        let back = SwipeBack()
        let first = UUID()
        back.drag = 80
        back.beginReturn(first, width: 400)
        XCTAssertTrue(back.pulling && back.finishing)
        back.reset()
        XCTAssertFalse(back.pulling || back.finishing)
        XCTAssertEqual(back.drag, 0)
        back.beginReturn(UUID(), width: 400)
        XCTAssertNotEqual(back.returnID, first)
    }
}
