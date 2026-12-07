// The phone's own small rules (Sources/Plain.swift) and the tray's trims, on the simulator.
import UIKit
import XCTest
@testable import Airband

@MainActor final class PlainTests: XCTestCase {
    func testNothingTypedIsSpacesAndLineBreaksAlike() {
        // a draft of line breaks is nothing to send
        XCTAssertTrue("\n\n  \n".isBlank)
        XCTAssertTrue(" \t".isBlank)
        XCTAssertFalse(" ok\n".isBlank)
        XCTAssertEqual("  key-123\n".trimmed, "key-123")
        XCTAssertNil("".orNone)
        XCTAssertEqual("a".orNone, "a")
    }

    func testAMomentInMillisecondsIsThatMoment() {
        XCTAssertEqual(Date(ms: UInt64(1_700_000_000_500)).timeIntervalSince1970, 1_700_000_000.5, accuracy: 0.0001)
        XCTAssertEqual(Date(ms: Int64(0)), Date(timeIntervalSince1970: 0))
    }

    func testTheHandlesOfATrimStayInsideAClipShorterThanASecond() {
        // a half-second clip gives no negative start and no end past its length
        let length = 0.5
        XCTAssertEqual(TrimBounds.start(0.4, end: 0.5, length: length), 0)
        XCTAssertEqual(TrimBounds.end(0.1, start: 0, length: length), 0.5)
        XCTAssertGreaterThanOrEqual(TrimBounds.start(-3, end: 0.2, length: length), 0)
        XCTAssertLessThanOrEqual(TrimBounds.end(9, start: 0.4, length: length), length)
    }

    func testTheHandlesOfATrimKeepASecondBetweenThem() {
        let length = 10.0
        XCTAssertEqual(TrimBounds.start(9.5, end: 6, length: length), 5)
        XCTAssertEqual(TrimBounds.end(2, start: 4, length: length), 5)
        XCTAssertEqual(TrimBounds.end(12, start: 4, length: length), 10)
        XCTAssertEqual(TrimBounds.start(-1, end: 6, length: length), 0)
    }

    @MainActor func testTrimmedTwiceQuicklyOnlyTheNewestClipIsSent() {
        // the first trim's export ends after the second began, and is thrown away
        let model = RadioModel.shared
        let source = FileManager.default.temporaryDirectory.appendingPathComponent("trim-\(UUID().uuidString).mov")
        FileManager.default.createFile(atPath: source.path, contents: Data())
        var item = TrayItem(video: true, number: 99)
        item.source = source
        model.tray.append(item)
        defer { model.tray.removeAll { $0.id == item.id }; try? FileManager.default.removeItem(at: source) }
        model.trim(item, to: 0...1)
        let first = model.tray.first { $0.id == item.id }!.making
        model.trim(item, to: 0...2)
        let second = model.tray.first { $0.id == item.id }!.making
        let reserved = model.tray.first { $0.id == item.id }!.attachment
        XCTAssertNotEqual(first, second)
        let late = FileManager.default.temporaryDirectory.appendingPathComponent("late-\(UUID().uuidString).mp4")
        FileManager.default.createFile(atPath: late.path, contents: Data())
        model.prepared(item.id, .success((late, "video-99.mp4", nil)), source: source, making: first)
        XCTAssertEqual(model.tray.first { $0.id == item.id }!.attachment, reserved, "the older trim's clip was sent")
        XCTAssertFalse(FileManager.default.fileExists(atPath: late.path), "the older trim's clip was kept")
        XCTAssertTrue(FileManager.default.fileExists(atPath: source.path), "the video to trim again was let go")
    }

    func testWhatTheKeychainGaveGoesToTheCoreAsItWasAndAFailedReadIsNeverNothingKept() {
        XCTAssertEqual(KeychainRead<[String]>.found(["a"]).kept, .found(links: ["a"]))
        XCTAssertEqual(KeychainRead<[String]>.none.kept, .nothing)
        XCTAssertEqual(KeychainRead<[String]>.failed(-25308).kept, .unread)
    }

    func testANotificationShownBeforeTheRecordHadAVersionIsStillAnswered() {
        // what an older build kept with a notification, each under its own name
        let info: [AnyHashable: Any] = ["aps": ["alert": "x"], "station": "ch1", "message": "m1", "rev": NSNumber(value: 7), "room": "r", "agent": "a1", "options": ["Ship it"], "from": "shop 1", "words": "Ship it?", "tag": "t1"]
        guard case .answer(_, let message, _, _, let text, _, _) = noticeResponse(carry: Push.carry(info), action: noticeOptionId(index: 0), typed: nil) else { return XCTFail() }
        XCTAssertEqual([message, text], ["m1", "Ship it"])
    }

    func testAPastedLinkThatIsNotOneIsToldAsThat() {
        let board = UIPasteboard.withUniqueName()
        defer { UIPasteboard.remove(withName: board.name) }
        board.string = "  not a link\n"
        // what he is told is the core's, the same as for any other words that are not a link
        XCTAssertEqual(RadioModel.shared.pairPasted(from: board), RadioModel.shared.desk.pair(link: "not a link").told)
        board.string = nil
        XCTAssertNotNil(RadioModel.shared.pairPasted(from: board))
    }

    /// A photo he attaches keeps its size: made no larger than the core's long side, never the tray's small
    /// picture, and his line and the viewer show that same photo. Before, his line kept only the tray's small
    /// picture of it, and the viewer showed that, blurred.
    func testAnAttachedPhotoKeepsItsSize() async throws {
        let long = Int(Prepare.rules.photoLongSide)
        for (width, height) in [(1500, 2000), (3000, 4000)] {
            let format = UIGraphicsImageRendererFormat.default()
            format.scale = 1
            let png = UIGraphicsImageRenderer(size: CGSize(width: width, height: height), format: format).pngData { c in
                UIColor.systemTeal.setFill()
                c.fill(CGRect(x: 0, y: 0, width: width, height: height))
            }
            let made = try XCTUnwrap(Prepare.photo(png, number: 1))
            let scale = min(1, Double(long) / Double(max(width, height)))
            let sent = try XCTUnwrap(PictureLoader.pixels(made.0.path))
            XCTAssertEqual(sent, CGSize(width: (Double(width) * scale).rounded(), height: (Double(height) * scale).rounded()), "a \(width) by \(height) photo was sent as \(sent)")
            let looked = await RadioModel.look(of: made.0, thumb: made.2, video: false)
            let look = try XCTUnwrap(looked)
            XCTAssertEqual(PictureLoader.pixels(look.still), sent, "his line shows \(look.still), not the photo sent")
            XCTAssertEqual(CGSize(width: Int(look.width), height: Int(look.height)), sent)
        }
    }
}
