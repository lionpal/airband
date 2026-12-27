import Photos
import PhotosUI
import UniformTypeIdentifiers
import SwiftUI
#if os(iOS)
import UIKit
#endif

/// The two tiles in the + panel, side by side: his photos, and any file (Files on a phone, an open panel on a Mac).
struct AttachTiles: View {
    let done: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            AttachPicker(done: done) {
                // the whole name where it fits, the short one on a narrow phone
                AttachTileLabel(symbol: "photo.on.rectangle.angled") {
                    ViewThatFits(in: .horizontal) { Text("Photo or video"); Text("Photos") }
                }
            }
            .accessibilityLabel("Photo or video")
            FilePicker(done: done) {
                AttachTileLabel(symbol: "doc") { Text("File") }
            }
            .accessibilityLabel("File")
        }
    }
}

/// How a tile in the + panel looks: its symbol and its name, half the panel wide.
private struct AttachTileLabel<Name: View>: View {
    let symbol: String
    @ViewBuilder var name: () -> Name

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: symbol).font(.system(size: 18, weight: .semibold))
            name().font(.system(size: 16, weight: .semibold)).lineLimit(1)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 16).frame(maxWidth: .infinity, minHeight: 54)
        .background(Palette.raised, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Palette.read.opacity(0.55), lineWidth: 1))
        .contentShape(RoundedRectangle(cornerRadius: 16))
    }
}

/// Opens the system's file picker from whatever it is given to look like (Files on a phone, an open panel on a
/// Mac), for any kind of file, as many at once as the photo picker takes, and adds what he picks to what he is
/// about to say. `done` runs once something has been added.
struct FilePicker<Label: View>: View {
    @EnvironmentObject var model: RadioModel
    @State private var picking = false
    var done: () -> Void = {}
    @ViewBuilder var label: () -> Label

    var body: some View {
        #if os(iOS)
        Button(action: {
            FilesPicker.open(many: Prepare.rules.mostAtOnce > 1) { urls in
                model.attach(files: urls)
                done()
            }
        }, label: label)
        .buttonStyle(.plain)
        #else
        Button(action: { picking = true }, label: label)
            .buttonStyle(.plain)
            .fileImporter(isPresented: $picking, allowedContentTypes: [.item], allowsMultipleSelection: Prepare.rules.mostAtOnce > 1) { result in
                guard case .success(let urls) = result, !urls.isEmpty else { return }
                model.attach(files: urls)
                done()
            }
        #endif
    }
}

#if os(iOS)
/// Files, on a phone: the system's document picker, opened to hand over the file he picks where it is, not a
/// copy of it. Opened by SwiftUI's file importer, the picker downloaded a file that was only in iCloud before it
/// let go, and on a poor connection failed inside itself with an alert of its own (NSFileProviderErrorDomain
/// -5009, iCloud not reached) and nothing reached the app. Handed the file where it is, the app gets it at once,
/// puts it in the tray and downloads it itself (`Prepare.copy`), with a tap to try again when that fails.
@MainActor enum FilesPicker {
    /// The picker's delegate, held while it is open: the picker keeps only a weak hold on it.
    private static var showing: Delegate?

    static func open(many: Bool, picked: @escaping ([URL]) -> Void) {
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: false)
        picker.allowsMultipleSelection = many
        let delegate = Delegate { urls in
            showing = nil
            if !urls.isEmpty { picked(urls) }
        }
        picker.delegate = delegate
        guard let top = top() else { return }
        showing = delegate
        top.present(picker, animated: true)
    }

    /// What is showing at the front of the window he is using, to open the picker over.
    static func top() -> UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let windows = scenes.filter { $0.activationState == .foregroundActive }.flatMap(\.windows) + scenes.flatMap(\.windows)
        guard var top = (windows.first(where: \.isKeyWindow) ?? windows.first)?.rootViewController else { return nil }
        while let next = top.presentedViewController, !next.isBeingDismissed { top = next }
        return top
    }

    private final class Delegate: NSObject, UIDocumentPickerDelegate {
        let done: ([URL]) -> Void
        init(_ done: @escaping ([URL]) -> Void) { self.done = done }
        func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) { done(urls) }
        func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) { done([]) }
    }
}
#endif

#if os(iOS)
/// In-process recent-photos store backed by `PHCachingImageManager` and `PHPhotoLibraryChangeObserver`.
/// Replaces Apple's out-of-process `PhotosPicker(.inline)` on iOS, which cold-starts an ExtensionKit XPC view on
/// every `+` tap and frequently hangs indefinitely on "Loading...". Pre-warms thumbnails in memory while authorized
/// so opening `+` shows recent screenshots and photos on the first frame.
@MainActor final class RecentPhotos: NSObject, ObservableObject, PHPhotoLibraryChangeObserver {
    static let shared = RecentPhotos()
    private static let maxCount = 24
    private static let thumbPixels = CGSize(width: 184, height: 184)

