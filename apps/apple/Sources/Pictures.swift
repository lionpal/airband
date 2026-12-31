// Pictures that come with a message: a row of small ones under the text, and a full-screen view with zoom.
// The Rust core fetches each picture once and keeps it as a file; what is shown here is decoded from that file
// at the size it is drawn, so a row of screenshots costs a few hundred kilobytes of memory and not tens of megabytes.
// A video shows as its first frame in the row and plays in the full-screen view, from the file the core says.
import AVFoundation
import Combine
import ImageIO
import SwiftUI
#if os(iOS)
import UIKit
#endif

/// Decoded frames and per-frame delays of an animated GIF (or other multi-frame image), kept under a bounded
/// memory budget so animated pictures play smoothly in both the strip and full-screen viewer on iOS and macOS.
final class AnimatedPicture: @unchecked Sendable {
    let frames: [UIImage]
    let delays: [TimeInterval]
    let totalDuration: TimeInterval
    let cost: Int

    init(frames: [UIImage], delays: [TimeInterval], cost: Int) {
        self.frames = frames
        self.delays = delays
        self.totalDuration = max(0.05, delays.reduce(0, +))
        self.cost = cost
    }

    func frame(at elapsed: TimeInterval) -> UIImage {
        guard frames.count > 1 else { return frames[0] }
        var t = elapsed.truncatingRemainder(dividingBy: totalDuration)
        if t < 0 { t += totalDuration }
        for (i, d) in delays.enumerated() {
            if t < d { return frames[i] }
            t -= d
        }
        return frames.last ?? frames[0]
    }
}

enum PictureLoader {
    private static let cache: NSCache<NSString, UIImage> = {
        let c = NSCache<NSString, UIImage>()
        c.totalCostLimit = 24 * 1024 * 1024
        return c
    }()

    private static let animatedCache: NSCache<NSString, AnimatedPicture> = {
        let c = NSCache<NSString, AnimatedPicture>()
        c.totalCostLimit = 32 * 1024 * 1024
        return c
    }()

    /// Decode a multi-frame animated image (such as an animated GIF) no larger than `side` pixels on its long side.
    /// Returns `nil` for single-frame static images so they stay on the fast `image(_:side:)` path.
    static func animated(_ path: String, side: CGFloat) -> AnimatedPicture? {
        let cappedSide = min(side, 960)
        let key = "\(path)#anim#\(Int(cappedSide))" as NSString
        if let hit = animatedCache.object(forKey: key) { return hit }
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary) else { return nil }
        let count = CGImageSourceGetCount(source)
        guard count > 1 else { return nil }
        let maxFrames = 180
        let step = max(1, (count + maxFrames - 1) / maxFrames)
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: cappedSide,
        ]
        var frames: [UIImage] = []
        var delays: [TimeInterval] = []
        var totalCost = 0
        var i = 0
        while i < count {
            if let cg = CGImageSourceCreateThumbnailAtIndex(source, i, options as CFDictionary) {
                frames.append(UIImage(cgImage: cg))
                var delay = frameDelay(source, index: i) * Double(step)
                if delay < 0.02 { delay = 0.1 }
                delays.append(delay)
                totalCost += cg.bytesPerRow * cg.height
            }
            i += step
        }
        guard frames.count > 1 else { return nil }
        let anim = AnimatedPicture(frames: frames, delays: delays, cost: totalCost)
        animatedCache.setObject(anim, forKey: key, cost: totalCost)
        return anim
    }

    private static func frameDelay(_ source: CGImageSource, index: Int) -> TimeInterval {
        guard let props = CGImageSourceCopyPropertiesAtIndex(source, index, nil) as? [CFString: Any] else { return 0.1 }
        if let gif = props[kCGImagePropertyGIFDictionary] as? [CFString: Any] {
            if let unclamped = gif[kCGImagePropertyGIFUnclampedDelayTime] as? TimeInterval, unclamped >= 0.02 { return unclamped }
            if let clamped = gif[kCGImagePropertyGIFDelayTime] as? TimeInterval, clamped >= 0.02 { return clamped }
        }
        if let webp = props[kCGImagePropertyWebPDictionary] as? [CFString: Any] {
            if let unclamped = webp[kCGImagePropertyWebPUnclampedDelayTime] as? TimeInterval, unclamped >= 0.02 { return unclamped }
            if let clamped = webp[kCGImagePropertyWebPDelayTime] as? TimeInterval, clamped >= 0.02 { return clamped }
        }
        return 0.1
    }

    /// The picture in this file, decoded no larger than `side` pixels on its long side.
    static func image(_ path: String, side: CGFloat) -> UIImage? {
        let key = "\(path)#\(Int(side))" as NSString
        if let hit = cache.object(forKey: key) { return hit }
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: side,
        ]
        guard let cg = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        let image = UIImage(cgImage: cg)
        cache.setObject(image, forKey: key, cost: cg.bytesPerRow * cg.height)
        return image
    }

    /// The picture's size in pixels, turned the way it is seen, read from the file's header alone.
    static func pixels(_ path: String) -> CGSize? {
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary),
              let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = properties[kCGImagePropertyPixelWidth] as? Int, let height = properties[kCGImagePropertyPixelHeight] as? Int
        else { return nil }
        // orientations 5 to 8 are a quarter turn: width and height swap
        let turned = ((properties[kCGImagePropertyOrientation] as? Int) ?? 1) >= 5
        return turned ? CGSize(width: height, height: width) : CGSize(width: width, height: height)
    }

    /// Of two files of the same picture, the one with more pixels; either, when there is only one.
    static func sharper(_ a: String?, _ b: String?) -> String? {
        guard let a, let b else { return a ?? b }
        func long(_ path: String) -> CGFloat { pixels(path).map { max($0.width, $0.height) } ?? 0 }
        return long(b) > long(a) ? b : a
    }

    /// The long side a picture is decoded at full screen: as large as it was sent, up to this.
    static let fullSide: CGFloat = 4096
}

