// What he attached, made ready to send: a photo or video picked, copied and shrunk, or any other file copied as
// it is, and handed to the core.
import AVFoundation
import ImageIO
import Photos
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
import UIKit
#endif

/// A photo, video or other file he has attached and not yet sent: its small picture for the tray (or, for a file
/// with none, its name and size), and the id it travels under once the phone has made it ready to send.
struct TrayItem: Identifiable, Equatable {
    let id = UUID()
    var thumb: UIImage?
    var video = false
    /// A file sent as it is (a PDF, a zip): what it is called and how large it is, for its chip. Nothing for a
    /// photo or a video.
    var file: Picked?
    /// The app's own copy of a file he picked from Files, kept until it is sent or taken off.
    var copy: URL?
    /// The file he picked in Files, where it is (often only in iCloud), until the app has its own copy: kept so a
    /// download that failed can be tried again. Never removed by the app: it is his.
    var picked: URL?
    /// The download of a file he picked failed, and a tap tries again.
    var retries: Bool { picked != nil && failed }
    /// The id the desk gave it the moment he picked it, while the phone still makes it ready: what he sends next
    /// takes it, even before it is ready. Nothing when the desk could not take it (the tray says why).
    var attachment: String?
    /// Why the phone could not make it ready to send, in words for him.
    var why: String?
    var failed: Bool { why != nil }
    /// Which making-ready of it counts: each trim starts a new one, and only the newest is sent. One that ends
    /// after a newer one began is thrown away, however it ends.
    var making = UUID()
    /// For a video: the one he picked, kept until it is sent or taken off, so it can be trimmed again.
    var source: URL?
    /// For a video: the part of it he kept, in seconds. Nothing means all of it.
    var kept: ClosedRange<Double>?
    /// For a photo: the file made ready to send, to see full screen and draw on. Nothing until it is made.
    var photo: URL?
    let number: Int
}

/// A file he picked from Files, by what it is called and how large it is.
struct Picked: Equatable {
    let name: String
    let bytes: UInt64
    /// Its size as the system says one: "2.4 MB".
    var size: String { ByteCountFormatter.string(fromByteCount: Int64(bytes), countStyle: .file) }
}

/// A video picked from the library, copied to somewhere the app can read it.
private struct PickedMovie: Transferable {
    let url: URL
    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(contentType: .movie) { SentTransferredFile($0.url) } importing: { received in
            let copy = FileManager.default.temporaryDirectory.appendingPathComponent("picked-\(UUID().uuidString)" + Prepare.ending(received.file))
            try FileManager.default.copyItem(at: received.file, to: copy)
            return PickedMovie(url: copy)
        }
    }
}

