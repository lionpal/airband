// The phone of the end-to-end tests: the app's own radio core (a Desk) in a throwaway folder, with a host made
// for the tests. One host for both test files: `TestHost` has no sound and keeps no keys; `Speaking` gives it a
// microphone that says a recording, the app's own listening engine, and keys kept in memory.
import XCTest
@testable import Airband

/// The phone: a Desk of its own in a throwaway folder.
final class Phone {
    let desk: Desk
    private let host: TestHost

    /// `front`: whether the app says the chat is in front of him.
    convenience init(front: Bool = true) {
        self.init(host: TestHost(front: front))
    }
    init(host: TestHost) {
        self.host = host
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("airband-e2e-" + UUID().uuidString)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        desk = Desk.open(dataDir: dir.path, host: host)
    }

    func unpair() { _ = desk.setLinks(links: []) }

    /// Wait until what the desk shows gives an answer, each time it says it has changed (and at least each
    /// second), up to `seconds`.
    func until<T>(_ what: String, seconds: Double, _ found: (DeskView) -> T?) throws -> T {
        let end = Date().addingTimeInterval(seconds)
        while true {
            if let it = found(desk.view()) { return it }
            if Date() >= end { break }
            host.wait(until: min(end, Date().addingTimeInterval(1)))
        }
        throw Failed(what: what, seconds: seconds, notes: host.told())
    }

    /// The computer answers, and the stand-in agent is on it: its id.
    func agentOnline() throws -> String {
        try until("the computer answers with its agent", seconds: 60) { view in
            let members = view.rooms.flatMap(\.members)
            return view.online && members.count == 1 ? members[0].id : nil
        }
    }

    /// The agent's answer to these words, once it is in the chat: what it said. Its line is the one it was given
    /// whole as his line.
    func answer(to words: String, from agent: String, tower: Tower) throws -> String {
        try until("the agent's answer is in the chat", seconds: 120) { view in
            guard let said = (try? tower.heard())?.first(where: { $0.line == words })?.said else { return nil }
            return view.feed.contains { !$0.his && $0.agent == agent && $0.text == said } ? said : nil
        }
    }

    /// The chat's line with this id, once the phone has it.
    func line(_ id: String) throws -> ChatMessage {
        try until("line \(id) is in the chat", seconds: 60) { view in view.feed.first { $0.id == id } }
    }

    struct Failed: Error, CustomStringConvertible {
        let what: String
        let seconds: Double
        let notes: [String]
        var description: String { "not within \(Int(seconds)) s: \(what). Told: \(notes)" }
    }
}

/// A phone's host with no sound and no keys: it keeps what he is told, and wakes a wait each time the desk says
/// something changed.
class TestHost: DeskHost, @unchecked Sendable {
    let lock = NSCondition()
    private let front: Bool
    private var notes: [String] = []
    private var changes = 0
    init(front: Bool) { self.front = front }

    func told() -> [String] { lock.lock(); defer { lock.unlock() }; return notes }
    /// Forget what he was told.
    func forget() { lock.lock(); notes = []; lock.unlock() }
    /// Until the desk says something changed, or until then.
    func wait(until: Date) {
        lock.lock()
        defer { lock.unlock() }
        let seen = changes
        while changes == seen && lock.wait(until: until) {}
    }

    func play(rate: UInt32, pcm: Data, last: Bool) {}
    func recordStart(rate: UInt32) -> Bool { false }
    func recordRead() -> Data { Data() }
    func recordStop() {}
    func changed() { lock.lock(); changes += 1; lock.broadcast(); lock.unlock() }
    func status(status: RadioStatus) {}
    func note(text: String) { lock.lock(); notes.append(text); changes += 1; lock.broadcast(); lock.unlock() }
    func hearing(text: String) {}
    func words(text: String, starts: [UInt32], atMs: [UInt32]) {}
    func watching() -> Bool { front }
    /// The engines it runs models on: none.
    var engines: [String] { [] }
    func device() -> HostDevice {
        HostDevice(engines: engines, os: "ios", osVersion: UInt32(ProcessInfo.processInfo.operatingSystemVersion.majorVersion), osBuild: NeuralEngineListening.preparedFor, teamColours: UInt8(TeamColours.rgb.count))
    }
    func runModel(engine: String, folder: String, job: ChoiceJob, input: Data) -> Data? { nil }
    func hearMeanwhile(engine: String, folder: String, input: Data) -> Data? { nil }
    func secret(name: String) -> String? { nil }
    func keepSecret(name: String, value: String?) {}
}

