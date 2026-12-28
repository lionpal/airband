// What he sees, driven as he drives it: the app in its demo (no computer), tapped, typed into and swiped on the
// simulator. Each test checks what is on the screen, and waits for it rather than for a while.
//   xcodebuild test -scheme AirbandUITests -destination <a simulator>, or tools/ui-tests.sh
import XCTest

class DemoTestCase: XCTestCase {
    let app = XCUIApplication()

    override func setUpWithError() throws {
        continueAfterFailure = false
    }

    /// The app opened on the demo's chat of everyone, past the first run, with no notifications asked for and the
    /// half button on the left edge. `extra`: more of the development switches (apps/apple/Sources/Dev.swift).
    func launch(_ extra: [String] = []) {
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devDemo", "YES", "-airband.devNoPush", "YES", "-airband.edgeSide", "left"] + extra
        app.launch()
        XCTAssert(app.buttons["airband"].waitForExistence(timeout: 30), "the app did not open")
    }

    /// The demo starts with no pinned chats. Only the home bar shows this hint.
    var everyone: XCUIElement { app.buttons["home-pin-hint"] }

    /// Wait up to `seconds` for `fact` to hold, looking again as the screen changes.
    func until(_ seconds: TimeInterval, _ fact: @escaping () -> Bool) -> Bool {
        let held = expectation(for: NSPredicate { _, _ in fact() }, evaluatedWith: nil)
        return XCTWaiter().wait(for: [held], timeout: seconds) == .completed
    }

    /// `fact` holds for all of `seconds`: for what must not happen, which nothing can be waited for.
    func steady(_ seconds: TimeInterval, _ fact: @escaping () -> Bool) -> Bool {
        let broke = expectation(for: NSPredicate { _, _ in !fact() }, evaluatedWith: nil)
        broke.isInverted = true
        return XCTWaiter().wait(for: [broke], timeout: seconds) == .completed && fact()
    }
}

/// Settings' Listening and Voice pages: their choices are there once the page is shown, and stay. In 1.3 they
/// flashed and went, because pushing a page over the list told the core Settings had closed.
final class SettingsUITests: DemoTestCase {
    func testListeningKeepsItsChoices() { keepsItsChoices("Listening") }

    func testVoiceKeepsItsChoices() { keepsItsChoices("Voice") }

    /// A computer's picture is picked from one grid, computers then fun ones: the cat is tapped, the grid closes,
    /// and the computer is drawn as a cat; opened again, the cat is the one marked.
    func testComputerPictureGridPicksTheCat() {
        launch()
        openSettings()
        let picker = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'picture '")).firstMatch
        XCTAssert(picker.waitForExistence(timeout: 10), "Settings has no computer to pick a picture for")
        picker.tap()
        let cat = app.buttons["Cat"]
        XCTAssert(cat.waitForExistence(timeout: 10), "the grid offers no cat")
        XCTAssert(app.buttons["PC tower"].exists, "the grid offers no tower")
        XCTAssert(app.buttons["Octopus"].exists, "the grid offers no octopus")
        XCTAssert(!app.staticTexts["Fun"].exists, "the grid has headings")
        XCTAssert(app.buttons["Laptop"].frame.minY < cat.frame.minY, "the computers do not come before the fun ones")
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = "picture-grid"
        shot.lifetime = .keepAlways
        add(shot)
        cat.tap()
        XCTAssert(until(10) { !cat.exists }, "the grid did not close")
        XCTAssert(until(10) { picker.value as? String == "Cat" }, "the cat was not picked: \(String(describing: picker.value))")
        picker.tap()
        XCTAssert(cat.waitForExistence(timeout: 10), "the grid did not open again")
        XCTAssert(cat.isSelected, "the cat is not the one marked")
    }

    /// Accounts by computer, then by tool, then account: with two computers each is a row of its own; on its page,
    /// each tool is a section with its accounts in it, the one in use first.
    func testAccountsAreGroupedByComputerThenTool() {
        // the demo's pretend accounts on two computers, Settings opened on Accounts
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devDemo", "YES", "-airband.devNoPush", "YES", "-airband.devAccounts", "2"]
        app.launch()
        let mini = app.buttons["Mac mini"]
        XCTAssert(mini.waitForExistence(timeout: 30), "Accounts does not list the computers")
        XCTAssert(app.buttons["MacBook Air"].exists, "Accounts lists one computer of two")
        XCTAssertFalse(app.staticTexts["Claude Code"].exists, "the tools are shown before a computer is opened")
        let list = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        list.name = "accounts-computers"
        list.lifetime = .keepAlways
        add(list)
        mini.tap()
        let inUse = app.buttons["work@example.com, in use"]
        XCTAssert(inUse.waitForExistence(timeout: 10), "the computer's page has no account in use")
        let other = app.buttons["Switch to home@example.com"]
        XCTAssert(other.exists, "the other account is missing")
        let claude = app.staticTexts["Claude Code"], codex = app.staticTexts["Codex"]
        XCTAssert(claude.exists && codex.exists, "the tools are not headings")
        XCTAssert(claude.frame.minY < inUse.frame.minY && inUse.frame.minY < other.frame.minY && other.frame.minY < codex.frame.minY,
                  "the accounts are not under their tool, the one in use first")
        let page = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        page.name = "accounts-computer"
        page.lifetime = .keepAlways
        add(page)
        // a switch is asked first, and an account with a window used up says so; Cancel leaves the one in use
        other.tap()
        let ask = app.staticTexts["Switch Mac mini’s Claude Code to home@example.com?"]
        XCTAssert(ask.waitForExistence(timeout: 5), "the switch was not asked first")
        XCTAssert(app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Its week is used up until'")).firstMatch.exists, "no warning for a week used up")
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = "accounts-switch"
        shot.lifetime = .keepAlways
        add(shot)
        app.buttons["Cancel"].tap()
        XCTAssert(ask.waitForNonExistence(timeout: 5), "Cancel did not close it")
        XCTAssert(steady(2) { inUse.exists && other.exists }, "Cancel changed the account in use")
    }

    private func openSettings() {
        app.buttons["airband"].tap()
        let settings = app.buttons["Settings"]
        XCTAssert(settings.waitForExistence(timeout: 10), "tapping the airband logo did not open the menu")
        settings.tap()
        XCTAssert(app.navigationBars["Settings"].waitForExistence(timeout: 10), "Settings did not open")
    }

    /// The page's choices, opened from the list, and again once back on it, and again once Settings is closed and
    /// opened again.
    private func keepsItsChoices(_ page: String) {
        launch()
        openSettings()
        for time in ["first", "second", "after Settings opened again"] {
            if time == "after Settings opened again" {
                app.navigationBars["Settings"].buttons["Done"].tap()
                XCTAssert(app.navigationBars["Settings"].waitForNonExistence(timeout: 10), "Settings did not close")
                openSettings()
            }
            let row = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", page)).firstMatch
            XCTAssert(row.waitForExistence(timeout: 10), "Settings has no \(page) row (\(time) time)")
            row.tap()
            XCTAssert(app.navigationBars[page].waitForExistence(timeout: 10), "the \(page) page did not open (\(time) time)")
            let choices = app.buttons.matching(identifier: "choice")
            XCTAssert(choices.firstMatch.waitForExistence(timeout: 10), "the \(page) page shows no choices (\(time) time)")
            if time == "first" {
                let link = app.descendants(matching: .any).matching(identifier: "model-license").firstMatch
                XCTAssertTrue(link.waitForExistence(timeout: 10), "The model has no license link")
                let target = link.frame
                XCTAssertGreaterThanOrEqual(target.height.rounded(), 44)
                for choice in choices.allElementsBoundByIndex {
                    XCTAssertFalse(choice.frame.intersects(target.insetBy(dx: -8, dy: 0)), "The license is too close to a selection")
                }
            }
            XCTAssert(steady(2) { choices.count > 0 }, "the \(page) page's choices went within 2 s (\(time) time)")
            XCTAssert(app.navigationBars[page].exists, "the \(page) page closed by itself (\(time) time)")
            app.navigationBars[page].buttons["Settings"].tap()
            XCTAssert(app.navigationBars["Settings"].waitForExistence(timeout: 10), "back from \(page) did not reach Settings (\(time) time)")
        }
    }
}

/// An agent's chat: the keyboard keeps its newest message in view, and both ways back reach everyone's chat.
final class ChatUITests: DemoTestCase {
    /// The demo's first agent, by its id in the demo's script (crates/airband-radio/src/demo/script.json).
    private let agent = "demo-shop-1"

