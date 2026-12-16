import XCTest
@testable import Airband

final class CarMicrophoneTests: XCTestCase {
    func testCarFramesFinishStartupWithoutChangingInputs() {
        var attempts: [CarMicrophone] = []
        XCTAssertTrue(CarMicrophone.open(allowed: { true }, phoneOffered: { true }) { mic in
            attempts.append(mic)
            return true
        })
        XCTAssertEqual(attempts, [.car])
    }

    func testNoCarFramesRetriesOnceOnThePhoneWithCarOutput() {
        var attempts: [CarMicrophone] = []
        XCTAssertTrue(CarMicrophone.open(allowed: { true }, phoneOffered: { true }) { mic in
            attempts.append(mic)
            // Both routes initially settle, but only the phone delivers a buffer.
            return mic.matches(input: mic, carOutput: true) && mic == .phone
        })
        XCTAssertEqual(attempts, [.car, .phone])
    }

    func testAStaleInputOrALostCarOutputCannotStartTheFallback() {
        XCTAssertFalse(CarMicrophone.car.matches(input: nil, carOutput: true))
        XCTAssertFalse(CarMicrophone.phone.matches(input: .car, carOutput: true))
        XCTAssertFalse(CarMicrophone.phone.matches(input: nil, carOutput: true))
        var attempts: [CarMicrophone] = []
        XCTAssertFalse(CarMicrophone.open(allowed: { true }, phoneOffered: { true }) { mic in
            attempts.append(mic)
            return mic.matches(input: .phone, carOutput: false)
        })
        XCTAssertEqual(attempts, [.car, .phone])
    }

    func testWithoutAPhoneInputOnlyTheCarIsRetried() {
        var attempts: [CarMicrophone] = []
        XCTAssertFalse(CarMicrophone.open(allowed: { true }, phoneOffered: { false }) { mic in
            attempts.append(mic)
            return false
        })
        XCTAssertEqual(attempts, [.car, .car])
    }

    func testEndingTheTakeDuringStartupPreventsTheFallback() {
        var active = true
        var attempts: [CarMicrophone] = []
        XCTAssertFalse(CarMicrophone.open(allowed: { active }, phoneOffered: { true }) { mic in
            attempts.append(mic)
            active = false
            return false
        })
        XCTAssertEqual(attempts, [.car])
        XCTAssertFalse(CarMicrophone.open(allowed: { active }, phoneOffered: { true }) { _ in
            XCTFail("A closed take must not start another microphone.")
            return true
        })
    }
}
