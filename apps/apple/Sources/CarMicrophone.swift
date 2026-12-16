// A CarPlay take has one retry. The phone can supply the microphone only if
// the car still has the speakers. The route can change again as the engine starts.
enum CarMicrophone: String {
    case car, phone

    func matches(input: CarMicrophone?, carOutput: Bool) -> Bool {
        input == self && carOutput
    }

    static func open(allowed: () -> Bool, phoneOffered: () -> Bool, capture: (CarMicrophone) -> Bool) -> Bool {
        guard allowed() else { return false }
        if capture(.car) { return true }
        guard allowed() else { return false }
        return capture(phoneOffered() ? .phone : .car)
    }
}
