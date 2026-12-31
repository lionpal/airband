#if os(iOS)
import Foundation
import WatchConnectivity

/// Companion WatchConnectivity bridge on iPhone: pushes compact `WatchSnapshot` updates from `Desk` to the
/// paired Apple Watch and executes incoming Watch actions (answers, permissions, single-agent Poke, quick
/// replies, Walkie-Talkie PCM clips, Read Aloud, and Handoff to iPhone) without disturbing the phone's focus.
final class WatchBridge: NSObject, WCSessionDelegate {
    static let shared = WatchBridge()

    private weak var model: RadioModel?
    private let queue = DispatchQueue(label: "dev.airband.watch-bridge", qos: .userInitiated)
    private var lastSentJSON: String?
    private var pendingPush = false

    private override init() {
        super.init()
    }

    func attach(to model: RadioModel) {
        self.model = model
        guard WCSession.isSupported() else { return }
        let session = WCSession.default
        session.delegate = self
        session.activate()
    }

    /// Coalesced push of the latest compact Watch snapshot whenever `Desk` changes.
    func pushSnapshot(force: Bool = false) {
        guard WCSession.isSupported() else { return }
        queue.async { [weak self] in
            guard let self else { return }
            let session = WCSession.default
            guard session.activationState == .activated, session.isPaired, session.isWatchAppInstalled else { return }
            if !force && self.pendingPush { return }
            self.pendingPush = true
            let delay: TimeInterval = force ? 0 : 0.15
            self.queue.asyncAfter(deadline: .now() + delay) { [weak self] in
                guard let self else { return }
                self.pendingPush = false
                self.sendSnapshotNow(force: force)
            }
        }
    }

    private func sendSnapshotNow(force: Bool) {
        guard let desk = model?.desk else { return }
        let session = WCSession.default
        guard session.activationState == .activated, session.isPaired, session.isWatchAppInstalled else { return }
        let json = desk.watchSnapshotJson()
        // Compare ignoring `updated_at` timestamp noise? Keep force for explicit Watch refresh, else skip exact dupes.
        if !force, json == lastSentJSON { return }
        lastSentJSON = json
        try? session.updateApplicationContext([WatchWire.snapshotKey: json])
        if session.isReachable {
            session.sendMessage([WatchWire.snapshotKey: json], replyHandler: nil, errorHandler: nil)
        }
    }

    // MARK: - WCSessionDelegate

    func session(_ session: WCSession, activationDidCompleteWith activationState: WCSessionActivationState, error: Error?) {
        if activationState == .activated {
            pushSnapshot(force: true)
        }
    }

    func sessionDidBecomeInactive(_ session: WCSession) {}

    func sessionDidDeactivate(_ session: WCSession) {
        session.activate()
    }

    func sessionReachabilityDidChange(_ session: WCSession) {
        if session.isReachable {
            pushSnapshot(force: true)
        }
    }

    func session(_ session: WCSession, didReceiveMessage message: [String: Any]) {
        handleIncoming(message, replyHandler: nil)
    }

    func session(_ session: WCSession, didReceiveMessage message: [String: Any], replyHandler: @escaping ([String: Any]) -> Void) {
        handleIncoming(message, replyHandler: replyHandler)
    }

    func session(_ session: WCSession, didReceiveUserInfo userInfo: [String: Any] = [:]) {
        handleIncoming(userInfo, replyHandler: nil)
    }

    func session(_ session: WCSession, didReceiveMessageData messageData: Data) {
        handleAudioPacket(messageData, replyHandler: nil)
    }

    func session(_ session: WCSession, didReceiveMessageData messageData: Data, replyHandler: @escaping (Data) -> Void) {
        handleAudioPacket(messageData, replyHandler: replyHandler)
    }

    func session(_ session: WCSession, didReceive file: WCSessionFile) {
        let re = file.metadata?[WatchWire.audioReKey] as? String
        let agent = file.metadata?[WatchWire.audioAgentKey] as? String
        guard let pcm = try? Data(contentsOf: file.fileURL), !pcm.isEmpty else { return }
        queue.async { [weak self] in
            guard let self, let desk = self.model?.desk else { return }
            _ = desk.watchSendAudio(pcm16: pcm, re: re, agent: agent)
            DispatchQueue.main.async { self.model?.refresh() }
            self.pushSnapshot(force: true)
        }
    }

