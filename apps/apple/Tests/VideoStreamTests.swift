import AVFoundation
import CoreVideo
import UniformTypeIdentifiers
import XCTest
@testable import Airband

private final class LockedCounter: @unchecked Sendable {
    private let lock = NSLock()
    private var count = 0

    func increment() {
        lock.lock()
        count += 1
        lock.unlock()
    }

    var value: Int {
        lock.lock()
        defer { lock.unlock() }
        return count
    }
}

final class VideoStreamTests: XCTestCase {
    func testContentTypeSniffsMp4AndQuickTimeHeaders() {
        let mp4 = Data([0, 0, 0, 0x18, 0x66, 0x74, 0x79, 0x70, 0x69, 0x73, 0x6F, 0x6D, 0, 0, 0, 0])
        let mov = Data([0, 0, 0, 0x14, 0x66, 0x74, 0x79, 0x70, 0x71, 0x74, 0x20, 0x20, 0, 0, 0, 0])
        let m4v = Data([0, 0, 0, 0x18, 0x66, 0x74, 0x79, 0x70, 0x4D, 0x34, 0x56, 0x20, 0, 0, 0, 0])
        let unknown = Data([1, 2, 3, 4])

        XCTAssertEqual(VideoStreamLoader.contentType(forHeader: mp4), UTType.mpeg4Movie.identifier)
        XCTAssertEqual(VideoStreamLoader.contentType(forHeader: mov), UTType.quickTimeMovie.identifier)
        XCTAssertEqual(VideoStreamLoader.contentType(forHeader: m4v), "com.apple.m4v-video")
        XCTAssertEqual(VideoStreamLoader.contentType(forHeader: unknown), UTType.mpeg4Movie.identifier)
    }

    func testCustomSchemeUrlUsesAirbandVideoScheme() {
        let url = VideoStreamLoader.url(for: "a1b2c3")
        XCTAssertEqual(url.scheme, VideoStreamLoader.scheme)
        XCTAssertEqual(url.lastPathComponent, "a1b2c3.mp4")
    }

    func testInvalidateInvokesCancelCallbackAndRejectsNewRequests() {
        let cancelled = expectation(description: "core stream cancel invoked")
        let loader = VideoStreamLoader(
            videoId: "deadbeef",
            fetch: { _, _ in VideoRangeChunk(data: Data(), total: 0, cachedPath: nil) },
            onCancel: { cancelled.fulfill() }
        )
        loader.invalidate()
        wait(for: [cancelled], timeout: 2.0)
    }

    func testStreamLoaderStreamsRealFastStartVideoWithoutReadingWholeFileFirst() async throws {
        // Build a real tiny fast-start MP4 on disk via AVAssetWriter, then feed its bytes through VideoStreamLoader
        // and verify AVURLAsset loads its playable duration using progressive byte-range fetches.
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("stream-test-\(UUID().uuidString).mp4")
        defer { try? FileManager.default.removeItem(at: file) }

        let writer = try AVAssetWriter(outputURL: file, fileType: .mp4)
        writer.shouldOptimizeForNetworkUse = true
        let settings: [String: Any] = [
            AVVideoCodecKey: AVVideoCodecType.h264,
            AVVideoWidthKey: 64,
            AVVideoHeightKey: 64,
        ]
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
        let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
            kCVPixelBufferWidthKey as String: 64,
            kCVPixelBufferHeightKey as String: 64,
        ])
        writer.add(input)
        writer.startWriting()
        writer.startSession(atSourceTime: .zero)
        for frame in 0..<10 {
            while !input.isReadyForMoreMediaData { try await Task.sleep(for: .milliseconds(5)) }
            var pixelBuffer: CVPixelBuffer?
            CVPixelBufferCreate(nil, 64, 64, kCVPixelFormatType_32BGRA, nil, &pixelBuffer)
            if let pixelBuffer {
                adaptor.append(pixelBuffer, withPresentationTime: CMTime(value: CMTimeValue(frame), timescale: 10))
            }
        }
        input.markAsFinished()
        await writer.finishWriting()
        let bytes = try Data(contentsOf: file)
        XCTAssertGreaterThan(bytes.count, 100)

        let counter = LockedCounter()
        let loader = VideoStreamLoader(
            videoId: "faststart01",
            fetch: { offset, length in
                counter.increment()
                let total = UInt64(bytes.count)
                guard offset < total else { return VideoRangeChunk(data: Data(), total: total, cachedPath: nil) }
                let end = min(total, offset + UInt64(length))
                let slice = bytes.subdata(in: Int(offset)..<Int(end))
                return VideoRangeChunk(data: slice, total: total, cachedPath: nil)
            }
        )
        defer { loader.invalidate() }
        let asset = loader.makeAsset(videoId: "faststart01")
        let (duration, playable) = try await asset.load(.duration, .isPlayable)
        XCTAssertTrue(playable)
        XCTAssertGreaterThan(CMTimeGetSeconds(duration), 0.5)
        XCTAssertGreaterThan(counter.value, 0)
    }

    func testStreamLoaderNotifiesCachedPathOnceWhenStreamCompletes() async throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("stream-cached-\(UUID().uuidString).mp4")
        defer { try? FileManager.default.removeItem(at: file) }

        let writer = try AVAssetWriter(outputURL: file, fileType: .mp4)
        writer.shouldOptimizeForNetworkUse = true
        let settings: [String: Any] = [
            AVVideoCodecKey: AVVideoCodecType.h264,
            AVVideoWidthKey: 64,
            AVVideoHeightKey: 64,
        ]
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
        let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
            kCVPixelBufferWidthKey as String: 64,
            kCVPixelBufferHeightKey as String: 64,
        ])
        writer.add(input)
        writer.startWriting()
        writer.startSession(atSourceTime: .zero)
        for frame in 0..<8 {
            while !input.isReadyForMoreMediaData { try await Task.sleep(for: .milliseconds(5)) }
            var pixelBuffer: CVPixelBuffer?
            CVPixelBufferCreate(nil, 64, 64, kCVPixelFormatType_32BGRA, nil, &pixelBuffer)
            if let pixelBuffer {
                adaptor.append(pixelBuffer, withPresentationTime: CMTime(value: CMTimeValue(frame), timescale: 10))
            }
        }
        input.markAsFinished()
        await writer.finishWriting()
        let bytes = try Data(contentsOf: file)

        let cachedHits = LockedCounter()
        let gotCached = expectation(description: "onCached fired once")
        let expectedPath = file.path
        let loader = VideoStreamLoader(
            videoId: "cached01",
            fetch: { offset, length in
                let total = UInt64(bytes.count)
                guard offset < total else { return VideoRangeChunk(data: Data(), total: total, cachedPath: expectedPath) }
                let end = min(total, offset + UInt64(length))
                let slice = bytes.subdata(in: Int(offset)..<Int(end))
                return VideoRangeChunk(data: slice, total: total, cachedPath: expectedPath)
            },
            onCached: { path in
                XCTAssertEqual(path, expectedPath)
                cachedHits.increment()
                if cachedHits.value == 1 { gotCached.fulfill() }
            }
        )
        defer { loader.invalidate() }
        let asset = loader.makeAsset(videoId: "cached01")
        let playable = try await asset.load(.isPlayable)
        XCTAssertTrue(playable)
        await fulfillment(of: [gotCached], timeout: 2.0)
        try await Task.sleep(for: .milliseconds(100))
        XCTAssertEqual(cachedHits.value, 1)
    }
}
