import AudioToolbox
import Foundation

enum MicrophoneStart {
    case opened, failed, unsupportedFormat

    init(error: Error) {
        self = (error as NSError).code == Int(kAudioUnitErr_FormatNotSupported) ? .unsupportedFormat : .failed
    }

    // A route change can leave the old engine with a format the new input refuses.
    // Rebuild once for that error, while the same press still owns the microphone.
    static func onPhone(allowed: () -> Bool, rebuild: () -> Void, start: () -> MicrophoneStart) -> Bool {
        let first = start()
        guard first == .unsupportedFormat, allowed() else { return first == .opened }
        rebuild()
        return allowed() && start() == .opened
    }
}
