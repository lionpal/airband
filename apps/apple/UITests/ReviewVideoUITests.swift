// A walk through first launch for App Review's screen recording: a fresh install clicked through, the demo, and
// Settings, which has no account, sign-in or profile. Launched with no switches, so it looks as a first launch
// does; paced for a person to follow. Recorded from outside with `xcrun simctl io <udid> recordVideo`.
import XCTest

final class ReviewVideoUITests: XCTestCase {
    let app = XCUIApplication()

    override func setUpWithError() throws {
        continueAfterFailure = false
    }

    private func pause(_ seconds: TimeInterval = 1.2) { Thread.sleep(forTimeInterval: seconds) }

    /// A slow drag on the screen, by `dy` points (negative: up, scrolling down the page).
    private func drag(_ dy: CGFloat, on element: XCUIElement? = nil) {
        let on = element ?? app
        let from = on.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: dy < 0 ? 0.7 : 0.3))
        let to = from.withOffset(CGVector(dx: 0, dy: dy))
        from.press(forDuration: 0.05, thenDragTo: to, withVelocity: 600, thenHoldForDuration: 0.1)
    }

    func testFirstLaunchThroughTheDemo() {
        app.launchArguments = []
        app.launch()
        // the system asking to send notifications, if it does: allowed, as most would
        addUIInterruptionMonitor(withDescription: "system alert") { alert in
            let allow = alert.buttons["Allow"]
            if allow.exists { allow.tap() } else { alert.buttons.element(boundBy: 1).tap() }
            return true
        }

        let claude = app.buttons["Claude Code"]
        XCTAssert(claude.waitForExistence(timeout: 30), "the first run did not open")
        pause(2)
        claude.tap()
        pause()

        let cont = app.buttons["Continue"]
        let last = app.staticTexts["Last, your computer."]
        for _ in 0..<10 where !last.exists {
            XCTAssert(cont.waitForExistence(timeout: 10), "no Continue")
            cont.tap()
            pause(0.5)
            // a download offered for a choice: not now
            let offered = app.buttons["Not now"]
            if offered.exists { pause(0.8); offered.tap(); pause(0.5) }
            pause(1.0)
        }
        XCTAssert(last.waitForExistence(timeout: 10), "the last screen did not show")
        pause(1.8)

        let demo = app.buttons["Try the demo"]
        XCTAssert(demo.waitForExistence(timeout: 5), "no Try the demo")
        demo.tap()
        // the voice and speech models offered for download: not now
        let notNow = app.buttons["Not now"]
        if notNow.waitForExistence(timeout: 4) { pause(1.5); notNow.tap() }

        let settings = app.buttons["airband. Pairing."]
        XCTAssert(settings.waitForExistence(timeout: 20), "the demo did not open")
        pause(2)
        // a little scroll through the chat, and back to the newest
        drag(250)
        pause(1.2)
        drag(-300)
        pause(1.2)

        let merge = app.buttons["Merge them"]
        if !merge.isHittable { drag(200); pause(0.8) }
        XCTAssert(merge.waitForExistence(timeout: 5), "no answer on the question card")
        merge.tap()
        pause(2.2)

        settings.tap()
        XCTAssert(app.navigationBars["Settings"].waitForExistence(timeout: 10), "Settings did not open")
        pause(1.8)
        // to its end, slowly, and back to the top
        for _ in 0..<12 {
            drag(-280)
            pause(0.9)
        }
        pause(1.2)
        for _ in 0..<12 {
            drag(320)
            pause(0.25)
        }
        pause(1.2)
        let leave = app.buttons["Leave the demo"]
        XCTAssert(leave.waitForExistence(timeout: 5), "no Leave the demo")
        leave.tap()
        pause(2.5)
        NSLog("review-video: done")
    }
}