/// Making what he picked ready to send, to the sizes, quality and names the core says (`attachRules`): a photo
/// at a size an agent can use, a video small, so neither takes long on a phone connection. Returns the file, what
/// to call it, and a small picture of it.
enum Prepare {
    static let rules = attachRules()
    /// The ending a file's name needs to say what it is, with its dot: its own, or the one its type has as the
    /// system reads it. Nothing when neither says.
    static func ending(_ file: URL) -> String {
        let own = file.pathExtension.isEmpty ? (try? file.resourceValues(forKeys: [.contentTypeKey]))?.contentType?.preferredFilenameExtension : file.pathExtension
        return own.map { "." + $0 } ?? ""
    }
    /// A photo, shrunk by the core (`shrink.rs`). JPEG and PNG it reads itself; anything else (HEIC, from the
    /// camera) is read here and its pixels handed over.
    static func photo(_ data: Data, number: Int) -> (URL, String, UIImage)? {
        guard let shrunk = shrinkPhoto(encoded: data) ?? read(data).flatMap({ shrinkPixels(rgba: $0.rgba, width: $0.width, height: $0.height, icc: $0.icc) }),
              let thumb = UIImage(data: shrunk.thumb) else { return nil }
        let name = attachName(kind: .photo, number: UInt32(number))
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString)-\(name)")
        guard (try? shrunk.jpeg.write(to: file)) != nil else { return nil }
        return (file, name, thumb)
    }

    /// `kept`: the part of the video to send, in seconds; nothing sends all of it. The picked video is left as it
    /// is, so he can trim it again.
    static func video(_ source: URL, number: Int, kept: ClosedRange<Double>? = nil) async -> Made {
        let asset = AVURLAsset(url: source)
        let name = attachName(kind: .video, number: UInt32(number))
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString)-\(name)")
        var picture: UIImage?
        let frames = AVAssetImageGenerator(asset: asset)
        frames.appliesPreferredTrackTransform = true
        frames.maximumSize = CGSize(width: Int(rules.frameSide), height: Int(rules.frameSide))
        let first = CMTime(seconds: kept?.lowerBound ?? 0, preferredTimescale: 600)
        if let frame = try? await frames.image(at: first).image, let pixels = Pixels.of(frame) {
            picture = thumbPixels(rgba: pixels.rgba, width: pixels.width, height: pixels.height, icc: pixels.icc).flatMap { UIImage(data: $0) }
        }
        // smaller first, at the size the core says; with no way to make it smaller it is not sent: the whole
        // recording never goes in its place, and the tray shows it failed
        guard let export = AVAssetExportSession(asset: asset, presetName: preset(rules.videoSize)) else { return .failure(Unmade(why: Unmade.notSmaller)) }
        export.shouldOptimizeForNetworkUse = true
        if let kept { export.timeRange = CMTimeRange(start: first, end: CMTime(seconds: kept.upperBound, preferredTimescale: 600)) }
        // one that could not be made is not sent as the whole recording: the tray shows it failed
        do { try await export.export(to: file, as: .mp4) } catch { return .failure(Unmade(why: Unmade.notSmaller)) }
        return .success((file, name, picture))
    }

    /// What came of making something ready: the file, what to call it and its small picture, or why not.
    typealias Made = Result<(URL, String, UIImage?), Unmade>
    struct Unmade: Error {
        let why: String
        static let notSmaller = "This video could not be made small enough to send."
        #if os(iOS)
        static let unread = "This could not be read on the phone."
        #else
        static let unread = "This could not be read on this Mac."
        #endif
        static let notDownloaded = "This could not be downloaded from iCloud. \(Words.tap) to try again."
        static let notOpened = "This could not be opened. \(Words.tap) to try again."
    }

    /// A file he picked from Files (or, on a Mac, an open panel), copied into a folder of the app's own so it can
    /// be read until it is sent: opened under the leave the picker gave, and read through the system's file
    /// coordination, which first downloads one that is only in iCloud (asked to start at once) and hands a
    /// package (a Keynote file) over as one zip. The copy keeps the name the coordination gives it. Waits as long
    /// as `patience` for a slow download on a poor connection, then gives up so he can try again; never blocks a
    /// thread while it waits.
    static func copy(_ picked: URL, patience: Duration = .seconds(600)) async -> Result<URL, Unmade> {
        let scoped = picked.startAccessingSecurityScopedResource()
        defer { if scoped { picked.stopAccessingSecurityScopedResource() } }
        let cloud = (try? picked.resourceValues(forKeys: [.isUbiquitousItemKey]))?.isUbiquitousItem == true
        let failed = Unmade(why: cloud ? Unmade.notDownloaded : Unmade.notOpened)
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("picked-\(UUID().uuidString)", isDirectory: true)
        guard (try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)) != nil else { return .failure(Unmade(why: Unmade.unread)) }
        // the download asked for now, so it is under way at once; the coordinated read waits for it either way
        if cloud { try? FileManager.default.startDownloadingUbiquitousItem(at: picked) }
        let coordinator = NSFileCoordinator()
        let intent = NSFileAccessIntent.readingIntent(with: picked, options: [.forUploading])
        let timeout = Task {
            try await Task.sleep(for: patience)
            coordinator.cancel()
        }
        let copied: URL? = await withCheckedContinuation { done in
            coordinator.coordinate(with: [intent], queue: reading) { refused in
                guard refused == nil else { return done.resume(returning: nil) }
                let copy = folder.appendingPathComponent(intent.url.lastPathComponent)
                done.resume(returning: (try? FileManager.default.copyItem(at: intent.url, to: copy)) != nil ? copy : nil)
            }
        }
        timeout.cancel()
        guard let copied else {
            try? FileManager.default.removeItem(at: folder)
            return .failure(failed)
        }
        return .success(copied)
    }
    /// Where a picked file is copied once the system lets it be read: off the main thread.
    private static let reading: OperationQueue = {
        let queue = OperationQueue()
        queue.qualityOfService = .userInitiated
        return queue
    }()

    /// How large a file is, as the system says, when it can say.
    static func bytes(_ file: URL) -> UInt64? {
        (try? file.resourceValues(forKeys: [.fileSizeKey]))?.fileSize.map(UInt64.init)
    }

    /// What kind of thing a file he picked is, by the type the system gives it: a photo or a video when the core
    /// makes that kind ready to send itself (`attachRules().kinds`), else a file to send as it is.
    static func kind(of type: UTType?) -> AttachKind? {
        guard let type else { return nil }
        return rules.kinds.first { kind in
            switch kind {
            case .photo: type.conforms(to: .image)
            case .video: type.conforms(to: .movie)
            }
        }
    }

    /// The system's name for a size the core says a video is made.
    private static func preset(_ size: VideoSize) -> String {
        switch size {
        case .qhd960x540: AVAssetExportPreset960x540
        }
    }

    /// A photo the core does not read, read by the system: turned the way it is to be seen, and no larger on its
    /// long side than the core sends, so a large photo is never held in memory whole.
    private static func read(_ data: Data) -> Pixels? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: Int(rules.photoLongSide),
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary).flatMap(Pixels.of)
    }

    /// A picture's pixels for the core: four bytes each (alpha multiplied in), in Display P3, which holds every
    /// colour the camera takes, with that colour profile.
    struct Pixels {
        let rgba: Data
        let width: UInt32
        let height: UInt32
        let icc: Data?
        static func of(_ image: CGImage) -> Pixels? {
            let (width, height) = (image.width, image.height)
            guard width > 0, height > 0, let space = CGColorSpace(name: CGColorSpace.displayP3) else { return nil }
            var rgba = Data(count: width * height * 4)
            let drawn = rgba.withUnsafeMutableBytes { bytes -> Bool in
                guard let context = CGContext(data: bytes.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
                context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
                return true
            }
            guard drawn else { return nil }
            return Pixels(rgba: rgba, width: UInt32(width), height: UInt32(height), icc: space.copyICCData() as Data?)
        }
    }
}

