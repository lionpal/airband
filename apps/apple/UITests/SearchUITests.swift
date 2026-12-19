// Search: the button beside the name finds a line by words in it, and the line opens its agent's chat.
import XCTest

final class SearchUITests: DemoTestCase {
    func testAFoundLineOpensItsAgentsChat() throws {
        launch(["-airband.devTeam", "YES"])
        XCTAssert(everyone.waitForExistence(timeout: 10), "the chat of everyone is not there")
        app.buttons["Search"].tap()
        let words = app.textFields["search-words"]
        XCTAssert(words.waitForExistence(timeout: 5), "search did not open")
        words.tap()
        words.typeText("SIGNUP")
        let line = app.buttons["found-demo-line-signup"]
        XCTAssert(line.waitForExistence(timeout: 10), "the line with the word in it was not found")
        XCTAssert(line.label.contains("signup page"), line.label)
        line.tap()
        // search closes, and the chat is that agent's: the chip of everyone's chat is gone
        XCTAssert(until(10) { !words.exists && !self.everyone.exists }, "its agent's chat did not open")
        XCTAssert(app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "signup page loads")).firstMatch.waitForExistence(timeout: 5), "the line is not in view")
    }

    func testWordsThatAreNowhereFindNothing() throws {
        launch()
        app.buttons["Search"].tap()
        let words = app.textFields["search-words"]
        XCTAssert(words.waitForExistence(timeout: 5), "search did not open")
        words.tap()
        words.typeText("zzqqxx")
        XCTAssert(app.staticTexts["Nothing found"].waitForExistence(timeout: 10))
    }
}
