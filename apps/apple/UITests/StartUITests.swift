// A new chat started from the card on a real computer (TEST_RUNNER_AIRBAND_LINK, a pairing link, and
// TEST_RUNNER_AIRBAND_TOOL, the tool's id): the card closes on the new agent's chat, and how long it took is said.
import XCTest

final class StartUITests: DemoTestCase {
    func testANewChatOpensItsAgent() throws {
        let env = ProcessInfo.processInfo.environment
        guard let link = env["AIRBAND_LINK"], let tool = env["AIRBAND_TOOL"] else { throw XCTSkip("no computer given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devTeam", "YES"]
        app.launch()
        // the plus beside his team: the card opens in its folder, as his tap opens it
        let plus = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'New chat in'")).firstMatch
        XCTAssert(plus.waitForExistence(timeout: 60), "no team to start a chat in")
        plus.tap()
        let pick = app.descendants(matching: .any)["new-agent-start-\(tool)"]
        XCTAssert(pick.waitForExistence(timeout: 60), "the card did not offer \(tool)")
        pick.tap()
        // a mode he picks for it (TEST_RUNNER_AIRBAND_MODE, as the card names it), and its menu says it once it runs
        let mode = env["AIRBAND_MODE"]
        if let mode {
            let row = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH %@ AND (label BEGINSWITH %@ OR label == %@ OR label BEGINSWITH %@)", "new-agent-setting-", "Mode,", "Mode", "Permissions")).firstMatch
            XCTAssert(row.waitForExistence(timeout: 10), "no Mode row")
            row.tap()
            let choice = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", mode)).firstMatch
            _ = choice.waitForExistence(timeout: 10)
            if let out = env["SHOTS"] { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: out + "/modes.png")) }
            XCTAssert(choice.waitForExistence(timeout: 10), "no \(mode) to pick")
            choice.tap()
            sleep(2)
            if let out = env["SHOTS"] { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: out + "/picked.png")) }
            // the question a widest choice asks first: its yes
            let alert = app.alerts.firstMatch
            if alert.exists {
                print("START alert: " + alert.buttons.allElementsBoundByIndex.map(\.label).joined(separator: " | "))
                alert.buttons.allElementsBoundByIndex.first { $0.label != "Cancel" }?.tap()
            }
            let sheetYes = app.sheets.firstMatch
            if sheetYes.exists {
                print("START sheet: " + sheetYes.buttons.allElementsBoundByIndex.map(\.label).joined(separator: " | "))
                sheetYes.buttons.allElementsBoundByIndex.first { $0.label != "Cancel" }?.tap()
                sleep(1)
                // back from the choices to the card
                if !app.buttons["new-agent-start"].exists { app.navigationBars.buttons.firstMatch.tap(); sleep(1) }
            }
            sleep(1)
        }
        let start = app.buttons["new-agent-start"]
        let ready = until(30) { start.isEnabled }
        if let out = env["SHOTS"] { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: out + "/card.png")) }
        XCTAssert(ready, "Start never became ready")
        let began = Date()
        start.tap()
        let closed = until(60) { !self.app.buttons["new-agent-start"].exists }
        print("START \(tool): card closed=\(closed) after \(Int(Date().timeIntervalSince(began)))s")
        if let out = env["SHOTS"] { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: out + "/start.png")) }
        XCTAssert(closed, "the card was still open after 60 s")
        if let mode {
            sleep(8)
            app.buttons["agent menu"].firstMatch.tap()
            let said = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", mode)).firstMatch
            let shows = said.waitForExistence(timeout: 10)
            if let out = env["SHOTS"] { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: out + "/menu.png")) }
            print("START menu shows \(mode): \(shows)")
            XCTAssert(shows, "its menu does not say \(mode)")
        }
    }
}