extension RadioModel {
    /// He trimmed a video in the tray: what was on its way is dropped and the part he kept is sent in its place.
    /// Trimmed twice quickly, the second trim wins: the first one's clip is thrown away when it is done, and
    /// only one is ever sent.
    @MainActor func trim(_ item: TrayItem, to range: ClosedRange<Double>?) {
        guard let i = tray.firstIndex(where: { $0.id == item.id }), let source = tray[i].source, tray[i].kept != range else { return }
        if let id = tray[i].attachment { dropUpload(id) }
        tray[i].attachment = nil
        tray[i].why = nil
        tray[i].kept = range
        tray[i].making = UUID()
        reserve(&tray[i])
        let (ident, number, making) = (item.id, item.number, tray[i].making)
        Task {
            let made = await Prepare.video(source, number: number, kept: range)
            await MainActor.run { self.prepared(ident, made, source: source, making: making) }
        }
    }

    /// What went with a message is that message's, as the desk says: it leaves the tray at once. Its files stay on
    /// the phone while the desk still holds it for that message (being made ready, on its way, or failed), and
    /// are let go of after, with the video it was trimmed from and the copy of a file from Files.
    func letGoOfSent() {
        guard !tray.isEmpty || !sentFiles.isEmpty else { return }
        // Only one the screens have shown the desk holding can have gone with a message. What the screens show
        // is worked out a moment behind what he does: one attached just now is not in it yet, and taken for
        // sent it left the tray while it was still attached, and went with his next message unseen.
        for u in view.uploads { heldSeen.insert(u.id) }
        for id in view.held { heldSeen.insert(id) }
        let sent = tray.filter { item in item.attachment.map { id in heldSeen.contains(id) && !view.uploads.contains { $0.id == id } } ?? false }
        if !sent.isEmpty {
            // in the same glide as his line coming into the chat (FeedRows), so the bar shrinking and the chat
            // moving down with it are one movement
            withAnimation(.snappy(duration: 0.3)) { tray.removeAll { item in sent.contains { $0.id == item.id } } }
            sentFiles.append(contentsOf: sent)
        }
        let done = sentFiles.filter { item in !view.held.contains(item.attachment ?? "") }
        guard !done.isEmpty else { return }
        done.forEach { item in [item.source, item.copy?.deletingLastPathComponent()].compactMap { $0 }.forEach { try? FileManager.default.removeItem(at: $0) } }
        sentFiles.removeAll { item in done.contains { $0.id == item.id } }
        // nothing waits any more: the ids seen are let go of
        if tray.isEmpty && sentFiles.isEmpty { heldSeen.removeAll() }
    }

