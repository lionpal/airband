// The new-chat card on a real computer (TEST_RUNNER_AIRBAND_LINK, TEST_RUNNER_AIRBAND_TOOL): once he changes a
// setting from his default, a box under Start keeps it as his default, ticked; changed back, the box goes.
// Nothing is started, so his defaults are left as they were.
import XCTest

final class KeepDefaultUITests: DemoTestCase {
    func testAChangedSettingOffersToKeepItTicked() throws {
        let env = ProcessInfo.processInfo.environment
        guard let link = env["AIRBAND_LINK"], let tool = env["AIRBAND_TOOL"] else { throw XCTSkip("no computer given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devTeam", "YES"]
        app.launch()
        let shot = { (name: String) in if let out = env["SHOTS"] { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: out + "/\(name).png")) } }
        let plus = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'New chat in'")).firstMatch
        if !plus.waitForExistence(timeout: 60) { shot("keep-noteam"); XCTFail("no team to start a chat in"); return }
        plus.tap()
        let pick = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH %@", "new-agent-start-\(tool)")).firstMatch
        if !pick.waitForExistence(timeout: 60) { shot("keep-notool"); XCTFail("the card did not offer \(tool)"); return }
        pick.tap()
        let keep = app.buttons["new-agent-keep-default"]
        let row = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'new-agent-setting-'")).firstMatch
        XCTAssert(row.waitForExistence(timeout: 30), "no settings")
        XCTAssertFalse(keep.exists, "the box shows before anything changed")
        row.tap()
        sleep(1)
        let choices = app.cells.allElementsBoundByIndex.filter { $0.isHittable }
        let buttons = app.collectionViews.buttons.allElementsBoundByIndex.filter { $0.isHittable }
        let all = buttons.isEmpty ? choices : buttons
        guard let was = all.firstIndex(where: { $0.isSelected }) ?? all.indices.first, all.count > 1 else { XCTFail("no choices"); return }
        let other = was == 0 ? 1 : 0
        print("KEEP was \(all[was].label), picking \(all[other].label)")
        all[other].tap()
        sleep(1)
        if !app.buttons["new-agent-start"].exists { app.navigationBars.buttons.firstMatch.tap(); sleep(1) }
        XCTAssert(keep.waitForExistence(timeout: 5), "no box after a change")
        shot("keep-ticked")
        XCTAssert(keep.isSelected, "the box is not ticked")
        print("KEEP box: \(keep.label) ticked=\(keep.isSelected)")
        keep.tap()
        XCTAssertFalse(keep.isSelected, "the box did not untick")
        // changed back: the box goes
        row.tap(); sleep(1)
        let again = app.collectionViews.buttons.allElementsBoundByIndex.filter { $0.isHittable }
        (again.isEmpty ? app.cells.allElementsBoundByIndex.filter { $0.isHittable } : again)[was].tap()
        sleep(1)
        if !app.buttons["new-agent-start"].exists { app.navigationBars.buttons.firstMatch.tap(); sleep(1) }
        XCTAssertFalse(keep.exists, "the box stayed after changing back")
        app.buttons["Cancel"].tap()
    }
}
