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

    func testAStaleInputCannotStartTheFallback() {
        XCTAssertFalse(CarMicrophone.car.matches(input: nil, carOutput: true))
        XCTAssertFalse(CarMicrophone.phone.matches(input: .car, carOutput: true))
        XCTAssertFalse(CarMicrophone.phone.matches(input: nil, carOutput: true))
        // iOS commonly pairs the built-in mic with Receiver while recording; that is still a valid phone capture.
        XCTAssertTrue(CarMicrophone.phone.matches(input: .phone, carOutput: false))
        var attempts: [CarMicrophone] = []
        XCTAssertTrue(CarMicrophone.open(allowed: { true }, phoneOffered: { true }) { mic in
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

    func testPhonePressBeforeTheCoreDoesNotWaitForCarPlay() {
        var request = CarMicRequest()
        request.opened(onPhone: true, voiceVisible: false)
        XCTAssertTrue(request.ready(voiceVisible: false))
        XCTAssertTrue(request.takePhoneTap())
        XCTAssertFalse(request.ready(voiceVisible: false))
        XCTAssertFalse(request.takePhoneTap())
    }

    func testPhonePressCanWakeTheCoreWhileMapsIsShowing() {
        var request = CarMicRequest()
        XCTAssertFalse(request.ready(voiceVisible: false))
        request.opened(onPhone: true, voiceVisible: false)
        XCTAssertTrue(request.ready(voiceVisible: false))
        XCTAssertTrue(request.takePhoneTap())
        XCTAssertTrue(CarMicrophone.handset.matches(input: .phone, carOutput: false))
        XCTAssertTrue(CarMicrophone.handset.matches(input: .phone, carOutput: true))
        XCTAssertFalse(CarMicrophone.handset.matches(input: .car, carOutput: true))
        XCTAssertFalse(CarMicrophone.handset.matches(input: nil, carOutput: true))
    }

    func testCarAndHandsFreeStartsStillRequireTheVoiceScreen() {
        var request = CarMicRequest()
        request.opened(onPhone: false, voiceVisible: false)
        XCTAssertFalse(request.ready(voiceVisible: false))
        XCTAssertTrue(request.ready(voiceVisible: true))
        XCTAssertFalse(request.takePhoneTap())
        request.opened(onPhone: true, voiceVisible: true)
        XCTAssertFalse(request.takePhoneTap())
        XCTAssertTrue(CarMicrophone.phone.matches(input: .phone, carOutput: false))
    }

    func testCancelledPhonePressCannotAuthorizeTheNextCarTake() {
        var request = CarMicRequest()
        request.opened(onPhone: true, voiceVisible: false)
        request.cancel()
        XCTAssertFalse(request.ready(voiceVisible: false))
        XCTAssertFalse(request.takePhoneTap())
    }
}