    /// The desk gives it its id at once, while the phone makes it ready: from now on it goes with whatever he
    /// sends next, ready or not.
    func reserve(_ item: inout TrayItem, re: String? = nil) {
        do { item.attachment = try desk.attachLater(re: re, room: room, agent: only) } catch { item.why = Self.words(for: error, else: "It was not sent.") }
    }

    /// The number the next thing he attaches is called by: one past the highest in the tray, so a removal
    /// never lets two have the same name.
    private var nextNumber: Int { (tray.map(\.number).max() ?? 0) + 1 }

    /// Each item has a place in the outbox. Preparing and uploading can continue in chat.
    var trayReady: Bool {
        !tray.isEmpty && tray.allSatisfy { item in
            guard !item.failed, let id = item.attachment else { return false }
            return view.uploads.first { $0.id == id }?.state != .failed
        }
    }

    /// He picked these from his photos: each appears in the tray at once, is made ready on the phone, then sent.
    func attach(_ picked: [PhotosPickerItem]) {
        for pick in picked.prefix(room(for: picked.count)) {
            let item = newItem(video: pick.supportedContentTypes.contains { $0.conforms(to: .movie) })
            Task {
                if item.video, let movie = try? await pick.loadTransferable(type: PickedMovie.self) {
                    await ready(item, video: movie.url)
                } else {
                    await ready(item, photo: try? await pick.loadTransferable(type: Data.self))
                }
            }
        }
    }

    #if os(iOS)
    /// He tapped a recent photo or video from the in-process PhotoKit strip: show its cached thumbnail in the tray
    /// immediately while loading and shrinking the full asset off the main thread.
    func attach(asset: PHAsset) {
        guard room(for: 1) > 0 else { return }
        let isVideo = asset.mediaType == .video
        let item = newItem(video: isVideo)
        if let thumb = RecentPhotos.shared.thumbs[asset.localIdentifier], let i = tray.firstIndex(where: { $0.id == item.id }) {
            tray[i].thumb = thumb
        }
        Task.detached(priority: .userInitiated) {
            if isVideo {
                let url = await Self.loadVideoURL(asset)
                if let url {
                    await self.ready(item, video: url)
                } else {
                    await MainActor.run { self.prepared(item.id, .failure(Prepare.Unmade(why: Prepare.Unmade.unread)), source: nil, making: item.making) }
                }
            } else {
                let data = await Self.loadPhotoData(asset)
                await self.ready(item, photo: data)
            }
        }
    }

    private nonisolated static func loadPhotoData(_ asset: PHAsset) async -> Data? {
        await withCheckedContinuation { done in
            let lock = NSLock()
            var finished = false
            let opts = PHImageRequestOptions()
            opts.version = .current
            opts.deliveryMode = .highQualityFormat
            opts.isNetworkAccessAllowed = true
            PHImageManager.default().requestImageDataAndOrientation(for: asset, options: opts) { data, _, _, _ in
                lock.lock()
                let first = !finished
                finished = true
                lock.unlock()
                if first { done.resume(returning: data) }
            }
        }
    }

    private nonisolated static func loadVideoURL(_ asset: PHAsset) async -> URL? {
        let avAsset: AVAsset? = await withCheckedContinuation { done in
            let lock = NSLock()
            var finished = false
            let opts = PHVideoRequestOptions()
            opts.version = .current
            opts.deliveryMode = .highQualityFormat
            opts.isNetworkAccessAllowed = true
            PHImageManager.default().requestAVAsset(forVideo: asset, options: opts) { loaded, _, _ in
                lock.lock()
                let first = !finished
                finished = true
                lock.unlock()
                if first { done.resume(returning: loaded) }
            }
        }
        guard let avAsset else { return nil }
        if let urlAsset = avAsset as? AVURLAsset {
            let copy = FileManager.default.temporaryDirectory.appendingPathComponent("picked-\(UUID().uuidString)" + Prepare.ending(urlAsset.url))
            guard (try? FileManager.default.copyItem(at: urlAsset.url, to: copy)) != nil else { return nil }
            return copy
        }
        guard let export = AVAssetExportSession(asset: avAsset, presetName: AVAssetExportPresetPassthrough) else { return nil }
        let copy = FileManager.default.temporaryDirectory.appendingPathComponent("picked-\(UUID().uuidString).mp4")
        do {
            try await export.export(to: copy, as: .mp4)
            return copy
        } catch {
            return nil
        }
    }
    #endif

