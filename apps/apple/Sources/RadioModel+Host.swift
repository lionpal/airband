// The app's side of the core's host: sound in and out, what changed, the keys he gave, and the models this phone
// runs itself. The core calls these on its own threads.
import AVFoundation
import Foundation
import SwiftUI
#if os(iOS)
import UIKit
#endif
#if canImport(CoreAI)
import CoreAI
#endif

extension DeviceKind {
    /// The kind of device this build runs on: what the core and the screens call it.
    static var here: DeviceKind {
        #if os(macOS)
        .mac
        #else
        .phone
        #endif
    }
    /// What he calls it, in the core's words: "phone", "Mac".
    var word: String { deviceWord(kind: self) }
}

extension RadioModel {
    /// Where the core keeps the keys he has given this phone: the Keychain group only the app can read, on this
    /// phone only. Only the core reads a key, to use it: no screen is ever handed one.
    nonisolated func vault() -> Vault { KeychainVault.shared }

    nonisolated func device() -> HostDevice {
        HostDevice(engines: engines.keys.sorted(), os: "ios", osVersion: Self.systemVersion, arch: Self.chipArchitecture, osBuild: NeuralEngineListening.preparedFor, teamColours: UInt8(TeamColours.rgb.count), kind: .here)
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

    /// What Core AI calls this device's chip ("h16g"), from iOS and macOS 27: the core fetches a model's files
    /// compiled for that chip when its row has them (`CoreAIListening.asset` picks them by the same name). Empty
    /// before 27.
    nonisolated static var chipArchitecture: String {
        #if canImport(CoreAI)
        if #available(iOS 27, macOS 27, *) { return AIModel.deviceArchitectureName }
        #endif
        return ""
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
    nonisolated func note(text: String, level: NoteLevel) {
        // he may not be looking at the screen: what went wrong, or wants him, is heard as well as shown
        if level == .error || level == .warning { voice.uhOh() }
        // the core says only that the microphone did not start: which step failed, and on what route, is the app's
        let why = voice.whyNotStarted().map { " (\($0))" } ?? ""
        DispatchQueue.main.async { self.notice = Notice(text: text + why, level: level) }
    }
    nonisolated func watching() -> Bool {
        frontLock.lock()
        defer { frontLock.unlock() }
        return front
    }
}