extension RadioModel {
    /// The sharpest file of this picture on the phone: the photo he sent from here, or the copy fetched from his
    /// computer. Reads the files' headers: for a tap, not for drawing.
    func pictureFile(_ p: ChatPicture) -> String? {
        PictureLoader.sharper(p.onPhone, pictureFiles[p.id])
    }
}

/// Picture download paths by id, observed only by picture views so thumbnails do not redraw on every chat tick.
@MainActor final class PictureFiles: ObservableObject {
    @Published var byId: [String: String] = [:]
}

/// One picture at a given size: grey until it has been fetched and decoded.
struct PictureImage: View {
    let m: ChatMessage
    let p: ChatPicture
    /// The long side to decode at, in pixels.
    let side: CGFloat
    var fill = true
    /// Full screen: the sharpest copy there is, the phone's or his computer's (`pictureFile`).
    var full = false
    @State private var fetchedPath: String?
    @State private var image: UIImage?
    @State private var animated: AnimatedPicture?
    @State private var started = Date()

    var body: some View {
        ZStack {
            if let animated {
                TimelineView(.periodic(from: started, by: 1.0 / 30.0)) { context in
                    Image(uiImage: animated.frame(at: context.date.timeIntervalSince(started)))
                        .resizable()
                        .aspectRatio(contentMode: fill ? .fill : .fit)
                }
            } else if let image {
                Image(uiImage: image).resizable().aspectRatio(contentMode: fill ? .fill : .fit)
            } else {
                Palette.raised
                Image(systemName: "photo").font(.system(size: 20)).foregroundStyle(Palette.quiet)
            }
        }
        // one of his own: the phone's picture of it, from the first frame; otherwise fetched from his computer.
        // Full screen, his computer's copy is fetched too, and the sharper of the two shown
        .onAppear {
            fetchedPath = RadioModel.shared.pictureStore.byId[p.id]
            if p.onPhone == nil || full { RadioModel.shared.loadPicture(m, p) }
        }
        .onReceive(RadioModel.shared.pictureStore.$byId.map { $0[p.id] }.removeDuplicates()) { path in
            if fetchedPath != path { fetchedPath = path }
        }
        .task(id: [p.onPhone, fetchedPath]) {
            let (here, fetched, side, full) = (p.onPhone, fetchedPath, side, full)
            guard here != nil || fetched != nil else { return }
            let loaded: (AnimatedPicture?, UIImage?) = await Task.detached(priority: .userInitiated) {
                guard let path = full ? PictureLoader.sharper(here, fetched) : here ?? fetched else { return (nil, nil) }
                if let anim = PictureLoader.animated(path, side: side) { return (anim, nil) }
                return (nil, PictureLoader.image(path, side: side))
            }.value
            animated = loaded.0
            image = loaded.1
            if loaded.0 != nil { started = Date() }
        }
    }
}

/// The pictures of one message in a row. Tap one to see it full screen.
struct PictureStrip: View {
    let m: ChatMessage
    let height: CGFloat
    /// Laid out as wide as its pictures and no wider, without scrolling: for a few pictures that must line up
    /// with something else.
    var still = false
    @State private var viewing: Viewing?

    struct Viewing: Identifiable {
        let id: String
    }

    private func width(_ p: ChatPicture) -> CGFloat {
        let ratio = p.height > 0 ? CGFloat(p.width) / CGFloat(p.height) : 1
        // a phone screenshot is shown whole; only a very tall or very wide picture is cropped in the row
        return min(max(height * ratio, height * 0.4), height * 2.4)
    }

    private var row: some View {
        let shown = still ? Array(m.pictures.prefix(3)) : m.pictures
        let extra = m.pictures.count - shown.count
        return HStack(spacing: 8) {
            ForEach(Array(shown.enumerated()), id: \.element.id) { index, p in
                Button { viewing = Viewing(id: p.id) } label: {
                    PictureImage(m: m, p: p, side: 420)
                        .frame(width: still ? min(width(p), 96) : width(p), height: height).clipShape(RoundedRectangle(cornerRadius: 14))
                        // if a still strip is ever capped, show how many more are hidden instead of dropping them silently
                        .overlay {
                            if extra > 0, index == shown.count - 1 {
                                RoundedRectangle(cornerRadius: 14).fill(.black.opacity(0.55))
                                Text("+\(extra)").font(.system(size: 20, weight: .bold)).foregroundStyle(.white)
                            }
                        }
                        // a video of his: how long it is; on its way: how far it has got, over it
                        .overlay(alignment: .bottomTrailing) {
                            if let seconds = p.seconds {
                                Text(Duration.seconds(seconds).formatted(.time(pattern: .minuteSecond))).font(.system(size: 11, weight: .semibold)).foregroundStyle(.white)
                                    .padding(.horizontal, 5).padding(.vertical, 2).background(.black.opacity(0.5), in: Capsule()).padding(5)
                            }
                        }
                        // a video: a play mark in the middle, once it is not on its way
                        .overlay {
                            if p.video != nil, p.sent == nil {
                                Image(systemName: "play.fill").font(.system(size: 15, weight: .bold)).foregroundStyle(.white)
                                    .frame(width: 36, height: 36).background(.black.opacity(0.45), in: Circle())
                            }
                        }
                        .overlay {
                            if let sent = p.sent {
                                ZStack {
                                    Circle().stroke(.white.opacity(0.3), lineWidth: 3)
                                    Circle().trim(from: 0, to: sent).stroke(.white, style: StrokeStyle(lineWidth: 3, lineCap: .round)).rotationEffect(.degrees(-90))
                                }
                                .frame(width: 26, height: 26).animation(.linear(duration: 0.25), value: sent)
                            }
                        }
                }
                .buttonStyle(.plain).accessibilityLabel(p.video == nil ? "Picture. Opens full screen." : "Video. Plays full screen.")
            }
        }
    }

    var body: some View {
        Group {
            if still { row } else { ScrollView(.horizontal, showsIndicators: false) { row } }
        }
        .fullScreenCover(item: $viewing) { v in PictureViewer(m: m, start: v.id).environmentObject(RadioModel.shared) }
    }
}