    /// The half button on the left edge, which is there only in a team's or an agent's chat.
    /// The way back to all the teams, at the top left of a team's or agent's chat.
    private var edgeBack: XCUIElement { app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "All teams")).firstMatch }

    private var box: XCUIElement { app.textViews.firstMatch }

    /// The agent's chat, as a tap on it would open it.
    private func openAgent() {
        launch(["-airband.devLook", agent])
        XCTAssert(edgeBack.waitForExistence(timeout: 20), "the agent's chat did not open")
        XCTAssertFalse(everyone.exists, "the home hint is still there in the agent's chat")
    }

    /// The bottom of the newest message, on the screen: the lowest of the messages' parts.
    private var newestBottom: CGFloat {
        app.descendants(matching: .any).matching(identifier: "message").allElementsBoundByIndex.map(\.frame.maxY).max() ?? 0
    }

    /// Typed, then back to talking from beside the keyboard: send sends what he typed with what he said, and the
    /// note opens the box again with what he typed all still there. It is never lost.
    func testBackToTalkingFromTheBoxKeepsWhatHeTyped() {
        openAgent()
        app.buttons["Type"].tap()
        XCTAssert(box.waitForExistence(timeout: 5), "Type did not open the text box")
        if !app.keyboards.firstMatch.waitForExistence(timeout: 3) { box.tap() }
        box.typeText("Half a thought")
        let talk = app.buttons["back-to-talking"]
        XCTAssert(talk.waitForExistence(timeout: 5), "there is no way back to talking beside the keyboard")
        talk.tap()
        XCTAssert(app.keyboards.firstMatch.waitForNonExistence(timeout: 5), "the keyboard stayed up")
        let kept = app.descendants(matching: .any)["typed-kept"]
        XCTAssert(kept.waitForExistence(timeout: 5), "nothing says what he typed is kept")
        // talking (where the simulator can listen), send sends it with what was said; otherwise the note opens
        // the box again
        let mic = app.buttons["mic"]
        if mic.label == "Send it with what you typed" {
            mic.tap()
            XCTAssert(until(10) { self.app.staticTexts.containing(NSPredicate(format: "label CONTAINS 'Half a thought'")).count > 0 }, "what he typed was not sent with what he said")
            return
        }
        kept.tap()
        XCTAssert(box.waitForExistence(timeout: 5), "the box did not open again")
        XCTAssert(until(15) { (self.box.value as? String ?? "").contains("Half a thought") }, "what he typed is gone: \(box.value ?? "")")
    }

    /// An agent's chat opens on its card: its name, what it is working on, its computer and its state.
    func testAnAgentsChatOpensOnItsCard() {
        openAgent()
        let card = app.descendants(matching: .any)["agent-card"]
        XCTAssert(card.waitForExistence(timeout: 10), "the agent's chat has no card at the top")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "agent-chat-card"
        shot.lifetime = .keepAlways
        add(shot)
    }

    func testEmptyAgentKeepsItsCard() {
        launch(["-airband.devLook", "demo-shop-1", "-airband.devEmptyChat", "YES"])
        let card = app.descendants(matching: .any)["agent-card"]
        XCTAssertTrue(card.waitForExistence(timeout: 10))
        // Wait past the delay before Home shows its empty state.
        XCTAssertTrue(steady(2.5) { card.exists && !self.app.staticTexts["No messages yet"].exists })
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "empty-agent"
        shot.lifetime = .keepAlways
        add(shot)
    }

    func testLatestRestsAboveBothComposersAndHidesWithKeyboard() {
        launch(["-airband.devLongChat", "YES"])
        let latest = app.buttons["Go to the latest message"]
        let type = app.buttons["Type"]
        XCTAssertTrue(type.waitForExistence(timeout: 10))
        let window = app.windows.firstMatch
        let start = window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3))
        start.press(forDuration: 0.05, thenDragTo: start.withOffset(CGVector(dx: 0, dy: window.frame.height * 0.35)))
        XCTAssertTrue(until(5) { latest.isHittable })
        // with the round buttons it rests above them, and they go down into the strip the screen ends in (asked
        // again until the chat he pushed has come to rest: a frame read in the middle of that is anywhere)
        XCTAssertTrue(until(5) { latest.frame.maxY <= type.frame.minY + 1 && type.frame.maxY > window.frame.maxY - 48 },
                      "latest \(latest.frame) is not above Type \(type.frame) at the foot of \(window.frame)")
        let mic = latest.frame
        func record(_ name: String) {
            let shot = XCTAttachment(screenshot: app.screenshot())
            shot.name = name
            shot.lifetime = .keepAlways
            add(shot)
        }
        record("latest-mic")
        type.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5))
        XCTAssertFalse(latest.exists)
        app.buttons["hide-keyboard"].tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 5))
        XCTAssertTrue(until(5) { latest.isHittable })
        // over the chat, above the box, and on the screen whole: nothing of it under the foot of the screen
        XCTAssertEqual(latest.frame.midX, mic.midX, accuracy: 1)
        XCTAssertLessThanOrEqual(latest.frame.maxY, box.frame.minY + 1)
        XCTAssertLessThanOrEqual(latest.frame.maxY, window.frame.maxY - 34)
        record("latest-typing")
        latest.tap()
        XCTAssertTrue(latest.waitForNonExistence(timeout: 5))
        XCTAssertFalse(app.keyboards.firstMatch.exists)
    }

    func testKeyboardKeepsTheNewestMessageInView() {
        openAgent()
        // a chat taller than the screen: a few lines typed to the agent, each answered by the demo
        app.buttons["Type"].tap()
        XCTAssert(box.waitForExistence(timeout: 5), "Type did not open the text box")
        // Lazy rows can leave the accessibility tree as new ones arrive. Check each
        // addressed line and its reply below it, even when the row count stays flat.
        let replies = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", "nobody read that"))
        for n in 1...5 {
            let text = "Line \(n) for the agent"
            box.typeText(text)
            app.buttons["Send"].tap()
            let sent = app.descendants(matching: .any).matching(NSPredicate(format: "label == %@", "You, to demo shop 1: \(text)")).firstMatch
            XCTAssertTrue(sent.waitForExistence(timeout: 5))
            XCTAssertTrue(until(10) {
                let bottom = sent.frame.maxY
                let top = self.box.frame.minY
                return replies.allElementsBoundByIndex.contains { $0.frame.midY > bottom && $0.frame.maxY <= top + 1 }
            }, "line \(n) and its answer did not show above the box")
            // the box is empty again, and still has the keyboard
            XCTAssertFalse((box.value as? String ?? "").contains("Line \(n)"), "the box still shows what was sent")
            XCTAssert(app.keyboards.firstMatch.exists, "the keyboard went down after a send")
        }
        // the box closed, and the chat left and come back to, so it is opened fresh
        app.buttons["Back to talking"].tap()
        XCTAssert(app.keyboards.firstMatch.waitForNonExistence(timeout: 5), "the keyboard stayed up")
        edgeBack.tap()
        XCTAssert(everyone.waitForExistence(timeout: 5), "back did not reach everyone's chat")
        // opened again from the list of agents, as he would
        app.buttons["Agents"].tap()
        let row = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "demo shop 1,")).firstMatch
        XCTAssert(row.waitForExistence(timeout: 5), "the list of agents has no demo shop 1")
        // Choose the name, away from the pin button at the right of the row.
        XCTAssert(until(10) { row.isHittable })
        row.coordinate(withNormalizedOffset: CGVector(dx: 0.25, dy: 0.5)).tap()
        XCTAssert(edgeBack.waitForExistence(timeout: 5), "the agent's chat did not open again")
        app.buttons["Type"].tap()
        XCTAssert(box.waitForExistence(timeout: 5), "Type did not open the text box")
        box.tap()
        let keyboard = app.keyboards.firstMatch
        XCTAssert(keyboard.waitForExistence(timeout: 5), "no keyboard came up")
        let inView = until(15) {
            let bottom = self.newestBottom
            return bottom > 0 && bottom <= self.box.frame.minY + 1
        }
        XCTAssert(inView, "the newest message (bottom at \(newestBottom)) is under the text box (top at \(box.frame.minY)) or the keyboard (top at \(keyboard.frame.minY))")
    }

    func testTapAnAgentThenPullBack() throws {
        launch()
        let window = app.windows.firstMatch
        XCTAssert(everyone.waitForExistence(timeout: 10))
        let warning = app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'Unlock your phone'")).firstMatch
        XCTAssert(warning.waitForNonExistence(timeout: 12))
        let names = app.buttons.matching(NSPredicate(format: "label ENDSWITH 'Show only this agent.'"))
        let sender = try XCTUnwrap(names.allElementsBoundByIndex.first { $0.isHittable })
        let before = sender.frame
        sender.tap()
        XCTAssert(edgeBack.waitForExistence(timeout: 5))
        let edge = window.coordinate(withNormalizedOffset: CGVector(dx: 0, dy: 0.43)).withOffset(CGVector(dx: 4, dy: 0))
        func pull(_ amount: CGFloat, _ velocity: XCUIGestureVelocity) {
            edge.press(forDuration: 0.05, thenDragTo: edge.withOffset(CGVector(dx: window.frame.width * amount, dy: 0)), withVelocity: velocity, thenHoldForDuration: 0)
        }
        pull(0.18, .slow)
        XCTAssert(steady(0.5) { self.edgeBack.exists && !self.everyone.exists })
        pull(0.68, .fast)
        XCTAssert(everyone.waitForExistence(timeout: 5))
        XCTAssertFalse(edgeBack.exists)
        XCTAssertEqual(sender.frame.midY, before.midY, accuracy: 2)
    }

    func testTopBackGoesBackToEveryone() {
        openAgent()
        edgeBack.tap()
        XCTAssert(everyone.waitForExistence(timeout: 5), "the back button did not go back to everyone's chat")
        XCTAssert(everyone.isSelected, "the home hint is not the one chosen")
        XCTAssertFalse(edgeBack.exists, "the back button is still there on everyone's chat")
    }

    func testASwipeBackStartingOnANameOpensNothingElse() {
        // a short swipe from the edge, starting on the name at the start of a line: back to everyone, and the
        // name's own page or conversation never opens
        openAgent()
        sleep(1)
        let name = app.buttons.matching(NSPredicate(format: "label ENDSWITH 'Show only this agent.'")).allElementsBoundByIndex.first { $0.isHittable }
        XCTAssertNotNil(name, "no name at the start of a line")
        guard let name else { return }
        let y = name.frame.midY
        let window = app.windows.firstMatch
        let from = window.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: 6, dy: y))
        from.press(forDuration: 0.05, thenDragTo: from.withOffset(CGVector(dx: window.frame.width * 0.75, dy: 0)), withVelocity: .fast, thenHoldForDuration: 0)
        sleep(2)
        XCTAssertFalse(app.navigationBars["Conversation"].exists, "the swipe opened a conversation")
        XCTAssert(everyone.waitForExistence(timeout: 5) && everyone.isSelected, "the swipe did not go back to everyone's")
    }

    func testSwipeFromTheLeftGoesBackToEveryone() {
        openAgent()
        // from the very edge, above the half button (which hangs in the middle of it), most of the way across
        let window = app.windows.firstMatch
        let start = window.coordinate(withNormalizedOffset: CGVector(dx: 0, dy: 0.3)).withOffset(CGVector(dx: 4, dy: 0))
        start.press(forDuration: 0.05, thenDragTo: start.withOffset(CGVector(dx: window.frame.width * 0.75, dy: 0)), withVelocity: .fast, thenHoldForDuration: 0)
        XCTAssert(everyone.waitForExistence(timeout: 5), "a swipe from the left edge did not go back to everyone's chat")
        XCTAssert(everyone.isSelected, "the home hint is not the one chosen")
    }
}

/// The menu at the top of an agent's chat: Rename opens a box holding the name it has, and the name he types
/// is what the chat calls it at once; Move to offers a new team.
final class AgentMenuUITests: DemoTestCase {
    func testStopInterruptsTheSelectedAgentOnTheFirstTap() {
        launch(["-airband.devLook", "demo-site-2"])
        let menu = app.buttons["agent menu"]
        XCTAssert(menu.waitForExistence(timeout: 20))
        menu.tap()
        let stop = app.buttons["Stop"]
        XCTAssert(stop.waitForExistence(timeout: 5))
        stop.tap()

        app.buttons["Agents"].tap()
        let stopped = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@ AND label ENDSWITH %@", "demo site 2,", ", idle")).firstMatch
        XCTAssert(stopped.waitForExistence(timeout: 10), "the selected agent should become idle after one tap")
    }

