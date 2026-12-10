#if DEBUG && os(iOS)
import SwiftUI
import QuartzCore
import os

/// Development only: how smoothly the screen draws while something moves. `-airband.devSwipe YES` pulls an agent's
/// chat back across the screen as a finger does, a step each frame, and logs how many frames were late, the
/// longest, and how many times the chat's views were drawn again (subsystem "airband.dev").
enum DevFrames {
    static let log = Logger(subsystem: "airband.dev", category: "frames")
    /// How many times each counted view's body was asked for since the count began.
    nonisolated(unsafe) static var bodies: [String: Int] = [:]
    nonisolated(unsafe) static var counting = false
    static func body(_ name: String) { if counting { bodies[name, default: 0] += 1 } }
    /// Where the chat's end was on screen, each time the chat moved while counting: for a smooth move it only
    /// ever goes one way.
    nonisolated(unsafe) static var ends: [Int] = []
    static func end(_ y: CGFloat) { if counting, ends.last != Int(y) { ends.append(Int(y)) } }

    private final class Clock: NSObject {
        var link: CADisplayLink?
        var last: CFTimeInterval = 0
        var frames: [CFTimeInterval] = []
        @objc func tick(_ l: CADisplayLink) {
            if last > 0 { frames.append(l.timestamp - last) }
            last = l.timestamp
        }
    }
    nonisolated(unsafe) private static var clock: Clock?

    static func start() {
        bodies = [:]
        ends = []
        counting = true
        let c = Clock()
        let link = CADisplayLink(target: c, selector: #selector(Clock.tick(_:)))
        link.add(to: .main, forMode: .common)
        c.link = link
        clock = c
    }

    static func stop(_ what: String) {
        counting = false
        guard let c = clock else { return }
        c.link?.invalidate()
        clock = nil
        let ms = c.frames.map { $0 * 1000 }
        let late = ms.filter { $0 > 25 }.count
        let worst = ms.max() ?? 0
        let counts = bodies.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: " ")
        // the times the chat's end turned round: up then down, or down then up
        // by more than a few points: a point either way is rounding
        var turns = 0, way = 0, from = ends.first ?? 0
        for y in ends.dropFirst() where abs(y - from) >= 4 {
            let now = y > from ? 1 : -1
            if way != 0 && now != way { turns += 1 }
            way = now
            from = y
        }
        log.notice("\(what, privacy: .public): \(ms.count) frames, \(late) late, worst \(Int(worst)) ms, bodies \(counts, privacy: .public), end turned \(turns) times, ends \(ends.map(String.init).joined(separator: ","), privacy: .public)")
    }
}
#endif
