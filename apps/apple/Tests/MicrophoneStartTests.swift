import AudioToolbox
import XCTest
@testable import Airband

final class MicrophoneStartTests: XCTestCase {
    func testFormatRejectionRebuildsBeforeTheSecondAttempt() {
        var steps: [String] = []
        let error = NSError(domain: NSOSStatusErrorDomain, code: -10868)
        XCTAssertTrue(MicrophoneStart.onPhone(allowed: { true }, rebuild: { steps.append("rebuild") }) {
            steps.append("start")
            return steps.count == 1 ? MicrophoneStart(error: error) : .opened
        })
        XCTAssertEqual(steps, ["start", "rebuild", "start"])
    }

    func testOnlyOneRetryAndOnlyForAnUnsupportedFormat() {
        let other = MicrophoneStart(error: NSError(domain: NSOSStatusErrorDomain, code: -10875))
        for result in [MicrophoneStart.opened, .failed, other, .unsupportedFormat] {
            var attempts = 0
            var rebuilds = 0
            let opened = MicrophoneStart.onPhone(allowed: { true }, rebuild: { rebuilds += 1 }) {
                attempts += 1
                return result
            }
            XCTAssertEqual(opened, result == .opened)
            XCTAssertEqual(rebuilds, result == .unsupportedFormat ? 1 : 0)
            XCTAssertEqual(attempts, 1 + rebuilds)
        }
        XCTAssertEqual(other, .failed)
    }

    func testCancellationBeforeOrDuringRebuildPreventsRestart() {
        for active in [false, true] {
            var allowed = active
            var attempts = 0
            XCTAssertFalse(MicrophoneStart.onPhone(allowed: { allowed }, rebuild: {
                XCTAssertTrue(active)
                allowed = false
            }) {
                attempts += 1
                return .unsupportedFormat
            })
            XCTAssertEqual(attempts, 1)
        }
    }
}