/// Full screen: swipe between a message's pictures, pinch or double-tap to zoom, drag to move around; a tap, or a
/// swipe up or down, closes it. Its buttons are in bars of their own above and below the picture, never over it:
/// a screenshot has buttons of its own. Above, Close and the pen; below, the microphone and the keyboard, each of
/// which puts the picture (with his lines, when he drew) in the tray and starts his message about it.
struct PictureViewer: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject var model: RadioModel
    @ObservedObject private var pictures = RadioModel.shared.pictureStore
    let m: ChatMessage
    @State var start: String
    /// How far he has dragged the picture away, up or down. The chat comes through behind as it goes.
    @State private var pull: CGFloat = 0
    /// The file of the picture he is drawing on, once he turned the pen on.
    @State private var marking: String?
    /// The file Save shares: a copy of the one shown, named so the share sheet offers Save Image or Save Video.
    @State private var saving: URL?
    /// Video id the user tapped Save on while it was still streaming: shows a ring spinner around the button
    /// while the full file downloads, then opens the Save sheet automatically once ready.
    @State private var downloadingVideo: String?
    #if os(iOS)
    /// File URL to present in the system share/save sheet immediately after an on-demand video download completes.
    @State private var shareAfterDownload: URL?
    #endif
    /// How far he has dragged the pictures sideways, and how wide one is: a phone's pages.
    @State private var slide: CGFloat = 0
    @State private var width: CGFloat = 0
    private var index: Int { m.pictures.firstIndex { $0.id == start } ?? 0 }
    private var away: Double { min(abs(pull) / 260, 1) }
    /// The picture shown, when it is a picture (not a video) the phone has a file of.
    private var drawable: ChatPicture? {
        guard let p = m.pictures.first(where: { $0.id == start }), p.video == nil, p.onPhone != nil || pictures.byId[p.id] != nil else { return nil }
        return p
    }

    /// The video currently shown in the viewer, when this page is a video.
    private var currentVideo: ChatVideo? {
        m.pictures.first(where: { $0.id == start })?.video
    }

    /// True while the currently shown video is downloading in full for Save/Share.
    private var isDownloadingCurrentVideo: Bool {
        guard let video = currentVideo, saving == nil else { return false }
        if downloadingVideo == video.id { return true }
        if case .loading = model.view.videos[video.id] { return true }
        return false
    }

    /// The file of the picture or video shown, once it is on the phone: what Save gives the share sheet.
    private var shownFile: String? {
        guard let p = m.pictures.first(where: { $0.id == start }) else { return nil }
        if let video = p.video {
            if case .here(let path) = model.view.videos[video.id] { return path }
            if let onPhone = video.onPhone, FileManager.default.fileExists(atPath: onPhone) { return onPhone }
            return nil
        }
        return PictureLoader.sharper(p.onPhone, pictures.byId[p.id])
    }
    /// Which of the message's pictures is shown, for VoiceOver and the UI test: "2 of 4".
    private var place: String {
        "\(index + 1) of \(m.pictures.count)"
    }

    var body: some View {
        // with the pen on: that picture alone, drawn on; Done puts the picture with his lines in the tray
        if let marking {
            MarkupScreen(path: marking, drawing: true, close: { dismiss() }, done: { drawn in model.attach(picture: drawn, re: m.id) },
                         reply: ViewerReply(to: m) { way, drawn in reply(way, drawn: drawn) })
        } else {
            viewer
        }
    }

    /// The microphone or the keyboard: the picture in the tray as an upload, as he would pick it from his photos
    /// (`drawn`, with his lines, when he drew), the viewer closed, and the microphone open or the box up. Nothing
    /// is sent until he sends. An agent's picture: his words answer its line, as a reply to it does. One of his
    /// own: they go where his pick says.
    private func reply(_ way: ViewerReply.Way, drawn: Data? = nil) {
        if let drawn {
            model.attach(picture: drawn, re: m.id)
        } else if let path = marking ?? drawable.flatMap(model.pictureFile) {
            model.attach(pictureAt: path, re: m.id)
        }
        let re = m.his ? nil : m.id
        dismiss()
        switch way {
        case .talk: Task { await model.talk(re: re) }
        case .type:
            if let re { model.pick(re) }
            // once the viewer has gone: the box takes the keyboard only when nothing covers it
            Task {
                try? await Task.sleep(for: .milliseconds(400))
                model.typeNow = true
            }
        }
    }

    private var viewer: some View {
        VStack(spacing: 0) {
            ViewerTopBar(close: { dismiss() }) {
                // to his photos, his files, or anywhere the share sheet goes
                if let saving {
                    ShareLink(item: saving) { ViewerGlyph(symbol: "square.and.arrow.down") }
                        .buttonStyle(.plain).accessibilityLabel("Save").accessibilityIdentifier("viewer-save").tip("Save")
                } else if let video = currentVideo {
                    let downloading = isDownloadingCurrentVideo
                    Button {
                        guard !downloading else { return }
                        downloadingVideo = video.id
                        model.openVideo(m, video)
                    } label: {
                        ViewerGlyph(symbol: "square.and.arrow.down")
                            .overlay {
                                if downloading {
                                    ViewerDownloadRing()
                                }
                            }
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(downloading ? "Downloading video" : "Download and save video")
                    .accessibilityIdentifier("viewer-save")
                    .tip(downloading ? "Downloading video" : "Save")
                }
                if let drawable {
                    Button { marking = model.pictureFile(drawable) } label: { ViewerGlyph(symbol: "pencil.tip") }
                        .buttonStyle(.plain).accessibilityLabel("Draw").tip("Draw")
                }
            }
            .opacity(1 - away)
            pages
            ViewerReplyBar(reply: ViewerReply(to: m) { way, _ in reply(way) }, dots: m.pictures.count > 1 ? (m.pictures.count, index) : nil)
                .opacity(1 - away)
        }
        .task(id: shownFile) {
            let ready = shownFile.flatMap { SavedCopy.url(for: $0) }
            saving = ready
            if let ready, let video = currentVideo, downloadingVideo == video.id {
                downloadingVideo = nil
                #if os(iOS)
                shareAfterDownload = ready
                #endif
            }
        }
        .onChange(of: currentVideo.flatMap { model.view.videos[$0.id] }) { _, state in
            guard let video = currentVideo, downloadingVideo == video.id else { return }
            if case .failed(let why) = state {
                downloadingVideo = nil
                model.notice = .error(why)
            }
        }
        #if os(iOS)
        .sheet(isPresented: Binding(get: { shareAfterDownload != nil }, set: { if !$0 { shareAfterDownload = nil } })) {
            if let url = shareAfterDownload {
                VideoShareSheet(url: url)
                    .ignoresSafeArea()
            }
        }
        #endif
        .presentationBackground(.clear)
        // on a Mac, Escape closes it
        .closesOnEscape { dismiss() }
        .preferredColorScheme(.dark)
        #if os(macOS)
        // a sheet over the window, which would otherwise shrink to the picture's least size: as big as the drawing
        // screen the pen turns it into, so it does not jump when he draws
        .frame(minWidth: 720, minHeight: 560)
        #endif
    }

    /// The pictures, between the bars and inside them only.
    private var pages: some View {
        ZStack {
            Color.black.opacity(1 - 0.75 * away)
            #if os(iOS)
            // the pictures side by side, the one shown filling the space. Not a paged TabView: its scrolling gave
            // way to the drag that closes the viewer and moves a zoomed picture, so a swipe sideways did nothing
            // (141). The pages' own drag moves them along instead (`swipe`).
            GeometryReader { geo in
                HStack(spacing: 0) {
                    ForEach(Array(m.pictures.enumerated()), id: \.element.id) { i, p in
                        Group {
                            // the one shown and those either side, ready to slide in; the rest wait
                            if abs(i - index) <= 1 { page(p) } else { Color.clear }
                        }
                        .frame(width: geo.size.width, height: geo.size.height).accessibilityHidden(i != index)
                    }
                }
                .frame(width: geo.size.width, alignment: .leading)
                .offset(x: -CGFloat(index) * geo.size.width + slide)
                .onAppear { width = geo.size.width }
                .onChange(of: geo.size.width) { _, now in width = now }
            }
            #else
            // a Mac has no pages to swipe: the one he opened, and the arrows to the ones beside it
            if let p = m.pictures.first(where: { $0.id == start }) ?? m.pictures.first {
                page(p).id(p.id)
            }
            if m.pictures.count > 1 {
                HStack {
                    Button { step(-1) } label: { Image(systemName: "chevron.left") }.keyboardShortcut(.leftArrow, modifiers: [])
                        .accessibilityLabel("Previous").tip("Previous")
                    Spacer()
                    Button { step(1) } label: { Image(systemName: "chevron.right") }.keyboardShortcut(.rightArrow, modifiers: [])
                        .accessibilityLabel("Next").tip("Next")
                }
                .buttonStyle(.plain).font(.system(size: 22, weight: .semibold)).foregroundStyle(.white.opacity(0.8))
                .padding(.horizontal, 18).frame(maxHeight: .infinity)
            }
            #endif
        }
        // the pages beside the one shown, and a zoomed picture, stop at the bars
        .clipped()
        .accessibilityElement(children: .contain).accessibilityIdentifier("viewer").accessibilityValue(place)
    }

    /// One picture or video, as big as the space between the bars.
    @ViewBuilder private func page(_ p: ChatPicture) -> some View {
        if let video = p.video {
            VideoPage(m: m, p: p, video: video, current: start == p.id, pull: $pull, swipe: swipe, close: { dismiss() })
        } else {
            Zoomable(m: m, p: p, current: start == p.id, pull: $pull, swipe: swipe, close: { dismiss() })
        }
    }

    /// A drag sideways on a phone: the pictures follow his finger, held back past the first and the last, and let
    /// go a fifth of the way across, or flicked, the next or previous one comes in. A Mac moves by its arrows.
    private var swipe: Swipe {
        #if os(iOS)
        Swipe(moved: { dx in
            let edge = (index == 0 && dx > 0) || (index == m.pictures.count - 1 && dx < 0)
            slide = edge ? dx / 3 : dx
        }, ended: { dx, flung in
            let by = dx < -width * 0.2 || flung < -width * 0.5 ? 1 : dx > width * 0.2 || flung > width * 0.5 ? -1 : 0
            let to = min(max(index + by, 0), m.pictures.count - 1)
            withAnimation(.snappy) {
                start = m.pictures[to].id
                slide = 0
            }
        })
        #else
        Swipe(moved: { _ in }, ended: { _, _ in })
        #endif
    }

    #if os(macOS)
    /// The picture `by` along from the one shown, round from the last to the first.
    private func step(_ by: Int) {
        guard let i = m.pictures.firstIndex(where: { $0.id == start }) else { return }
        start = m.pictures[(i + by + m.pictures.count) % m.pictures.count].id
    }
    #endif
}

