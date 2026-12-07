// Development only: a busy day in the demo, and a meter of how hard the main thread works, for timing the chat
// (apps/apple/UITests/FeedPerfUITests.swift). A release build has neither.
#if DEBUG && os(iOS)
import Foundation
import QuartzCore
import SwiftUI
import UIKit

/// `-airband.devBusy YES`: the demo's chat as it is on a busy day. Ten agents on two computers, the chat as full as
/// the core lets it be (80 lines, of the 400 said today), a quarter of them between agents (two badges each), some
/// with a screenshot or a link, three questions open, and all ten at work: what one of them is doing changes
/// every half second, and a new line comes every three seconds.
enum DevBusy {
    static let on = Dev.flag("devBusy")
    /// How many half-seconds the busy day has run.
    static var tick = 0
    /// How many lines have been said before the chat opened, and how many it shows (the core's FEED_SHOWN).
    private static let said = 400
    private static let shown = 80
    /// How often what the agents are doing changes, and every how many of those a line arrives.
    static let every: TimeInterval = 0.5
    private static let lineEvery = 6

    private static let doing = ["reading FeedView.swift", "running the tests", "searching for member(", "editing Messages.swift", "building the app", "checking the diff", "writing the summary", "fetching main", "reading the logs", "thinking"]
    private static let words = [
        "The build is green again.",
        "I moved the badge colors into the core, so the phone and the Mac draw them the same way, and the tests for both pass.",
        "Found it: the feed redrew every row each time a step came in. I kept the rows apart, so only the line that changed is drawn.",
        "Done. The pull request is up, with the screenshots from the simulator.",
        "Can you check the copy on the pairing screen? I kept it to one line, as in en-style.ts.",
        "Tests: 312 passed, 0 failed. Clippy is clean.",
    ]

    /// The agents: the demo's four, and six more like them, on its two teams and two computers.
    private static func agents(_ rooms: [DeskRoom]) -> [(id: String, name: String, team: String, room: String, badge: String, colour: UInt8?, computer: String)] {
        var out: [(String, String, String, String, String, UInt8?, String)] = []
        let members = rooms.flatMap { r in r.members.map { (r, $0) } }
        for (i, (r, m)) in members.enumerated() { out.append((m.id, m.callsign, r.name, r.id, m.badge, r.colour, i % 2 == 0 ? "demo" : "dev-pc")) }
        var n = 3
        while out.count < 10, let r = rooms[safe: out.count % max(rooms.count, 1)] {
            out.append(("busy-agent-\(out.count)", "\(r.name) \(n)", r.name, r.id, String(r.name.prefix(1)).uppercased() + "\(n)", r.colour, out.count % 2 == 0 ? "demo" : "dev-pc"))
            n += 1
        }
        return out.map { (id: $0.0, name: $0.1, team: $0.2, room: $0.3, badge: $0.4, colour: $0.5, computer: $0.6) }
    }

    /// The chat as it is `tick` half-seconds into the busy day: what the demo's core gave, with the busy day in it.
    static func apply(_ view: inout DeskView, tick: Int) {
        guard view.demo, let template = view.feed.first(where: { !$0.his && !$0.id.hasPrefix("busy-") }) ?? kept else { return }
        kept = template
        guard var first = view.stations.first else { return }
        first.picture = .mini
        view.stations = [first, DeskComputer(id: "dev-pc", name: "PC", shape: first.shape, picture: .pc)]
        let crew = agents(view.rooms)
        guard !crew.isEmpty else { return }
        func who(_ a: (id: String, name: String, team: String, room: String, badge: String, colour: UInt8?, computer: String)) -> ChatWho {
            ChatWho(agent: a.id, name: a.name, team: a.team, badge: a.badge, colour: a.colour, computer: a.computer == "demo" ? first.id : "dev-pc")
        }
        let arrived = tick / lineEvery
        let now = UInt64(Date().timeIntervalSince1970 * 1000)
        var lines: [ChatMessage] = []
        for n in (said + arrived - shown)..<(said + arrived) {
            let a = crew[n % crew.count]
            var m = template
            m.seq = UInt64(n)
            m.id = "busy-\(n)"
            m.at = now - UInt64(said + arrived - n) * 60_000
            m.from = a.name
            m.agent = a.id
            m.room = a.room
            m.group = a.team
            m.badge = a.badge
            m.colour = a.colour
            m.writer = who(a)
            m.reader = nil
            m.peer = nil
            m.text = words[n % words.count]
            m.long = n % 5 == 0
            m.marks = n % 13 == 0 ? [.unjudged] : []
            m.pictures = []
            m.links = []
            m.options = []
            (m.needsYou, m.open, m.permission, m.fyi) = (false, false, false, false)
            m.starts = .folded
            if n % 4 == 1 {
                // between agents, on the two computers: two badges, two names, two computers' pictures
                let b = crew[(n + 3) % crew.count]
                m.reader = who(b)
                m.peer = ChatPeer(thread: "busy-thread-\(n % 3)", agents: [a.id, b.id], writer: a.id)
            }
            if n % 7 == 3 {
                // a screenshot it sent, fetched from his computer (`pictureFiles`)
                m.pictures = [ChatPicture(id: "busy-picture-\(n)", width: 1179, height: 2556, onPhone: nil, seconds: nil, sent: nil, video: nil)]
            }
            if n % 11 == 5 {
                m.links = [ChatLink(address: "https://github.com/example/app/pull/\(n)", kind: "Pull request", symbol: "arrow.triangle.pull", title: "Keep the rows apart", host: "github.com")]
            }
            if n % 27 == 0 || n == said + arrived - 2 {
                m.needsYou = true
                m.open = true
                m.starts = .open
                m.text = "Merge the pull request now, or wait for the review?"
                m.options = ["Merge it", "Wait"]
            }
            lines.append(m)
        }
        let feed = lines.filter { m in
            if let agent = view.focus.agent { return m.agent == agent || m.peer?.agents.contains(agent) == true }
            if let room = view.focus.room { return m.room == room }
            return true
        }
        // his own lines and what the core has on its way stay, after the busy day's
        view.feed = feed + view.feed.filter { !$0.id.hasPrefix("busy-") && $0.his }
        view.working = crew.enumerated().map { i, a in
            DeskWorker(id: a.id, callsign: a.name, badge: a.badge, colour: a.colour, doing: doing[(tick + i * 3) % doing.count] + (i == tick % crew.count ? " (\(tick))" : ""), subagents: UInt32(i % 3))
        }
    }
    /// A line of the demo's own, to make the busy day's from: its records have fields this file need not name.
    private static var kept: ChatMessage?