    func testRenameFromTheAgentsMenu() {
        launch(["-airband.devLook", "demo-shop-1"])
        let menu = app.buttons["agent menu"]
        XCTAssert(menu.waitForExistence(timeout: 20), "the agent's chat has no menu")
        menu.tap()
        let rename = app.buttons["Rename"]
        XCTAssert(rename.waitForExistence(timeout: 5), "the menu has no Rename")
        rename.tap()
        let alert = app.alerts["Rename agent"]
        let field = alert.textFields.firstMatch
        XCTAssert(field.waitForExistence(timeout: 5), "Rename did not ask for a name")
        XCTAssertEqual(field.value as? String, "demo shop 1", "the box does not hold the name it has")
        field.tap()
        field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 12) + "invoices")
        alert.buttons["Rename"].tap()
        XCTAssert(until(10) { menu.label == "invoices" }, "the chat does not call it by the new name (it says \(menu.label))")
        // the box again: Cancel leaves the name as it is
        menu.tap()
        app.buttons["Rename"].tap()
        XCTAssert(alert.waitForExistence(timeout: 5), "Rename did not ask again")
        XCTAssertEqual(alert.textFields.firstMatch.value as? String, "invoices")
        alert.buttons["Cancel"].tap()
        XCTAssert(steady(1) { menu.label == "invoices" }, "Cancel changed the name")
    }
}

/// The agent's chat has a new chat button beside the menu on the right.
final class AgentChipUITests: DemoTestCase {
    func testNewChatAndMenuInTheAgentHeader() {
        launch(["-airband.devLook", "demo-shop-1"])
        let menu = app.buttons["agent menu"]
        XCTAssert(menu.waitForExistence(timeout: 20), "the agent's chat has no menu")
        let back = app.buttons["All teams"]
        XCTAssert(back.waitForExistence(timeout: 5), "no way back to all the teams")
        XCTAssertEqual(menu.frame.midY, back.frame.midY, accuracy: 6, "the menu is not in the row of the team's agents: \(menu.frame) \(back.frame)")
        let new = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'New chat in'")).firstMatch
        XCTAssert(new.exists, "the row has no new agent button")
        XCTAssertEqual(new.frame.midY, back.frame.midY, accuracy: 6, "the new agent button is not in the row")
        XCTAssertLessThanOrEqual(new.frame.maxX, menu.frame.minX, "new chat should come before the menu")
        if let shots = ProcessInfo.processInfo.environment["AIRBAND_UI_SHOTS"] {
            try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: shots + "/agent.png"))
        }
        menu.tap()
        XCTAssert(app.buttons["Rename"].waitForExistence(timeout: 5), "the agent's menu did not open")
    }
}

/// The list of agents opens where he left it: scrolled down, an agent picked, and opened again, it is still
/// scrolled down, from the first frame.
final class AgentsListUITests: DemoTestCase {
    /// Beside Settings at the foot of the list, Agents opens his Agents page, with no switch for agent teams:
    /// they are always on. Done closes it.
    func testAgentsBesideSettingsOpensTheAgentsPage() {
        launch()
        let open = app.buttons["Agents"]
        XCTAssert(open.waitForExistence(timeout: 20), "there is no button for the list of agents")
        open.tap()
        let page = app.buttons["open-agents-page"]
        XCTAssert(page.waitForExistence(timeout: 10), "there is no Agents button beside Settings")
        page.tap()
        XCTAssert(app.navigationBars["Agents"].waitForExistence(timeout: 10), "the Agents page did not open")
        XCTAssertFalse(app.switches["agents-page-switch"].exists, "the Agents page still has a switch for agent teams")
        app.buttons["Done"].tap()
        XCTAssert(app.navigationBars["Agents"].waitForNonExistence(timeout: 5), "Done did not close the Agents page")
    }

    /// The Agents page's tree: the demo's lead with its two workers under it; tapped, the lead's own page, with
    /// how it works (Decides on its own / Asks you first / Never), and its picture, which asks where a new one
    /// comes from.
    func testAnAgentDefinedInMemoryOpensToItsCard() {
        launch()
        let open = app.buttons["Agents"]
        XCTAssert(open.waitForExistence(timeout: 20), "there is no button for the list of agents")
        open.tap()
        let page = app.buttons["open-agents-page"]
        XCTAssert(page.waitForExistence(timeout: 10), "there is no Agents button beside Settings")
        page.tap()
        let lead = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "watchdog")).firstMatch
        XCTAssert(lead.waitForExistence(timeout: 10), "the tree has no watchdog")
        XCTAssert(app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "shop research")).firstMatch.exists, "its worker is not in the tree")
        keep("agents-tree")
        lead.tap()
        let child = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "shop research")).firstMatch
        XCTAssert(child.waitForExistence(timeout: 10), "the detail page has no subagent card")
        keep("agent-card")
        child.tap()
        XCTAssert(app.navigationBars["shop research"].waitForExistence(timeout: 5))
        app.navigationBars.buttons.firstMatch.tap()
        XCTAssert(app.navigationBars["watchdog"].waitForExistence(timeout: 5))
        // its picture: the choice every app gives, of where a new one comes from
        let picture = app.buttons["agent-card-picture"]
        XCTAssert(picture.exists, "the card's picture cannot be tapped")
        picture.tap()
        XCTAssert(app.buttons["Photo Library"].waitForExistence(timeout: 5) && app.buttons["Choose File"].exists, "no choice of where the picture comes from")
        keep("agent-picture-choice")
    }

    private func keep(_ name: String) {
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }

    func testTheListOpensWhereHeLeftIt() throws {
        launch()
        let open = app.buttons["Agents"]
        XCTAssert(open.waitForExistence(timeout: 20), "there is no button for the list of agents")
        open.tap()
        // the list's agents, each "name, what it is doing"; its last is the one lowest down
        let agents = app.buttons.matching(NSPredicate(format: "label MATCHES %@", "demo (shop|site) [0-9],.*"))
        XCTAssert(agents.firstMatch.waitForExistence(timeout: 10), "the list has no agents")
        let last = agents.allElementsBoundByIndex.max { $0.frame.maxY < $1.frame.maxY }!
        let name = String(last.label.prefix { $0 != "," })
        let bottom = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", name + ",")).firstMatch
        guard !(topRow.isHittable && bottom.isHittable) else {
            throw XCTSkip("the whole list fits on this screen, so there is nowhere to scroll to")
        }
        // pushed up, over the list, until its last row is in view and its first is not
        let window = app.windows.firstMatch
        let low = window.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.7))
        let high = window.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.3))
        for _ in 0..<agents.count where !(bottom.isHittable && !topRow.isHittable) {
            low.press(forDuration: 0.05, thenDragTo: high)
        }
        XCTAssert(bottom.isHittable && !topRow.isHittable, "the list did not scroll to its bottom")
        bottom.tap()
        XCTAssert(until(5) { !self.topRow.exists || self.topRow.frame.width < self.app.windows.firstMatch.frame.width / 2 }, "picking an agent did not close the list")
        open.tap()
        XCTAssert(bottom.waitForExistence(timeout: 5), "the list did not open again")
        XCTAssert(bottom.isHittable, "the list did not open at its bottom, where he left it")
        XCTAssertFalse(topRow.isHittable, "the list opened at its top, not where he left it")
    }

    /// Held, an agent in the list offers one Move to, which opens onto the teams and a new team: never a line
    /// for each team in the menu itself.
    func testHoldingAnAgentOffersOneMoveTo() {
        launch()
        let open = app.buttons["Agents"]
        XCTAssert(open.waitForExistence(timeout: 20), "there is no button for the list of agents")
        open.tap()
        let agent = app.buttons.matching(NSPredicate(format: "label MATCHES %@", "demo (shop|site) [0-9],.*")).firstMatch
        XCTAssert(agent.waitForExistence(timeout: 10), "the list has no agents")
        agent.press(forDuration: 1.2)
        let move = app.buttons["Move to"]
        XCTAssert(move.waitForExistence(timeout: 5), "holding an agent offers no Move to")
        XCTAssertEqual(app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Move to '")).count, 0, "the menu still has a Move to line for each team")
        move.tap()
        XCTAssert(app.buttons["New team"].waitForExistence(timeout: 5), "Move to offers no new team")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "move to"
        shot.lifetime = .keepAlways
        add(shot)
    }

    /// The list's first row, everyone: the wide one of the two called "all agents" (the other is the chip over
    /// the chat).
    private var topRow: XCUIElement {
        app.buttons.matching(NSPredicate(format: "label == 'all agents'")).allElementsBoundByIndex.max { $0.frame.width < $1.frame.width } ?? app.buttons["all agents"]
    }
}

/// The team he is looking at: its chip opens its menu, where it is renamed and drawn in another colour.
final class TeamMenuUITests: DemoTestCase {
    func testTheTeamsChipRenamesItAndChangesItsColour() {
        launch(["-airband.devLook", "demo-shop-1"])
        XCTAssert(app.buttons["agent menu"].waitForExistence(timeout: 20), "the agent's chat did not open")
        // its team's chip: the team itself, with no agent of it alone
        let team = app.buttons.matching(NSPredicate(format: "label == 'demo shop' OR label BEGINSWITH 'demo shop,'")).firstMatch
        XCTAssert(team.waitForExistence(timeout: 5), "no chip for its team")
        team.tap()
        let menu = app.buttons["team menu"]
        XCTAssert(menu.waitForExistence(timeout: 5), "the team's chip does not open a menu")
        XCTAssertFalse(app.buttons["agent menu"].exists, "an agent's menu is still there on the team's view")
        menu.tap()
        let rename = app.buttons["Rename team"]
        XCTAssert(rename.waitForExistence(timeout: 5), "the menu has no Rename team")
        XCTAssert(app.buttons["Org & comms"].exists, "the menu has no Org & comms")
        XCTAssert(app.buttons["Color"].exists, "the menu has no Color")
        XCTAssert(app.buttons["New chat"].exists, "the menu has no New chat")
        rename.tap()
        let alert = app.alerts["Rename team"]
        let field = alert.textFields.firstMatch
        XCTAssert(field.waitForExistence(timeout: 5), "Rename team did not ask for a name")
        XCTAssertEqual(field.value as? String, "demo shop", "the box does not hold the name it has")
        field.tap()
        field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 12) + "storefront")
        alert.buttons["Rename"].tap()
        XCTAssert(until(10) { menu.label == "storefront" }, "the chip does not call the team by its new name (it says \(menu.label))")
        // another colour: the one it is drawn in is checked, and a tap on another draws it in that one
        let was = menu.value as? String ?? ""
        let to = ["Green", "Blue"].first { $0 != was }!
        menu.tap()
        app.buttons["Color"].tap()
        let pick = app.buttons[to]
        XCTAssert(pick.waitForExistence(timeout: 5), "Color offers no \(to)")
        if let shots = ProcessInfo.processInfo.environment["AIRBAND_UI_SHOTS"] {
            try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: shots + "/team-menu.png"))
        }
        pick.tap()
        XCTAssert(until(10) { (menu.value as? String) == to }, "the team is not drawn in \(to) (it is \(menu.value ?? "nothing"))")
        XCTAssert(steady(1) { menu.label == "storefront" }, "the name went with the colour")
    }
}

