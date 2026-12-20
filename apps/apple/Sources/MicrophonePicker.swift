#if os(iOS)
import AVFoundation
import SwiftUI

// Read once per take, on the audio queue. A change on screen never moves a live recording.
enum MicChoice: String, CaseIterable {
    case automatic, builtIn, car, bluetooth

    static let key = "airband.microphone"
    static var saved: MicChoice {
        MicChoice(rawValue: UserDefaults.standard.string(forKey: key) ?? "") ?? .automatic
    }

    func available(inCar: Bool) -> MicChoice {
        switch self {
        case .car where !inCar, .bluetooth where inCar: return .automatic
        default: return self
        }
    }

    func next(inCar: Bool) -> MicChoice {
        switch available(inCar: inCar) {
        case .automatic: return .builtIn
        case .builtIn: return inCar ? .car : .bluetooth
        case .car, .bluetooth: return .automatic
        }
    }

    // nil keeps automatic car-first selection and the one retry on the phone.
    func carInput(phoneTap: Bool) -> CarMicrophone? {
        if phoneTap { return .handset }
        switch self {
        case .builtIn: return .handset
        case .car: return .car
        default: return nil
        }
    }

    func phonePort(bluetoothOffered: Bool) -> AVAudioSession.Port? {
        switch self {
        case .builtIn: return .builtInMic
        case .bluetooth where bluetoothOffered: return .bluetoothHFP
        default: return nil
        }
    }

    var label: String {
        switch self {
        case .automatic: return "Automatic"
        case .builtIn: return UIDevice.current.userInterfaceIdiom == .pad ? "iPad mic" : "iPhone mic"
        case .car: return "CarPlay on voice screen"
        case .bluetooth: return "Bluetooth when connected"
        }
    }

    var symbol: String {
        switch self {
        case .automatic: return "mic"
        case .builtIn: return UIDevice.current.userInterfaceIdiom == .pad ? "ipad" : "iphone"
        case .car: return "car.fill"
        case .bluetooth: return "headphones"
        }
    }
}

// Only the button observes route changes. Idle playback has no active microphone.
final class MicRoute: ObservableObject {
    struct Input: Equatable {
        let name: String
        let symbol: String

        init(_ port: AVAudioSessionPortDescription) {
            name = port.portName
            switch port.portType {
            case .carAudio: symbol = MicChoice.car.symbol
            case .builtInMic: symbol = MicChoice.builtIn.symbol
            case .bluetoothHFP, .headsetMic: symbol = MicChoice.bluetooth.symbol
            default: symbol = "mic.fill"
            }
        }
    }

    @Published private(set) var inCar = false
    @Published private(set) var active: Input?
    /// Something besides the phone itself is connected for sound: a car, Bluetooth, a headset, AirPlay. Only then
    /// is there a microphone to choose between, and only then is the button shown.
    @Published private(set) var several = MicRoute.severalNow()

    #if DEBUG
    /// For a test: as with something else connected for sound, or with the phone alone.
    convenience init(several: Bool) {
        self.init()
        self.several = several
    }
    #endif

    init() {
        NotificationCenter.default.addObserver(forName: AVAudioSession.routeChangeNotification, object: nil, queue: .main) { [weak self] _ in
            let now = MicRoute.severalNow()
            if self?.several != now { self?.several = now }
        }
    }

    /// Whether the phone's sound goes or can go anywhere but its own speaker and microphone, as it stands now.
    static func severalNow() -> Bool {
        let session = AVAudioSession.sharedInstance()
        let own: Set<AVAudioSession.Port> = [.builtInMic, .builtInSpeaker, .builtInReceiver]
        let route = session.currentRoute
        return (route.inputs + route.outputs).contains { !own.contains($0.portType) }
            || (session.availableInputs ?? []).contains { !own.contains($0.portType) }
    }

    func update(car: Bool, input: AVAudioSessionPortDescription?) {
        let current = input.map(Input.init)
        DispatchQueue.main.async {
            if self.inCar != car { self.inCar = car }
            if self.active != current { self.active = current }
        }
    }
}

struct MicrophonePicker: View {
    @ObservedObject var route: MicRoute
    @AppStorage(MicChoice.key) private var saved = MicChoice.automatic

    @State private var changed: MicChoice?

    var body: some View {
        // with only the phone's own microphone there is nothing to choose: no button
        if route.inCar || route.several { picker }
    }

    private var picker: some View {
        let choice = saved.available(inCar: route.inCar)
        let next = choice.next(inCar: route.inCar)
        return Menu {
            if let active = route.active { Text("Recording with \(active.name)") }
            Picker("Next microphone", selection: Binding(get: { choice }, set: { saved = $0 })) {
                ForEach(MicChoice.allCases.filter { $0.available(inCar: route.inCar) == $0 }, id: \.self) { mic in
                    Label(mic.label, systemImage: mic.symbol).tag(mic)
                }
            }
        } label: {
            RoundIcon(route.active?.symbol ?? choice.symbol, side: 40, glyph: 17, weight: .semibold)
                .foregroundStyle(route.active == nil ? Palette.ink : Palette.signal)
                .overlay(alignment: .bottomTrailing) {
                    if route.active != nil || choice != .automatic {
                        Image(systemName: "mic.circle.fill").font(.system(size: 15))
                            .foregroundStyle(Palette.ink, Palette.raised)
                    }
                }
        } primaryAction: {
            saved = next
        }
        .buttonStyle(.plain)
        .onChange(of: saved) { _, choice in changed = choice }
        .overlay(alignment: .topTrailing) {
            if let changed {
                Text(route.active == nil ? changed.label : "Next recording\n\(changed.label)")
                    .font(.footnote.weight(.semibold)).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 12).padding(.vertical, 8)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 12))
                    .frame(width: 156, alignment: .trailing).offset(y: 46)
                    .allowsHitTesting(false).accessibilityHidden(true)
                    .task(id: changed) {
                        try? await Task.sleep(for: .seconds(1.5))
                        if !Task.isCancelled { self.changed = nil }
                    }
            }
        }
        .accessibilityLabel("Microphone input")
        .accessibilityValue(route.active.map { "Recording with \($0.name). Next recording, \(choice.label)" } ?? choice.label)
        .accessibilityHint("Tap for \(next.label). Hold to choose a microphone.")
        .accessibilityIdentifier("microphone-input")
    }
}
#endif
