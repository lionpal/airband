import AVFoundation
import Foundation
import UniformTypeIdentifiers

/// One byte range returned by a streaming video source.
struct VideoRangeChunk: Sendable {
    let data: Data
    let total: UInt64
    let cachedPath: String?
}

/// Feeds `AVURLAsset` byte ranges over Airband's encrypted link so fast-start MP4/MOV files begin playing
/// after the first few 120 KiB chunks instead of waiting for the full file download, while still supporting
/// random-access seeking and trailing-`moov` files.
final class VideoStreamLoader: NSObject, AVAssetResourceLoaderDelegate, @unchecked Sendable {
    static let scheme = "airband-video"
    /// Size of a single initial header probe chunk (matches `airband_core::radio::PICTURE_PART`).
    static let headerChunkSize: UInt32 = 120 * 1024
    /// Maximum bytes asked per slice call during sequential streaming (2 parts).
    static let streamSliceSize: UInt32 = 240 * 1024

    static func url(for videoId: String) -> URL {
        URL(string: "\(scheme)://video/\(videoId).mp4")!
    }

    /// Sniffs the Apple UTI from the ISO Base Media `ftyp` header so AVFoundation picks the right demuxer.
    static func contentType(forHeader bytes: Data) -> String {
        let b = [UInt8](bytes.prefix(16))
        guard b.count >= 12 else { return UTType.mpeg4Movie.identifier }
        if b[4] == 0x66, b[5] == 0x74, b[6] == 0x79, b[7] == 0x70 {
            let brand = String(decoding: b[8..<12], as: UTF8.self)
            if brand == "qt  " { return UTType.quickTimeMovie.identifier }
            if brand == "M4V " { return "com.apple.m4v-video" }
        }
        return UTType.mpeg4Movie.identifier
    }

    let delegateQueue: DispatchQueue
    private let workerQueue = DispatchQueue(label: "dev.airband.video.stream", qos: .userInitiated, attributes: .concurrent)
    private let fetch: @Sendable (UInt64, UInt32) throws -> VideoRangeChunk
    private let onCancel: @Sendable () -> Void
    private let onCached: @MainActor (String) -> Void
    private let onError: @MainActor (String) -> Void

    private let lock = NSLock()
    private var invalidated = false
    private var reportedError = false
    private var nextToken: UInt64 = 0
    /// Active requests keyed by object identity with a monotonic token so a freed/reused
    /// `AVAssetResourceLoadingRequest` address can never inherit a prior request's cancellation state.
    private var activeRequests: [ObjectIdentifier: (token: UInt64, request: AVAssetResourceLoadingRequest)] = [:]
    private var cachedContentType: String?
    private var cachedTotal: UInt64?
    private var cachedFilePath: String?

    init(
        videoId: String,
        fetch: @escaping @Sendable (UInt64, UInt32) throws -> VideoRangeChunk,
        onCancel: @escaping @Sendable () -> Void = {},
        onCached: @escaping @MainActor (String) -> Void = { _ in },
        onError: @escaping @MainActor (String) -> Void = { _ in }
    ) {
        self.delegateQueue = DispatchQueue(label: "dev.airband.video.loader.\(videoId)")
        self.fetch = fetch
        self.onCancel = onCancel
        self.onCached = onCached
        self.onError = onError
        super.init()
    }

    /// Creates an `AVURLAsset` backed by this streaming loader. Callers must retain `self` alongside the player
    /// because `AVAssetResourceLoader` keeps only a weak reference to its delegate.
    func makeAsset(videoId: String) -> AVURLAsset {
        let asset = AVURLAsset(url: Self.url(for: videoId))
        asset.resourceLoader.setDelegate(self, queue: delegateQueue)
        return asset
    }