/// The paste button by the + button, and the way to add an account.
final class ComposerUITests: DemoTestCase {
    /// On everyone's chat he taps an agent's line and sends to it twice: the bubble saying whom his words go to
    /// stays through both, both reach that agent, and a tap on the bubble lets go of it.
    func testAPickedLineStaysThroughSendsUntilTappedOff() {
        launch()
        XCTAssert(everyone.waitForExistence(timeout: 20), "the app did not open on everyone's chat")
        // demo shop 1's report, as the demo's script has it (crates/airband-radio/src/demo/script.json)
        let line = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Checkout totals now include tax")).firstMatch
        XCTAssert(line.waitForExistence(timeout: 20), "demo shop 1's line is not on everyone's chat")
        line.tap()
        app.buttons["Type"].tap()
        let box = app.textFields.firstMatch.exists ? app.textFields.firstMatch : app.textViews.firstMatch
        XCTAssert(box.waitForExistence(timeout: 5), "Type did not open the text box")
        let sendTo = app.descendants(matching: .any)["send-to"]
        let picked = { sendTo.exists && sendTo.label.contains("tap to deselect") }
        XCTAssert(until(5, picked), "picking the line showed no bubble to tap off")
        // each of his lines says whom it went to: demo shop 1, both times
        for text in ["First for the shop", "Second for the shop"] {
            box.tap()
            box.typeText(text)
            app.buttons["Send"].tap()
            let sent = app.descendants(matching: .any).matching(NSPredicate(format: "label == %@", "You, to demo shop 1: \(text)")).firstMatch
            XCTAssert(sent.waitForExistence(timeout: 15), "\(text) did not reach demo shop 1")
            XCTAssert(steady(1.5, picked), "the bubble went after sending \(text)")
        }
        // a tap on the bubble lets go of it: no bubble for everyone's chat
        sendTo.tap()
        XCTAssert(until(5) { !sendTo.exists }, "tapping the bubble did not let go of the line")
        // The native text view draws its own placeholder and exposes it as its label.
        XCTAssert(until(5) { box.label == "say anything" }, "the box still names demo shop 1")
    }

    func testPasteButtonClearsThePlusButton() throws {
        UIPasteboard.general.string = "https://airband.dev"
        launch()
        let paste = app.buttons["Paste"]
        guard paste.waitForExistence(timeout: 10) else { throw XCTSkip("the system's paste button did not show for what the test copied") }
        let plus = app.buttons["Attach"]
        XCTAssert(plus.exists, "no + button")
        // round, and touching the + button's circle without covering it
        XCTAssertEqual(paste.frame.width, paste.frame.height, accuracy: 1, "the paste button is not round: \(paste.frame)")
        let apart = hypot(paste.frame.midX - plus.frame.midX, paste.frame.midY - plus.frame.midY)
        let touching = (paste.frame.width + plus.frame.width) / 2
        XCTAssert(apart >= touching - 3 && apart <= touching + 4, "the paste button \(paste.frame) does not touch the + button \(plus.frame) without covering it")
        // and it pastes: what was copied shows by the box
        paste.tap()
        XCTAssert(app.staticTexts.containing(NSPredicate(format: "label CONTAINS %@", "airband.dev")).firstMatch.waitForExistence(timeout: 5), "tapping the paste button pasted nothing")
    }

    /// The + opens his photos and any file, side by side as two tiles of one height; File opens the system's
    /// file picker.
    func testPlusOffersPhotosAndAFileSideBySide() {
        launch()
        let plus = app.buttons["Attach"]
        XCTAssert(plus.waitForExistence(timeout: 10), "no + button")
        plus.tap()
        let photos = app.buttons["Photo or video"], file = app.buttons["File"]
        XCTAssert(file.waitForExistence(timeout: 5), "the + panel has no File")
        XCTAssert(photos.exists, "the + panel has no Photo or video")
        XCTAssertEqual(photos.frame.midY, file.frame.midY, accuracy: 1, "the two are not in one row: \(photos.frame) \(file.frame)")
        XCTAssertEqual(photos.frame.height, file.frame.height, accuracy: 1)
        XCTAssertEqual(photos.frame.width, file.frame.width, accuracy: 2, "the two are not half the panel each")
        XCTAssertLessThan(photos.frame.maxX, file.frame.minX, "Photo or video is not left of File")
        file.tap()
        // the system's document picker, which runs apart from the app: its Cancel button is in the app's tree
        XCTAssert(app.buttons["Cancel"].waitForExistence(timeout: 10), "File did not open the file picker")
    }

    /// The demo's Settings list has no Accounts row (it is for a paired computer): the page is opened as that row
    /// would open it, by its development switch.
    func testAccountsOffersTheCommandToAdd() throws {
        launch(["-airband.devAccounts", "1"])
        XCTAssert(app.navigationBars["Accounts"].waitForExistence(timeout: 10), "the Accounts page did not open")
        XCTAssert(app.buttons["Copy airband accounts add"].waitForExistence(timeout: 15), "the Accounts page has no row to copy `airband accounts add`")
    }
}

/// What he says with a picture: one upright picture (a screenshot) stands to the left of his words, costing no
/// height; one on its side, or several, sit over them. In 1.3 (122) an upright one sat over his words, because
/// the phone cut the picture it shows to a square and his line took its shape from that.
final class PictureUITests: DemoTestCase {
    /// His line sent to the demo's first agent, with pictures of this shape (`-airband.devPicture`): the frames
    /// of the picture and of his words' bubble, once both are on the screen.
    private func sent(_ shape: String) -> (picture: CGRect, words: CGRect) {
        launch(["-airband.devPicture", shape, "-airband.devLook", "demo-shop-1"])
        XCTAssert(app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "All teams")).firstMatch.waitForExistence(timeout: 20), "the agent's chat did not open")
        app.buttons["Type"].tap()
        let field = app.textFields.firstMatch
        let box = field.waitForExistence(timeout: 5) ? field : app.textViews.firstMatch
        XCTAssert(box.waitForExistence(timeout: 5), "Type did not open the text box")
        box.typeText("This screen, the button at the top")
        app.buttons["Send"].tap()
        let picture = app.descendants(matching: .any).matching(identifier: "picture").firstMatch
        let words = app.descendants(matching: .any).matching(identifier: "words").firstMatch
        XCTAssert(picture.waitForExistence(timeout: 10), "his line shows no picture")
        XCTAssert(words.waitForExistence(timeout: 5), "his line shows no words")
        app.buttons["Back to talking"].tap()
        XCTAssert(app.keyboards.firstMatch.waitForNonExistence(timeout: 5), "the keyboard stayed up")
        // settled where it ends up, the line risen from the box
        XCTAssert(until(5) { self.steadyFrame(words) }, "his words kept moving")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "picture \(shape)"
        shot.lifetime = .keepAlways
        add(shot)
        return (picture.frame, words.frame)
    }

    private func steadyFrame(_ e: XCUIElement) -> Bool {
        let before = e.frame
        Thread.sleep(forTimeInterval: 0.3)
        return e.frame == before
    }

    func testUprightPictureStandsLeftOfHisWords() {
        let (picture, words) = sent("upright")
        XCTAssertLessThanOrEqual(picture.maxX, words.minX + 1, "the picture \(picture) is not left of his words \(words)")
        XCTAssert(picture.minY < words.maxY && words.minY < picture.maxY, "the picture \(picture) is not beside his words \(words), level with them")
        XCTAssertGreaterThan(picture.height, picture.width, "the upright picture shows as \(picture), not upright")
        // the two together at the screen's right edge, as his lines are
        let window = app.windows.firstMatch.frame
        XCTAssertGreaterThan(words.maxX, window.maxX - 30, "his words \(words) are not at the right edge of \(window)")
    }

    func testWidePictureSitsOverHisWords() {
        let (picture, words) = sent("wide")
        XCTAssertLessThanOrEqual(picture.maxY, words.minY + 1, "the picture \(picture) is not over his words \(words)")
    }

    func testTwoPicturesSitOverHisWords() {
        let (picture, words) = sent("two")
        XCTAssertLessThanOrEqual(picture.maxY, words.minY + 1, "the pictures \(picture) are not over his words \(words)")
    }

    /// Four pictures sent at once: the second opened full screen, a swipe left shows the third and a swipe right
    /// the second again; up or down still closes it. In 1.3 (141) a swipe sideways did nothing.
    func testSwipeBetweenAMessagesPictures() {
        _ = sent("four")
        // the row of the line just sent, the lowest on the screen, and its second picture from the left
        let all = app.buttons.matching(NSPredicate(format: "label == 'Picture. Opens full screen.'"))
        XCTAssert(all.firstMatch.waitForExistence(timeout: 5), "the line shows no pictures")
        let frames = all.allElementsBoundByIndex.map(\.frame)
        let lowest = frames.map(\.minY).max() ?? 0
        let row = frames.filter { abs($0.minY - lowest) < 2 }.sorted { $0.minX < $1.minX }
        XCTAssertGreaterThanOrEqual(row.count, 2, "the line shows \(row.count) pictures, not several")
        let second = app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: row[1].midX, dy: row[1].midY))
        let viewer = app.descendants(matching: .any).matching(identifier: "viewer").firstMatch
        for _ in 0..<10 where !viewer.exists {
            second.tap()
            _ = viewer.waitForExistence(timeout: 2)
        }
        XCTAssert(viewer.exists, "tapping the second picture did not open it full screen")
        XCTAssert(until(5) { viewer.value as? String == "2 of 4" }, "the viewer opened on \(viewer.value ?? "nothing"), not the second of four")
        app.swipeLeft()
        XCTAssert(until(5) { viewer.value as? String == "3 of 4" }, "a swipe left shows \(viewer.value ?? "nothing"), not the third")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "picture third of four"
        shot.lifetime = .keepAlways
        add(shot)
        app.swipeRight()
        XCTAssert(until(5) { viewer.value as? String == "2 of 4" }, "a swipe right shows \(viewer.value ?? "nothing"), not the second again")
        app.swipeDown(velocity: .fast)
        XCTAssert(viewer.waitForNonExistence(timeout: 5), "a swipe down did not close the viewer")
    }
}

