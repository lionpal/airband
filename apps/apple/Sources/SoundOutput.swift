// The system's names for where sound goes, as the core's (`audio_policy.rs`): the core decides what each means.
#if os(iOS)
import AVFoundation

extension AVAudioSession.Port {
    var soundOutput: SoundOutput {
        switch self {
        case .builtInSpeaker: .phoneSpeaker
        case .builtInReceiver: .phoneEarpiece
        case .headphones: .wiredHeadphones
        case .bluetoothA2DP, .bluetoothHFP, .bluetoothLE: .bluetooth
        case .carAudio: .car
        default: .other
        }
    }
}
#endif
