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

    func testBadgeIconsAreUniqueAndValidSystemSymbols() {
        var seen = Set<String>()
        for icon in BadgeIcon.all {
            XCTAssertTrue(seen.insert(icon.symbol).inserted, "Duplicate badge icon: \(icon.symbol)")
            XCTAssertNotNil(UIImage(systemName: icon.symbol), "Missing SF Symbol: \(icon.symbol)")
        }
        XCTAssertGreaterThanOrEqual(BadgeIcon.all.count, 150)
        XCTAssertEqual(BadgeChoice.clampLetters("  abC "), "AB")
        XCTAssertEqual(BadgeChoice.clampLetters("w"), "W")
    }

    func testBadgeRendererProducesCrisp256SquarePNGForIconAndLetters() throws {
        let iconChoice = BadgeChoice(colorId: "pink-500", mode: .icon, symbol: "video.fill", letters: "AR")
        let iconBytes = try XCTUnwrap(BadgeRenderer.render(iconChoice))
        XCTAssertTrue(iconBytes.starts(with: [137, 80, 78, 71, 13, 10, 26, 10]))
        XCTAssertLessThanOrEqual(iconBytes.count, 256 * 1024)
        let iconCG = try XCTUnwrap(UIImage(data: iconBytes)?.cgImage)
        XCTAssertEqual(iconCG.width, 256)
        XCTAssertEqual(iconCG.height, 256)

        let textChoice = BadgeChoice(colorId: "yellow-500", mode: .letters, symbol: "crown.fill", letters: "wq")
        let textBytes = try XCTUnwrap(BadgeRenderer.render(textChoice))
        XCTAssertTrue(textBytes.starts(with: [137, 80, 78, 71, 13, 10, 26, 10]))
        XCTAssertLessThanOrEqual(textBytes.count, 256 * 1024)
        let textCG = try XCTUnwrap(UIImage(data: textBytes)?.cgImage)
        XCTAssertEqual(textCG.width, 256)
        XCTAssertEqual(textCG.height, 256)
    }

    func testBadgeIconCategoryAndSearchFilteringMatchesDevices() {
        for cat in BadgeCategory.allCases where cat != .all {
            let byCat = BadgeIcon.filtered(category: cat, query: "")
            XCTAssertFalse(byCat.isEmpty, "Category \(cat.rawValue) should contain icons")
            XCTAssertTrue(byCat.allSatisfy { $0.category == cat })
        }
        let devicesByCategory = BadgeIcon.filtered(category: .devices, query: "")
        let devicesBySearch = BadgeIcon.filtered(category: .all, query: "devices")
        let deviceSingular = BadgeIcon.filtered(category: .all, query: "device")
        XCTAssertEqual(devicesByCategory.map(\.symbol), devicesBySearch.map(\.symbol))
        XCTAssertEqual(devicesByCategory.map(\.symbol), deviceSingular.map(\.symbol))
        XCTAssertTrue(devicesBySearch.contains { $0.symbol == "iphone" })
        XCTAssertTrue(BadgeIcon.filtered(category: .all, query: "ios device").contains { $0.symbol == "iphone" })
    }

    func testAvatarCachePersistsImagesOnDiskAcrossRestart() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("avatar-cache-test-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: dir) }

        let badge = BadgeChoice(colorId: "pink-500", mode: .icon, symbol: "video.fill", letters: "AR")
        let bytes = try XCTUnwrap(BadgeRenderer.render(badge))
        let image = try XCTUnwrap(UIImage(data: bytes))

        let first = AvatarCache(directory: dir)
        XCTAssertTrue(first.begin(name: "video reels", image: image))
        first.finish(name: "video reels", previous: nil, version: "v1", bytes: bytes)

        // Wait for the async atomic disk write to land: over at once here, seconds on a busy CI Mac. Its temporary
        // file shows up in the folder first.
        for _ in 0..<1500 {
            let files = (try? FileManager.default.contentsOfDirectory(atPath: dir.path)) ?? []
            if files.contains(where: { $0.hasSuffix("-v1.img") }) { break }
            try await Task.sleep(for: .milliseconds(20))
        }

        // A brand-new AvatarCache (cold app restart) loads the icon straight from disk synchronously,
        // regardless of agent name casing, and marks it exact so menu redraws never re-fetch over the network.
        let restarted = AvatarCache(directory: dir)
        XCTAssertTrue(restarted.hasExact(name: "Video Reels", version: "v1"))
        let loaded = try XCTUnwrap(restarted.preview(name: "Video Reels", version: "v1"))
        XCTAssertEqual(loaded.cgImage?.width, 256)
        XCTAssertEqual(loaded.cgImage?.height, 256)
        // Fallback keeps the last known image while a newer version downloads instead of flashing initials.
        XCTAssertNotNil(restarted.fallback(name: "video reels"))

        // Clearing removes it from disk and fallback too.
        restarted.clear(name: "video reels", previous: "v1")
        XCTAssertNil(restarted.fallback(name: "video reels"))
        for _ in 0..<1500 {
            let files = (try? FileManager.default.contentsOfDirectory(atPath: dir.path)) ?? []
            if files.isEmpty { break }
            try await Task.sleep(for: .milliseconds(20))
        }
        let afterClear = AvatarCache(directory: dir)
        XCTAssertNil(afterClear.preview(name: "video reels", version: "v1"))
    }
}