/// A picture in the tray opens full screen, and he draws on it: the pen on, a line drawn, Done, and the tray
/// still has the one picture, now with his line. The X closes it, and so does a swipe down.
final class PenUITests: DemoTestCase {
    private var thumb: XCUIElement { app.descendants(matching: .any).matching(identifier: "tray picture").firstMatch }
    private var markup: XCUIElement { app.descendants(matching: .any).matching(identifier: "markup").firstMatch }

    /// The tray's picture tapped until it opens: it opens once the phone has made it ready.
    private func open() {
        XCTAssert(thumb.waitForExistence(timeout: 20), "the tray has no picture")
        for _ in 0..<10 where !markup.exists {
            thumb.tap()
            _ = markup.waitForExistence(timeout: 2)
        }
        XCTAssert(markup.exists, "tapping the tray's picture did not open it full screen")
    }

    func testDrawOnATrayPictureKeepsOnePicture() {
        launch(["-airband.devTray", "YES"])
        open()
        XCTAssertFalse(app.buttons["Color"].exists, "the colour button shows with the pen off")
        app.buttons["Draw"].tap()
        let colour = app.buttons["Color"]
        XCTAssert(colour.waitForExistence(timeout: 3), "the pen on shows no colour button")
        XCTAssertEqual(colour.value as? String, "Pink", "the pen does not start pink")
        XCTAssert(app.buttons["Undo"].exists, "the pen on shows no Undo")
        markup.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.45))
            .press(forDuration: 0.1, thenDragTo: markup.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.55)))
        let done = app.buttons["Done"]
        XCTAssert(done.waitForExistence(timeout: 3), "a line drawn shows no Done")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "picture pen"
        shot.lifetime = .keepAlways
        add(shot)
        done.tap()
        XCTAssert(markup.waitForNonExistence(timeout: 5), "Done did not close the picture")
        let pictures = app.descendants(matching: .any).matching(identifier: "tray picture")
        XCTAssert(steady(3) { pictures.count == 1 }, "the tray has \(pictures.count) pictures, not one, after drawing")

        // the X closes it
        open()
        app.buttons["Close"].tap()
        XCTAssert(markup.waitForNonExistence(timeout: 5), "the X did not close the picture")

        // and a swipe down does, the pen off
        open()
        markup.swipeDown(velocity: .fast)
        XCTAssert(markup.waitForNonExistence(timeout: 5), "a swipe down did not close the picture")
        XCTAssertEqual(pictures.count, 1, "the tray lost its picture")
    }
}

/// A picture an agent sent, opened full screen from its line: its buttons sit in bars above and below it, never
/// over it (a screenshot has buttons of its own in the same places); the pen draws on it at once, and Done puts it
/// in the tray as a photo he picked would be; the keyboard under it opens the box with the picture attached.
final class AgentPictureUITests: DemoTestCase {
    private var viewer: XCUIElement { app.descendants(matching: .any).matching(identifier: "viewer").firstMatch }
    private var markup: XCUIElement { app.descendants(matching: .any).matching(identifier: "markup").firstMatch }
    private var trayPictures: XCUIElementQuery { app.descendants(matching: .any).matching(identifier: "tray picture") }

    /// The demo's shop agent's chat, its newest line with a screenshot it sent, opened full screen.
    private func open() {
        launch(["-airband.devAgentPicture", "demo-shop-1", "-airband.devLook", "demo-shop-1"])
        XCTAssert(app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "All teams")).firstMatch.waitForExistence(timeout: 20), "the agent's chat did not open")
        let picture = app.buttons.matching(NSPredicate(format: "label == 'Picture. Opens full screen.'")).firstMatch
        XCTAssert(picture.waitForExistence(timeout: 10), "the agent's line shows no picture")
        for _ in 0..<10 where !viewer.exists {
            picture.tap()
            _ = viewer.waitForExistence(timeout: 2)
        }
        XCTAssert(viewer.exists, "tapping the agent's picture did not open it full screen")
    }

    private func shot(_ name: String) {
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }

    private func clear(_ button: XCUIElement, of picture: XCUIElement, _ what: String) {
        XCTAssert(button.waitForExistence(timeout: 5), "\(what) is not there")
        XCTAssert(button.isHittable, "\(what) cannot be tapped")
        XCTAssertFalse(button.frame.intersects(picture.frame), "\(what) \(button.frame) is over the picture \(picture.frame)")
    }

    func testTheViewersButtonsAreInBarsAndNotOverThePicture() {
        open()
        shot("viewer agent picture")
        clear(app.buttons["Close"], of: viewer, "Close")
        clear(app.buttons["Draw"], of: viewer, "the pen")
        clear(app.buttons["viewer-save"], of: viewer, "Save")
        clear(app.buttons["viewer-mic"], of: viewer, "the microphone")
        clear(app.buttons["viewer-type"], of: viewer, "the keyboard")
        // the keyboard is to the right of the microphone, on its row
        let (mic, type) = (app.buttons["viewer-mic"].frame, app.buttons["viewer-type"].frame)
        XCTAssertGreaterThan(type.minX, mic.maxX, "the keyboard \(type) is not right of the microphone \(mic)")
        XCTAssert(type.midY > mic.minY && type.midY < mic.maxY, "the keyboard \(type) is not beside the microphone \(mic)")
        // and with the pen on, its tools too
        app.buttons["Draw"].tap()
        XCTAssert(markup.waitForExistence(timeout: 5), "the pen did not open the picture to draw on")
        clear(app.buttons["Close"], of: markup, "Close, with the pen on")
        clear(app.buttons["Undo"], of: markup, "Undo")
        clear(app.buttons["Color"], of: markup, "the color")
        clear(app.buttons["viewer-type"], of: markup, "the keyboard, with the pen on")
    }

    func testThePenOnAnAgentsPictureAttachesItDrawnOn() {
        open()
        app.buttons["Draw"].tap()
        XCTAssert(markup.waitForExistence(timeout: 5), "the pen did not open the picture to draw on")
        // the pen is on at once: a drag draws
        markup.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.45))
            .press(forDuration: 0.1, thenDragTo: markup.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.55)))
        let done = app.buttons["Done"]
        XCTAssert(done.waitForExistence(timeout: 3), "a line drawn shows no Done")
        clear(done, of: markup, "Done")
        shot("viewer agent picture pen")
        done.tap()
        XCTAssert(markup.waitForNonExistence(timeout: 5), "Done did not close the picture")
        XCTAssert(trayPictures.firstMatch.waitForExistence(timeout: 10), "the drawn picture is not in the tray")
        XCTAssert(steady(2) { self.trayPictures.count == 1 }, "the tray has \(trayPictures.count) pictures, not one")
        shot("viewer agent picture in the tray")
    }

    func testTheKeyboardUnderAPictureOpensTheBoxWithItAttached() {
        open()
        app.buttons["viewer-type"].tap()
        XCTAssert(viewer.waitForNonExistence(timeout: 5), "the keyboard did not close the viewer")
        let field = app.textFields.firstMatch
        let box = field.waitForExistence(timeout: 5) ? field : app.textViews.firstMatch
        XCTAssert(box.waitForExistence(timeout: 5), "the keyboard did not open the text box")
        XCTAssert(trayPictures.firstMatch.waitForExistence(timeout: 10), "the picture is not attached")
        XCTAssertEqual(trayPictures.count, 1, "the tray has \(trayPictures.count) pictures, not one")
        XCTAssert(app.descendants(matching: .any)["send-to"].waitForExistence(timeout: 5), "the box does not say who it goes to")
        shot("viewer agent picture typed")
    }
}

/// The live panel (who is at work, slid up from the working line) and the keyboard take turns: never both on
/// screen, so the keyboard never covers the bottom of the panel.
final class LivePanelUITests: DemoTestCase {
    private var box: XCUIElement {
        let field = app.textFields.firstMatch
        return field.exists ? field : app.textViews.firstMatch
    }
    private var keyboard: XCUIElement { app.keyboards.firstMatch }
    private var panel: XCUIElement { app.descendants(matching: .any).matching(identifier: "live-panel").firstMatch }
    /// The line of who is at work, under the chat: the demo's site two is at work from the start.
    private var working: XCUIElement { app.descendants(matching: .any).matching(identifier: "working").firstMatch }

    /// The box open with a few words in it and the keyboard up; then the working line tapped.
    private func typeThenOpenThePanel() {
        // the chat come to rest at its end first, with the working line on screen
        XCTAssert(working.waitForExistence(timeout: 10) && until(15) { self.working.isHittable }, "the working line is not on screen before typing")
        app.buttons["Type"].tap()
        XCTAssert(box.waitForExistence(timeout: 5), "Type did not open the text box")
        if !keyboard.exists { box.tap() }
        XCTAssert(keyboard.waitForExistence(timeout: 5), "no keyboard came up")
        box.typeText("Half a thought")
        let shown = working.waitForExistence(timeout: 10) && working.isHittable
        if !shown {
            let seen = XCTAttachment(screenshot: app.screenshot())
            seen.name = "no working line"
            seen.lifetime = .keepAlways
            add(seen)
        }
        XCTAssert(shown, "the working line is not on screen over the keyboard")
        working.tap()
        // The demo can bring the keyboard back after three seconds. Observe both states together.
        XCTAssert(until(5) { self.panel.exists && !self.keyboard.exists }, "the live panel did not open with the keyboard down")
    }