/// What the microphone and the keyboard under a picture do: start his message about it, to whom it was from.
struct ViewerReply {
    enum Way { case talk, type }
    /// Who sent the picture: the microphone says it to VoiceOver.
    let to: ChatMessage
    /// `drawn`: the picture with his lines, when he drew on it; nothing for the picture as it is.
    let start: (Way, _ drawn: Data?) -> Void
    init(to: ChatMessage, _ start: @escaping (Way, Data?) -> Void) {
        (self.to, self.start) = (to, start)
    }
}

/// The bar above a picture shown full screen: a solid strip of its own, so its buttons are never taken for the
/// picture's. Close on the left, the picture's tools on the right.
struct ViewerTopBar<Tools: View>: View {
    let close: () -> Void
    @ViewBuilder let tools: Tools

    var body: some View {
        HStack(spacing: 6) {
            Button(action: close) { ViewerGlyph(symbol: "xmark") }
                .buttonStyle(.plain).accessibilityLabel("Close").tip("Close")
            Spacer(minLength: 8)
            tools
        }
        .padding(.horizontal, 8).padding(.vertical, 2)
        .frame(maxWidth: .infinity)
        .background(Palette.ground.ignoresSafeArea(edges: .top))
        .overlay(alignment: .bottom) { Rectangle().fill(Palette.raised).frame(height: 1) }
    }
}

