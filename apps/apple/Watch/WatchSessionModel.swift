import AVFoundation
import Foundation
import WatchConnectivity
import WatchKit

/// Target for contextual Walkie-Talkie / reply from a specific card or agent (nil = route freely).
struct WalkieTarget: Equatable, Identifiable {
    var id: String { (re ?? "") + ":" + (agentId ?? "all") }
    let re: String?
    let agentId: String?
    let callsign: String?
    let badge: String?
    let colour: UInt8?
}

@MainActor
final class WatchSessionModel: NSObject, ObservableObject, WCSessionDelegate {
    static let shared = WatchSessionModel()

    private static let cacheKey = "airband.watch.snapshot.v1"

    @Published var snapshot: WatchSnapshot
    @Published var isReachable = false
    @Published var toast: String?
    @Published var walkieTarget: WalkieTarget?
    @Published var showWalkie = false
    @Published var showAgents = false
    @Published var speakingCardId: String?
    @Published var answeredCardIds: Set<String> = []

    private let synthesizer = AVSpeechSynthesizer()
    private var handoffActivity: NSUserActivity?
    private var toastTask: Task<Void, Never>?

    private override init() {
        if let cached = UserDefaults.standard.string(forKey: Self.cacheKey),
           let data = cached.data(using: .utf8),
           let decoded = try? JSONDecoder().decode(WatchSnapshot.self, from: data) {
            self.snapshot = decoded
        } else {
            self.snapshot = .empty
        }
        super.init()
        if WCSession.isSupported() {
            let session = WCSession.default
            session.delegate = self
            session.activate()
        }
    }

    /// Cards still visible on the wrist (excluding ones optimistically answered seconds ago).
    var visibleCards: [WatchCard] {
        snapshot.cards.filter { !answeredCardIds.contains($0.id) }
    }

    func openWalkie(for target: WalkieTarget?) {
        walkieTarget = target
        showWalkie = true
    }

    func refresh() {
        send(.refresh)
    }

    func tapCard(_ card: WatchCard, action: String, index: UInt32? = nil, label: String) {
        answeredCardIds.insert(card.id)
        WKInterfaceDevice.current().play(.success)
        showToast(label)
        send(.tap(messageId: card.id, action: action, index: index))
    }

    func pokeAgent(_ agentId: String, callsign: String) {
        WKInterfaceDevice.current().play(.directionUp)
        showToast("Poked \(callsign)")
        send(.pokeAgent(agentId: agentId))
    }

    func pokeAll() {
        WKInterfaceDevice.current().play(.directionUp)
        showToast("Poking stalled")
        send(.pokeAll)
    }

    func stopAgent(_ agentId: String, callsign: String) {
        WKInterfaceDevice.current().play(.stop)
        showToast("Stopping \(callsign)")
        send(.stopAgent(agentId: agentId))
    }