    /// The panel opened while he types: the keyboard goes down and all of the panel shows, his words still in the box.
    func testOpeningThePanelPutsTheKeyboardDown() {
        launch()
        typeThenOpenThePanel()
        let screen = app.windows.firstMatch.frame
        XCTAssert(until(3) { self.panel.frame.maxY >= screen.maxY - 1 && self.panel.frame.minY > screen.minY }, "the panel (\(panel.frame)) is not all on screen (\(screen))")
        XCTAssert(steady(1.5) { !self.keyboard.exists && self.panel.exists }, "the keyboard came back, or the panel went")
        // closed by a tap on the chat behind it: the box is still open with his words, and a tap brings the keyboard
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.2)).tap()
        XCTAssert(panel.waitForNonExistence(timeout: 5), "a tap beside the panel did not close it")
        XCTAssert((box.value as? String ?? "").contains("Half a thought"), "what he typed is gone from the box")
        box.tap()
        XCTAssert(keyboard.waitForExistence(timeout: 5), "a tap on the box did not bring the keyboard up")
        XCTAssertFalse(panel.exists, "the panel is up with the keyboard")
    }

    /// The keyboard brought up while the panel is open (as a reply picked elsewhere does): the panel closes.
    func testTheKeyboardComingUpClosesThePanel() {
        launch(["-airband.devTypeOverLive", "YES"])
        typeThenOpenThePanel()
        XCTAssert(keyboard.waitForExistence(timeout: 8), "the keyboard did not come up")
        XCTAssert(panel.waitForNonExistence(timeout: 5), "the panel stayed open under the keyboard")
        XCTAssert((box.value as? String ?? "").contains("Half a thought"), "what he typed is gone from the box")
    }
}

/// The answers under a question: whatever buttons it has, his own words, aloud or typed, are always there. A
/// question only its agent's own session takes (`answer_apart`) once showed YOLO alone, with no way to answer
/// in his own words.
final class AnswerCardUITests: DemoTestCase {
    /// The question's answer row: the microphone and the keyboard.
    private func ownWords(_ why: String) {
        XCTAssert(app.buttons["Answer by voice"].firstMatch.waitForExistence(timeout: 10), "\(why): no Answer by voice")
        XCTAssert(app.buttons["Type an answer"].firstMatch.exists, "\(why): no Type an answer")
    }

    func testAQuestionOffersItsAnswersAndHisOwnWords() {
        launch(["-airband.devLook", "demo-shop-2"])
        XCTAssert(app.buttons["Merge them"].firstMatch.waitForExistence(timeout: 10), "the question's answers are not there")
        ownWords("a question")
    }

    func testAQuestionAnsweredOnlyInItsOwnSessionStillTakesHisOwnWords() {
        launch(["-airband.devAnswerApart", "YES", "-airband.devLook", "demo-shop-2"])
        let why = app.staticTexts["Answer this on your computer, or take it over and answer here."].firstMatch
        XCTAssert(why.waitForExistence(timeout: 10), "the line that says why an answer from here would not count is not there")
        // its answers, each of which takes the agent over first, then his own words under them
        XCTAssert(app.buttons["Merge them"].firstMatch.exists, "the answers that take it over are not there")
        ownWords("a question answered only in its own session")
        XCTAssertGreaterThan(app.buttons["Type an answer"].firstMatch.frame.minY, app.buttons["Merge them"].firstMatch.frame.minY, "his own words are not under the answers")
        // handing it back is a small square at the end of that row, beside the keyboard: never a row of its own
        let back = app.buttons["Your call"].firstMatch, keys = app.buttons["Type an answer"].firstMatch
        XCTAssert(back.exists, "there is no way to hand it back")
        XCTAssertEqual(back.frame.midY, keys.frame.midY, accuracy: 4, "the hand-back is not on the row with Respond and the keyboard")
        XCTAssertGreaterThan(back.frame.minX, keys.frame.minX, "the hand-back is not after the keyboard")
        XCTAssertLessThan(back.frame.width, 60, "the hand-back is wide, not a small square")
        // typing an answer opens the text box for this question, with no take-over asked
        app.buttons["Type an answer"].firstMatch.tap()
        XCTAssert(app.keyboards.firstMatch.waitForExistence(timeout: 5), "Type an answer did not bring up the keyboard")
        XCTAssertFalse(app.alerts.firstMatch.exists, "typing an answer asked to take the agent over")
    }

    /// A question once answered is a line like any other: no answers under it, and a tap on it picks its agent
    /// (the bubble over the buttons), as a tap on a report does, and opens nothing.
    /// A line shown as written while its summary is still being made is picked by a tap like any other, and stays
    /// picked when the summary takes its place.
    func testALineAwaitingItsSummaryIsPickedAndStaysPicked() {
        launch(["-airband.devUnjudged", "YES"])
        let line = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "What I changed")).firstMatch
        XCTAssert(line.waitForExistence(timeout: 15), "the line as written is not in the chat")
        line.tap()
        let bubble = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", "tap to deselect")).firstMatch
        XCTAssert(bubble.waitForExistence(timeout: 3), "a tap on a line awaiting its summary did not pick its agent")
        // its summary comes: the same line, still picked
        let summary = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "I'm shrinking its photos next")).firstMatch
        XCTAssert(summary.waitForExistence(timeout: 30), "the summary did not take the line's place")
        XCTAssert(bubble.exists, "the pick went when the summary took the line's place")
    }

    func testAnAnsweredQuestionIsPickedLikeAnyLine() {
        launch(["-airband.devLook", "demo-shop-2"])
        let merge = app.buttons["Merge them"].firstMatch
        XCTAssert(merge.waitForExistence(timeout: 10), "the question's answers are not there")
        merge.tap()
        XCTAssert(merge.waitForNonExistence(timeout: 10), "the answers stayed once it was answered")
        let deselect = NSPredicate(format: "label CONTAINS %@", "tap to deselect")
        let bubble = app.descendants(matching: .any).matching(deselect).firstMatch
        // what he answered picked nothing: let any pick go first, so the bubble seen below is the tap's
        if bubble.waitForExistence(timeout: 2) { bubble.tap() }
        XCTAssert(bubble.waitForNonExistence(timeout: 5), "the pick did not go")
        let question = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Two customer accounts")).firstMatch
        XCTAssert(question.waitForExistence(timeout: 5), "the answered question is not in the chat")
        question.tap()
        XCTAssert(bubble.waitForExistence(timeout: 5), "a tap on the answered question did not pick its agent")
        XCTAssertFalse(merge.exists, "a tap on the answered question brought its answers back")
        XCTAssertFalse(app.buttons["Close"].exists, "a tap on the answered question opened what was behind it")
    }

    /// A request for leave once answered is a line like any other, and its command still reads as code: the marks
    /// around it are drawn, never shown as backticks.
    func testAnAnsweredRequestShowsItsCommandAsCode() {
        launch(["-airband.devLook", "demo-site-1", "-airband.devLongCommand", "YES"])
        let allow = app.buttons["Allow"].firstMatch
        XCTAssert(allow.waitForExistence(timeout: 10), "the request's Allow is not there")
        allow.tap()
        XCTAssert(allow.waitForNonExistence(timeout: 10), "Allow stayed once it was answered")
        let line = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "rm -r build/old-photos")).firstMatch
        XCTAssert(line.waitForExistence(timeout: 5), "the answered request is not in the chat")
        XCTAssertFalse(line.label.contains("`"), "the answered request shows its backticks: \(line.label)")
        // its command runs to four lines: answered, it shows its first three, and the button beside it the rest
        XCTAssert(until(5) { line.frame.height < 110 }, "the answered request did not fold: it is \(line.frame.height) points tall")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "answered request"
        shot.lifetime = .keepAlways
        add(shot)
    }

    /// A request to call a tool is drawn as the call itself, each kind its own way, never its input as JSON; open
    /// and answered. Screenshots for a look, one per kind.
    func testARequestToCallAToolIsDrawnAsTheCall() {
        for kind in ["agent", "files", "start", "tool"] {
            launch(["-airband.devLook", "demo-site-1", "-airband.devCall", kind])
            let allow = app.buttons["Allow"].firstMatch
            XCTAssert(allow.waitForExistence(timeout: 10), "\(kind): the request's Allow is not there")
            XCTAssertFalse(app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "{\"")).firstMatch.exists, "\(kind): the call is shown as JSON")
            shoot("call \(kind) open")
            allow.tap()
            XCTAssert(allow.waitForNonExistence(timeout: 10), "\(kind): Allow stayed once it was answered")
            shoot("call \(kind) answered")
            app.terminate()
        }
    }

    private func shoot(_ name: String) {
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }
}

/// The + on a team opens one New agent card, filled in as the team has it: its computer, and its folder. Each
/// row slides to its choices and back, and nothing starts until Start.
/// What waits on him and is scrolled away: a bubble under the teams says how many, and a tap brings the nearest
/// into view.
final class NeedsYouBubbleUITests: DemoTestCase {
    /// The chat may already stand scrolled back (`devBehind`) when the test looks, and a line that is off the
    /// screen is not there to be found: back to the latest first, where the demo's request for leave is.
    private func atTheLatest() {
        let latest = app.buttons["Go to the latest message"]
        if !app.buttons["Allow"].firstMatch.waitForExistence(timeout: 8), latest.waitForExistence(timeout: 8) { latest.tap() }
    }