    @Published private(set) var status: PHAuthorizationStatus = PHPhotoLibrary.authorizationStatus(for: .readWrite)
    @Published private(set) var assets: [PHAsset] = []
    @Published private(set) var thumbs: [String: UIImage] = [:]

    private let manager = PHCachingImageManager()
    private var fetchResult: PHFetchResult<PHAsset>?
    private var observing = false
    private var loading = false

    private override init() { super.init() }

    /// Start observing and pre-warming thumbnails once the user has granted Full or Limited photo access.
    func warm() {
        let now = PHPhotoLibrary.authorizationStatus(for: .readWrite)
        if status != now { status = now }
        guard now == .authorized || now == .limited else { return }
        if !observing {
            PHPhotoLibrary.shared().register(self)
            observing = true
        }
        if assets.isEmpty && !loading { reload() }
    }

    func requestAccess() {
        PHPhotoLibrary.requestAuthorization(for: .readWrite) { [weak self] newStatus in
            DispatchQueue.main.async {
                guard let self else { return }
                self.status = newStatus
                if newStatus == .authorized || newStatus == .limited {
                    self.warm()
                    self.reload()
                }
            }
        }
    }

    func reload() {
        guard !loading else { return }
        loading = true
        let allowVideo = Prepare.rules.kinds.contains(.video)
        let allowPhoto = Prepare.rules.kinds.contains(.photo)
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let opts = PHFetchOptions()
            opts.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: false)]
            opts.fetchLimit = Self.maxCount
            if allowPhoto && allowVideo {
                opts.predicate = NSPredicate(format: "mediaType == %d OR mediaType == %d", PHAssetMediaType.image.rawValue, PHAssetMediaType.video.rawValue)
            } else if allowPhoto {
                opts.predicate = NSPredicate(format: "mediaType == %d", PHAssetMediaType.image.rawValue)
            } else if allowVideo {
                opts.predicate = NSPredicate(format: "mediaType == %d", PHAssetMediaType.video.rawValue)
            }
            let result = PHAsset.fetchAssets(with: opts)
            var list: [PHAsset] = []
            list.reserveCapacity(result.count)
            result.enumerateObjects { asset, _, _ in list.append(asset) }
            DispatchQueue.main.async {
                guard let self else { return }
                self.loading = false
                self.fetchResult = result
                self.assets = list
                let keep = Set(list.map(\.localIdentifier))
                self.thumbs = self.thumbs.filter { keep.contains($0.key) }
                let req = PHImageRequestOptions()
                req.deliveryMode = .opportunistic
                req.resizeMode = .fast
                req.isNetworkAccessAllowed = true
                self.manager.stopCachingImagesForAllAssets()
                self.manager.startCachingImages(for: list, targetSize: Self.thumbPixels, contentMode: .aspectFill, options: req)
                for asset in list {
                    let id = asset.localIdentifier
                    self.manager.requestImage(for: asset, targetSize: Self.thumbPixels, contentMode: .aspectFill, options: req) { [weak self] image, _ in
                        guard let image else { return }
                        DispatchQueue.main.async {
                            guard let self, self.assets.contains(where: { $0.localIdentifier == id }) else { return }
                            self.thumbs[id] = image
                        }
                    }
                }
            }
        }
    }

    nonisolated func photoLibraryDidChange(_ changeInstance: PHChange) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            if let existing = self.fetchResult, changeInstance.changeDetails(for: existing) == nil { return }
            self.reload()
        }
    }
}

/// Recent photos & videos across the top of the + panel on iOS, rendered directly from in-process PhotoKit
/// thumbnails so opening + is instant and never hangs on an out-of-process picker.
struct RecentStrip: View {
    @ObservedObject private var recent = RecentPhotos.shared
    let done: () -> Void

