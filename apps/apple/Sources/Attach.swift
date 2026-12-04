import PhotosUI
import SwiftUI
#if os(iOS)
import UIKit
#endif

/// The tile in the + panel that opens his photos.
struct AttachTile: View {
    let done: () -> Void

    var body: some View {
        AttachPicker(done: done) {
            HStack(spacing: 10) {
                Image(systemName: "photo.on.rectangle.angled").font(.system(size: 18, weight: .semibold))
                Text("Photo or video").font(.system(size: 16, weight: .semibold))
                Spacer()
                Image(systemName: "plus").font(.system(size: 14, weight: .bold)).foregroundStyle(Palette.quiet)
            }
            .padding(.horizontal, 16).frame(maxWidth: .infinity, minHeight: 54)
            .background(Palette.raised, in: RoundedRectangle(cornerRadius: 16))
            .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Palette.read.opacity(0.55), lineWidth: 1))
        }
    }
}

/// His photos, newest first, as a grid across the top of the + panel that fills its place and scrolls: the
/// system's own picker, embedded, which draws its square cells, the mark on one picked and a video's length. It
/// runs apart from the app and hands over only what he taps, so nothing is asked of him to see his library;
/// for the same reason how many columns it has is the system's to say. A tap attaches that one at once, the
/// way one picked from the whole library is. Its place is the same size from the first frame.
struct RecentStrip: View {
    @EnvironmentObject var model: RadioModel
    @State private var picked: [PhotosPickerItem] = []
    let done: () -> Void

    var body: some View {
        PhotosPicker(selection: $picked, maxSelectionCount: Int(Prepare.rules.recentAtOnce), selectionBehavior: .continuous, matching: Prepare.picks) {}
            .photosPickerStyle(.inline)
            .photosPickerAccessoryVisibility(.hidden, edges: .all)
            .photosPickerDisabledCapabilities([.search, .collectionNavigation, .stagingArea, .selectionActions])
            .frame(height: 92)
            .clipShape(RoundedRectangle(cornerRadius: 16))
            .onChange(of: picked) { _, items in
                guard !items.isEmpty else { return }
                model.attach(items)
                picked = []
                done()
            }
    }
}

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
    /// What the system's picker offers: the kinds the core says he can attach.
    static var picks: PHPickerFilter {
        .any(of: rules.kinds.map { kind in
            switch kind {
            case .photo: .images
            case .video: .videos
            }
        })
    }
}
