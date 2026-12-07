// The way to a first success from where he starts: no agents yet, the hint where his words will show, and the
// one from the speaker button. Each is checked on the screen, waited for rather than slept on.
import XCTest

/// A computer paired (the demo's, emptied: `-airband.devEmptyDemo`) with no agents on it.
final class NoAgentsUITests: DemoTestCase {
    private var newAgent: XCUIElement { app.buttons["zero-new-agent"] }

    func testNoAgentsLeadsToNewAgentAndKeepsTheMicrophone() {
        launch(["-airband.devEmptyDemo", "YES"])
        XCTAssert(newAgent.waitForExistence(timeout: 20), "no way to start an agent on a computer with none")
        XCTAssert(app.staticTexts["Start an agent and talk to it hands-free."].exists, "the line over the button is missing")
        // the microphone is there and can be tapped: what he says can start one too
        let mic = app.buttons["mic"]
        XCTAssert(mic.exists && mic.isEnabled, "the microphone is missing or turned off with no agents")
        newAgent.tap()
        XCTAssert(app.navigationBars["New agent"].waitForExistence(timeout: 10), "the button did not open New agent")
    }

    func testNoAgentsHintSaysWhatToSay() {
        launch(["-airband.devEmptyDemo", "YES", "-airband.devMicHint", "YES", "-airband.hint.micTurns", "0"])
        let hint = app.descendants(matching: .any)["mic-hint"]
        XCTAssert(hint.waitForExistence(timeout: 20), "no hint where his words will show")
        XCTAssert(until(10) { hint.label.contains("say what to work on") }, "the hint with no agents is \(hint.label)")
        XCTAssertFalse(hint.label.contains("agent\u{2019}s name"), "the hint names agents there are none of: \(hint.label)")
    }

    /// With agents, the empty state never shows, not even for a moment while they load.
    func testAgentsNeverShowTheEmptyState() {
        launch()
        XCTAssert(steady(4) { !self.newAgent.exists }, "the empty state showed with agents there")
    }
}

/// The hint where his words will show while he talks to nobody in particular (`-airband.devMicHint` draws the
/// microphone's line as if it were open, since a test cannot talk).
final class MicHintUITests: DemoTestCase {
    private var hint: XCUIElement { app.descendants(matching: .any)["mic-hint"] }

    func testHomeHintNamesOneOfHisAgents() {
        launch(["-airband.devMicHint", "YES", "-airband.hint.micTurns", "0"])
        XCTAssert(hint.waitForExistence(timeout: 20), "no hint on the chat of everyone")
        // one of the demo's agents (crates/airband-radio/src/demo/script.json), by its name
        XCTAssert(until(10) { self.hint.label.contains("say an agent\u{2019}s name to talk to it directly") && self.hint.label.contains("e.g. \u{201C}demo s") && self.hint.label.contains(", check the tests\u{201D}") }, "the hint is \(hint.label)")
    }

    func testNoHintInAnAgentsChat() {
        launch(["-airband.devMicHint", "YES", "-airband.hint.micTurns", "0", "-airband.devLook", "demo-shop-1"])
        XCTAssert(app.buttons["Back"].waitForExistence(timeout: 20), "the agent's chat did not open")
        XCTAssert(steady(3) { !self.hint.exists }, "a hint in an agent's own chat, where his words are for it already")
    }

    func testNoHintOnceHeKnowsIt() {
        launch(["-airband.devMicHint", "YES", "-airband.hint.micTurns", "3"])
        XCTAssert(app.buttons["mic"].waitForExistence(timeout: 20), "the app did not open on the chat")
        XCTAssert(steady(3) { !self.hint.exists }, "the hint still shows after he has spoken with it up")
    }
}

/// The hint from the speaker button: once, when his first message is answered, and away at a tap.
final class SpeakerHintUITests: DemoTestCase {
    private var hint: XCUIElement { app.buttons["speaker-hint"] }

    private func sendToAgent(_ extra: [String]) {
        launch(["-airband.devLook", "demo-shop-1"] + extra)
        XCTAssert(app.buttons["Back"].waitForExistence(timeout: 20), "the agent's chat did not open")
        app.buttons["Type"].tap()
        let field = app.textFields.firstMatch
        let box = field.waitForExistence(timeout: 5) ? field : app.textViews.firstMatch
        XCTAssert(box.waitForExistence(timeout: 5), "Type did not open the text box")
        box.typeText("Are the tests green?")
        app.buttons["Send"].tap()
        app.buttons["Back to talking"].tap()
    }

    func testShownOnceHisMessageIsAnsweredAndGoneAtATap() {
        sendToAgent(["-airband.speaker.used", "0", "-airband.speaker.hinted", "0"])
        XCTAssert(hint.waitForExistence(timeout: 15), "no hint from the speaker button once his message was answered")
        XCTAssert(hint.label.contains("turn on the speaker"), "the speaker hint says \(hint.label)")
        hint.tap()
        XCTAssert(hint.waitForNonExistence(timeout: 5), "a tap did not put the speaker hint away")
    }

    func testNotShownWhenHeUsesTheSpeaker() {
        sendToAgent(["-airband.speaker.used", String(Date().timeIntervalSince1970), "-airband.speaker.hinted", "0"])
        XCTAssert(steady(6) { !self.hint.exists }, "the speaker hint showed though he used the speaker lately")
    }
}
