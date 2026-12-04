// The app's side of the core's host: sound in and out, what changed, the keys he gave, and the models this phone
// runs itself. The core calls these on its own threads.
import AVFoundation
import Foundation
import SwiftUI
#if os(iOS)
import UIKit
#endif

extension RadioModel {
    /// The keys he has given this phone, by provider. Kept in the Keychain group only the app can read, on this
    /// phone only. Only the core asks for one, to use it: no screen is ever handed a key.
    nonisolated private var keys: KeychainRead<[String: String]> {
        Stored.load("airband.keys", in: .appOnly)
    }

    nonisolated func secret(name: String) -> String? {
        keysLock.lock()
        defer { keysLock.unlock() }
        guard case .found(let all) = keys else { return nil }
        return all[name]
    }
    nonisolated func keepSecret(name: String, value: String?) {
        keysLock.lock()
        defer { keysLock.unlock() }
        // keys that could not be read are never written over with this one alone
        var all: [String: String]
        switch keys {
        case .found(let kept): all = kept
        case .none: all = [:]
        case .failed: note(text: RadioModel.keysUnread); return
        }
        all[name] = value
        if !Stored.keep("airband.keys", all, in: .appOnly) { note(text: RadioModel.keyNotKept) }
    }

    nonisolated func device() -> HostDevice {
        HostDevice(engines: engines.keys.sorted(), os: "ios", osVersion: Self.systemVersion, osBuild: NeuralEngineListening.preparedFor, teamColours: UInt8(TeamColours.rgb.count))
    }

    /// The system's major version, as the catalogue's rows count it: by the phone's. A Mac runs what the phone of
    /// its year runs (Core ML's models and their engines come to both together), so macOS 15 counts as iOS 18,
    /// and from 26, when Apple gave both one number, as itself.
    nonisolated static var systemVersion: UInt32 {
        let major = ProcessInfo.processInfo.operatingSystemVersion.majorVersion
        #if os(macOS)
        return UInt32(major >= 26 ? major : major + 3)
        #else
        return UInt32(major)
        #endif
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
    nonisolated func recordStart(rate: UInt32) -> Bool {
        #if os(macOS)
        // a call listening for his reply opens the microphone without his press: the model loads as he starts
        ownListening.warm()
        #endif
        return voice.recordStart(rate: rate)
    }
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
