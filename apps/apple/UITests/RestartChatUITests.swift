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

    /// Restarted while it works, with a message waiting its turn: the waiting message is answered in the same
    /// conversation. Then "send now" stops a turn so a waiting message goes at once.
    func testRestartMidTurnThenSendNow() throws {
        let env = ProcessInfo.processInfo.environment
        guard let link = env["AIRBAND_LINK"], let id = env["AIRBAND_AGENT_ID"] else { throw XCTSkip("no agent given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devLook", id]
        app.launch()
        let menu = app.buttons["agent menu"].firstMatch
        XCTAssert(menu.waitForExistence(timeout: 90), "no chat")
        sleep(2)
        say("Remember the word marigold. Reply with just: noted")
        XCTAssert(heard("noted", within: 120), "it did not answer")
        say("Run the shell command: sleep 90. Then reply with just: slept")
        sleep(12)
        say("What word did I ask you to remember? Reply with just the word.")
        XCTAssert(app.buttons["take-back"].firstMatch.waitForExistence(timeout: 20), "the question is not waiting its turn")
        let before = lines("marigold")
        menu.tap()
        app.buttons["Restart chat"].firstMatch.tap()
        let yes = app.alerts.buttons["Restart"].firstMatch
        XCTAssert(yes.waitForExistence(timeout: 5))
        yes.tap()
        print("RESTARTED MIDTURN \(Date())")
        let answered = until(240) { self.lines("marigold") > before }
        print("MIDTURN answered=\(answered) \(Date())")
        let shot = XCTAttachment(screenshot: app.screenshot()); shot.name = "after mid-turn restart"; shot.lifetime = .keepAlways; add(shot)
        XCTAssert(answered, "the waiting message was not answered from the same conversation after the restart")
        XCTAssert(until(60) { !self.app.buttons["take-back"].firstMatch.exists }, "a message still waits its turn")
        // send now: a long turn, a message waiting, and a tap that stops the turn so it goes
        say("Run the shell command: sleep 120. Then reply with just: slept")
        sleep(12)
        say("Reply with just: pong")
        let now = app.buttons["send-now"].firstMatch
        XCTAssert(now.waitForExistence(timeout: 20), "no send now on a waiting message to an agent that can be stopped")
        now.tap()
        print("SENDNOW \(Date())")
        let ponged = heard("pong", within: 90)
        print("SENDNOW answered=\(ponged) \(Date())")
        let shot2 = XCTAttachment(screenshot: app.screenshot()); shot2.name = "after send now"; shot2.lifetime = .keepAlways; add(shot2)
        XCTAssert(ponged, "send now did not get the waiting message answered")
    }

    /// A long turn, a message waiting its turn, and send now: the turn is stopped and the message answered.
    func testSendNow() throws {
        let env = ProcessInfo.processInfo.environment
        guard let link = env["AIRBAND_LINK"], let id = env["AIRBAND_AGENT_ID"] else { throw XCTSkip("no agent given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devLook", id]
        app.launch()
        XCTAssert(app.buttons["agent menu"].firstMatch.waitForExistence(timeout: 90), "no chat")
        sleep(2)
        say("Run the shell command sleep 150 in the foreground and wait for it to finish, without checking on it early. Then reply with just: slept")
        sleep(15)
        let code = String(Int.random(in: 10000...99999))
        say("Reply with just the number \(code) plus one, nothing else.")
        let want = String(Int(code)! + 1)
        let now = app.buttons["send-now"].firstMatch
        XCTAssert(now.waitForExistence(timeout: 20), "no send now on a waiting message to an agent that can be stopped")
        // clear of the bar along the foot
        if now.frame.maxY > app.frame.height - 260 {
            let from = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.45))
            from.press(forDuration: 0.1, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.62)), withVelocity: .slow, thenHoldForDuration: 0.5)
            sleep(2)
        }
        XCTAssert(now.isHittable, "send now is covered")
        print("SENDNOW at \(now.frame) \(Date())")
        now.tap()
        // The local progress label replaces the button immediately. On a fast connection the
        // line may already have left the queue by the time XCTest asks.
        XCTAssertTrue(until(2) {
            self.app.staticTexts["sending-now"].firstMatch.exists || !now.exists
        }, "send now stayed tappable without feedback")
        let answered = until(120) { self.lines(want) > 0 }
        print("SENDNOW answered=\(answered) \(Date())")
        let shot = XCTAttachment(screenshot: app.screenshot()); shot.name = "after send now"; shot.lifetime = .keepAlways; add(shot)
        XCTAssert(answered, "send now did not get the waiting message answered")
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