    /// He picked these in Files (on a Mac, in an open panel): as many as he can pick at once, each in the tray at
    /// once, by its name and size, while the phone downloads it when it is only in iCloud. One larger than his
    /// computer takes is refused with why before anything of it is copied. Each is copied into the app's own
    /// folder; a photo or a video then goes the way one from his photos does, when the phone can make it ready,
    /// and anything else is sent as it is, under its own name.
    func attach(files picked: [URL]) {
        for url in picked.prefix(room(for: picked.count)) {
            let scoped = url.startAccessingSecurityScopedResource()
            let values = try? url.resourceValues(forKeys: [.contentTypeKey, .fileSizeKey])
            if scoped { url.stopAccessingSecurityScopedResource() }
            if let why = values?.fileSize.flatMap({ attachRefusal(bytes: UInt64($0)) }) {
                notice = .error(why)
                continue
            }
            let kind = Prepare.kind(of: values?.contentType)
            let item = newItem(video: kind == .video, file: kind == nil ? Picked(name: url.lastPathComponent, bytes: UInt64(values?.fileSize ?? 0)) : nil, picked: url)
            get(item, from: url, kind: kind)
        }
    }

    /// He drew on a picture in the tray: the picture with his lines takes its place. The new one is given its id
    /// before the old one is let go of, so it goes to the same computer and the tray never loses a picture: when
    /// the desk will not take the new one, the old one stays as it was.
    @MainActor func markUp(_ item: TrayItem, with drawn: Data) {
        let (ident, number) = (item.id, item.number)
        Task.detached(priority: .userInitiated) {
            let made = Prepare.photo(drawn, number: number)
            await MainActor.run { self.markedUp(ident, made) }
        }
    }
    @MainActor private func markedUp(_ item: UUID, _ made: (URL, String, UIImage)?) {
        guard let made else { return notice = .error(Self.notDrawn) }
        // sent, or taken off, while it was made ready: the new one is not wanted
        guard let i = tray.firstIndex(where: { $0.id == item }) else {
            try? FileManager.default.removeItem(at: made.0)
            return
        }
        let new: String
        do { new = try desk.attachLater(re: nil, room: room, agent: only) } catch {
            try? FileManager.default.removeItem(at: made.0)
            return notice = .error(Self.words(for: error, else: Self.notDrawn))
        }
        if let old = tray[i].attachment { desk.detach(id: old) }
        tray[i].attachment = new
        tray[i].why = nil
        tray[i].making = UUID()
        prepared(item, .success((made.0, made.1, made.2)), source: nil, making: tray[i].making)
    }
    private static let notDrawn = "The drawing could not be added."

    /// A picture in the chat, as he drew on it or as it is: in the tray as a new photo, for his next message, made
    /// ready as one picked from his photos is. `re`: the message it is from, whose computer it goes to unless the
    /// tray holds something for another already.
    func attach(picture: Data, re: String?) {
        let item = newItem(video: false, re: re)
        Task { await ready(item, photo: picture) }
    }
    /// The same, from the picture's file on the phone, read off the main thread.
    func attach(pictureAt path: String, re: String?) {
        let item = newItem(video: false, re: re)
        Task {
            let data = await Task.detached(priority: .userInitiated) { try? Data(contentsOf: URL(fileURLWithPath: path)) }.value
            await ready(item, photo: data)
        }
    }

    #if DEBUG
    /// Development only: `-airband.devTray YES` puts a photo in the tray as one picked from his photos would be,
    /// for a UI test (the photo picker runs apart from the app and cannot be driven).
    func attachDevPhoto() {
        let size = CGSize(width: 1200, height: 900)
        let format = UIGraphicsImageRendererFormat.default()
        format.scale = 1
        let drawn = UIGraphicsImageRenderer(size: size, format: format).image { c in
            UIColor.systemTeal.setFill()
            c.fill(CGRect(origin: .zero, size: size))
            UIColor.white.setFill()
            c.fill(CGRect(x: 120, y: 120, width: 960, height: 120))
        }
        let item = newItem(video: false)
        Task { await ready(item, photo: drawn.pngData()) }
    }
    #endif

    /// One whose download failed, tried again: back to the spinner while the phone downloads it.
    @MainActor func getAgain(_ item: TrayItem) {
        guard let i = tray.firstIndex(where: { $0.id == item.id }), let url = tray[i].picked, tray[i].failed else { return }
        tray[i].why = nil
        tray[i].making = UUID()
        // the desk was told it could not be made: it starts again under a new id, still in the tray
        if let old = tray[i].attachment { desk.detach(id: old) }
        reserve(&tray[i])
        get(tray[i], from: url, kind: tray[i].file != nil ? nil : tray[i].video ? .video : .photo)
    }