    var body: some View {
        Group {
            switch recent.status {
            case .authorized, .limited:
                if !recent.assets.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        LazyHStack(spacing: 6) {
                            ForEach(recent.assets, id: \.localIdentifier) { asset in
                                Button {
                                    RadioModel.shared.attach(asset: asset)
                                    done()
                                } label: {
                                    ZStack(alignment: .bottomTrailing) {
                                        if let img = recent.thumbs[asset.localIdentifier] {
                                            Image(uiImage: img).resizable().aspectRatio(contentMode: .fill)
                                        } else {
                                            Palette.raised
                                        }
                                        if asset.mediaType == .video {
                                            Text(Duration.seconds(asset.duration).formatted(.time(pattern: .minuteSecond)))
                                                .font(.system(size: 10, weight: .semibold))
                                                .foregroundStyle(.white)
                                                .padding(.horizontal, 5).padding(.vertical, 2)
                                                .background(.black.opacity(0.6), in: Capsule())
                                                .padding(4)
                                        }
                                    }
                                    .frame(width: 84, height: 84)
                                    .clipShape(RoundedRectangle(cornerRadius: 12))
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel(asset.mediaType == .video ? "Recent video" : "Recent photo")
                            }
                            if recent.status == .limited {
                                Button {
                                    if let top = FilesPicker.top() {
                                        PHPhotoLibrary.shared().presentLimitedLibraryPicker(from: top)
                                    }
                                } label: {
                                    VStack(spacing: 4) {
                                        Image(systemName: "plus").font(.system(size: 18, weight: .semibold))
                                        Text("More").font(.system(size: 11, weight: .medium))
                                    }
                                    .foregroundStyle(Palette.soft)
                                    .frame(width: 68, height: 84)
                                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 12))
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel("Select more photos")
                            }
                        }
                        .padding(.horizontal, 2)
                    }
                    .frame(height: 88)
                }
            case .notDetermined:
                Button { recent.requestAccess() } label: {
                    HStack(spacing: 10) {
                        Image(systemName: "photo.stack").font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.soft)
                        Text("Show recent photos").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink)
                        Spacer(minLength: 0)
                        Text("Allow").font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.signal)
                    }
                    .padding(.horizontal, 16).frame(maxWidth: .infinity, minHeight: 48)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 16))
                    .contentShape(RoundedRectangle(cornerRadius: 16))
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("allow-recent-photos")
            default:
                EmptyView()
            }
        }
        .onAppear { recent.warm() }
    }
}
#else
/// His photos, newest first, as a grid across the top of the + panel on macOS (no sandbox entitlement needed).
struct RecentStrip: View, Equatable {
    nonisolated static func == (a: RecentStrip, b: RecentStrip) -> Bool { true }
    @State private var picked: [PhotosPickerItem] = []
    let done: () -> Void

    var body: some View {
        PhotosPicker(
            selection: $picked,
            maxSelectionCount: Int(Prepare.rules.recentAtOnce),
            selectionBehavior: .continuous,
            matching: Prepare.picks,
            photoLibrary: .shared()
        ) {}
            .photosPickerStyle(.inline)
            .photosPickerAccessoryVisibility(.hidden, edges: .all)
            .photosPickerDisabledCapabilities([.search, .collectionNavigation, .stagingArea, .selectionActions])
            .frame(maxWidth: .infinity)
            .frame(height: 92)
            .clipShape(RoundedRectangle(cornerRadius: 16))
            .transaction { $0.animation = nil }
            .onChange(of: picked) { _, items in
                guard !items.isEmpty else { return }
                RadioModel.shared.attach(items)
                picked = []
                done()
            }
    }
}
#endif

/// Opens the photo picker from whatever it is given to look like, and adds what he picks to what he is
/// about to say. `done` runs once something has been added.
struct AttachPicker<Label: View>: View {
    @EnvironmentObject var model: RadioModel
    @State private var picked: [PhotosPickerItem] = []
    var done: () -> Void = {}
    @ViewBuilder var label: () -> Label

    var body: some View {
        PhotosPicker(selection: $picked, maxSelectionCount: Int(Prepare.rules.mostAtOnce), matching: Prepare.picks, label: label)
            .buttonStyle(.plain)
            .onChange(of: picked) { _, items in
                guard !items.isEmpty else { return }
                model.attach(items)
                picked = []
                done()
            }
    }
}

/// A round button that opens the photo picker and nothing else: for adding to what he is saying while the
/// microphone is open.
struct AttachButton: View {
    var body: some View {
        AttachPicker {
            Image(systemName: "photo.on.rectangle.angled").font(.system(size: 19, weight: .semibold)).foregroundStyle(Palette.ink)
                .frame(width: 56, height: 56).frosted(Circle())
        }
        .accessibilityLabel("Attach a photo or a video")
    }
}

struct PlusButtonLabel: View {
    let open: Bool
    var body: some View {
        Image(systemName: "plus").font(.system(size: 24, weight: .semibold))
            .foregroundStyle(open ? Palette.ground : Palette.ink).rotationEffect(.degrees(open ? 45 : 0))
            .frame(width: 56, height: 56).background { if open { Circle().fill(Palette.ink) } }.frosted(Circle(), shown: !open)
    }
}

extension Prepare {
    /// What the system's picker offers: the kinds the core says he can attach. Cached once so SwiftUI never
    /// sees a changed filter value and resets an open inline `PhotosPicker`.
    static let picks: PHPickerFilter = .any(of: rules.kinds.map { kind in
        switch kind {
        case .photo: .images
        case .video: .videos
        }
    })
}