/// A phone's host with a microphone that says a recording, a tenth of a second each tenth of a second, then stops
/// (he tapped send), the app's own listening engine, and keys kept in memory (as a key is tested and kept).
final class Speaking: TestHost, @unchecked Sendable {
    private var left: Data
    private var started: Date?
    private var given = 0
    private var shown: [String] = []
    private var shownEver: [String] = []
    private var talking = false
    private let speech: Data
    private var secrets: [String: String] = [:]
    /// Each run of the model: how much sound, what came back (its size only), how long it took.
    private var runs: [String] = []
    let listening = NeuralEngineListening(options: NeuralEngineListening.onPhone) { folder, done, of in modelSteps(folder: folder, done: UInt32(done), of: UInt32(of)) }

    init(speech: Data) {
        self.speech = speech
        left = speech
        super.init(front: true)
    }

    /// He says it again, from the start.
    func again() {
        lock.lock()
        left = speech
        started = nil
        given = 0
        shown = []
        shownEver = []
        lock.unlock()
        forget()
    }

    /// What was shown of his words while the microphone was still giving sound.
    func shownWhileTalking() -> [String] { lock.lock(); defer { lock.unlock() }; return shown }
    /// What was shown of his words before what was heard was given back.
    func shownAtAll() -> [String] { lock.lock(); defer { lock.unlock() }; return shownEver }
    func ranModel() -> [String] { lock.lock(); defer { lock.unlock() }; return runs }

    override func recordStart(rate: UInt32) -> Bool {
        lock.lock(); defer { lock.unlock() }
        talking = true
        return rate == 16000
    }
    override func recordRead() -> Data {
        lock.lock()
        let begun = started ?? Date()
        started = begun
        let piece = left.prefix(3200)
        left = left.dropFirst(piece.count)
        given += 1
        talking = !piece.isEmpty
        lock.unlock()
        // as fast as he spoke it
        Thread.sleep(until: begun.addingTimeInterval(Double(given) * 0.1))
        return Data(piece)
    }
    override func recordStop() { lock.lock(); talking = false; lock.unlock() }
    override func hearing(text: String) {
        lock.lock(); defer { lock.unlock() }
        if talking && !text.isEmpty { shown.append(text) }
        if !text.isEmpty { shownEver.append(text) }
    }
    override func runModel(engine: String, folder: String, job: ChoiceJob, input: Data) -> Data? {
        let began = Date()
        let out = engine == NeuralEngineListening.name && job == .ears ? listening.hear(folder: folder, pcm: input) : nil
        lock.lock(); runs.append("\(input.count / 32000)s of sound: \(out.map { "\($0.count) bytes" } ?? "nothing") in \(Int(Date().timeIntervalSince(began) * 1000)) ms"); lock.unlock()
        return out
    }
    override func hearMeanwhile(engine: String, folder: String, input: Data) -> Data? {
        let began = Date()
        let out = engine == NeuralEngineListening.name ? listening.meanwhile(folder: folder, pcm: input) : nil
        lock.lock(); runs.append("\(input.count / 32000)s of sound on the GPU: \(out.map { "\($0.count) bytes" } ?? "nothing") in \(Int(Date().timeIntervalSince(began) * 1000)) ms"); lock.unlock()
        return out
    }
    override var engines: [String] { [NeuralEngineListening.name] }
    override func secret(name: String) -> String? { lock.lock(); defer { lock.unlock() }; return secrets[name] }
    override func keepSecret(name: String, value: String?) { lock.lock(); secrets[name] = value; lock.unlock() }
}
