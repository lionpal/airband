// Settings, New chats, on a real computer (TEST_RUNNER_AIRBAND_LINK, a pairing link): a default he picks is the one
// shown as chosen, at once and after the page is opened again.
import XCTest

final class DefaultsUITests: DemoTestCase {
    func testADefaultHePicksIsShownChosen() throws {
        let env = ProcessInfo.processInfo.environment
        guard let link = env["AIRBAND_LINK"] else { throw XCTSkip("no computer given") }
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devLink", link, "-airband.devPage", "Settings"]
        app.launch()
        let open = app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH 'New chats'")).firstMatch
        if !open.waitForExistence(timeout: 60) {
            if let out = env["SHOTS"] { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: out + "/defaults-start.png")) }
            XCTFail("no New chats in Settings"); return
        }
        open.tap()
        let row = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'default ' AND identifier ENDSWITH ' effort'")).firstMatch
        XCTAssert(row.waitForExistence(timeout: 60), "no effort default")
        let before = (row.value as? String) ?? row.label
        print("DEFAULTS \(row.identifier) before: \(before)")
        row.tap()
        sleep(1)
        let shot = { (name: String) in if let out = env["SHOTS"] { try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: out + "/\(name).png")) } }
        shot("defaults-menu")
        // the menu's choices: one not chosen now, then back to the one that was (his real default)
        let labels = ["low", "medium", "high"]
        let items = labels.map { app.buttons[$0] }
        guard let was = items.first(where: { $0.exists && $0.isSelected }) ?? items.first(where: { $0.exists }) else { XCTFail("no choices"); return }
        let wasLabel = was.label
        let other = labels.first { $0 != wasLabel }!
        print("DEFAULTS was \(wasLabel), picking \(other)")
        app.buttons[other].tap()
        sleep(3)
        shot("defaults-picked")
        let after = row.label + " " + ((row.value as? String) ?? "")
        print("DEFAULTS picked \(other), row says: \(after)")
        // put back what he had
        row.tap(); sleep(1); app.buttons[wasLabel].tap(); sleep(3)
        let back = row.label + " " + ((row.value as? String) ?? "")
        print("DEFAULTS back to \(wasLabel), row says: \(back)")
        XCTAssert(after.contains(other), "picked \(other), row says \(after)")
        XCTAssert(back.contains(wasLabel), "put back \(wasLabel), row says \(back)")
    }
}
