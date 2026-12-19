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

    /// Scrolled back in one chat, away to another and back, then to the latest without touching the chat, a line
    /// sent, an agent's chat and back, over and over: the app keeps answering. A chat that fought over where it
    /// was scrolled to held the main thread for good, and the phone ended the app.
    func testTheChatKeepsAnsweringThroughScrollsSwitchesAndLatest() throws {
        launch(["-airband.devLongChat", "YES"])
        let window = app.windows.firstMatch
        let latest = app.buttons["Go to the latest message"]
        let team = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "demo shop")).firstMatch
        let back = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "All teams")).firstMatch
        func scrollBack(_ far: CGFloat) {
            let from = window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3))
            from.press(forDuration: 0.05, thenDragTo: from.withOffset(CGVector(dx: 0, dy: window.frame.height * far)))
        }
        /// The app answers: asked what is on screen, it says, in a few seconds.
        func answers(_ when: String) {
            let asked = Date()
            XCTAssert(app.buttons["Agents"].waitForExistence(timeout: 20), "the app stopped answering \(when)")
            XCTAssertLessThan(Date().timeIntervalSince(asked), 15, "the app took too long to answer \(when)")
        }
        XCTAssert(everyone.waitForExistence(timeout: 20))
        for round in 1...4 {
            scrollBack(0.3)
            answers("after scrolling back in everyone's chat, round \(round)")
            XCTAssert(team.waitForExistence(timeout: 10))
            team.tap()
            XCTAssert(back.waitForExistence(timeout: 10), "the team's chat did not open")
            scrollBack(0.25)
            back.tap()
            XCTAssert(everyone.waitForExistence(timeout: 10), "did not come back to everyone's chat")
            answers("back in a chat he had scrolled back in, round \(round)")
            // to the latest, the chat itself not touched since he came back
            if latest.waitForExistence(timeout: 3), latest.isHittable { latest.tap() }
            answers("after Latest, round \(round)")
            if app.buttons["Type"].exists { app.buttons["Type"].tap() }
            let field = app.textFields.firstMatch.waitForExistence(timeout: 3) ? app.textFields.firstMatch : app.textViews.firstMatch
            XCTAssert(field.waitForExistence(timeout: 5))
            if !app.keyboards.firstMatch.exists { field.tap() }
            XCTAssert(app.keyboards.firstMatch.waitForExistence(timeout: 5))
            field.typeText("Round \(round)")
            XCTAssert(app.buttons["Send"].waitForExistence(timeout: 10), "nothing to send, round \(round)")
            app.buttons["Send"].tap()
            answers("after sending, round \(round)")
            if app.buttons["hide-keyboard"].exists { app.buttons["hide-keyboard"].tap() }
            // scrolled back as the answer comes in, then straight into a team and out again
            scrollBack(0.35)
            team.tap()
            XCTAssert(back.waitForExistence(timeout: 10))
            if latest.exists, latest.isHittable { latest.tap() }
            back.tap()
            answers("at the end of round \(round)")
        }
    }
}
