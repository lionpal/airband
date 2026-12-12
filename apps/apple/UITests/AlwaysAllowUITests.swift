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
        say("Use your Bash tool to run exactly this command: python3 -c \"print('always-\(code)')\"")
        let always = app.buttons["always-allow"].firstMatch
        let offered = always.waitForExistence(timeout: 120)
        shot("permission card")
        print("ALWAYS offered=\(offered) label=\(offered ? always.label : "")")
        XCTAssert(offered, "the card did not offer Always allow")
        sleep(3)
        // its accessibility frame sits to one side of where it is drawn: tap the drawn row, half way down
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.505)).tap()
        XCTAssert(until(120) { self.mentions("always-\(code)") > 1 }, "it did not run after Always allow")
        shot("after always allow")
        // the same command again: no card this time
        say("Run that same command again with your Bash tool, with the same text.")
        let asked = app.buttons["always-allow"].firstMatch.waitForExistence(timeout: 60)
        shot("second time")
        print("ALWAYS asked again=\(asked)")
        XCTAssertFalse(asked, "it asked again after Always allow")
    }

    /// The card already open: Always allow once it has settled.
    func testTapTheOpenCard() throws {
        let env = ProcessInfo.processInfo.environment
        guard let link = env["AIRBAND_LINK"], let id = env["AIRBAND_AGENT_ID"] else { throw XCTSkip("no agent given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devLook", id]
        app.launch()
        let always = app.buttons["always-allow"].firstMatch
        XCTAssert(always.waitForExistence(timeout: 90), "no Always allow")
        sleep(4)
        let copies = app.buttons.matching(identifier: "always-allow").allElementsBoundByIndex
        for c in copies { print("TAP copy \(c.frame)") }
        let before = XCTAttachment(screenshot: app.screenshot()); before.name = "before tap"; before.lifetime = .keepAlways; add(before)
        // where the row is drawn (its accessibility frame is offset from it): the middle of the screen, half way down
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.505)).tap()
        print("TAP drawn row \(Date())")
        sleep(10)
        let s = XCTAttachment(screenshot: app.screenshot()); s.name = "after tap"; s.lifetime = .keepAlways; add(s)
        print("TAP still there=\(always.exists) alert=\(app.staticTexts["It was not sent."].exists)")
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