/// Spinning circular ring around the 40pt `ViewerGlyph` circle while a streaming video downloads in full for Save.
private struct ViewerDownloadRing: View {
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var spin = false

    var body: some View {
        ZStack {
            Circle()
                .stroke(Palette.signal.opacity(0.25), lineWidth: 2.5)
            Circle()
                .trim(from: 0, to: 0.3)
                .stroke(Palette.signal, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                .rotationEffect(.degrees(spin ? 360 : 0))
                .animation(still ? nil : .linear(duration: 0.9).repeatForever(autoreverses: false), value: spin)
        }
        .frame(width: 44, height: 44)
        .allowsHitTesting(false)
        .onAppear { spin = true }
    }
}

#if os(iOS)
private struct VideoShareSheet: UIViewControllerRepresentable {
    let url: URL
    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [url], applicationActivities: nil)
    }
    func updateUIViewController(_ vc: UIActivityViewController, context: Context) {}
}
#endif

/// The bar under a picture shown full screen: the microphone, and the keyboard to its right. With several
/// pictures, which one is shown, above them.
struct ViewerReplyBar: View {
    @EnvironmentObject var model: RadioModel
    let reply: ViewerReply
    /// How many pictures, and which is shown.
    var dots: (count: Int, shown: Int)?
    /// The listening model he chose is getting ready and nothing else can hear him: it opens nothing, and looks it.
    private var waiting: Bool { !model.micOpens && !model.listening }

    var body: some View {
        VStack(spacing: 10) {
            if let dots {
                HStack(spacing: 7) {
                    ForEach(0..<dots.count, id: \.self) { i in
                        Circle().fill(Palette.ink.opacity(i == dots.shown ? 0.9 : 0.3)).frame(width: 7, height: 7)
                    }
                }
                .accessibilityHidden(true)
            }
            HStack(spacing: 22) {
                // as wide as the keyboard, so the microphone is in the middle
                Color.clear.frame(width: 56, height: 56)
                Button {
                    if waiting { model.explainMicWait() } else { reply.start(.talk, nil) }
                } label: {
                    Image(systemName: "mic.fill").font(.system(size: 28, weight: .semibold)).foregroundStyle(waiting ? Palette.soft : Palette.ground)
                        .frame(width: 76, height: 76).background(waiting ? Palette.raised : Palette.ink, in: Circle())
                }
                .buttonStyle(.plain).accessibilityIdentifier("viewer-mic")
                .accessibilityLabel(reply.to.his ? labelWords(label: .talk) : "Talk to \(reply.to.from) about this picture")
                .tip(reply.to.his ? labelWords(label: .talk) : "Talk to \(reply.to.from) about this picture")
                Button { reply.start(.type, nil) } label: {
                    Image(systemName: "keyboard").font(.system(size: 20, weight: .semibold)).foregroundStyle(Palette.ink)
                        .frame(width: 56, height: 56).background(Palette.raised, in: Circle())
                }
                .buttonStyle(.plain).accessibilityIdentifier("viewer-type").accessibilityLabel("Type").tip("Type")
            }
        }
        .padding(.top, 12).padding(.bottom, 8)
        .frame(maxWidth: .infinity)
        .background(Palette.ground.ignoresSafeArea(edges: .bottom))
        .overlay(alignment: .top) { Rectangle().fill(Palette.raised).frame(height: 1) }
    }
}

/// What a page does with a drag sideways: hands it to the viewer, which moves the pages along.
struct Swipe {
    /// How far across, so far.
    let moved: (CGFloat) -> Void
    /// Let go: how far it went, and how far it would have gone at the speed it was let go.
    let ended: (_ moved: CGFloat, _ flung: CGFloat) -> Void
}

private struct Zoomable: View {
    let m: ChatMessage
    let p: ChatPicture
    /// It is the page shown: once it is not, it is back to its whole size.
    let current: Bool
    @Binding var pull: CGFloat
    let swipe: Swipe
    let close: () -> Void
    /// Which way this drag started: up or down takes the picture away, sideways is left to the page swipe.
    @State private var upDown: Bool?
    @State private var scale: CGFloat = 1
    @State private var settled: CGFloat = 1
    @State private var offset: CGSize = .zero
    @State private var rested: CGSize = .zero

    var body: some View {
        PictureImage(m: m, p: p, side: PictureLoader.fullSide, fill: false, full: true)
            .scaleEffect(scale).offset(offset)
            .offset(y: pull).scaleEffect(1 - min(abs(pull) / 1600, 0.12))
            .frame(maxWidth: .infinity, maxHeight: .infinity).contentShape(Rectangle())
            .gesture(MagnifyGesture().onChanged { g in scale = min(max(settled * g.magnification, 1), 6) }.onEnded { _ in
                settled = scale
                if scale == 1 { withAnimation(.snappy) { offset = .zero }; rested = .zero }
            })
            // zoomed in, a drag moves the picture. Not zoomed, a drag up or down takes it away and closes the
            // viewer, and a sideways one goes to the next or previous picture
            .simultaneousGesture(DragGesture(minimumDistance: 12).onChanged { g in
                if scale > 1 {
                    // a pinch that began as a sideways drag: the pages back where they were
                    if upDown == false { swipe.moved(0) }
                    offset = CGSize(width: rested.width + g.translation.width, height: rested.height + g.translation.height)
                } else {
                    if upDown == nil { upDown = abs(g.translation.height) > abs(g.translation.width) }
                    if upDown == true { pull = g.translation.height } else { swipe.moved(g.translation.width) }
                }
            }.onEnded { g in
                if upDown == false {
                    upDown = nil
                    swipe.ended(scale > 1 ? 0 : g.translation.width, scale > 1 ? 0 : g.predictedEndTranslation.width)
                }
                if scale > 1 { rested = offset; return }
                let going = upDown == true && (abs(pull) > 110 || abs(g.predictedEndTranslation.height) > 500)
                upDown = nil
                if going { close() } else { withAnimation(.snappy) { pull = 0 } }
            })
            .onTapGesture(count: 2) {
                withAnimation(.snappy) {
                    scale = scale > 1 ? 1 : 2.5
                    offset = .zero
                }
                settled = scale
                rested = .zero
            }
            // one tap anywhere closes it; SwiftUI waits a moment first to see whether it is the first of two
            .onTapGesture { close() }
            .onChange(of: current) { _, now in
                guard !now else { return }
                scale = 1
                settled = 1
                offset = .zero
                rested = .zero
            }
    }
}

