// What a banner for something he said offers, by what the core says of it.
import XCTest
@testable import Airband

@MainActor final class TakeTests: XCTestCase {
    func testSendNowGivesImmediateFeedbackAndDoesNotInterruptTwice() throws {
        let sends = QueuedSends()
        let first = try XCTUnwrap(sends.begin(agent: "a", line: "first"))
        XCTAssertEqual(sends.status(agent: "a", line: "first"), "Sending…")
        XCTAssertNil(sends.begin(agent: "a", line: "first"))
        XCTAssertNil(sends.begin(agent: "a", line: "second"))
        XCTAssertNotNil(sends.begin(agent: "b", line: "another"))
        sends.waiting(first)
        XCTAssertEqual(sends.status(agent: "a", line: "first"), "Still waiting for the computer…")
        XCTAssertTrue(sends.finish(first))
        XCTAssertNil(sends.status(agent: "a", line: "first"))
        let retry = try XCTUnwrap(sends.begin(agent: "a", line: "first"))
        sends.waiting(first)
        XCTAssertFalse(sends.finish(first))
        XCTAssertEqual(sends.status(agent: "a", line: "first"), "Sending…")
        XCTAssertTrue(sends.finish(retry))
        XCTAssertEqual(sends.status(agent: "b", line: "another"), "Sending…")
    }

    func testABannerBeingHeardAgainCannotBeTriedAgain() {
        XCTAssertFalse(TakeActions(DeskTake(id: "a", line: "Listening again.", busy: true)).canAct)
        XCTAssertTrue(TakeActions(DeskTake(id: "a", line: "Not heard. No words came back.", busy: false)).canAct)
    }

    func testTheRecordingsFolderIsLeftOutOfBackups() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("takes-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }
        RadioModel.protectTakes(dataDir: dir.path)
        let folder = URL(fileURLWithPath: takesFolder(dataDir: dir.path), isDirectory: true)
        XCTAssertEqual(try folder.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup, true)
    }

    func testARecordingIsPlayedOnlyThroughTheVoiceThatHoldsTheAudio() {
        let voice = Voice()
        // what cannot be read as sound is said to be so, and nothing is played
        XCTAssertEqual(voice.playClip(Data([1, 2, 3]), ended: {}), .unreadable)
        // a clip that plays is stopped by the same voice, and says it ended
        let ended = expectation(description: "ended")
        XCTAssertNil(voice.playClip(Voice.wav(frequency: 440, seconds: 2), ended: { ended.fulfill() }))
        voice.stopClip()
        // The audio session is set for playing, and set back after, on the voice's own queue and not before
        // playClip returns. On a simulator in CI the two together take most of a second (0.8 s in a run that
        // passed), so the wait is for those as well as for the stop.
        wait(for: [ended], timeout: 5)
    }
}