    func sendText(_ text: String, target: WalkieTarget?) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        if let re = target?.re {
            answeredCardIds.insert(re)
        }
        WKInterfaceDevice.current().play(.success)
        showToast(target?.callsign.map { "Sent to \($0)" } ?? "Sent")
        send(.sendText(text: trimmed, re: target?.re, agent: target?.agentId))
    }

    func choose(_ guess: WatchWhoGuess) {
        WKInterfaceDevice.current().play(.success)
        showToast("Sent to \(guess.callsign)")
        send(.choose(agentId: guess.id))
    }

    func chooseAll() {
        WKInterfaceDevice.current().play(.success)
        showToast("Sent to all")
        send(.chooseAll)
    }

    func dropAsk() {
        WKInterfaceDevice.current().play(.click)
        send(.dropAsk)
    }

    /// Read a card's summary aloud on the Watch speaker / AirPods (and stop if tapped again).
    func toggleSpeak(_ card: WatchCard) {
        if speakingCardId == card.id {
            synthesizer.stopSpeaking(at: .immediate)
            speakingCardId = nil
            send(.stopReading)
            return
        }
        synthesizer.stopSpeaking(at: .immediate)
        speakingCardId = card.id
        WKInterfaceDevice.current().play(.click)
        let text = card.fullShort.isEmpty ? card.preview : card.fullShort
        let utterance = AVSpeechUtterance(string: "\(card.callsign). \(text)")
        utterance.rate = AVSpeechUtteranceDefaultSpeechRate * 1.05
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .spokenAudio, options: [.duckOthers])
        try? AVAudioSession.sharedInstance().setActive(true)
        synthesizer.speak(utterance)
        // Clear speaking indicator after estimated duration if user hasn't stopped it.
        let id = card.id
        let approxSeconds = max(3.0, Double(text.count) / 14.0)
        Task {
            try? await Task.sleep(for: .seconds(approxSeconds))
            if self.speakingCardId == id && !self.synthesizer.isSpeaking {
                self.speakingCardId = nil
            }
        }
    }

    /// Hand off a long card to the paired iPhone via both Handoff (`NSUserActivity`) and a live `WCSession` command.
    func openOnPhone(_ card: WatchCard) {
        advertiseHandoff(agentId: card.agentId, messageId: card.id)
        WKInterfaceDevice.current().play(.directionUp)
        showToast("Opening on iPhone")
        send(.openOnPhone(agentId: card.agentId, messageId: card.id))
    }

    func advertiseHandoff(agentId: String, messageId: String?) {
        handoffActivity?.invalidate()
        let activity = NSUserActivity(activityType: WatchWire.openMessageActivityType)
        activity.title = "Open in airband"
        activity.isEligibleForHandoff = true
        var info: [String: Any] = [WatchWire.activityAgentKey: agentId]
        if let messageId { info[WatchWire.activityMessageKey] = messageId }
        activity.userInfo = info
        activity.becomeCurrent()
        handoffActivity = activity
    }

    /// Send raw 16 kHz mono 16-bit PCM recorded by `WatchAudioRecorder` to the iPhone companion bridge.
    func sendAudio(_ pcm16: Data, target: WalkieTarget?) {
        guard !pcm16.isEmpty else { return }
        if let re = target?.re {
            answeredCardIds.insert(re)
        }
        WKInterfaceDevice.current().play(.success)
        showToast(target?.callsign.map { "Sent to \($0)" } ?? "Sent voice")

        guard WCSession.isSupported() else { return }
        let session = WCSession.default
        var meta: [String: String] = [:]
        if let re = target?.re { meta[WatchWire.audioReKey] = re }
        if let agent = target?.agentId { meta[WatchWire.audioAgentKey] = agent }

        // Use fast live `sendMessageData` when reachable and clip fits comfortably under WatchConnectivity's ~65 KB
        // message limit (~1.7s at 32 KB/s); otherwise use reliable background `transferFile`.
        if session.isReachable, pcm16.count <= 52_000,
           let header = try? JSONSerialization.data(withJSONObject: meta) {
            var packet = Data()
            var lengthBE = UInt32(header.count).bigEndian
            packet.append(Data(bytes: &lengthBE, count: 4))
            packet.append(header)
            packet.append(pcm16)
            session.sendMessageData(packet, replyHandler: { [weak self] _ in
                Task { @MainActor in self?.refresh() }
            }, errorHandler: { [weak self] _ in
                Task { @MainActor in self?.transferAudioFile(pcm16, meta: meta) }
            })
        } else {
            transferAudioFile(pcm16, meta: meta)
        }
    }

    private func transferAudioFile(_ pcm16: Data, meta: [String: String]) {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("watch-\(UUID().uuidString).pcm")
        do {
            try pcm16.write(to: url, options: .atomic)
            WCSession.default.transferFile(url, metadata: meta)
        } catch {
            showToast("Couldn\u{2019}t send audio")
        }
    }

    private func send(_ command: WatchCommand) {
        guard WCSession.isSupported(), let data = try? JSONEncoder().encode(command) else { return }
        let payload: [String: Any] = [WatchWire.commandKey: data]
        let session = WCSession.default
        if session.isReachable {
            session.sendMessage(payload, replyHandler: { [weak self] reply in
                if let json = reply[WatchWire.snapshotKey] as? String {
                    Task { @MainActor in self?.applySnapshotJSON(json) }
                }
            }, errorHandler: { _ in
                if case .refresh = command {} else {
                    session.transferUserInfo(payload)
                }
            })
        } else if case .refresh = command {
            // Nothing to queue while unreachable; keep cached applicationContext.
        } else {
            session.transferUserInfo(payload)
        }
    }

    private func showToast(_ text: String) {
        toast = text
        toastTask?.cancel()
        toastTask = Task {
            try? await Task.sleep(for: .seconds(1.6))
            if !Task.isCancelled && self.toast == text {
                self.toast = nil
            }
        }
    }

    private func applySnapshotJSON(_ json: String) {
        guard let data = json.data(using: .utf8),
              let decoded = try? JSONDecoder().decode(WatchSnapshot.self, from: data) else { return }
        let previousAskIds = Set(snapshot.cards.filter { $0.kind == .permission || $0.kind == .question }.map(\.id))
        let nextAskIds = Set(decoded.cards.filter { $0.kind == .permission || $0.kind == .question }.map(\.id))
        if !nextAskIds.subtracting(previousAskIds).isEmpty && snapshot.updatedAt > 0 {
            WKInterfaceDevice.current().play(.notification)
        }
        snapshot = decoded
        // Prune optimistic answered markers once the snapshot no longer carries those ids.
        let activeIds = Set(decoded.cards.map(\.id))
        answeredCardIds = answeredCardIds.intersection(activeIds)
        UserDefaults.standard.set(json, forKey: Self.cacheKey)
    }

    // MARK: - WCSessionDelegate

    nonisolated func session(_ session: WCSession, activationDidCompleteWith activationState: WCSessionActivationState, error: Error?) {
        let reachable = session.isReachable
        let contextJSON = session.receivedApplicationContext[WatchWire.snapshotKey] as? String
        Task { @MainActor in
            self.isReachable = reachable
            if let contextJSON { self.applySnapshotJSON(contextJSON) }
            if activationState == .activated { self.refresh() }
        }
    }

    nonisolated func sessionReachabilityDidChange(_ session: WCSession) {
        let reachable = session.isReachable
        Task { @MainActor in
            self.isReachable = reachable
            if reachable { self.refresh() }
        }
    }

    nonisolated func session(_ session: WCSession, didReceiveApplicationContext applicationContext: [String: Any]) {
        guard let json = applicationContext[WatchWire.snapshotKey] as? String else { return }
        Task { @MainActor in self.applySnapshotJSON(json) }
    }

    nonisolated func session(_ session: WCSession, didReceiveMessage message: [String: Any]) {
        guard let json = message[WatchWire.snapshotKey] as? String else { return }
        Task { @MainActor in self.applySnapshotJSON(json) }
    }
}