/// A video, full screen: plays immediately from disk when already kept on this device, or streams progressively
/// over Airband's encrypted link so fast-start videos begin playing after the first few chunks while caching
/// to disk in the background. Its first frame stays visible until the first decoded frame is ready. A tap plays
/// or pauses it; below it, the button that does the same and the bar to move through it. A swipe up or down
/// closes the viewer, as for a picture.
private struct VideoPage: View {
    @EnvironmentObject var model: RadioModel
    let m: ChatMessage
    let p: ChatPicture
    let video: ChatVideo
    /// It is the page he is on: only that one plays.
    let current: Bool
    @Binding var pull: CGFloat
    let swipe: Swipe
    let close: () -> Void
    @State private var upDown: Bool?
    @State private var player: AVPlayer?
    @State private var streamLoader: VideoStreamLoader?
    @State private var cachedPath: String?
    @State private var starting = false
    @State private var playing = false
    @State private var finished = false
    @State private var buffering = false
    @State private var hasFrame = false
    @State private var loadError: String?
    /// Where in it the player is, and how long it is, in seconds.
    @State private var at: Double = 0
    @State private var length: Double = 0
    @State private var scrubbing = false
    @State private var watch: Any?
    @State private var statusWatch: NSKeyValueObservation?
    @State private var itemStatusWatch: NSKeyValueObservation?

