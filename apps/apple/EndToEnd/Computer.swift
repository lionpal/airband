// The computer's side of the phone's end-to-end tests, as tools/e2e-phone.py serves it: its routes and what the
// agents there say are written once, in control.json (in this bundle), which the script serves from too.
import UserNotifications
import XCTest
@testable import Airband

/// control.json: each route the script serves, and what each kind of agent says, asks or asks for leave about.
struct Contract: Decodable {
    struct Route: Decodable {
        let method: String
        /// With `{x}` where a part is filled in.
        let path: String
        let query: [String]?
    }
    struct Ask: Decodable {
        let agent: String
        /// What the agent says, asks, or asks leave for, as the agent puts it.
        let words: String
    }
    let computer: String
    let app: String
    let routes: [String: Route]
    let asks: [String: Ask]

    struct Missing: Error, CustomStringConvertible {
        var description: String { "control.json is not in the test bundle" }
    }
    static func load() throws -> Contract {
        guard let url = Bundle(for: Phone.self).url(forResource: "control", withExtension: "json") else { throw Missing() }
        return try JSONDecoder().decode(Contract.self, from: Data(contentsOf: url))
    }
}

/// What a push does, opened with this pairing as the extension opens it.
func opening(_ push: Tower.Push, _ pairing: Tower.Pairing) -> NoticeOpening {
    openNotice(links: [pairing.link], sealed: push.payload.sealed, colours: [:])
}

/// The computer's side, as tools/e2e-phone.py serves it.
struct Tower {
    struct Pairing {
        let link: String
        let name: String
        let shape: MachineShape
        var picture: ComputerPicture { Tower.picture[shape]! }
    }
    /// What the stand-in agent was given (`heard`), the line of it that is his (`line`), and what it answered.
    struct Heard: Decodable {
        let heard: String
        let line: String
        let said: String
    }
    /// The catalogue's shapes by their names in its rows.
    static let shapes: [String: MachineShape] = ["laptop": .laptop, "mini": .mini, "studio": .studio, "imac": .imac, "pro": .pro, "": .unknown]
    /// The picture a computer he has not picked one for is drawn with: its shape's, and a plain one when its shape
    /// is not known.
    static let picture: [MachineShape: ComputerPicture] = [.laptop: .laptop, .mini: .mini, .studio: .studio, .imac: .imac, .pro: .pro, .unknown: .plain]

    let control: URL
    let contract: Contract
    struct NoTower: Error, CustomStringConvertible {
        var description: String { "no AIRBAND_E2E_CONTROL: these are run by tools/e2e-phone.py, which starts the tower and relay they need" }
    }

    init() throws {
        guard let at = ProcessInfo.processInfo.environment["AIRBAND_E2E_CONTROL"], let url = URL(string: at) else {
            throw NoTower()
        }
        control = url
        contract = try Contract.load()
    }

    /// What the agent `kind` names says, as control.json has it.
    func words(_ kind: String) throws -> String { try XCTUnwrap(contract.asks[kind], kind).words }

    /// A new pairing, which the tower already serves through the relay.
    func pair() throws -> Pairing {
        struct Made: Decodable {
            let link, name, model, shape: String
            let carried: [String: String]
        }
        let made = try JSONDecoder().decode(Made.self, from: call("pair"))
        XCTAssertEqual(made.carried["name"], made.name, "the link carries the computer's name")
        XCTAssertEqual(made.carried["model"], made.model, "and its model, as its system gives it")
        XCTAssertFalse(made.model.isEmpty)
        return Pairing(link: made.link, name: made.name, shape: try XCTUnwrap(Tower.shapes[made.shape]))
    }

    /// Stop or start the relay. Whether it answers once that is done.
    func relay(_ act: String) throws -> Bool {
        struct Done: Decodable { let listening: Bool }
        return try JSONDecoder().decode(Done.self, from: call("relay", ["act": act])).listening
    }

    /// An agent of his checks in, in this folder of the run's (each folder a team), with the name he gave its
    /// session when there is one.
    func agent(_ id: String, folder: String, title: String? = nil, gone: Bool = false) throws {
        var query = ["id": id, "folder": folder]
        if let title { query["title"] = title }
        if gone { query["gone"] = "1" }
        _ = try call("agent", query: query)
    }

    /// Have an agent report, ask, or ask for leave (`kind` as control.json names them).
    func ask(_ kind: String) throws { _ = try call("ask", ["kind": kind]) }

    /// Can the tower wake the phone: its page says the newest pairing's phone gave it an address.
    func wakeable() throws -> Bool {
        struct Said: Decodable { let wakeable: Bool }
        return try JSONDecoder().decode(Said.self, from: call("wakeable")).wakeable
    }

    /// The first push after the first `after` to this address that `match` takes, waiting up to `seconds` (with
    /// the main loop running, for what the system shows meanwhile).
    func next(after: Int, to address: String, within seconds: Double, _ shown: PhonePushTests.Shown, where match: (Push) -> Bool) throws -> Push? {
        var found: Push?
        _ = shown.until(seconds) {
            found = ((try? pushes()) ?? []).dropFirst(after).first { $0.to == address && match($0) }
            return found != nil
        }
        return found
    }

