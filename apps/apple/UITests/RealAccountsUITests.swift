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
}
