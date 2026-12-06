// Each picture a computer can be drawn with is a mark this app can draw: a system symbol, or one of its own.
import UIKit
import XCTest
@testable import Airband

@MainActor final class ComputerTests: XCTestCase {
    func testEveryPictureIsAMarkThatExists() {
        let all = RadioModel.pictures.map(\.picture)
        for picture in all {
            XCTAssertNotNil(RadioModel.glyph(picture).uiImage, "\(picture)")
        }
        XCTAssertEqual(Set(all.map(RadioModel.glyph)).count, all.count)
        XCTAssertEqual(RadioModel.glyph(.plain), .sf("display"))
        XCTAssertEqual(RadioModel.glyph(.cat), .asset("face.cat"))
        XCTAssertEqual(all.count, 51)
    }

    /// Every system symbol a picture uses is there on the oldest system the app runs on (iOS 18), by the system's
    /// own list of when each came; one that came later is used only behind `#available`, with the app's own before.
    func testEverySystemSymbolIsOnTheOldestSystem() throws {
        let root = ProcessInfo.processInfo.environment["IPHONE_SIMULATOR_ROOT"] ?? ""
        let path = root + "/System/Library/CoreServices/CoreGlyphs.bundle/name_availability.plist"
        let data = try XCTUnwrap(FileManager.default.contents(atPath: path), "no list of symbols at \(path)")
        let list = try XCTUnwrap(PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any])
        let symbols = try XCTUnwrap(list["symbols"] as? [String: String])
        let releases = try XCTUnwrap(list["year_to_release"] as? [String: [String: String]])
        let behindAvailable: Set<String> = ["pizza.slice"]
        for p in RadioModel.pictures {
            guard case .sf(let name) = RadioModel.glyph(p.picture), !behindAvailable.contains(name) else { continue }
            let year = try XCTUnwrap(symbols[name], "\(name) is not a system symbol")
            let ios = try XCTUnwrap(releases[year]?["iOS"], name)
            XCTAssertNotEqual(ios.compare("18.0", options: .numeric), .orderedDescending, "\(name) needs iOS \(ios)")
        }
    }
}