    /// One transmission the reading-aloud queue handed a radio.
    struct Transmitted: Decodable {
        /// The line's id, the agent that said it, by id, and who said it as it is spoken; `say` is the whole
        /// line read out, `words` the line alone, without who said it.
        let id, agent, callsign, say, words: String
    }
    /// Turn reading aloud on, on a radio of the computer's own, and take what it reads out in order until this
    /// line, each heard; then off again. What was handed, in order.
    func aloud(line: String) throws -> [Transmitted] {
        try JSONDecoder().decode([Transmitted].self, from: call("aloud", query: ["line": line]))
    }

    /// A question asked while a radio of the computer's own reads aloud: the transmission it was first handed,
    /// the reminder it was read again as once heard and not answered, and the question as it is read to him
    /// before he answers it.
    struct Reminded: Decodable {
        let first, again: Transmitted
        let asked: Asked
    }
    /// The question as it is read to him before he answers it (`part=asked`): the whole reading, and its two
    /// parts apart.
    struct Asked: Decodable {
        let text: String
        let asked: Parts
        struct Parts: Decodable { let from, words: String }
    }
    func reminded(_ kind: String) throws -> Reminded {
        try JSONDecoder().decode(Reminded.self, from: call("reminded", ["kind": kind]))
    }

    /// What the relay handed the push service, in order.
    struct Push: Decodable {
        struct Payload: Decodable {
            struct Aps: Decodable {
                struct Alert: Decodable { let title, body: String }
                /// Nothing for one that goes to the app in the background, which is never shown.
                let alert: Alert?
                let mutableContent: Int?
                let contentAvailable: Int?
                let sound: String?
                /// How the system is to show it when the phone cannot open it; `passive` lights nothing.
                let interruptionLevel: String?
                enum CodingKeys: String, CodingKey {
                    case alert, sound
                    case mutableContent = "mutable-content"
                    case contentAvailable = "content-available"
                    case interruptionLevel = "interruption-level"
                }
            }
            let aps: Aps
            let sealed: String
        }
        let to, pushType, priority, topic: String
        /// The id it is kept under, for a later one to take its place.
        let collapse: String?
        let payload: Payload
        let delivered: Bool
        /// As the extension is handed it: Apple's few words, and what it carried.
        func came() -> UNMutableNotificationContent {
            let content = UNMutableNotificationContent()
            (content.title, content.body, content.userInfo) = (payload.aps.alert?.title ?? "", payload.aps.alert?.body ?? "", ["sealed": payload.sealed])
            return content
        }
        enum CodingKeys: String, CodingKey {
            case to, priority, topic, payload, delivered, collapse
            case pushType = "push_type"
        }
    }
    func pushes() throws -> [Push] {
        try JSONDecoder().decode([Push].self, from: call("pushes"))
    }

    /// Everything the stand-in agent has been given, and what it answered each.
    func heard() throws -> [Heard] {
        try JSONDecoder().decode([Heard].self, from: call("heard"))
    }

    /// What each listening service's stand-in was given, by provider: seconds of sound, how many unfinished
    /// answers it gave, whether it gave its final words and what they were, and anything wrong with what it was sent.
    struct Listened: Decodable {
        let seconds: Double
        let partials: Int
        let final: Bool
        let said: String?
        let wrong: [String]
    }
    func listening() throws -> [String: Listened] {
        try JSONDecoder().decode([String: Listened].self, from: call("listening"))
    }
    /// The listening services the catalogue has, by provider: each stood in for on the Mac.
    func services() throws -> [String] {
        struct Have: Decodable { let providers: [String] }
        return try JSONDecoder().decode(Have.self, from: call("services")).providers
    }

    /// The script could not do what it was asked, and what it said.
    struct Refused: LocalizedError, CustomStringConvertible {
        let path: String
        let body: String
        var description: String { "\(path): \(body)" }
        /// A test that fails on it says which route and what the script answered, not only that it failed.
        var errorDescription: String? { description }
    }

    /// One of control.json's routes, with its `{x}` parts and its query filled in.
    private func call(_ name: String, _ parts: [String: String] = [:], query: [String: String] = [:]) throws -> Data {
        let route = try XCTUnwrap(contract.routes[name], "control.json has no route \(name)")
        var path = route.path
        for (key, value) in parts {
            path = path.replacingOccurrences(of: "{\(key)}", with: value.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? value)
        }
        var at = try XCTUnwrap(URLComponents(url: URL(string: path, relativeTo: control)!.absoluteURL, resolvingAgainstBaseURL: false))
        XCTAssertTrue(Set(query.keys).isSubset(of: Set(route.query ?? [])), "\(name) takes \(route.query ?? [])")
        if !query.isEmpty { at.queryItems = query.sorted { $0.key < $1.key }.map { URLQueryItem(name: $0.key, value: $0.value) } }
        var request = URLRequest(url: try XCTUnwrap(at.url), timeoutInterval: 60)
        request.httpMethod = route.method
        var answer: Result<Data, Error> = .failure(URLError(.timedOut))
        let done = DispatchSemaphore(value: 0)
        URLSession.shared.dataTask(with: request) { data, response, error in
            if let error { answer = .failure(error) } else if (response as? HTTPURLResponse)?.statusCode == 200, let data { answer = .success(data) } else { answer = .failure(Refused(path: path, body: String(decoding: data ?? Data(), as: UTF8.self))) }
            done.signal()
        }.resume()
        done.wait()
        return try answer.get()
    }
}
