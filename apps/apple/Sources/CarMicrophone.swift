// A CarPlay take tries the car mic first and retries once on the phone's built-in mic.
// While recording, iOS commonly pairs the built-in mic with the earpiece (Receiver) instead
// of CarAudio, so matching only checks the active input port; playback restores CarAudio
// separately when switching back to `.playback`.
enum CarMicrophone: String {
    case car, phone
    // A phone press with Maps or another app on the dashboard. The car
    // fallback above requires car output, an independent phone press does not.
    case handset = "built-in"

    func matches(input: CarMicrophone?, carOutput: Bool) -> Bool {
        switch self {
        case .car: return input == .car
        case .phone, .handset: return input == .phone
        }
    }

    static func open(allowed: () -> Bool, phoneOffered: () -> Bool, capture: (CarMicrophone) -> Bool) -> Bool {
        guard allowed() else { return false }
        if capture(.car) { return true }
        guard allowed() else { return false }
        return capture(phoneOffered() ? .phone : .car)
    }
}

// The core can call recordStart before or after the UI gets its "opened" result.
// Remember just the foreground phone tap that can start without a car template.
// A CarPlay action or automatic reply may never make that choice for him.
struct CarMicRequest {
    private(set) var phoneTap = false

    mutating func opened(onPhone: Bool, voiceVisible: Bool) {
        phoneTap = onPhone && !voiceVisible
    }

    func ready(voiceVisible: Bool) -> Bool { phoneTap || voiceVisible }

    mutating func takePhoneTap() -> Bool {
        defer { phoneTap = false }
        return phoneTap
    }

    mutating func cancel() { phoneTap = false }
}
