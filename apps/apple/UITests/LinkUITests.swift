// A web link in a message's words opens, from a sheet over the chat (the formatting sample, -airband.devProse).
import XCTest

final class LinkUITests: DemoTestCase {
    func testAWebLinkInWordsOpens() throws {
        launch(["-airband.devProse", "YES"])
        let link = app.links["See the run"]
        XCTAssert(link.waitForExistence(timeout: 20), "no link in the sample")
        link.tap()
        let safari = XCUIApplication(bundleIdentifier: "com.apple.mobilesafari")
        let opened = safari.wait(for: .runningForeground, timeout: 15)
        print("LINK opened in Safari: \(opened)")
        XCTAssert(opened, "the link did not open")
    }
}