    /// Stops all active range reads and cancels background read-ahead in the core.
    func invalidate() {
        let pending: [AVAssetResourceLoadingRequest]
        lock.lock()
        invalidated = true
        pending = activeRequests.values.map { $0.request }
        activeRequests.removeAll()
        lock.unlock()

        let cancelCore = onCancel
        workerQueue.async { cancelCore() }
        delegateQueue.async {
            let err = CocoaError(.userCancelled)
            for req in pending where !req.isFinished && !req.isCancelled {
                req.finishLoading(with: err)
            }
        }
    }

    // MARK: - AVAssetResourceLoaderDelegate

    private struct DataRequestSpec: Sendable {
        let requestedStart: UInt64
        let initialCursor: UInt64
        let requestedLength: UInt64
        let toEnd: Bool
    }

    func resourceLoader(_ resourceLoader: AVAssetResourceLoader, shouldWaitForLoadingOfRequestedResource loadingRequest: AVAssetResourceLoadingRequest) -> Bool {
        let key = ObjectIdentifier(loadingRequest)
        let token: UInt64
        lock.lock()
        if invalidated {
            lock.unlock()
            return false
        }
        nextToken &+= 1
        token = nextToken
        activeRequests[key] = (token, loadingRequest)
        lock.unlock()

        // Snapshot request metadata on delegateQueue so workerQueue never reads AVFoundation properties off-queue.
        let wantsInfo = loadingRequest.contentInformationRequest != nil
        let dataSpec = loadingRequest.dataRequest.map {
            DataRequestSpec(
                requestedStart: UInt64(max(0, $0.requestedOffset)),
                initialCursor: UInt64(max(0, $0.currentOffset)),
                requestedLength: UInt64(max(0, $0.requestedLength)),
                toEnd: $0.requestsAllDataToEndOfResource
            )
        }

        workerQueue.async { [weak self] in
            self?.serve(loadingRequest, key: key, token: token, wantsInfo: wantsInfo, dataSpec: dataSpec)
        }
        return true
    }

    func resourceLoader(_ resourceLoader: AVAssetResourceLoader, didCancel loadingRequest: AVAssetResourceLoadingRequest) {
        let key = ObjectIdentifier(loadingRequest)
        lock.lock()
        if activeRequests[key]?.request === loadingRequest {
            activeRequests.removeValue(forKey: key)
        }
        lock.unlock()
    }

    // MARK: - Range Serving

