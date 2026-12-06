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
    }
}
