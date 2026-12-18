import XCTest
@testable import Airband

final class OthersSoundTests: XCTestCase {
    func testASessionThatPlaysAloneLeavesHisMusicPaused() {
        XCTAssertEqual(OthersSound.untouched.after(mixes: false, ducks: false), .paused)
        XCTAssertEqual(OthersSound.turnedDown.after(mixes: false, ducks: false), .paused)
    }

    func testOurVoiceTurnsHisMusicDownAndPlayingOverItLeavesItAlone() {
        XCTAssertEqual(OthersSound.untouched.after(mixes: true, ducks: true), .turnedDown)
        XCTAssertEqual(OthersSound.turnedDown.after(mixes: true, ducks: false), .untouched)
        XCTAssertEqual(OthersSound.untouched.after(mixes: true, ducks: false), .untouched)
    }

    /// Setting the session to play over other apps never brings back music it paused: it stays owed until the
    /// session is let go.
    func testPausedMusicStaysPausedWhateverIsSetNext() {
        XCTAssertEqual(OthersSound.paused.after(mixes: true, ducks: true), .paused)
        XCTAssertEqual(OthersSound.paused.after(mixes: true, ducks: false), .paused)
    }

    func testPausedMusicIsGivenBackBeforeAnythingButListeningIsSet() {
        XCTAssertTrue(OthersSound.paused.givenBackFirst(listening: false))
        XCTAssertFalse(OthersSound.paused.givenBackFirst(listening: true))
        XCTAssertFalse(OthersSound.turnedDown.givenBackFirst(listening: false))
        XCTAssertFalse(OthersSound.untouched.givenBackFirst(listening: false))
    }

    func testLettingGoIsTriedAgainAFewTimesAndThenNoMore() {
        XCTAssertNotNil(OthersSound.again(after: 1))
        XCTAssertNotNil(OthersSound.again(after: 7))
        XCTAssertNil(OthersSound.again(after: 8))
    }
}
