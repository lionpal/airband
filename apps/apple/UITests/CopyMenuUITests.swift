import XCTest

final class CopyMenuUITests: DemoTestCase {
    func testReportCopy() {
        launch(["-airband.devLook", "demo-shop-1"])
        let line = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Checkout totals now include tax")).firstMatch
        XCTAssert(line.waitForExistence(timeout: 20))
        let back = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "All teams")).firstMatch
        XCTAssert(back.waitForExistence(timeout: 15))
        line.press(forDuration: 1)
        selectCopyAction()
    }

    private func selectCopyAction() {
        let item = app.buttons["Copy"].firstMatch
        XCTAssert(item.waitForExistence(timeout: 8))
        item.tap()
        XCTAssert(item.waitForNonExistence(timeout: 5))
    }

    func testSentTextCopyWithKeyboard() { sentCopy(open: true) }
    func testSentTextCopyAfterClosingKeyboard() { sentCopy(open: false) }

    private func sentCopy(open: Bool) {
        launch(["-airband.devLook", "demo-shop-1", "-airband.devPicture", "none"])
        XCTAssert(app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "All teams")).firstMatch.waitForExistence(timeout: 15))
        app.buttons["Type"].tap()
        let box = app.textFields.firstMatch.exists ? app.textFields.firstMatch : app.textViews.firstMatch
        XCTAssert(box.waitForExistence(timeout: 5))
        XCTAssert(app.keyboards.firstMatch.waitForExistence(timeout: 10))
        box.typeText("Sample line for the clipboard")
        app.buttons["Send"].tap()
        let line = app.descendants(matching: .any).matching(identifier: "words").firstMatch
        XCTAssert(line.waitForExistence(timeout: 10))
        XCTAssert(app.keyboards.firstMatch.waitForExistence(timeout: 5))
        if !open {
            app.buttons["Back to talking"].tap()
            XCTAssert(app.keyboards.firstMatch.waitForNonExistence(timeout: 8))
        }
        XCTAssert(line.isHittable)
        line.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).press(forDuration: 1.6)
        selectCopyAction()
    }
}
