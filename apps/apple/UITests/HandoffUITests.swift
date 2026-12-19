import XCTest

/// The Hand off card, opened from an agent's menu in the demo, and Agent Builder's card beside it: both are the
/// New chat card's tiles from the start.
final class HandoffUITests: DemoTestCase {
    private func picked(_ prefix: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH %@ AND isSelected == true", prefix)).firstMatch
    }

    private func openCard() -> XCUIElement {
        launch(["-airband.devLook", "demo-shop-1"])
        let menu = app.buttons["agent menu"]
        XCTAssert(menu.waitForExistence(timeout: 20), "the agent's chat has no menu")
        menu.tap()
        let item = app.buttons["Hand off\u{2026}"]
        XCTAssert(item.waitForExistence(timeout: 5), "the menu has no Hand off")
        item.tap()
        let go = app.buttons["handoff-go"]
        XCTAssert(go.waitForExistence(timeout: 10), "Hand off did not open its card")
        return go
    }

    func testTheCardOpensAsTheAgentRunsAndHandsItOffWithANote() {
        let go = openCard()
        // its own computer and its own coding tool are the ones picked
        XCTAssert(until(10) { self.picked("handoff-computer-").exists && self.picked("handoff-computer-").label.contains("Demo computer") }, "its computer is not the one picked")
        let own = app.buttons["handoff-start-demo"]
        XCTAssert(until(10) { own.exists && own.isSelected }, "its coding tool is not the one picked")
        let note = app.buttons["handoff-note"]
        XCTAssert(note.isSelected, "the note is not asked for from the start")
        XCTAssert(until(10) { go.isEnabled }, "Hand off is off with everything filled in")
        go.tap()
        XCTAssert(go.waitForNonExistence(timeout: 10), "the card stayed open")
        XCTAssert(app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "Handing off to demo: asked for a note first")).firstMatch.waitForExistence(timeout: 10), "its chat does not say it is being handed off")
    }

    func testAnotherToolIsPickedAndNoNoteAsked() {
        let go = openCard()
        let own = app.buttons["handoff-start-demo"]
        XCTAssert(until(10) { own.exists && own.isSelected }, "its coding tool is not the one picked")
        // another coding tool on the same computer: it becomes the one picked
        let others = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'handoff-start-' AND identifier != 'handoff-start-demo'"))
        guard others.firstMatch.exists else { return }
        let other = others.firstMatch
        let tool = other.identifier.replacingOccurrences(of: "handoff-start-", with: "")
        other.tap()
        XCTAssert(until(5) { other.isSelected && !own.isSelected }, "the other tool was not picked")
        let note = app.buttons["handoff-note"]
        if !note.isHittable { app.swipeUp() }
        note.tap()
        XCTAssert(until(5) { !note.isSelected }, "the note is still asked for")
        XCTAssert(until(10) { go.isEnabled }, "Hand off is off")
        go.tap()
        XCTAssert(app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "Handing off to \(tool).")).firstMatch.waitForExistence(timeout: 10), "its chat does not say which tool it goes to")
    }

    func testAgentBuildersCardHasItsComputerAndToolsAsTilesFromTheStart() {
        launch(["-airband.devNewAgent", "builder"])
        let start = app.buttons["new-agent-start"]
        XCTAssert(start.waitForExistence(timeout: 20), "the New agent card did not open")
        XCTAssert(until(10) { self.picked("new-agent-computer-").exists }, "no computer tile is picked")
        XCTAssert(until(10) { self.picked("new-agent-start-").exists }, "no coding agent tile is picked")
        XCTAssertFalse(app.buttons["new-agent-change"].exists, "the card still hides its choices behind Change")
        XCTAssert(app.buttons["new-agent-folder"].exists, "the card has no folder row")
    }
}
