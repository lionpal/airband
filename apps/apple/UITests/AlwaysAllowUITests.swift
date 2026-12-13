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
            say("Run exactly this shell command, asking for approval to run it outside the sandbox: touch \(file)-always-\(code)")
        } else {
            say("Use your Bash tool to run exactly this command: python3 -c \"print('always-\(code)')\"")
        }
        // the one on screen: its row's identifier covers the button's own
        let always = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@ AND label CONTAINS %@", "Always allow ", code)).firstMatch
        let offered = always.waitForExistence(timeout: 120)
        shot("permission card")
        print("ALWAYS offered=\(offered) label=\(offered ? always.label : "")")
        for b in app.buttons.allElementsBoundByIndex where b.label.hasPrefix("Always allow ") || b.label == "Allow" || b.label == "Deny" {
            print("ALWAYS button \(b.label.prefix(30)) frame=\(b.frame)")
        }
        XCTAssert(offered, "the card did not offer Always allow")
        XCTAssert(always.frame.minX >= 0, "Always allow is read out off the screen")
        sleep(3)
        always.tap()
        XCTAssert(until(20) { !always.exists }, "the tap did not answer the card")
        XCTAssert(until(120) { self.mentions("always-\(code)") > 1 }, "it did not run after Always allow")
        shot("after always allow")
        // the same command again: no card this time
        say("Run that same command again with your Bash tool, with the same text.")
        let asked = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@ AND label CONTAINS %@", "Always allow ", code)).firstMatch.waitForExistence(timeout: 60)
        shot("second time")
        print("ALWAYS asked again=\(asked)")
        XCTAssertFalse(asked, "it asked again after Always allow")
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
