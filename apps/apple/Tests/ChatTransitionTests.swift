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

final class FollowEndTests: XCTestCase {
    func testOneScrollWaitsAtATime() {
        var follow = FollowEnd()
        XCTAssertTrue(follow.asks(at: 0))
        XCTAssertFalse(follow.asks(at: 0.01))
        follow.done()
        XCTAssertTrue(follow.asks(at: 0.02))
    }

    /// A chat whose end will not stay in view is not scrolled for ever: after so many in a second it is left,
    /// and followed again once it has been quiet.
    func testItStopsAfterTooManyInARowAndStartsAgainLater() {
        var follow = FollowEnd()
        for n in 0..<FollowEnd.most {
            XCTAssertTrue(follow.asks(at: Double(n) * 0.01))
            follow.done()
        }
        XCTAssertFalse(follow.asks(at: 0.5))
        XCTAssertFalse(follow.asks(at: 0.9))
        XCTAssertTrue(follow.asks(at: 0.2 + FollowEnd.within))
    }
}
