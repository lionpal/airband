// Settings → Accounts on a real computer (TEST_RUNNER_AIRBAND_LINK): each tool's usage, as its tower reads it, drawn.
import XCTest

final class RealAccountsUITests: DemoTestCase {
    func testAccountsShowUsage() throws {
        guard let link = ProcessInfo.processInfo.environment["AIRBAND_LINK"] else { throw XCTSkip("no computer given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devPage", "Settings"]
        app.launch()
        let accounts = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Accounts'")).firstMatch
        XCTAssert(accounts.waitForExistence(timeout: 60), "no Accounts in Settings")
        accounts.tap()
        // the usage comes after the list: the tools ask their own servers
        _ = app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'Gemini'")).firstMatch.waitForExistence(timeout: 60)
        sleep(3)
        let shot = XCTAttachment(screenshot: app.screenshot()); shot.name = "accounts"; shot.lifetime = .keepAlways; add(shot)
        app.swipeUp(); sleep(1)
        let more = XCTAttachment(screenshot: app.screenshot()); more.name = "accounts more"; more.lifetime = .keepAlways; add(more)
    }

    /// The way he gets there: launched paired, on the feed, then the drawer, Settings, and the computer's Accounts.
    func testAccountsThroughTheDrawer() throws {
        guard let link = ProcessInfo.processInfo.environment["AIRBAND_LINK"] else { throw XCTSkip("no computer given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link]
        app.launch()
        func shot(_ name: String) { let s = XCTAttachment(screenshot: app.screenshot()); s.name = name; s.lifetime = .keepAlways; add(s) }
        // his computer's agents are listed: the roster is in
        let roster = app.buttons.matching(NSPredicate(format: "label ENDSWITH ', working' OR label ENDSWITH ', idle'")).firstMatch
        XCTAssert(roster.waitForExistence(timeout: 90), "the roster never came")
        sleep(3)
        app.buttons["Agents"].firstMatch.tap()
        let page = app.descendants(matching: .any)["open-agents-page"]
        if !page.waitForExistence(timeout: 10) { shot("drawer did not open"); print("DRAWER " + app.debugDescription.prefix(3000)) }
        XCTAssert(page.exists, "the drawer did not open")
        let settings = app.buttons.matching(NSPredicate(format: "label == 'Settings'")).firstMatch
        if !settings.waitForExistence(timeout: 5) { shot("no settings"); print("NOSETTINGS " + app.debugDescription.prefix(3000)) }
        XCTAssert(settings.exists, "no Settings in the drawer")
        settings.tap()
        let accounts = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Accounts'")).firstMatch
        if !accounts.waitForExistence(timeout: 30) { shot("no accounts") }
        XCTAssert(accounts.exists, "no Accounts in Settings")
        // it is below the voice and summary rows: on screen before the tap
        let all = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Accounts'"))
        for k in 0..<all.count { print("ACCOUNTSROW \(k) \(all.element(boundBy: k).frame) hittable=\(all.element(boundBy: k).isHittable)") }
        shot("settings")
        // the row the sheet shows: the words "Accounts" in it, on screen
        let row = app.staticTexts.matching(NSPredicate(format: "label == 'Accounts'")).allElementsBoundByIndex.first { $0.isHittable }
        XCTAssert(row != nil, "no Accounts row on screen")
        row?.tap()
        sleep(20)
        shot("accounts top")
        // Antigravity is below Claude Code's logins and Codex
        let gemini = app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'Gemini Models'")).firstMatch
        for _ in 0..<4 where !gemini.exists { app.swipeUp(); sleep(2) }
        shot("accounts antigravity")
        XCTAssert(gemini.waitForExistence(timeout: 30), "no Antigravity usage drawn")
        sleep(2)
        let gem = app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'Gemini Models' OR label BEGINSWITH '\u{b7} resets'"))
        print("GEMINI " + (0..<min(gem.count, 8)).map { gem.element(boundBy: $0).label }.joined(separator: " | "))
        shot("accounts via drawer")
    }

}
