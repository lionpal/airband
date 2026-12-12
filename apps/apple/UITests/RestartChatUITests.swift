// A chat airband runs, restarted from its menu (TEST_RUNNER_AIRBAND_AGENT_ID: a throwaway one on the paired computer).
import XCTest

final class RestartChatUITests: DemoTestCase {
    func testRestartChatAsksFirstThenRestarts() throws {
        let env = ProcessInfo.processInfo.environment
        guard let link = env["AIRBAND_LINK"], let id = env["AIRBAND_AGENT_ID"] else { throw XCTSkip("no agent given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devLook", id]
        app.launch()
        let menu = app.buttons["agent menu"].firstMatch
        XCTAssert(menu.waitForExistence(timeout: 90), "no chat")
        sleep(2)
        // something for it to remember: the same conversation after the restart still has it
        say("Remember the word heliotrope. Reply with just: noted")
        XCTAssert(heard("noted", within: 120), "it did not answer before the restart")
        menu.tap()
        let restart = app.buttons["Restart chat"].firstMatch
        XCTAssert(restart.waitForExistence(timeout: 10), "no Restart chat in the menu of a chat airband runs")
        restart.tap()
        XCTAssert(app.staticTexts["Restart this chat?"].waitForExistence(timeout: 5), "Restart chat does not ask first")
        // Cancel leaves it alone
        app.buttons["Cancel"].firstMatch.tap()
        XCTAssertFalse(app.staticTexts["Restart this chat?"].waitForExistence(timeout: 2))
        menu.tap()
        XCTAssert(restart.waitForExistence(timeout: 10))
        restart.tap()
        let yes = app.alerts.buttons["Restart"].firstMatch
        XCTAssert(yes.waitForExistence(timeout: 5), "the question has no Restart")
        yes.tap()
        print("RESTARTED \(Date())")
        // no word that it did not restart, and the chat is still its own page
        sleep(15)
        XCTAssertFalse(app.staticTexts["It did not restart."].exists, "the restart failed")
        let before = lines("heliotrope")
        say("What word did I ask you to remember? Reply with just the word.")
        XCTAssert(until(180) { self.lines("heliotrope") > before }, "after the restart it did not answer from the same conversation")
        XCTAssert(menu.exists, "the chat's page went away")
        let shot = XCTAttachment(screenshot: app.screenshot()); shot.name = "after restart"; shot.lifetime = .keepAlways; add(shot)
        // its settings are fetched again: the menu has its Model, with what it runs now
        menu.tap()
        let model = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Model'")).firstMatch
        XCTAssert(model.waitForExistence(timeout: 20), "the menu has no Model after the restart")
        print("MODEL \(model.label)")
        model.tap(); sleep(1)
        let choices = XCTAttachment(screenshot: app.screenshot()); choices.name = "model after restart"; choices.lifetime = .keepAlways; add(choices)
    }

    private func say(_ text: String) {
        // the box is open, or Type opens it
        if !(app.textFields.firstMatch.exists || app.textViews.firstMatch.exists) { app.buttons["Type"].firstMatch.tap() }
        let box = app.textFields.firstMatch.exists ? app.textFields.firstMatch : app.textViews.firstMatch
        XCTAssert(box.waitForExistence(timeout: 5), "no text box")
        box.tap(); box.typeText(text)
        app.buttons["Send"].tap()
        let hide = app.descendants(matching: .any)["hide-keyboard"].firstMatch
        if hide.waitForExistence(timeout: 3) { hide.tap() }
        sleep(1)
    }
    /// How many lines of its own say `word`.
    private func lines(_ word: String) -> Int {
        app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS[c] %@ AND NOT (label BEGINSWITH 'You')", word)).count
    }
    /// A line of its own, after his, that says `word`.
    private func heard(_ word: String, within: Double) -> Bool {
        let line = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS[c] %@ AND NOT (label BEGINSWITH 'You')", word)).firstMatch
        return line.waitForExistence(timeout: within)
    }
}
