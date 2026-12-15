// Listening, end to end in the simulator: the app's own core and the app's own listening engine, a recording of
// speech given as the microphone would give it, a real time apart, and the words reaching the stand-in agent on
// the tower tools/e2e-phone.py runs. The recording is made by that script (`say`, 16 kHz 16-bit mono) and handed
// over by its path in AIRBAND_E2E_SPEECH, with the words it says in AIRBAND_E2E_SPEECH_WORDS.
import XCTest
@testable import Airband

final class ListeningEndToEndTests: XCTestCase {
    /// Each on-device model, fetched from the catalogue's address as the app fetches it and got ready as the app gets it
    /// ready, on the simulator's CPU: Settings says it is being got ready and then that it is ready; what he says
    /// shows as he says it; and what it heard is what the agent is given.
    func testTheListeningModelOnThePhoneHearsWhatHeSaysAndItIsSent() throws {
        try checkListener("phonon-2.5-en")
    }

    func testNanoHearsWhatHeSaysAndItIsSent() throws {
        try checkListener("cohere-transcribe-2-nano")
    }

    private func checkListener(_ id: String) throws {
        let speech = try Speech()
        let tower = try Tower()
        let pairing = try tower.pair()
        let host = Speaking(speech: speech.pcm)
        let phone = Phone(host: host)
        defer { phone.unpair() }
        XCTAssertEqual(phone.desk.setLinks(links: [pairing.link]).links, [pairing.link])
        let agent = try phone.agentOnline()

        let model = try XCTUnwrap(earChoices(phone.desk).first { $0.place == .phone && $0.id == id }, "the phone offers \(id)")
        // chosen: fetched, then got ready, which Settings shows while it happens
        let choosing = DispatchQueue(label: "choosing")
        var chose: Result<Void, Error>?
        let done = DispatchSemaphore(value: 0)
        choosing.async {
            chose = Result { try phone.desk.chooseFor(job: .ears, id: model.id, key: nil, settings: [:], later: false) }
            done.signal()
        }
        var sawPreparing = false
        while done.wait(timeout: .now() + 0.2) == .timedOut {
            if case .preparing? = earChoices(phone.desk).first(where: { $0.id == model.id })?.readying?.step { sawPreparing = true }
        }
        try XCTUnwrap(chose).get()
        XCTAssertTrue(sawPreparing, "Settings never said it was being got ready")
        let chosen = try XCTUnwrap(earChoices(phone.desk).first { $0.id == model.id })
        XCTAssertTrue(chosen.chosen)
        XCTAssertEqual(chosen.state, .ready)
        XCTAssertNil(phone.desk.cannotListen())

        // he talks to the agent: the microphone gives the recording as he says it, then he taps send
        let before = try tower.heard().count
        phone.desk.talk(re: nil, room: nil, agent: agent)
        // what the model heard is the model's: that it heard something, and that it is what was sent, is what is
        // checked here, not how well it heard
        let got = try phone.sent(after: before, tower: tower, seconds: 180, "the agent is given what he said")
        XCTAssertFalse(got.line.isEmpty)
        // his words showed while he was still talking
        // his words were shown before he was given what it heard: read again as he talks, here on the simulator's
        // CPU, which takes longer than the short recording does, so they may come just after he stops
        XCTAssertFalse(host.shownAtAll().isEmpty, "nothing was shown as he spoke; the model's runs: \(host.ranModel())")
        XCTAssertTrue(host.told().isEmpty, "he was told something went wrong: \(host.told())")
    }

    /// Every listening service in the catalogue, each stood in for on this Mac speaking its own protocol: chosen
    /// with a key (its key tested as the app tests it), it hears him; a live one shows his words while he is
    /// still talking; and what it heard is what the agent is given. A service with no live way of listening
    /// (one that takes the recording once he stops) shows nothing until then, and says so in its row.
    func testEveryListeningServiceHearsWhatHeSaysAndItIsSent() throws {
        let speech = try Speech()
        let tower = try Tower()
        let pairing = try tower.pair()
        let host = Speaking(speech: speech.pcm)
        let phone = Phone(host: host)
        defer { phone.unpair() }
        XCTAssertEqual(phone.desk.setLinks(links: [pairing.link]).links, [pairing.link])
        let agent = try phone.agentOnline()
        let services = earChoices(phone.desk).filter { $0.place == .service }
        XCTAssertEqual(Set(services.map(\.provider)), Set(try tower.services()), "every listening service in the catalogue, each stood in for")
        for service in services {
            try phone.desk.chooseFor(job: .ears, id: service.id, key: service.key ? "stand-in-key" : nil, settings: [:], later: false)
            XCTAssertNil(phone.desk.cannotListen(), service.title)
            let before = try tower.heard().count
            // what testing its key sent it is not what he says now
            let was = try tower.listening()[service.provider]
            host.again()
            phone.desk.talk(re: nil, room: nil, agent: agent)
            let got = try phone.sent(after: before, tower: tower, seconds: 60, "\(service.title): the agent is given what he said")
            let seen = try XCTUnwrap(tower.listening()[service.provider], "\(service.title) was never reached")
            // what the agent was given is the very words the service gave as final
            XCTAssertEqual(got.line, seen.said, service.title)
            XCTAssertEqual(seen.wrong, [], service.title)
            XCTAssertTrue(seen.final, service.title)
            XCTAssertEqual(seen.seconds - (was?.seconds ?? 0), Double(speech.pcm.count) / 32000, accuracy: 0.5, "\(service.title) was not given all of what he said")
            if service.live {
                XCTAssertGreaterThan(seen.partials - (was?.partials ?? 0), 0, service.title)
                XCTAssertFalse(host.shownWhileTalking().isEmpty, "\(service.title): nothing was shown as he spoke")
            } else {
                XCTAssertTrue(host.shownWhileTalking().isEmpty, service.title)
            }
            XCTAssertTrue(host.told().isEmpty, "\(service.title): he was told something went wrong: \(host.told())")
        }
    }
}

/// The recording the script made, and what it says.
struct Speech {
    let pcm: Data
    let words: String
    init() throws {
        let env = ProcessInfo.processInfo.environment
        let path = try XCTUnwrap(env["AIRBAND_E2E_SPEECH"], "run by tools/e2e-phone.py, which makes the recording")
        pcm = try Data(contentsOf: URL(fileURLWithPath: path))
        words = try XCTUnwrap(env["AIRBAND_E2E_SPEECH_WORDS"])
    }
}

extension Phone {
    /// Once the agent has been given something more than the first `before` things: the newest, and his line in
    /// the chat for it (what he was shown as said is what it was given).
    func sent(after before: Int, tower: Tower, seconds: Double, _ what: String) throws -> Tower.Heard {
        let got = try until(what, seconds: seconds) { _ in ((try? tower.heard()) ?? []).dropFirst(before).last }
        _ = try until("\(what): his line in the chat is what the agent was given", seconds: 30) { view in view.feed.contains { $0.his && $0.text == got.line } ? true : nil }
        return got
    }
}

/// What can listen, and how each stands, as Settings shows it: the core says it while a screen of them is open.
private func earChoices(_ desk: Desk) -> [Choice] {
    desk.settingsOpen(open: true)
    return desk.view().settings?.jobs.first { $0.job == .ears }?.choices ?? []
}