    /// The bubble's cross lets every question go at once, after he says so; a request for leave still waits.
    func testTheBubbleLetsEveryQuestionGoAtOnce() throws {
        launch(["-airband.devBehind", "1", "-airband.devLongChat", "YES"])
        atTheLatest()
        XCTAssert(app.buttons["Allow"].firstMatch.waitForExistence(timeout: 20), "the demo has no request for leave")
        let bubble = app.buttons["needs-you-bubble"]
        let window = app.windows.firstMatch
        for _ in 0..<12 where !bubble.exists {
            window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3)).press(forDuration: 0.05, thenDragTo: window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.85)))
        }
        XCTAssert(bubble.waitForExistence(timeout: 8), "no bubble with what waits on him scrolled away")
        // how many the bubble says wait on him, scrolled away
        func waiting() -> Int { bubble.exists ? Int(bubble.label.split(separator: " ").first ?? "") ?? 0 : 0 }
        let before = waiting()
        XCTAssert(before >= 2, "the demo's question and its request for leave are not both waiting: \(bubble.label)")
        app.buttons["needs-you-ignore-all"].tap()
        let all = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Ignore all ")).firstMatch
        XCTAssert(all.waitForExistence(timeout: 5), "he was not asked first")
        all.tap()
        // the question no longer waits; the request for leave does, with its answers
        XCTAssert(until(40) { waiting() == before - 1 }, "the bubble says \(waiting()) wait, after \(before)")
        // a line off the screen is not there to be found: back at the end of the chat, where the request is
        let latest = app.buttons["Go to the latest message"]
        if latest.waitForExistence(timeout: 3) { latest.tap() }
        XCTAssert(app.buttons["Allow"].firstMatch.waitForExistence(timeout: 5), "the request for leave was let go with them")
    }

    func testABubbleTakesHimBackToWhatWaitsOnHim() throws {
        // the demo's chat with its newest lines below the screen, a few seconds after it opens (`devBehind`)
        launch(["-airband.devBehind", "1", "-airband.devLongChat", "YES"])
        atTheLatest()
        let allow = app.buttons["Allow"].firstMatch
        XCTAssert(allow.waitForExistence(timeout: 20), "the demo has no request for leave")
        let bubble = app.buttons["needs-you-bubble"]
        // scrolled back, far from it
        let window = app.windows.firstMatch
        for _ in 0..<12 where !bubble.exists {
            window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3)).press(forDuration: 0.05, thenDragTo: window.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.85)))
        }
        guard bubble.waitForExistence(timeout: 8) else {
            let seen = XCTAttachment(screenshot: app.screenshot())
            seen.name = "no bubble"
            seen.lifetime = .keepAlways
            add(seen)
            XCTFail("no bubble with what waits on him scrolled away"); return }
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "needs you bubble"
        shot.lifetime = .keepAlways
        add(shot)
        XCTAssert(bubble.label.contains("need"), "the bubble says: \(bubble.label)")
        // each tap brings one into view, and the count goes down, till none is away and the bubble goes
        var label = bubble.label
        for _ in 0..<4 where bubble.exists {
            bubble.tap()
            XCTAssert(until(5) { !bubble.exists || bubble.label != label }, "a tap on the bubble brought nothing into view (it still says \(label))")
            if bubble.exists { label = bubble.label }
        }
        XCTAssert(until(5) { !bubble.exists }, "the bubble stayed once everything that waits on him had been shown")
        XCTAssert(allow.isHittable, "the request for leave is not in view at the end")
    }
}

/// Files between agents, and the way to his accounts from a usage limit: as the core words them.
final class PeerFilesUITests: DemoTestCase {
    func testFilesBetweenAgentsAndASecretSendAreDrawn() {
        launch(["-airband.devPeerFiles", "YES"])
        // each by what it says: a chat row's own identifier stands for everything in it
        let any = { (words: String) in self.app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch }
        XCTAssert(any("sent header-sizes.csv and header.png to").waitForExistence(timeout: 15), "no line of files between agents")
        XCTAssert(any("header-sizes.csv, ").exists, "a file that went is not shown by name and size")
        XCTAssert(any("2 files, secret").exists, "a secret transfer does not say how many, and secret")
        XCTAssert(any("Secret").exists, "a secret transfer is not marked")
        XCTAssert(any("Send 2 secret files?").waitForExistence(timeout: 5), "the request to send secret files has no card")
        XCTAssert(any("stripe-keys.json, ").exists, "the card does not name its files")
        XCTAssert(any("the deploy there needs the Stripe keys").exists, "the card does not say why")
        // the card says it all: not its line's words above it again, nor a note under it
        XCTAssertFalse(any("Wants to send").exists, "the line repeats the card above it")
        XCTAssertFalse(any("Allow sends").exists, "the card still has its note")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "peer files"
        shot.lifetime = .keepAlways
        add(shot)
    }

    func testAUsageLimitOffersHisAccounts() {
        launch(["-airband.devUsageLimit", "YES", "-airband.devAccounts", "2"])
        // the accounts page devAccounts opens at launch: closed first
        if app.navigationBars["Accounts"].waitForExistence(timeout: 5) {
            app.navigationBars.buttons.firstMatch.tap()
            app.navigationBars["Settings"].buttons["Done"].firstMatch.tap()
        }
        let link = app.buttons["Switch account"].firstMatch
        XCTAssert(link.waitForExistence(timeout: 10), "a usage limit offers no way to his accounts")
        link.tap()
        XCTAssert(app.navigationBars["Accounts"].waitForExistence(timeout: 5) || app.navigationBars["Mac mini"].waitForExistence(timeout: 1), "Switch account did not open his accounts")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "switch account"
        shot.lifetime = .keepAlways
        add(shot)
    }
}

/// "/" in everyone's chat: each command once per team, with a pile of the agents that have it and the team's name.
/// One several agents have asks which runs it; one only one agent has goes to it at once.
final class CommandPileUITests: DemoTestCase {
    func testASharedCommandIsOfferedOnceAndAsksWhichAgentRunsIt() {
        launch()
        app.buttons["Type"].tap()
        let box = app.textFields.firstMatch.exists ? app.textFields.firstMatch : app.textViews.firstMatch
        XCTAssert(box.waitForExistence(timeout: 5), "Type did not open the text box")
        box.typeText("/")
        let rows = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "/design,"))
        XCTAssert(rows.firstMatch.waitForExistence(timeout: 40), "no /design among the commands")
        // the demo's four agents all have it, two in each team: once for each team
        XCTAssertEqual(rows.count, 2, "/design is not offered once for each team (each of its agents, or once for all)")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "command pile"
        shot.lifetime = .keepAlways
        add(shot)
        rows.firstMatch.tap()
        let which = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "Which agent runs")).firstMatch
        XCTAssert(which.waitForExistence(timeout: 5), "picking a command several agents have did not ask which runs it")
        let agent = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Run it on ")).firstMatch
        XCTAssert(agent.exists, "there is no agent to pick")
        agent.tap()
        XCTAssert(until(5) { (box.value as? String ?? "").hasPrefix("/design") }, "picking its agent did not put the command in the box (it holds \(box.value ?? ""))")
    }
}

/// Settings, New agents: each coding tool's defaults for a new agent, every setting a menu of its choices.
final class NewAgentDefaultsUITests: DemoTestCase {
    func testNewAgentsListsEachToolsSettings() {
        launch()
        app.buttons["airband"].tap()
        let settings = app.buttons["Settings"]
        XCTAssert(settings.waitForExistence(timeout: 10), "tapping the airband logo did not open the menu")
        settings.tap()
        let row = app.buttons["settings-new-agents"]
        XCTAssert(row.waitForExistence(timeout: 10), "Settings has no New chats row")
        row.tap()
        XCTAssert(app.navigationBars["New chats"].waitForExistence(timeout: 5), "New chats did not open")
        let setting = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'default '")).firstMatch
        XCTAssert(setting.waitForExistence(timeout: 15), "no tool's settings on New chats")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "new agents"
        shot.lifetime = .keepAlways
        add(shot)
    }
}

final class NewAgentCardUITests: DemoTestCase {
    private var card: XCUIElement { app.navigationBars["New chat"] }
    private var start: XCUIElement { app.buttons["new-agent-start"] }
    /// The agent whose chat was showing when the card opened, as its menu is labeled.
    private var shown = ""
    /// What the demo's computer answers to a start it cannot do (`demo/script.json`, `cannot`).
    private var refused: XCUIElement { app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'once you pair your computer'")).firstMatch }

    /// On the chat of one of the demo shop's agents: its team's + tapped. Answers with the team's name.
    @discardableResult private func openFromTeam() -> String {
        launch(["-airband.devLook", "demo-shop-1"])
        let plus = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'New chat in '")).firstMatch
        XCTAssert(plus.waitForExistence(timeout: 20), "the team has no + for a new agent")
        let team = String(plus.label.dropFirst("New chat in ".count))
        let menu = app.buttons["agent menu"]
        shown = menu.waitForExistence(timeout: 5) ? menu.label : ""
        plus.tap()
        XCTAssert(card.waitForExistence(timeout: 10), "the + did not open the New chat card")
        return team
    }

    private func shot(_ name: String) {
        if let shots = ProcessInfo.processInfo.environment["AIRBAND_UI_SHOTS"] {
            try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: shots + "/\(name).png"))
        }
    }

    func testTheTeamsPlusOpensTheCardFilledIn() {
        let team = openFromTeam()
        // the computer is a tile on the card, the team's one picked
        let computers = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'new-agent-computer-'"))
        XCTAssert(computers.firstMatch.waitForExistence(timeout: 10), "the card has no computer tiles")
        let picked = computers.matching(NSPredicate(format: "isSelected == true")).firstMatch
        XCTAssert(until(10) { picked.exists && picked.label.contains("Demo computer") }, "the computer picked is not the team's: \(picked.exists ? picked.label : "none")")
        let folder = app.buttons["new-agent-folder"]
        XCTAssert(until(10) { folder.value as? String == team }, "the folder is not the team's: \(String(describing: folder.value))")
        XCTAssert(start.isEnabled, "Start is off with everything filled in")
        shot("new-agent-card")
    }

    func testTheFolderSlidesAndComesBack() {
        let team = openFromTeam()
        app.buttons["new-agent-folder"].tap()
        XCTAssert(app.navigationBars["Folder"].waitForExistence(timeout: 5), "the folder row did not slide to the folders")
        app.buttons["Choose another folder"].tap()
        XCTAssert(app.navigationBars["Choose a folder"].waitForExistence(timeout: 5), "no way to walk to another folder")
        shot("new-agent-folder-walk")
        app.navigationBars["Choose a folder"].buttons.firstMatch.tap()
        XCTAssert(app.navigationBars["Folder"].waitForExistence(timeout: 5), "back did not return to the folders")
        shot("new-agent-folder")
        // the team's folder on the card's list, not the team's chip in the chat behind the card
        app.collectionViews.buttons[team].tap()
        XCTAssert(card.waitForExistence(timeout: 5), "choosing a folder did not return to the card")
        XCTAssertEqual(app.buttons["new-agent-folder"].value as? String, team, "the chosen folder is not on the card")
    }

    func testStartStartsTheAgentAndOpensItsChat() {
        openFromTeam()
        let menu = app.buttons["agent menu"]
        XCTAssert(until(10) { self.start.isEnabled }, "Start is off")
        start.tap()
        // the start went to the computer: the card waits for the new agent, and Start says so
        XCTAssert(until(10) { !self.card.exists || (self.start.exists && self.start.label == "Starting\u{2026}") }, "Start did nothing")
        // the new agent's chat, once it shows up (the demo starts "demo shop 3"), with the card closed
        XCTAssert(until(15) { !self.card.exists }, "the card did not close")
        XCTAssert(until(10) { menu.exists && menu.label != self.shown }, "the new agent's chat is not showing")
    }

    func testCancelStartsNothing() {
        openFromTeam()
        app.navigationBars["New chat"].buttons["Cancel"].tap()
        XCTAssert(until(5) { !self.card.exists }, "Cancel did not close the card")
        XCTAssert(steady(5) { !self.refused.exists }, "Cancel started an agent")
    }
}

