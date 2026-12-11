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
    }
}