    var body: some View {
        ZStack {
            if !hasFrame {
                PictureImage(m: m, p: p, side: 1600, fill: false)
            }
            if let player {
                PlayerSurface(player: player)
                    .opacity(hasFrame ? 1 : 0.001)
            }
            if let why = loadError {
                VStack(spacing: 10) {
                    Text(why).font(.system(size: 14)).foregroundStyle(.white).multilineTextAlignment(.center)
                    Button("Try again") { retry() }.font(.system(size: 15, weight: .semibold)).foregroundStyle(.white).buttonStyle(.plain)
                }
                .padding(16).background(.black.opacity(0.6), in: RoundedRectangle(cornerRadius: 14)).padding(.horizontal, 32)
            } else if buffering || starting {
                ProgressView()
                    .controlSize(.large)
                    .tint(.white)
                    .padding(14)
                    .background(.black.opacity(0.45), in: Circle())
                    .accessibilityLabel("Loading the video")
            }
        }
        .offset(y: pull).scaleEffect(1 - min(abs(pull) / 1600, 0.12))
        .frame(maxWidth: .infinity, maxHeight: .infinity).contentShape(Rectangle())
        // a drag up or down takes it away and closes the viewer; a sideways one goes to the next or previous
        .simultaneousGesture(DragGesture(minimumDistance: 12).onChanged { g in
            if upDown == nil { upDown = abs(g.translation.height) > abs(g.translation.width) }
            if upDown == true { pull = g.translation.height } else { swipe.moved(g.translation.width) }
        }.onEnded { g in
            if upDown == false {
                upDown = nil
                swipe.ended(g.translation.width, g.predictedEndTranslation.width)
                return
            }
            let going = upDown == true && (abs(pull) > 110 || abs(g.predictedEndTranslation.height) > 500)
            upDown = nil
            if going { close() } else { withAnimation(.snappy) { pull = 0 } }
        })
        .onTapGesture { toggle() }
        .overlay(alignment: .bottom) {
            if player != nil, loadError == nil {
                HStack(spacing: 12) {
                    Button { toggle() } label: {
                        Image(systemName: playing ? "pause.fill" : "play.fill").font(.system(size: 18, weight: .semibold)).foregroundStyle(.white).frame(width: 44, height: 44)
                    }
                    .buttonStyle(.plain).accessibilityLabel(playing ? "Pause" : "Play").tip(playing ? "Pause" : "Play")
                    Text(time(at)).font(.system(size: 12, weight: .medium).monospacedDigit()).foregroundStyle(.white.opacity(0.8))
                    Slider(value: $at, in: 0...max(length, 0.1)) { editing in
                        scrubbing = editing
                        if !editing {
                            finished = false
                            if streamLoader != nil, let path = localCachedPath {
                                switchToLocal(path, seekTo: at, play: playing)
                            } else {
                                player?.seek(to: CMTime(seconds: at, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero)
                            }
                        }
                    }
                    .tint(.white)
                    .onChange(of: at) { _, now in
                        if scrubbing {
                            finished = false
                            player?.seek(to: CMTime(seconds: now, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero)
                        }
                    }
                    Text(time(length)).font(.system(size: 12, weight: .medium).monospacedDigit()).foregroundStyle(.white.opacity(0.8))
                }
                .padding(.horizontal, 16).padding(.bottom, 12).opacity(1 - min(abs(pull) / 260, 1))
            }
        }
        .onAppear {
            if current { begin() }
        }
        .onChange(of: current) { _, now in
            if now {
                if player == nil && !starting && loadError == nil {
                    begin()
                } else if streamLoader != nil, let path = localCachedPath {
                    switchToLocal(path, seekTo: finished ? 0 : at, play: true)
                } else {
                    if finished {
                        finished = false
                        player?.seek(to: .zero, toleranceBefore: .zero, toleranceAfter: .zero)
                        at = 0
                    }
                    player?.play()
                    playing = player != nil
                }
            } else {
                player?.pause()
                playing = false
            }
        }
        .onDisappear { stop() }
        .onReceive(NotificationCenter.default.publisher(for: AVPlayerItem.didPlayToEndTimeNotification)) { note in
            // at its end it waits at the start, to play again — switching to the local file once cached so replays
            // play straight from disk instead of re-streaming through the resource loader
            guard let item = note.object as? AVPlayerItem, item == player?.currentItem else { return }
            playing = false
            finished = true
            if streamLoader != nil {
                if let path = localCachedPath {
                    switchToLocal(path, seekTo: 0, play: false)
                    return
                }
                model.cachedVideo(m, video) { path in
                    guard let path, self.streamLoader != nil else { return }
                    self.cachedPath = path
                    if !self.playing {
                        self.switchToLocal(path, seekTo: self.finished ? 0 : self.at, play: false)
                    }
                }
            }
            player?.seek(to: .zero, toleranceBefore: .zero, toleranceAfter: .zero)
            at = 0
        }
    }

    private var localCachedPath: String? {
        if let path = cachedPath, FileManager.default.fileExists(atPath: path) { return path }
        if case .here(let path) = model.view.videos[video.id], FileManager.default.fileExists(atPath: path) { return path }
        if let onPhone = video.onPhone, FileManager.default.fileExists(atPath: onPhone) { return onPhone }
        return nil
    }

    private func begin() {
        guard player == nil, !starting else { return }
        loadError = nil
        if let path = localCachedPath {
            startLocal(path)
            return
        }
        starting = true
        model.cachedVideo(m, video) { path in
            guard self.starting, self.player == nil else { return }
            self.starting = false
            if let path {
                self.startLocal(path)
            } else {
                self.startStreaming()
            }
        }
    }

    private func retry() {
        stop()
        loadError = nil
        begin()
    }

    private func startLocal(_ path: String) {
        cachedPath = path
        let item = AVPlayerItem(url: URL(fileURLWithPath: path))
        attach(item: item, loader: nil)
    }

    private func startStreaming() {
        let loader = model.makeVideoStream(
            m,
            video,
            onCached: { path in
                self.cachedPath = path
            },
            onError: { message in
                guard self.streamLoader != nil else { return }
                self.loadError = message
                self.buffering = false
                self.playing = false
            }
        )
        let asset = loader.makeAsset(videoId: video.id)
        let item = AVPlayerItem(asset: asset)
        attach(item: item, loader: loader)
    }

    /// Replaces the streaming `AVPlayerItem` with the fully cached local file so replays and scrubs never re-stream.
    private func switchToLocal(_ path: String, seekTo seconds: Double, play: Bool) {
        guard let player else {
            startLocal(path)
            return
        }
        cachedPath = path
        loadError = nil
        buffering = false
        finished = false
        let oldLoader = streamLoader
        streamLoader = nil
        oldLoader?.invalidate()
        let item = AVPlayerItem(url: URL(fileURLWithPath: path))
        observeItem(item)
        player.replaceCurrentItem(with: item)
        at = seconds
        playing = play
        if seconds > 0 {
            let target = CMTime(seconds: seconds, preferredTimescale: 600)
            player.seek(to: target, toleranceBefore: .zero, toleranceAfter: .zero) { _ in
                DispatchQueue.main.async {
                    MainActor.assumeIsolated {
                        guard self.player === player, self.playing else { return }
                        player.play()
                    }
                }
            }
        } else if play {
            player.play()
        } else {
            player.pause()
        }
    }

    private func observeItem(_ item: AVPlayerItem) {
        itemStatusWatch?.invalidate()
        itemStatusWatch = item.observe(\.status, options: [.initial, .new]) { observed, _ in
            let status = observed.status
            let duration = observed.duration
            let errText = observed.error?.localizedDescription
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    guard self.player?.currentItem === observed else { return }
                    if status == .readyToPlay {
                        if duration.isNumeric, CMTimeGetSeconds(duration) > 0 { self.length = CMTimeGetSeconds(duration) }
                        if !self.playing { self.hasFrame = true }
                    } else if status == .failed, self.loadError == nil {
                        self.loadError = errText ?? "The video could not be played."
                        self.buffering = false
                        self.playing = false
                    }
                }
            }
        }
    }

    private func attach(item: AVPlayerItem, loader: VideoStreamLoader?) {
        let player = AVPlayer(playerItem: item)
        length = p.seconds ?? 0
        buffering = loader != nil
        hasFrame = false
        finished = false
        streamLoader = loader
        watch = player.addPeriodicTimeObserver(forInterval: CMTime(seconds: 0.25, preferredTimescale: 600), queue: .main) { now in
            MainActor.assumeIsolated {
                let secs = max(0, CMTimeGetSeconds(now))
                if !scrubbing { at = secs }
                if secs > 0 { hasFrame = true }
                if let d = player.currentItem?.duration, d.isNumeric, CMTimeGetSeconds(d) > 0 { length = CMTimeGetSeconds(d) }
            }
        }
        statusWatch = player.observe(\.timeControlStatus, options: [.initial, .new]) { p, _ in
            let status = p.timeControlStatus
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    guard self.player === p else { return }
                    self.buffering = (status == .waitingToPlayAtSpecifiedRate) && self.loadError == nil
                    if status == .playing { self.hasFrame = true }
                }
            }
        }
        observeItem(item)
        self.player = player
        if current {
            player.play()
            playing = true
        }
    }

    private func stop() {
        starting = false
        statusWatch?.invalidate()
        statusWatch = nil
        itemStatusWatch?.invalidate()
        itemStatusWatch = nil
        if let watch { player?.removeTimeObserver(watch) }
        watch = nil
        player?.pause()
        player?.replaceCurrentItem(with: nil)
        player = nil
        streamLoader?.invalidate()
        streamLoader = nil
        cachedPath = nil
        at = 0
        playing = false
        finished = false
        buffering = false
        hasFrame = false
    }

    private func toggle() {
        guard let player else { return }
        if playing {
            player.pause()
            playing = false
            return
        }
        if streamLoader != nil, let path = localCachedPath {
            switchToLocal(path, seekTo: finished ? 0 : at, play: true)
            return
        }
        if finished {
            finished = false
            at = 0
            playing = true
            player.seek(to: .zero, toleranceBefore: .zero, toleranceAfter: .zero) { _ in
                DispatchQueue.main.async {
                    MainActor.assumeIsolated {
                        guard self.player === player, self.playing else { return }
                        player.play()
                    }
                }
            }
            return
        }
        player.play()
        playing = true
    }

    private func time(_ seconds: Double) -> String {
        Duration.seconds(seconds.isFinite ? seconds : 0).formatted(.time(pattern: .minuteSecond))
    }
}