    /// The files of the screenshots the busy day's lines carry, by picture id, as if fetched from his computer.
    static func pictureFiles(_ view: DeskView, screenshot: String?) -> [String: String] {
        guard let screenshot else { return [:] }
        var out: [String: String] = [:]
        for m in view.feed { for p in m.pictures where p.id.hasPrefix("busy-picture-") { out[p.id] = screenshot } }
        return out
    }

    /// The busy day going: each half second what the agents do changes, as his computer would say it.
    @MainActor static func run(_ model: RadioModel) {
        Timer.scheduledTimer(withTimeInterval: every, repeats: true) { _ in
            MainActor.assumeIsolated {
                tick += 1
                var now = model.view
                apply(&now, tick: tick)
                model.view = now
                model.busyPictures()
            }
        }
    }
}

extension Array {
    subscript(safe i: Int) -> Element? { indices.contains(i) ? self[i] : nil }
}

/// `AIRBAND_DEV_METER=<file>` in the app's environment: how long the main thread was busy, and how late frames
/// came, written to that file four times a second for a UI test to read. Busy is each turn of the main run loop
/// from waking to sleeping again, the drawing it commits included; a hitch is a frame that came more than half a
/// frame late, counted by how late.
final class MainMeter {
    static let shared = MainMeter()
    let file = ProcessInfo.processInfo.environment["AIRBAND_DEV_METER"]
    private var woke: CFTimeInterval = 0
    private(set) var busy: Double = 0
    private(set) var hitch: Double = 0
    private(set) var frames = 0
    private(set) var turns = 0
    private var last: CFTimeInterval = 0
    private var link: CADisplayLink?
    private let write = DispatchQueue(label: "dev.airband.meter", qos: .utility)

    func start() {
        guard let file, link == nil else { return }
        let main = CFRunLoopGetMain()
        let wake = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.afterWaiting.rawValue, true, Int.min) { [unowned self] _, _ in woke = CACurrentMediaTime() }
        let sleep = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue, true, Int.max) { [unowned self] _, _ in
            guard woke > 0 else { return }
            busy += CACurrentMediaTime() - woke
            turns += 1
            woke = 0
        }
        CFRunLoopAddObserver(main, wake, .commonModes)
        CFRunLoopAddObserver(main, sleep, .commonModes)
        let link = CADisplayLink(target: self, selector: #selector(frame(_:)))
        link.add(to: .main, forMode: .common)
        self.link = link
        Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [unowned self] _ in
            let line = String(format: "{\"busy\": %.6f, \"hitch\": %.6f, \"frames\": %d, \"turns\": %d, \"at\": %.6f}", busy, hitch, frames, turns, CACurrentMediaTime())
            write.async { try? line.write(toFile: file, atomically: true, encoding: .utf8) }
        }
    }

    @objc private func frame(_ link: CADisplayLink) {
        defer { last = link.timestamp }
        frames += 1
        guard last > 0 else { return }
        let gap = link.timestamp - last
        let expected = link.duration > 0 ? link.duration : 1.0 / 60
        if gap > expected * 1.5 { hitch += gap - expected }
    }
}
#endif
