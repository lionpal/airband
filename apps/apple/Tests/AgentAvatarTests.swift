import UIKit
import XCTest
@testable import Airband

@MainActor
final class AgentAvatarTests: XCTestCase {
    func testSelectionShowsBeforeSaveAndRollsBackOnFailure() {
        let cache = AvatarCache()
        let a = UIImage(), b = UIImage()
        XCTAssertTrue(cache.begin(name: "lead", image: a))
        XCTAssertTrue(cache.preview(name: "lead", version: nil) === a)
        cache.finish(name: "lead", previous: nil, version: "a")
        XCTAssertTrue(cache.preview(name: "lead", version: nil) === a)
        XCTAssertTrue(cache.begin(name: "lead", image: b))
        XCTAssertTrue(cache.preview(name: "lead", version: "a") === b)
        XCTAssertFalse(cache.begin(name: "lead", image: a))
        cache.finish(name: "lead", previous: "a", version: nil)
        XCTAssertTrue(cache.preview(name: "lead", version: "a") === a)
        cache.listed(name: "lead", version: nil)
        XCTAssertTrue(cache.preview(name: "lead", version: nil) === a)
        cache.listed(name: "lead", version: "a")
        XCTAssertNil(cache.preview(name: "lead", version: nil))
        XCTAssertTrue(cache.preview(name: "lead", version: "a") === a)
        XCTAssertNil(cache.preview(name: "another agent", version: "a"))
        XCTAssertNil(cache.preview(name: "lead", version: "remote edit"))
    }

    func testSquarePreservesClearAndTranslucentPixelsAndKeepsOpaquePhotosAsJPEG() throws {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let renderer = UIGraphicsImageRenderer(size: CGSize(width: 12, height: 8), format: format)
        let source = renderer.image { _ in
            UIColor.red.withAlphaComponent(0.5).setFill()
            UIRectFillUsingBlendMode(CGRect(x: 4, y: 2, width: 4, height: 4), .copy)
        }
        let png = try XCTUnwrap(AgentCard.square(source))
        XCTAssertTrue(png.starts(with: [137, 80, 78, 71, 13, 10, 26, 10]))
        XCTAssertLessThanOrEqual(png.count, 256 * 1024)
        let decoded = try XCTUnwrap(UIImage(data: png)?.cgImage)
        XCTAssertEqual(decoded.width, 256)
        XCTAssertEqual(decoded.height, 256)
        let stride = decoded.width * 4
        let layout = CGBitmapInfo.byteOrder32Big.rawValue | CGImageAlphaInfo.premultipliedLast.rawValue
        let pixels = try XCTUnwrap(CGContext(data: nil, width: 256, height: 256, bitsPerComponent: 8,
                                              bytesPerRow: stride, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: layout))
        pixels.draw(decoded, in: CGRect(x: 0, y: 0, width: 256, height: 256))
        let data = try XCTUnwrap(pixels.data).assumingMemoryBound(to: UInt8.self)
        XCTAssertEqual(data[3], 0)
        XCTAssertEqual(Double(data[128 * stride + 128 * 4 + 3]), 128, accuracy: 1)

        let opaque = renderer.image { context in
            UIColor.blue.setFill()
            context.fill(CGRect(x: 0, y: 0, width: 12, height: 8))
        }
        XCTAssertTrue(try XCTUnwrap(AgentCard.square(opaque)).starts(with: [255, 216, 255]))
    }
}