#if os(iOS)
/// The picture a player draws, filling its space at the video's own shape.
private struct PlayerSurface: UIViewRepresentable {
    let player: AVPlayer
    final class Surface: UIView {
        override static var layerClass: AnyClass { AVPlayerLayer.self }
        var playerLayer: AVPlayerLayer? { layer as? AVPlayerLayer }
    }
    func makeUIView(context: Context) -> Surface {
        let view = Surface()
        view.playerLayer?.videoGravity = .resizeAspect
        view.playerLayer?.player = player
        return view
    }
    func updateUIView(_ view: Surface, context: Context) { view.playerLayer?.player = player }
}
#else
/// On a Mac: the same, an AppKit view with the player's layer (Mac/Kit.swift).
private typealias PlayerSurface = VideoSurface
#endif

/// The web addresses that go with a message. One whose maker's tool said what it is (a pull request, a
/// published page) is a card: what it is called and what kind of thing it is. Any other is a small button
/// called by the site it goes to. Every kind is drawn the same way from what the core says; there is no list
/// of kinds here. A tap opens the address, which the phone hands to the app that owns such addresses when it
/// is installed, and to the browser otherwise.
struct LinkRow: View {
    @Environment(\.openURL) private var openURL
    let m: ChatMessage

    private var made: [ChatLink] { m.links.filter { !$0.kind.isEmpty || !$0.title.isEmpty } }
    private var plain: [ChatLink] { m.links.filter { $0.kind.isEmpty && $0.title.isEmpty } }
    private func open(_ link: ChatLink) { if let url = URL(string: link.address) { openURL(url) } }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(made, id: \.address) { link in
                let title = link.title.isEmpty ? link.host : link.title
                Button { open(link) } label: {
                    HStack(spacing: 11) {
                        if !link.symbol.isEmpty {
                            Image(systemName: link.symbol).font(.system(size: 15, weight: .medium)).foregroundStyle(Palette.soft)
                                .frame(width: 32, height: 32).background(Palette.field, in: RoundedRectangle(cornerRadius: 9))
                        }
                        VStack(alignment: .leading, spacing: 2) {
                            Text(title).font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink).lineLimit(1)
                            if !link.kind.isEmpty { Text(link.kind).font(.system(size: 13)).foregroundStyle(Palette.quiet).lineLimit(1) }
                        }
                        Spacer(minLength: 4)
                        Image(systemName: "arrow.up.right").font(.system(size: 12, weight: .bold)).foregroundStyle(Palette.quiet)
                    }
                    .padding(.horizontal, 12).padding(.vertical, 9).frame(minHeight: 44)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 14))
                }
                .buttonStyle(.plain).accessibilityLabel("Open \([title, link.kind].filter { !$0.isEmpty }.joined(separator: ", "))")
            }
            if !plain.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(plain, id: \.address) { link in
                            Button { open(link) } label: {
                                HStack(spacing: 6) {
                                    Text(link.host.isEmpty ? "Link" : link.host).font(.system(size: 15, weight: .semibold)).lineLimit(1)
                                    Image(systemName: "arrow.up.right").font(.system(size: 12, weight: .bold))
                                }
                                .foregroundStyle(Palette.ink).padding(.horizontal, 14).frame(minHeight: 44)
                                .background(Palette.raised, in: Capsule())
                            }
                            .buttonStyle(.plain).accessibilityLabel("Open \(link.host.isEmpty ? "the link" : link.host)")
                        }
                    }
                }
            }
        }
    }
}

/// A copy of a picture or video, named with what it is, for the share sheet. The phone keeps fetched ones
/// under names of its own, and without the right extension the sheet offers no Save Image or Save Video.
enum SavedCopy {
    static func url(for path: String) -> URL? {
        let from = URL(fileURLWithPath: path)
        guard FileManager.default.fileExists(atPath: path) else { return nil }
        let known = ["jpg", "jpeg", "png", "heic", "gif", "webp", "mp4", "mov", "m4v"]
        if known.contains(from.pathExtension.lowercased()) { return from }
        guard let ext = kind(of: from) else { return from }
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("saving", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let to = dir.appendingPathComponent(from.deletingPathExtension().lastPathComponent).appendingPathExtension(ext)
        if !FileManager.default.fileExists(atPath: to.path) {
            // a hard link where it can, a copy where it cannot
            if (try? FileManager.default.linkItem(at: from, to: to)) == nil { try? FileManager.default.copyItem(at: from, to: to) }
        }
        return FileManager.default.fileExists(atPath: to.path) ? to : from
    }

    /// What the file is, from its first bytes.
    private static func kind(of url: URL) -> String? {
        guard let h = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? h.close() }
        let b = [UInt8](h.readData(ofLength: 16))
        guard b.count >= 12 else { return nil }
        if b[0] == 0xFF, b[1] == 0xD8 { return "jpg" }
        if b[0...3] == [0x89, 0x50, 0x4E, 0x47] { return "png" }
        if b[0...2] == [0x47, 0x49, 0x46] { return "gif" }
        if b[0...3] == [0x52, 0x49, 0x46, 0x46], b[8...11] == [0x57, 0x45, 0x42, 0x50] { return "webp" }
        if b[4...7] == [0x66, 0x74, 0x79, 0x70] {
            let brand = String(decoding: b[8...11], as: UTF8.self)
            if brand.hasPrefix("hei") || brand.hasPrefix("mif") { return "heic" }
            return brand == "qt  " ? "mov" : "mp4"
        }
        return nil
    }
}
