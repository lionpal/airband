// The app's side of the core's host: sound in and out, what changed, the keys he gave, and the models this phone
// runs itself. The core calls these on its own threads.
import AVFoundation
import Foundation
import SwiftUI
import UIKit

extension RadioModel {
    /// Where the core keeps the keys he has given this phone: the Keychain group only the app can read, on this
    /// phone only. Only the core reads a key, to use it: no screen is ever handed one.
    nonisolated func vault() -> Vault { KeychainVault.shared }

    nonisolated func device() -> HostDevice {
        HostDevice(engines: engines.keys.sorted(), os: "ios", osVersion: UInt32(ProcessInfo.processInfo.operatingSystemVersion.majorVersion), osBuild: NeuralEngineListening.preparedFor, teamColours: UInt8(TeamColours.rgb.count))
    }

    /// The core asks for a model to be run by one of the engines above.
    nonisolated func runModel(engine: String, folder: String, job: ChoiceJob, input: Data) -> Data? {
        engines[engine]?(folder, job, input)
    }

    /// How far the voice has got in what it is saying, in characters, by the clock of the sound itself.
    func captionReached() -> Int {
        guard let caption, let position = voice.clipPosition() else { return 0 }
        return caption.reached(position)
    }

    // MARK: DeskHost: called by the core, on its own threads

    nonisolated func play(rate: UInt32, pcm: Data, last: Bool) { voice.play(rate: rate, pcm: pcm, last: last) }
    nonisolated func recordStart(rate: UInt32) -> Bool { voice.recordStart(rate: rate) }
    nonisolated func recordRead() -> Data { voice.recordRead() }
    nonisolated func recordStop() { voice.recordStop() }
    nonisolated func changed() { DispatchQueue.main.async { self.refresh() } }
    nonisolated func status(status: RadioStatus) {
        DispatchQueue.main.async {
            self.status = status
            if case .speaking = status {} else { self.caption = nil }
            // his words stay up while they are being sent, and go when the microphone has closed and they have gone
            if case .listening = status {} else if case .sending = status {} else { self.hearing = "" }
        }
    }
    nonisolated func hearing(text: String) { DispatchQueue.main.async { self.hearing = text } }
    nonisolated func words(text: String, starts: [UInt32], atMs: [UInt32]) {
        DispatchQueue.main.async {
            let more = zip(starts, atMs).map { (Int($0), Double($1) / 1000) }
            if text.isEmpty { self.caption?.marks.append(contentsOf: more) } else { self.caption = Caption(text: text, marks: more) }
        }
    }
    nonisolated func note(text: String) {
        // he may not be looking at the screen: it is heard as well as shown
        voice.uhOh()
        DispatchQueue.main.async { self.problem = text }
    }
    nonisolated func watching() -> Bool {
        frontLock.lock()
        defer { frontLock.unlock() }
        return front
    }
}
