// A message waiting its turn, and the box's clear button, on a real chat (TEST_RUNNER_AIRBAND_AGENT_ID: a throwaway one
// with messages waiting).
import XCTest

final class QueuedRowUITests: DemoTestCase {
    private func shot(_ name: String) { let s = XCTAttachment(screenshot: app.screenshot()); s.name = name; s.lifetime = .keepAlways; add(s) }

    func testWaitingRowAndClearBox() throws {
        let env = ProcessInfo.processInfo.environment
        guard let link = env["AIRBAND_LINK"], let id = env["AIRBAND_AGENT_ID"] else { throw XCTSkip("no agent given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devLook", id]
        app.launch()
        XCTAssert(app.buttons["agent menu"].firstMatch.waitForExistence(timeout: 90), "no chat")
        let back = app.buttons["take-back"].firstMatch
        XCTAssert(back.waitForExistence(timeout: 20), "no take back on a waiting message")
        print("TAKEBACK frame \(back.frame)")
        let now = app.buttons["send-now"].firstMatch
        print("SENDNOW exists \(now.exists) \(now.exists ? "\(now.frame)" : "")")
        shot("waiting row")
        // the clear button: only with the keyboard up and words in the box
        XCTAssertFalse(app.buttons["clear-box"].exists, "clear shows while talking")
        if !(app.textFields.firstMatch.exists || app.textViews.firstMatch.exists) { app.buttons["Type"].firstMatch.tap() }
        let box = app.textFields.firstMatch.exists ? app.textFields.firstMatch : app.textViews.firstMatch
        XCTAssert(box.waitForExistence(timeout: 5))
        box.tap(); sleep(1)
        XCTAssertFalse(app.buttons["clear-box"].exists, "clear shows with nothing typed")
        box.typeText("blah blah blah")
        let clear = app.buttons["clear-box"].firstMatch
        XCTAssert(clear.waitForExistence(timeout: 3), "no clear button with words typed")
        shot("clear button")
        clear.tap(); sleep(1)
        let left = (box.value as? String) ?? ""
        print("BOX after clear '\(left)'")
        XCTAssertFalse(left.contains("blah"), "clear left the words")
        XCTAssertFalse(app.buttons["clear-box"].exists, "clear stays after the box is empty")
        shot("cleared")
        if now.exists {
            now.tap(); sleep(20)
            shot("after send now")
            print("AFTER send-now: take-back count \(app.buttons.matching(identifier: "take-back").count)")
        }
    }
}