/// A swipe from the left edge always settles: the chat all the way back to everyone's or back in its place, the
/// list of agents fully open or closed. A swipe iOS cancels rather than ends (the chat starting to scroll under the
/// finger as it moves up or down, the keyboard going down with it) once left the chat pulled part way to the right,
/// everyone's showing dimmed beside it, and nothing on screen answering.
final class EdgeSwipeUITests: DemoTestCase {
    /// The way back to all the teams, at the top left of a team's or agent's chat.
    private var edgeBack: XCUIElement { app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "All teams")).firstMatch }
    private var box: XCUIElement {
        let field = app.textFields.firstMatch
        return field.exists ? field : app.textViews.firstMatch
    }
    private var messages: XCUIElementQuery { app.descendants(matching: .any).matching(identifier: "message") }
    /// How far right the chat's messages start: near the left edge, unless the chat is pulled across.
    private var chatLeft: CGFloat { messages.allElementsBoundByIndex.map(\.frame.minX).filter { $0 > -1 }.min() ?? 0 }

    /// Settled: on everyone's chat, or on the agent's with the half button back and the chat in its place.
    private func settled() -> Bool {
        everyone.exists || (edgeBack.exists && chatLeft < 40)
    }

    /// From the left edge, `across` of the screen to the right and `down` of it, at the pace of a slow thumb.
    private func swipe(across: CGFloat, down: CGFloat, hold: TimeInterval = 0) {
        let window = app.windows.firstMatch
        let start = window.coordinate(withNormalizedOffset: CGVector(dx: 0, dy: 0.3)).withOffset(CGVector(dx: 4, dy: 0))
        start.press(forDuration: 0.05, thenDragTo: start.withOffset(CGVector(dx: window.frame.width * across, dy: window.frame.height * down)), withVelocity: .slow, thenHoldForDuration: hold)
    }

    func testOpeningDrawerOverAnAgentRequiresASeparateTapToSelectIt() throws {
        launch()
        let window = app.windows.firstMatch
        let origin = window.coordinate(withNormalizedOffset: .zero)
        let drawer = app.buttons["open-agents-page"]
        let agents = app.buttons.matching(NSPredicate(format: "label MATCHES %@", "demo (shop|site) [0-9],.*"))
        // Measure the real list rows before closing it so the swipe ends on a selectable agent.
        app.buttons["Agents"].tap()
        XCTAssertTrue(drawer.waitForExistence(timeout: 10))
        let screen = window.frame
        let rows = agents.allElementsBoundByIndex.map { ($0.label, $0.frame) }
            .filter { !$0.1.isEmpty && screen.contains($0.1) }
        window.coordinate(withNormalizedOffset: CGVector(dx: 0.96, dy: 0.5)).tap()
        XCTAssertTrue(drawer.waitForNonExistence(timeout: 5))

        // Start on a speaker button at the edge of a message, in reach of one of those rows.
        let speakers = app.buttons.matching(NSPredicate(format: "label ENDSWITH %@", "Show only this agent."))
        let edgeX: CGFloat = 25
        let speaker = try XCTUnwrap(speakers.allElementsBoundByIndex.first {
            $0.isHittable && $0.frame.minX <= edgeX && $0.frame.maxX >= edgeX
        }, "a visible message has a tappable speaker at the left edge")
        let y = speaker.frame.midY
        let (name, frame) = try XCTUnwrap(rows.min { abs($0.1.midY - y) < abs($1.1.midY - y) })
        let endX = frame.minX + frame.width * 0.65
        let target = origin.withOffset(CGVector(dx: endX, dy: frame.midY))
        XCTAssertGreaterThan(endX - edgeX, abs(frame.midY - y))
        origin.withOffset(CGVector(dx: edgeX, dy: y)).press(forDuration: 0.05,
            thenDragTo: target, withVelocity: .slow,
            thenHoldForDuration: 0.4)

        XCTAssertTrue(drawer.waitForExistence(timeout: 5))
        XCTAssertTrue(steady(1) { drawer.exists && !self.edgeBack.exists })
        // Tap the exact spot where the swipe ended. XCTest can report no hit point for
        // draggable rows. Check that the actual touch opens the intended agent.
        XCTAssertTrue(app.buttons[name].frame.contains(CGPoint(x: endX, y: frame.midY)))
        target.tap()
        XCTAssertTrue(drawer.waitForNonExistence(timeout: 5))
        XCTAssertTrue(edgeBack.waitForExistence(timeout: 5))
        let callsign = try XCTUnwrap(name.split(separator: ",").first)
        XCTAssertTrue(app.buttons[String(callsign)].waitForExistence(timeout: 5))
    }

    func testDraggingAcrossMessageTextDoesNotSelectAReplyTarget() throws {
        launch()
        let report = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "The signup page loads")).firstMatch
        XCTAssertTrue(report.waitForExistence(timeout: 20))
        let window = app.windows.firstMatch
        let origin = window.coordinate(withNormalizedOffset: .zero)
        let y = report.frame.midY
        XCTAssertTrue(report.isHittable)
        XCTAssertGreaterThan(y, window.frame.height * 0.2, "the drag must start in the chat below the header")
        for x: CGFloat in [25, 190] {
            XCTAssertTrue(report.frame.contains(CGPoint(x: x, y: y)), "both ends of the drag must be over the report")
        }
        origin.withOffset(CGVector(dx: 25, dy: y)).press(forDuration: 0.05,
            thenDragTo: origin.withOffset(CGVector(dx: 190, dy: y)), withVelocity: .slow, thenHoldForDuration: 0.2)
        let drawer = app.buttons["open-agents-page"]
        XCTAssertTrue(drawer.waitForExistence(timeout: 5))
        window.coordinate(withNormalizedOffset: CGVector(dx: 0.96, dy: 0.5)).tap()
        XCTAssertTrue(drawer.waitForNonExistence(timeout: 5))
        app.buttons["Type"].tap()
        let recipient = app.descendants(matching: .any)["send-to"]
        XCTAssertFalse(recipient.exists && recipient.label.contains("tap to deselect"))
    }

    func testVerticalDragFromLeftEdgeScrollsEveryone() {
        launch(["-airband.devLongChat", "YES"])
        let report = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "The signup page loads")).firstMatch
        XCTAssertTrue(report.waitForExistence(timeout: 15))
        let latest = app.buttons["Go to the latest message"]
        if latest.isHittable { latest.tap() }
        XCTAssertTrue(until(5) { report.isHittable })
        let y = report.frame.midY
        let window = app.windows.firstMatch
        let start = window.coordinate(withNormalizedOffset: CGVector(dx: 0, dy: 0.35)).withOffset(CGVector(dx: 17, dy: 0))
        start.press(forDuration: 0.05, thenDragTo: start.withOffset(CGVector(dx: 4, dy: window.frame.height * 0.35)))
        XCTAssertTrue(until(10) { !report.exists || report.frame.midY > y + 40 }, "the conversation must scroll under the finger (the report was at \(y), is at \(report.exists ? report.frame.midY : -1))")
        XCTAssertFalse(app.buttons["open-agents-page"].exists)
    }

    private func openAgentAndType() {
        launch(["-airband.devLook", "demo-shop-1"])
        XCTAssert(edgeBack.waitForExistence(timeout: 20), "the agent's chat did not open")
        app.buttons["Type"].tap()
        XCTAssert(box.waitForExistence(timeout: 5), "Type did not open the text box")
        if !app.keyboards.firstMatch.exists { box.tap() }
        XCTAssert(app.keyboards.firstMatch.waitForExistence(timeout: 5), "no keyboard came up")
    }

    /// Across and down at once, the keyboard up: the chat scrolls and the keyboard follows the finger down.
    func testASwipeThatAlsoScrollsSettles() {
        openAgentAndType()
        for (across, down) in [(0.6, 0.3), (0.35, 0.3), (0.7, 0.45)] {
            if everyone.exists { break }
            swipe(across: across, down: down)
            XCTAssert(until(3) { self.settled() }, "a swipe \(across) across and \(down) down was left part way (the chat starts at \(chatLeft))")
        }
    }

    /// Settings opened over the chat while the finger is still pulling it (as a call or a notification he opens
    /// would): iOS cancels the swipe, and the chat is there in its place once Settings closes.
    func testASwipeCancelledUnderTheFingerSettles() {
        launch(["-airband.devLook", "demo-shop-1", "-airband.devInterruptSwipe", "YES"])
        XCTAssert(edgeBack.waitForExistence(timeout: 20), "the agent's chat did not open")
        swipe(across: 0.6, down: 0, hold: 2)
        let done = app.navigationBars["Settings"].buttons["Done"]
        XCTAssert(done.waitForExistence(timeout: 5), "Settings did not open over the swipe")
        done.tap()
        XCTAssert(app.navigationBars["Settings"].waitForNonExistence(timeout: 10), "Settings did not close")
        XCTAssert(until(3) { self.settled() }, "the swipe cancelled under the finger was left part way (the chat starts at \(chatLeft))")
    }

    /// Held part way while a message goes and its answer comes in, then let go.
    func testASwipeHeldWhileTheChatChangesSettles() {
        openAgentAndType()
        box.typeText("While I swipe")
        app.buttons["Send"].tap()
        swipe(across: 0.3, down: 0.02, hold: 2)
        XCTAssert(until(3) { self.settled() }, "a swipe held as the answer came was left part way (the chat starts at \(chatLeft))")
    }
}

/// Run this one in Release too. Enter through the real demo button so a fresh launch builds the
/// populated chat and the composer together, with no development switches or pairing link.
final class FeedLaunchUITests: DemoTestCase {
    func testOpenPopulatedChatAndType() {
        app.launchArguments = ["-airband.onboarded", "YES"]
        app.launch()
        let demo = app.buttons["Try the demo"]
        XCTAssert(demo.waitForExistence(timeout: 20))
        demo.tap()
        let working = app.descendants(matching: .any).matching(identifier: "working").firstMatch
        XCTAssert(working.waitForExistence(timeout: 20))
        let type = app.buttons["Type"]
        XCTAssert(type.waitForExistence(timeout: 10))
        type.tap()
        XCTAssert(until(5) { self.app.textFields.firstMatch.exists || self.app.textViews.firstMatch.exists })
    }
}
