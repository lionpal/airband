import SwiftUI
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

    func testHomeBackdropNeverStretchesVerticallyAcrossKeyboardChanges() {
        let captured = CGSize(width: 393, height: 410)
        // Keyboard dropped: bounds grew taller, snapshot keeps its exact 1:1 captured height.
        XCTAssertEqual(
            SwipeBack.backdropFrame(captured: captured, in: CGRect(x: 0, y: 0, width: 393, height: 760)),
            CGRect(x: 0, y: 0, width: 393, height: 410)
        )
        // Keyboard rose: bounds shrank shorter, snapshot keeps its exact 1:1 captured height (clipped at bottom).
        XCTAssertEqual(
            SwipeBack.backdropFrame(captured: CGSize(width: 393, height: 760), in: CGRect(x: 0, y: 0, width: 393, height: 410)),
            CGRect(x: 0, y: 0, width: 393, height: 760)
        )
        // Width changed (rotation / Split View): discard stale snapshot.
        XCTAssertNil(SwipeBack.backdropFrame(captured: captured, in: CGRect(x: 0, y: 0, width: 852, height: 393)))
    }
}

final class ScrollMemoryTests: XCTestCase {
    private func chat(tall: CGFloat, at offset: CGFloat, bar: CGFloat = 100) -> ScrollGeometry {
        ScrollGeometry(contentOffset: CGPoint(x: 0, y: offset), contentSize: CGSize(width: 390, height: tall), contentInsets: EdgeInsets(top: 0, leading: 0, bottom: bar, trailing: 0), containerSize: CGSize(width: 390, height: 700))
    }

    /// A chat standing well past its end shows nothing of itself: that is told apart from being at its end,
    /// from a pull by hand, and from a chat shorter than the screen.
    func testAChatPastItsEndIsToldApart() {
        // 3000 tall with a 100 bar under it: its end is in view at offset 2400
        XCTAssertTrue(ScrollMemory.atEnd(chat(tall: 3000, at: 2400)))
        XCTAssertFalse(ScrollMemory.pastEnd(chat(tall: 3000, at: 2400)))
        XCTAssertFalse(ScrollMemory.pastEnd(chat(tall: 3000, at: 2400 + 80)), "a pull past the end springs back by itself")
        XCTAssertTrue(ScrollMemory.pastEnd(chat(tall: 3000, at: 2400 + 500)))
        XCTAssertFalse(ScrollMemory.pastEnd(chat(tall: 3000, at: 1000)))
        // lines above were let go and the chat is now far shorter than where it stands
        XCTAssertTrue(ScrollMemory.pastEnd(chat(tall: 900, at: 2400)))
        // a chat shorter than the screen, at its top
        XCTAssertFalse(ScrollMemory.pastEnd(chat(tall: 200, at: 0)))
    }
}