    /// A file he picked, downloaded when it is only in iCloud and copied into the app's own folder, then made
    /// ready and sent. One that could not be got stays in the tray, to be tried again with a tap.
    private func get(_ item: TrayItem, from url: URL, kind: AttachKind?) {
        Task.detached(priority: .userInitiated) {
            let copied = await Prepare.copy(url)
            let copy = try? copied.get()
            let kept = await MainActor.run { () -> Bool in
                guard let i = self.tray.firstIndex(where: { $0.id == item.id }), self.tray[i].making == item.making else { return false }
                guard let copy else { return true }
                self.tray[i].copy = copy
                self.tray[i].picked = nil
                self.tray[i].file = self.tray[i].file.map { Picked(name: copy.lastPathComponent, bytes: Prepare.bytes(copy) ?? $0.bytes) }
                return true
            }
            guard kept, let copy else {
                // taken off while it was copied: its copy goes. Not got: it stays in the tray, to be tried again
                if let copy { try? FileManager.default.removeItem(at: copy.deletingLastPathComponent()) }
                if kept, case .failure(let unmade) = copied { await MainActor.run { self.prepared(item.id, .failure(unmade), source: nil, making: item.making) } }
                return
            }
            // its size only now known for one that was in iCloud: refused all the same
            if let why = Prepare.bytes(copy).flatMap({ attachRefusal(bytes: $0) }) {
                await MainActor.run { self.prepared(item.id, .failure(Prepare.Unmade(why: why)), source: nil, making: item.making) }
                return
            }
            switch kind {
            case .photo:
                if let data = try? Data(contentsOf: copy), let photo = Prepare.photo(data, number: item.number) {
                    await MainActor.run { self.prepared(item.id, .success((photo.0, photo.1, photo.2)), source: nil, making: item.making) }
                    return
                }
            case .video:
                if case .success(let made) = await Prepare.video(copy, number: item.number) {
                    await MainActor.run { self.prepared(item.id, .success(made), source: copy, making: item.making) }
                    return
                }
            case nil: break
            }
            // a file, or a photo or video the phone could not make ready: sent as it is
            await MainActor.run { self.asFile(item.id, copy) }
        }
    }

    /// One he picked from Files is sent as it is, under its own name, shown in the tray by its name and size.
    @MainActor private func asFile(_ item: UUID, _ copy: URL) {
        guard let i = tray.firstIndex(where: { $0.id == item }) else { return }
        tray[i].video = false
        tray[i].file = Picked(name: copy.lastPathComponent, bytes: Prepare.bytes(copy) ?? 0)
        prepared(item, .success((copy, copy.lastPathComponent, nil)), source: nil, making: tray[i].making)
    }

    /// How many of `asked` the tray still takes for this message. Said when it is fewer: the rest are not left
    /// out without a word.
    private func room(for asked: Int) -> Int {
        let most = Int(Prepare.rules.mostInMessage)
        let room = max(0, most - tray.count)
        if asked > room { notice = .error("One message takes up to \(most) files. Send the rest in the next one.") }
        return room
    }

    /// A new item in the tray, shown at once while it is made ready.
    private func newItem(video: Bool, file: Picked? = nil, picked: URL? = nil, re: String? = nil) -> TrayItem {
        var item = TrayItem(video: video, number: nextNumber)
        item.file = file
        item.picked = picked
        reserve(&item, re: re)
        tray.append(item)
        return item
    }
    /// A video of the app's own, made ready to send: the tray keeps it as the source to trim again.
    private func ready(_ item: TrayItem, video copy: URL) async {
        let made = await Prepare.video(copy, number: item.number)
        await MainActor.run { self.prepared(item.id, made, source: copy, making: item.making) }
    }
    /// A photo made ready to send, or why it was not (decoded and shrunk off the main thread).
    private func ready(_ item: TrayItem, photo data: Data?) async {
        let number = item.number
        let made: Prepare.Made = await Task.detached(priority: .userInitiated) {
            data.flatMap { Prepare.photo($0, number: number) }.map { .success(($0.0, $0.1, $0.2)) } ?? .failure(Prepare.Unmade(why: Prepare.Unmade.unread))
        }.value
        await MainActor.run { self.prepared(item.id, made, source: nil, making: item.making) }
    }
}