    // MARK: - Command & Audio Dispatch

    /// Binary audio packet framing: 4-byte big-endian JSON header length + UTF-8 JSON `{re?, agent?}` + raw
    /// 16 kHz mono 16-bit PCM samples.
    private func handleAudioPacket(_ packet: Data, replyHandler: ((Data) -> Void)?) {
        guard packet.count > 4 else {
            replyHandler?(Data([0]))
            return
        }
        let headerLen = packet.withUnsafeBytes { Int(UInt32(bigEndian: $0.load(as: UInt32.self))) }
        guard headerLen >= 0, 4 + headerLen < packet.count else {
            replyHandler?(Data([0]))
            return
        }
        let headerData = packet.subdata(in: 4..<(4 + headerLen))
        let pcm = packet.subdata(in: (4 + headerLen)..<packet.count)
        let meta = (try? JSONSerialization.jsonObject(with: headerData) as? [String: String]) ?? [:]
        let re = meta[WatchWire.audioReKey]
        let agent = meta[WatchWire.audioAgentKey]
        queue.async { [weak self] in
            guard let self, let desk = self.model?.desk else {
                replyHandler?(Data([0]))
                return
            }
            let ok = desk.watchSendAudio(pcm16: pcm, re: re, agent: agent)
            DispatchQueue.main.async { self.model?.refresh() }
            self.pushSnapshot(force: true)
            replyHandler?(Data([ok ? 1 : 0]))
        }
    }

    private func handleIncoming(_ payload: [String: Any], replyHandler: (([String: Any]) -> Void)?) {
        guard let raw = payload[WatchWire.commandKey] as? Data,
              let command = try? JSONDecoder().decode(WatchCommand.self, from: raw) else {
            replyHandler?([:])
            return
        }
        queue.async { [weak self] in
            guard let self, let model = self.model, let desk = model.desk else {
                replyHandler?([:])
                return
            }
            self.execute(command, model: model, desk: desk)
            let snap = desk.watchSnapshotJson()
            self.lastSentJSON = snap
            replyHandler?([WatchWire.snapshotKey: snap])
            self.pushSnapshot(force: false)
        }
    }

    private func execute(_ command: WatchCommand, model: RadioModel, desk: Desk) {
        switch command {
        case .refresh:
            break
        case .tap(let messageId, let action, let index):
            let tapped: Tapped? = switch action {
            case "allow": .allow
            case "always": .alwaysAllow
            case "deny": .deny
            case "your_call": .yourCall
            case "option": index.map { .option(index: $0) }
            default: nil
            }
            if let tapped {
                _ = try? desk.tap(messageId: messageId, tapped: tapped)
                DispatchQueue.main.async { model.refresh() }
            }
        case .sendText(let text, let re, let agent):
            _ = desk.watchSendText(text: text, re: re, agent: agent)
            DispatchQueue.main.async { model.refresh() }
        case .pokeAgent(let agentId):
            desk.watchPokeAgent(agentId: agentId)
            DispatchQueue.main.async { model.refresh() }
        case .pokeAll:
            desk.poke(room: nil)
            DispatchQueue.main.async { model.refresh() }
        case .stopAgent(let agentId):
            _ = try? desk.stop(agent: agentId)
            DispatchQueue.main.async { model.refresh() }
        case .choose(let agentId):
            desk.choose(agent: agentId)
            DispatchQueue.main.async { model.refresh() }
        case .chooseAll:
            desk.chooseAll()
            DispatchQueue.main.async { model.refresh() }
        case .dropAsk:
            desk.dropAsk()
            DispatchQueue.main.async { model.refresh() }
        case .readAloud(let messageId):
            DispatchQueue.global(qos: .userInitiated).async {
                _ = try? desk.readQuestion(messageId: messageId)
            }
        case .stopReading:
            desk.stopReading()
        case .setCallMode(let on):
            desk.setCallMode(on: on)
            DispatchQueue.main.async { model.refresh() }
        case .openOnPhone(let agentId, let messageId):
            DispatchQueue.main.async {
                model.openFromWatch(agentId: agentId, messageId: messageId)
            }
        }
    }
}
#endif
