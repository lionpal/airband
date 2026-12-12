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
        sleep(2); menu.tap()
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
}
