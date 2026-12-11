// On a real computer (TEST_RUNNER_AIRBAND_LINK): a chat started with Effort changed and the box ticked makes that
// effort his default for new chats of the tool, as Settings, New chats, shows it. The default is put back after.
import XCTest

final class KeepDefaultEndUITests: DemoTestCase {
    func testStartingWithTheBoxTickedSavesTheDefault() throws {
        let env = ProcessInfo.processInfo.environment
        guard let link = env["AIRBAND_LINK"] else { throw XCTSkip("no computer given") }
        let shot = { (name: String) in if let out = env["SHOTS"] { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: out + "/\(name).png")) } }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devTeam", "YES"]
        app.launch()
        let plus = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'New chat in'")).firstMatch
        if !plus.waitForExistence(timeout: 60) { shot("e2e-noteam"); XCTFail("no team"); return }
        plus.tap()
        let tool = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'new-agent-start-claude'")).firstMatch
        XCTAssert(tool.waitForExistence(timeout: 60), "no Claude Code")
        tool.tap()
        let effort = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'new-agent-setting-' AND label BEGINSWITH 'Effort'")).firstMatch
        XCTAssert(effort.waitForExistence(timeout: 30), "no Effort row")
        let was = effort.label
        let target = was.contains("high") ? "low" : "high"
        print("E2E effort was: \(was), picking \(target)")
        effort.tap(); sleep(1)
        app.buttons.matching(NSPredicate(format: "label == %@", target)).firstMatch.tap(); sleep(1)
        if !app.buttons["new-agent-start"].exists { app.navigationBars.buttons.firstMatch.tap(); sleep(1) }
        let keep = app.buttons["new-agent-keep-default"]
        XCTAssert(keep.waitForExistence(timeout: 5) && keep.isSelected, "no ticked box")
        let start = app.buttons["new-agent-start"]
        XCTAssert(until(30) { start.isEnabled }, "Start not ready")
        shot("e2e-card")
        start.tap()
        XCTAssert(until(90) { !self.app.buttons["new-agent-start"].exists }, "the card stayed")
        sleep(5)
        shot("e2e-started")
        // Settings, New chats: the effort shown for Claude Code
        app.terminate()
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devPage", "Settings"]
        app.launch()
        let open = app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH 'New chats'")).firstMatch
        XCTAssert(open.waitForExistence(timeout: 60), "no New chats")
        open.tap()
        let row = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'default claude' AND identifier ENDSWITH ' effort'")).firstMatch
        XCTAssert(row.waitForExistence(timeout: 60), "no Claude Code effort default")
        sleep(2)
        let saved = row.label + " " + ((row.value as? String) ?? "")
        shot("e2e-settings")
        print("E2E saved default row: \(saved)")
        // put back his own default
        let back = was.components(separatedBy: ",").last?.trimmingCharacters(in: .whitespaces) ?? "medium"
        row.tap(); sleep(1); app.buttons[back].tap(); sleep(3)
        print("E2E put back \(back): \(row.label) \((row.value as? String) ?? "")")
        XCTAssert(saved.contains(target), "Settings says \(saved), not \(target)")
    }
}
