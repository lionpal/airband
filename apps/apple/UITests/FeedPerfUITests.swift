// How smooth the chat is on a busy day: the demo with ten agents at work, the chat full, a line between agents
// in every four (two badges each), screenshots, links and open questions (`-airband.devBusy`), timed by the app's
// own meter of its main thread (`AIRBAND_DEV_METER`, apps/apple/Sources/DevBusy.swift) while he scrolls, types,
// opens the list of agents, moves between teams and opens a picture.
//
// Build 144 felt laggy: every step an agent took (several a second on a busy day) drew every line of the chat
// again. The bounds below are a few times what the app does now on the simulator, and well under what 144 did.
//   AIRBAND_UI_ONLY=FeedPerfUITests tools/ui-tests.sh
import XCTest

final class FeedPerfUITests: DemoTestCase {
    private let meter = NSTemporaryDirectory() + "airband-meter-\(UUID().uuidString).json"

    /// The meter's totals, as the app last wrote them: seconds the main thread was busy, seconds frames were late.
    private struct Reading { let busy: Double; let hitch: Double; let frames: Int; let at: Double }

    private func read() -> Reading {
        // written four times a second: the next one is waited for, so what came before is in it
        let wait = Date().addingTimeInterval(0.3)
        while Date() < wait { RunLoop.current.run(until: Date().addingTimeInterval(0.05)) }
        guard let data = FileManager.default.contents(atPath: meter), let json = try? JSONSerialization.jsonObject(with: data) as? [String: Double] else {
            XCTFail("the app wrote no meter at \(meter)")
            return Reading(busy: 0, hitch: 0, frames: 0, at: 0)
        }
        return Reading(busy: json["busy"] ?? 0, hitch: json["hitch"] ?? 0, frames: Int(json["frames"] ?? 0), at: json["at"] ?? 0)
    }

    /// What one stretch of doing cost: main-thread ms per second and per time it was done, late-frame ms per second.
    private struct Cost: CustomStringConvertible {
        let seconds: Double, busy: Double, hitch: Double, times: Int
        var busyPerSecond: Double { busy * 1000 / seconds }
        var hitchPerSecond: Double { hitch * 1000 / seconds }
        var busyEach: Double { busy * 1000 / Double(max(times, 1)) }
        var description: String { String(format: "%.1f s, main thread %.0f ms/s (%.1f ms each of %d), hitches %.0f ms/s", seconds, busyPerSecond, busyEach, times, hitchPerSecond) }
    }

    private func cost(_ name: String, times: Int, _ doing: () -> Void) -> Cost {
        let before = read()
        doing()
        let after = read()
        let cost = Cost(seconds: after.at - before.at, busy: after.busy - before.busy, hitch: after.hitch - before.hitch, times: times)
        print("PERF \(name): \(cost)")
        let note = XCTAttachment(string: "\(name): \(cost)")
        note.name = "perf \(name)"
        note.lifetime = .keepAlways
        add(note)
        return cost
    }