    private func isDead(_ key: ObjectIdentifier, token: UInt64) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        return invalidated || activeRequests[key]?.token != token
    }

    private func snapshotMeta() -> (type: String?, total: UInt64?) {
        lock.lock()
        defer { lock.unlock() }
        return (cachedContentType, cachedTotal)
    }

    private func saveMeta(type: String? = nil, total: UInt64? = nil) {
        lock.lock()
        if let type { cachedContentType = type }
        if let total { cachedTotal = total }
        lock.unlock()
    }

    private func recordCachedPath(_ path: String?) {
        guard let path else { return }
        lock.lock()
        let first = cachedFilePath == nil
        if first { cachedFilePath = path }
        lock.unlock()
        if first {
            let notify = onCached
            Task { @MainActor in notify(path) }
        }
    }

    private func serve(
        _ request: AVAssetResourceLoadingRequest,
        key: ObjectIdentifier,
        token: UInt64,
        wantsInfo: Bool,
        dataSpec: DataRequestSpec?
    ) {
        defer {
            lock.lock()
            if activeRequests[key]?.token == token {
                activeRequests.removeValue(forKey: key)
            }
            lock.unlock()
        }
        do {
            var headChunk: VideoRangeChunk?
            if wantsInfo {
                var (uti, total) = snapshotMeta()
                if uti == nil || total == nil {
                    let first = try fetch(0, Self.headerChunkSize)
                    recordCachedPath(first.cachedPath)
                    let detected = Self.contentType(forHeader: first.data)
                    saveMeta(type: detected, total: first.total)
                    uti = detected
                    total = first.total
                    headChunk = first
                }
                guard !isDead(key, token: token) else { return }
                let resolvedType = uti ?? UTType.mpeg4Movie.identifier
                let resolvedTotal = total ?? 0
                delegateQueue.sync {
                    guard !self.isDead(key, token: token), !request.isCancelled, !request.isFinished,
                          let info = request.contentInformationRequest else { return }
                    info.contentType = resolvedType
                    info.contentLength = Int64(resolvedTotal)
                    info.isByteRangeAccessSupported = true
                }
            }

            if let spec = dataSpec {
                let requestedStart = spec.requestedStart
                var cursor = spec.initialCursor
                var total = snapshotMeta().total

                // Reuse the already-fetched chunk 0 when serving an initial header/probe range starting inside it.
                if let head = headChunk, cursor < UInt64(head.data.count) {
                    total = head.total
                    let end = spec.toEnd
                        ? head.total
                        : min(head.total, requestedStart &+ spec.requestedLength)
                    let avail = min(end, UInt64(head.data.count))
                    if avail > cursor {
                        let lo = head.data.startIndex + Int(cursor)
                        let hi = head.data.startIndex + Int(avail)
                        let piece = head.data.subdata(in: lo..<hi)
                        let responded = delegateQueue.sync { () -> Bool in
                            guard !self.isDead(key, token: token), !request.isCancelled, !request.isFinished,
                                  let dataRequest = request.dataRequest else { return false }
                            dataRequest.respond(with: piece)
                            return true
                        }
                        guard responded else { return }
                        cursor = avail
                    }
                }

                // If `total` wasn't learned from `contentInformationRequest`, fetch one slice at `cursor` to discover it.
                var targetEnd: UInt64
                if let total {
                    targetEnd = spec.toEnd
                        ? total
                        : min(total, requestedStart &+ spec.requestedLength)
                } else {
                    targetEnd = spec.toEnd
                        ? UInt64.max
                        : requestedStart &+ spec.requestedLength
                }

                while cursor < targetEnd {
                    guard !isDead(key, token: token) else { return }
                    let remaining = targetEnd - cursor
                    let want = UInt32(min(remaining, UInt64(Self.streamSliceSize)))
                    let slice = try fetch(cursor, want)
                    recordCachedPath(slice.cachedPath)
                    saveMeta(total: slice.total)
                    if spec.toEnd {
                        targetEnd = slice.total
                    } else {
                        targetEnd = min(slice.total, requestedStart &+ spec.requestedLength)
                    }
                    guard !slice.data.isEmpty else { break }
                    let piece: Data
                    if cursor + UInt64(slice.data.count) > targetEnd {
                        let keep = Int(max(0, Int64(targetEnd) - Int64(cursor)))
                        piece = slice.data.prefix(keep)
                    } else {
                        piece = slice.data
                    }
                    guard !piece.isEmpty else { break }
                    let responded = delegateQueue.sync { () -> Bool in
                        guard !self.isDead(key, token: token), !request.isCancelled, !request.isFinished,
                              let dataRequest = request.dataRequest else { return false }
                        dataRequest.respond(with: piece)
                        return true
                    }
                    guard responded else { return }
                    cursor += UInt64(piece.count)
                }
            }

            delegateQueue.sync {
                guard !self.isDead(key, token: token), !request.isCancelled, !request.isFinished else { return }
                request.finishLoading()
            }
        } catch {
            guard !isDead(key, token: token) else { return }
            let message = RadioModel.words(for: error, else: "The video could not be loaded.")
            delegateQueue.sync {
                guard !self.isDead(key, token: token), !request.isCancelled, !request.isFinished else { return }
                request.finishLoading(with: error)
            }
            lock.lock()
            let shouldReport = !reportedError
            reportedError = true
            lock.unlock()
            if shouldReport {
                let notify = onError
                Task { @MainActor in notify(message) }
            }
        }
    }
}
