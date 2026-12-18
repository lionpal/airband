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

    func testTheOpeningRunsOnUnderTheChatAndClosesTowardsItsAnchor() {
        let chat = CGRect(x: 0, y: 100, width: 400, height: 700)
        // open: the chat's frame and the strip under it, where the Latest button and a recording's colours are drawn
        XCTAssertEqual(StageOpening(radius: 0, scale: 1, anchor: 0.5, below: 34).frame(in: chat), CGRect(x: 0, y: 100, width: 400, height: 734))
        // closed: a band about the row he tapped
        let closed = StageOpening(radius: 20, scale: 0.12, anchor: 0.5, below: 34).frame(in: chat)
        XCTAssertEqual(closed.minY, 450 - 350 * 0.12, accuracy: 0.01)
        XCTAssertEqual(closed.maxY, 450 + 384 * 0.12, accuracy: 0.01)
    }

    func testTheDrawersPullIsMovingOnlyWhilePulled() {
        let pull = DrawerPull()
        XCTAssertFalse(pull.moving)
        pull.drag = 40
        XCTAssertTrue(pull.moving)
        pull.drag = -12
        XCTAssertTrue(pull.moving)
        pull.drag = 0
        XCTAssertFalse(pull.moving)
    }

    func testTheBarGoesDownIntoTheStripUnderTheScreenOnlyWhereThereIsOne() {
        XCTAssertEqual(FeedView.sunk(into: 34, box: false, keyboard: false), 28)
        XCTAssertEqual(FeedView.sunk(into: 34, box: true, keyboard: false), 14)
        XCTAssertEqual(FeedView.sunk(into: 0, box: false, keyboard: false), 0)
        XCTAssertEqual(FeedView.sunk(into: 336, box: true, keyboard: true), 0)
    }
}
