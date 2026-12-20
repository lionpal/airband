import Observation
import XCTest
@testable import Airband

/// The kept description of the screens tells only who reads a part that changed.
final class ScreenTests: XCTestCase {
    @MainActor
    func testEveryFieldOfTheDescriptionIsAPart() {
        let fields = Mirror(reflecting: RadioModel.shared.view.all).children.compactMap(\.label)
        XCTAssertEqual(Set(fields), Set(Screen.parts.map(\.name)))
        XCTAssertEqual(fields.count, Screen.parts.count)
    }

    @MainActor
    func testOnlyWhoReadsAChangedPartIsTold() {
        let screen = Screen(RadioModel.shared.view.all)
        var feed = 0, unread = 0
        withObservationTracking { _ = screen.feed } onChange: { feed += 1 }
        withObservationTracking { _ = screen.unread } onChange: { unread += 1 }
        var next = screen.all
        next.unread += 1
        XCTAssertEqual(screen.put(next), ["unread"])
        XCTAssertEqual([feed, unread], [0, 1])
        XCTAssertEqual(screen.unread, next.unread)
        // the same description again tells nobody
        withObservationTracking { _ = screen.unread } onChange: { unread += 1 }
        XCTAssertEqual(screen.put(next), [])
        XCTAssertEqual([feed, unread], [0, 1])
    }
}
