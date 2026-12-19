import XCTest
@testable import Airband

final class SearchTests: XCTestCase {
    private var calendar: Calendar {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "UTC")!
        return c
    }

    private func at(_ year: Int, _ month: Int, _ day: Int, _ hour: Int) -> Date {
        calendar.date(from: DateComponents(year: year, month: month, day: day, hour: hour))!
    }

    func testAFoundLineSaysItsDayOnlyWhenItIsNotToday() {
        let now = at(2026, 12, 19, 15)
        func said(_ date: Date) -> String { FoundWhen.said(UInt64(date.timeIntervalSince1970 * 1000), now: now, calendar: calendar) }
        let today = said(at(2026, 12, 19, 9)), before = said(at(2026, 11, 2, 9)), long = said(at(2020, 11, 2, 9))
        XCTAssertFalse(today.contains("19"), today)
        XCTAssert(before.contains("2") && !before.contains("2026"), before)
        XCTAssert(long.contains("2020"), long)
    }

    func testWhatComesBeforeHisWordsIsCutFromAWholeWord() {
        XCTAssertEqual(FoundWhen.lead("The cart "), "The cart ")
        let long = String(repeating: "word ", count: 40)
        let cut = FoundWhen.lead(long, most: 22)
        XCTAssertEqual(cut, "…word word word word ")
    }

    func testHisWordsAreAskedWithoutTheSpacesAroundThem() {
        XCTAssertEqual(SearchView.asked("  tax \n"), "tax")
        XCTAssertEqual(SearchView.asked("   "), "")
    }
}