    func testTheBusyChatStaysSmooth() {
        app.launchEnvironment["AIRBAND_DEV_METER"] = meter
        launch(["-airband.devBusy", "YES"])
        let messages = app.descendants(matching: .any).matching(identifier: "message")
        XCTAssert(until(20) { messages.count > 40 }, "the busy day's lines did not show")
        XCTAssert(app.descendants(matching: .any)["working"].waitForExistence(timeout: 10), "no agents at work")
        // settled: the pictures fetched and drawn
        _ = steady(3) { true }

        // left alone at the end of the chat, agents at work: what each step they take costs
        let idle = cost("idle at the end", times: 1) { _ = steady(5) { true } }

        // scrolled back through the chat and down again
        let window = app.windows.firstMatch
        let high = window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3))
        let low = window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.75))
        let scroll = cost("scroll", times: 12) {
            for _ in 0..<6 { high.press(forDuration: 0.01, thenDragTo: low, withVelocity: .default, thenHoldForDuration: 0) }
            for _ in 0..<6 { low.press(forDuration: 0.01, thenDragTo: high, withVelocity: .default, thenHoldForDuration: 0) }
        }

        // scrolled back, while new lines arrive below
        for _ in 0..<3 { high.press(forDuration: 0.01, thenDragTo: low, withVelocity: .default, thenHoldForDuration: 0) }
        let arriving = cost("scrolled back while lines arrive", times: 2) { _ = steady(6.5) { true } }

        // to the end again, and typed into the box
        let toEnd = app.buttons.matching(NSPredicate(format: "label CONTAINS[c] 'latest' OR label CONTAINS[c] 'newest'")).firstMatch
        if toEnd.exists { toEnd.tap() }
        app.buttons["Type"].tap()
        let box = app.textFields.firstMatch.exists ? app.textFields.firstMatch : app.textViews.firstMatch
        XCTAssert(box.waitForExistence(timeout: 5), "Type did not open the text box")
        box.tap()
        XCTAssert(app.keyboards.firstMatch.waitForExistence(timeout: 5), "no keyboard came up")
        let words = "the build looks good, merge it after lunch"
        let typing = cost("typing", times: words.count) { box.typeText(words) }
        app.buttons["hide-keyboard"].tap()
        XCTAssert(app.keyboards.firstMatch.waitForNonExistence(timeout: 5), "the keyboard stayed up")

        // the list of agents, opened and closed
        let agents = app.buttons["Agents"]
        let drawer = cost("drawer open and close", times: 3) {
            for _ in 0..<3 {
                agents.tap()
                XCTAssert(app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'demo shop 1,'")).firstMatch.waitForExistence(timeout: 5), "the list of agents did not open")
                window.coordinate(withNormalizedOffset: CGVector(dx: 0.97, dy: 0.5)).tap()
                XCTAssert(until(5) { self.everyone.isHittable }, "the list of agents did not close")
            }
        }

        // a team's chat and back to everyone's
        let team = app.buttons.matching(NSPredicate(format: "label == 'demo shop' OR label BEGINSWITH 'demo shop,'")).firstMatch
        let back = app.buttons["Back"]
        let chips = cost("team chip and back", times: 6) {
            for _ in 0..<3 {
                team.tap()
                XCTAssert(back.waitForExistence(timeout: 5), "the team's chat did not open")
                back.tap()
                XCTAssert(everyone.waitForExistence(timeout: 5), "back did not reach everyone's chat")
            }
        }

        // a screenshot an agent sent, full screen and closed
        let picture = app.buttons.matching(NSPredicate(format: "label == 'Picture. Opens full screen.'")).allElementsBoundByIndex.last { $0.isHittable }
        XCTAssertNotNil(picture, "no picture on screen")
        let viewer = app.descendants(matching: .any).matching(identifier: "viewer").firstMatch
        let pictures = cost("picture open and close", times: 2) {
            for _ in 0..<2 {
                picture?.tap()
                XCTAssert(viewer.waitForExistence(timeout: 5), "the picture did not open full screen")
                app.buttons["Close"].tap()
                XCTAssert(viewer.waitForNonExistence(timeout: 5), "the picture did not close")
            }
        }

        // The bounds: what a phone draws smoothly, with room for a busy simulator. Build 144 was over each.
        XCTAssertLessThan(idle.busyPerSecond, 150, "left alone, the main thread is busy \(idle)")
        XCTAssertLessThan(arriving.busyPerSecond, 200, "scrolled back while lines arrive \(arriving)")
        XCTAssertLessThan(scroll.hitchPerSecond, 100, "scrolling hitches \(scroll)")
        XCTAssertLessThan(typing.busyEach, 25, "each letter typed costs \(typing)")
        XCTAssertLessThan(drawer.busyEach, 400, "opening and closing the list costs \(drawer)")
        XCTAssertLessThan(chips.busyEach, 400, "moving between chats costs \(chips)")
        XCTAssertLessThan(pictures.busyEach, 600, "opening a picture costs \(pictures)")
    }
}
