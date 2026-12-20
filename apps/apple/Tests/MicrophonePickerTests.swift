import AVFoundation
import SwiftUI
import XCTest
@testable import Airband

final class MicrophonePickerTests: XCTestCase {
    func testTapReachesEveryChoiceAndReturnsToAutomatic() {
        for car in [false, true] {
            let device = MicChoice.automatic.next(inCar: car)
            XCTAssertEqual(device, .builtIn)
            let external = device.next(inCar: car)
            XCTAssertEqual(external, car ? .car : .bluetooth)
            XCTAssertEqual(external.next(inCar: car), .automatic)
        }
    }

    func testDisconnectDoesNotPinAnUnavailableMicOrStealCarAudioForBluetooth() {
        XCTAssertEqual(MicChoice.car.available(inCar: false), .automatic)
        XCTAssertEqual(MicChoice.bluetooth.available(inCar: true), .automatic)
        for car in [false, true] {
            XCTAssertEqual(MicChoice.builtIn.available(inCar: car), .builtIn)
            XCTAssertEqual(MicChoice.automatic.available(inCar: car), .automatic)
        }
    }

    func testOnlyRequestBluetoothIfTheActivatedSessionOffersIt() {
        XCTAssertNil(MicChoice.bluetooth.phonePort(bluetoothOffered: false))
        XCTAssertEqual(MicChoice.bluetooth.phonePort(bluetoothOffered: true), .bluetoothHFP)
        XCTAssertEqual(MicChoice.builtIn.phonePort(bluetoothOffered: true), .builtInMic)
        XCTAssertNil(MicChoice.automatic.phonePort(bluetoothOffered: true))
    }

    func testCarSelectionKeepsThePhonePathAndTheVoiceScreenSeparate() {
        for choice in MicChoice.allCases {
            XCTAssertEqual(choice.carInput(phoneTap: true), .handset)
        }
        XCTAssertEqual(MicChoice.builtIn.carInput(phoneTap: false), .handset)
        XCTAssertEqual(MicChoice.car.carInput(phoneTap: false), .car)
        XCTAssertNil(MicChoice.automatic.carInput(phoneTap: false))
        XCTAssertNil(MicChoice.bluetooth.carInput(phoneTap: false))
    }

    @MainActor
    func testSelectorHasACompactTapTarget() throws {
        // with something else connected for sound there is a microphone to choose: the button is there
        let picker = MicrophonePicker(route: MicRoute(several: true))
        let image = try XCTUnwrap(ImageRenderer(content: picker).uiImage)
        XCTAssertEqual(image.size.width, 40, accuracy: 1)
        XCTAssertEqual(image.size.height, 40, accuracy: 1)
        for mic in MicChoice.allCases {
            XCTAssertNotNil(UIImage(systemName: mic.symbol))
        }
    }
}
