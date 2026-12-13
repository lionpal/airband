// A real chat that asks first (TEST_RUNNER_AIRBAND_AGENT_ID): its tool offers not to ask again, and Always allow
// takes it up, so the same command runs without a card the second time.
import XCTest

final class AlwaysAllowUITests: DemoTestCase {
    func testAlwaysAllowIsOfferedAndTakesHold() throws {
        let env = ProcessInfo.processInfo.environment
        guard let link = env["AIRBAND_LINK"], let id = env["AIRBAND_AGENT_ID"] else { throw XCTSkip("no agent given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devLook", id]
        app.launch()
        func shot(_ name: String) { let s = XCTAttachment(screenshot: app.screenshot()); s.name = name; s.lifetime = .keepAlways; add(s) }
        XCTAssert(app.buttons["agent menu"].firstMatch.waitForExistence(timeout: 90), "no chat")
        sleep(2)
        let code = String(Int.random(in: 10000...99999))
        if let file = env["AIRBAND_WRITE"] {
            say("Run exactly this shell command, asking for approval to run it outside the sandbox: touch \(file)-\(code) && echo always-\(code)")
        } else {
            say("Use your Bash tool to run exactly this command: python3 -c \"print('always-\(code)')\"")
        }
        let always = app.buttons["always-allow"].firstMatch
        let offered = always.waitForExistence(timeout: 120)
        shot("permission card")
        print("ALWAYS offered=\(offered) label=\(offered ? always.label : "")")
        XCTAssert(offered, "the card did not offer Always allow")
        sleep(3)
        // its accessibility frame sits to one side of where it is drawn: tap the drawn row, just under the green Allow
        let row = drawnRow()
        print("ALWAYS frame=\(always.frame) drawn row at \(row)")
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: row)).tap()
        XCTAssert(until(20) { !self.app.buttons["always-allow"].firstMatch.exists }, "the tap did not answer the card")
        XCTAssert(until(120) { self.mentions("always-\(code)") > 1 }, "it did not run after Always allow")
        shot("after always allow")
        // the same command again: no card this time
        say("Run that same command again with your Bash tool, with the same text.")
        let asked = app.buttons["always-allow"].firstMatch.waitForExistence(timeout: 60)
        shot("second time")
        print("ALWAYS asked again=\(asked)")
        XCTAssertFalse(asked, "it asked again after Always allow")
    }

    /// Where the Always allow row is drawn, as a fraction of the screen's height: a little under the lowest line
    /// of the green Allow button, found on a screenshot.
    private func drawnRow() -> CGFloat {
        let image = app.screenshot().image
        guard let cg = image.cgImage, let data = cg.dataProvider?.data, let bytes = CFDataGetBytePtr(data) else { return 0.5 }
        let x = cg.width * 2 / 5, per = cg.bitsPerPixel / 8
        var lowest = 0
        for y in 0..<cg.height {
            let i = y * cg.bytesPerRow + x * per
            let (r, g, b) = (Int(bytes[i]), Int(bytes[i + 1]), Int(bytes[i + 2]))
            let (red, blue) = cg.bitmapInfo.contains(.byteOrder32Little) ? (b, r) : (r, b)
            if g > 180 && red < 120 && blue > 100 && blue < 190 { lowest = y }
        }
        // the row is 44 points tall and starts 8 points under Allow
        return (CGFloat(lowest) / CGFloat(cg.height)) + 30 / app.frame.height
    }

    private func mentions(_ word: String) -> Int {
        app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", word)).count
    }
    private func say(_ text: String) {
        if !(app.textFields.firstMatch.exists || app.textViews.firstMatch.exists) { app.buttons["Type"].firstMatch.tap() }
        let box = app.textFields.firstMatch.exists ? app.textFields.firstMatch : app.textViews.firstMatch
        XCTAssert(box.waitForExistence(timeout: 5), "no text box")
        box.tap(); box.typeText(text)
        app.buttons["Send"].tap()
        let hide = app.descendants(matching: .any)["hide-keyboard"].firstMatch
        if hide.waitForExistence(timeout: 3) { hide.tap() }
        sleep(1)
    }
}
