// A chat scrolled back stays where he leaves it: it never moves on its own afterwards, on the demo or (with
// TEST_RUNNER_AIRBAND_LINK set to a pairing link) on his real computers, where lines arrive and pictures load.
import XCTest

final class ScrollUITests: DemoTestCase {
    func testAScrollBackStaysWhereItStops() throws {
        if let link = ProcessInfo.processInfo.environment["AIRBAND_LINK"] {
            app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link] + (ProcessInfo.processInfo.environment["AIRBAND_EVERYONE"] == nil ? ["-airband.devTeam", "YES"] : [])
            app.launch()
            sleep(25)
        } else {
            launch(["-airband.devLongChat", "YES", "-airband.devTeam", "YES"])
            sleep(5)
        }
        let window = app.windows.firstMatch
        if let out = ProcessInfo.processInfo.environment["SHOTS"] { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: out + "/start.png")) }
        // something in the middle of the screen, followed by what it says
        func middle() -> String? {
            app.staticTexts.allElementsBoundByIndex.first { $0.frame.midY > 250 && $0.frame.midY < 450 && $0.label.count > 20 }?.label
        }
        for (a, b) in [(0.4, 0.5), (0.3, 0.6), (0.6, 0.45), (0.35, 0.65), (0.3, 0.6), (0.3, 0.7), (0.3, 0.7), (0.3, 0.7)] {
            window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: a)).press(forDuration: 0.05, thenDragTo: window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: b)), withVelocity: .slow, thenHoldForDuration: 0.1)
            guard let label = middle() else { continue }
            let mark = app.staticTexts.matching(NSPredicate(format: "label == %@", label)).firstMatch
            guard mark.exists else { continue }
            let stop = Int(mark.frame.minY)
            var after: [Int] = []
            for _ in 0..<8 { usleep(500_000); after.append(mark.exists ? Int(mark.frame.minY) : -9999) }
            print("SCROLL \(a)→\(b): \(stop) then \(after)")
            XCTAssert(after.allSatisfy { abs($0 - stop) < 20 }, "it moved on its own after drag \(a)→\(b): \(stop) → \(after)")
        }
    }

    /// The button beside a long line opens all of it, and again closes it.
    func testALongLineOpensAndCloses() throws {
        if let link = ProcessInfo.processInfo.environment["AIRBAND_LINK"] {
            app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devTeam", "YES"]
            app.launch()
            sleep(25)
        } else {
            launch(["-airband.devLongChat", "YES", "-airband.devTeam", "YES"])
            sleep(5)
        }
        let out = ProcessInfo.processInfo.environment["SHOTS"]
        func shot(_ name: String) { if let out { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: "\(out)/\(name).png")) } }
        let window = app.windows.firstMatch
        var open: XCUIElement?
        for _ in 0..<8 where open == nil {
            open = app.buttons.matching(identifier: "Show everything it wrote").allElementsBoundByIndex.first { $0.frame.midY > 220 && $0.frame.midY < 560 && $0.frame.minX > 300 }
            if open == nil { window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3)).press(forDuration: 0.05, thenDragTo: window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.6)), withVelocity: .slow, thenHoldForDuration: 0.1); sleep(1) }
        }
        print("LONG all: " + app.buttons.matching(identifier: "Show everything it wrote").allElementsBoundByIndex.map { "\($0.frame) hit=\($0.isHittable)" }.joined(separator: "; "))
        let button = try XCTUnwrap(open, "no long line on screen")
        print("LONG picked \(button.frame)")
        let frame = button.frame
        shot("long-0")
        button.tap()
        sleep(3)
        shot("long-1")
        print("LONG after tap: " + app.buttons.allElementsBoundByIndex.filter { abs($0.frame.minY - frame.minY) < 200 && $0.frame.minX > 300 }.map { "\($0.label) \($0.frame.minY)" }.joined(separator: "; "))
        let close = app.buttons["Show the short version"]
        XCTAssert(close.waitForExistence(timeout: 10), "it did not open")
        sleep(4)
        shot("long-1")
        close.firstMatch.tap()
        sleep(2)
        shot("long-2")
        XCTAssert(until(10) { !self.app.buttons["Show the short version"].exists }, "it did not close")
        print("LONG button was at \(frame)")
    }
}
