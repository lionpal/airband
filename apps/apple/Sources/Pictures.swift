// Pictures that come with a message: a row of small ones under the text, and a full-screen view with zoom.
// The Rust core fetches each picture once and keeps it as a file; what is shown here is decoded from that file
// at the size it is drawn, so a row of screenshots costs a few hundred kilobytes of memory and not tens of megabytes.
// A video shows as its first frame in the row and plays in the full-screen view, from the file the core says.
import AVFoundation
import ImageIO
import SwiftUI
#if os(iOS)
import UIKit
#endif

enum PictureLoader {
    private static let cache: NSCache<NSString, UIImage> = {
        let c = NSCache<NSString, UIImage>()
        c.totalCostLimit = 24 * 1024 * 1024
        return c
    }()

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
}

/// One picture at a given size: grey until it has been fetched and decoded.
struct PictureImage: View {
    @EnvironmentObject var model: RadioModel
    let m: ChatMessage
    let p: ChatPicture
    /// The long side to decode at, in pixels.
    let side: CGFloat
    var fill = true
    @State private var image: UIImage?

    var body: some View {
        ZStack {
            if let image {
                Image(uiImage: image).resizable().aspectRatio(contentMode: fill ? .fill : .fit)
            } else {
                Palette.raised
                Image(systemName: "photo").font(.system(size: 20)).foregroundStyle(Palette.quiet)
            }
        }
        // one of his own: the phone's picture of it, from the first frame; otherwise fetched from his computer
        .onAppear { if p.onPhone == nil { model.loadPicture(m, p) } }
        .task(id: p.onPhone ?? model.pictureFiles[p.id]) {
            guard let path = p.onPhone ?? model.pictureFiles[p.id] else { return }
            let side = side
            image = await Task.detached(priority: .userInitiated) { PictureLoader.image(path, side: side) }.value
        }
    }
}

/// The pictures of one message in a row. Tap one to see it full screen.
struct PictureStrip: View {
    @EnvironmentObject var model: RadioModel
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
        HStack(spacing: 8) {
            ForEach(still ? Array(m.pictures.prefix(3)) : m.pictures, id: \.id) { p in
                Button { viewing = Viewing(id: p.id) } label: {
                    PictureImage(m: m, p: p, side: 720)
                        .frame(width: still ? min(width(p), 96) : width(p), height: height).clipShape(RoundedRectangle(cornerRadius: 14))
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
        .fullScreenCover(item: $viewing) { v in PictureViewer(m: m, start: v.id).environmentObject(model) }
    }
}

/// Full screen: swipe between a message's pictures, pinch or double-tap to zoom, drag to move around; a tap, or a
/// swipe up or down, closes it.
struct PictureViewer: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject var model: RadioModel
    let m: ChatMessage
    @State var start: String
    /// How far he has dragged the picture away, up or down. The chat comes through behind as it goes.
    @State private var pull: CGFloat = 0
    /// The file of the picture he is drawing on, once he turned the pen on.
    @State private var marking: String?
    /// How far he has dragged the pictures sideways, and how wide one is: a phone's pages.
    @State private var slide: CGFloat = 0
    @State private var width: CGFloat = 0
    private var index: Int { m.pictures.firstIndex { $0.id == start } ?? 0 }
    private var listening: Bool { model.listening }
    private var away: Double { min(abs(pull) / 260, 1) }
    /// The file of the picture shown, when it is a picture (not a video) the phone has: the computer's copy, or
    /// for one of his own the phone's.
    private var drawable: String? {
        guard let p = m.pictures.first(where: { $0.id == start }), p.video == nil else { return nil }
        return model.pictureFiles[p.id] ?? p.onPhone
    }

    /// Which of the message's pictures is shown, for VoiceOver and the UI test: "2 of 4".
    private var place: String {
        "\(index + 1) of \(m.pictures.count)"
    }

    var body: some View {
        // with the pen on: that picture alone, drawn on; Done puts the picture with his lines in the tray
        if let marking {
            MarkupScreen(path: marking, drawing: true, close: { dismiss() }) { drawn in model.attach(drawn: drawn) }
        } else {
            viewer
        }
    }

    private var viewer: some View {
        ZStack(alignment: .topTrailing) {
            Color.black.opacity(1 - 0.75 * away).ignoresSafeArea()
            #if os(iOS)
            // the pictures side by side, the one shown filling the screen. Not a paged TabView: its scrolling gave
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
            .ignoresSafeArea()
            .accessibilityElement(children: .contain).accessibilityIdentifier("viewer").accessibilityValue(place)
            .overlay(alignment: .bottom) {
                if m.pictures.count > 1 {
                    HStack(spacing: 7) {
                        ForEach(m.pictures.indices, id: \.self) { i in
                            Circle().fill(.white.opacity(i == index ? 0.9 : 0.35)).frame(width: 7, height: 7)
                        }
                    }
                    .padding(.bottom, 4).opacity(1 - away).accessibilityHidden(true)
                }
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
            Button { dismiss() } label: {
                Image(systemName: "xmark").font(.system(size: 15, weight: .bold)).foregroundStyle(.white)
                    .frame(width: 38, height: 38).background(.white.opacity(0.18), in: Circle())
                    .frame(width: 52, height: 52)
            }
            .buttonStyle(.plain).padding(.trailing, 10).padding(.top, 4).accessibilityLabel("Close").tip("Close").opacity(1 - away)
            if let drawable {
                Button { marking = drawable } label: { ViewerGlyph(symbol: "pencil.tip") }
                    .buttonStyle(.plain).padding(.leading, 10).padding(.top, 4).accessibilityLabel("Draw").tip("Draw").opacity(1 - away)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        // the talk button is here too: he looks at the picture and says what he thinks, and it goes to the agent
        // that sent it
        .overlay(alignment: .bottom) {
            VStack(spacing: 8) {
                Text(listening ? (model.hearing.isEmpty ? "listening" : model.hearing) : "tell \(m.from)").font(.system(size: 14, weight: .medium)).foregroundStyle(.white.opacity(0.7))
                    .lineLimit(2).truncationMode(.head).multilineTextAlignment(.center).padding(.horizontal, 24)
                Button { Task { await model.talk(about: m) } } label: {
                    Image(systemName: listening ? "arrow.up" : "mic.fill").font(.system(size: 28, weight: .semibold)).foregroundStyle(Palette.ground)
                        .frame(width: 76, height: 76).background(listening ? Palette.signal : Palette.ink, in: Circle())
                }
                .buttonStyle(.plain).accessibilityLabel(listening ? "Send what you said" : "Talk to \(m.from) about this picture").tip(listening ? "Send what you said" : "Talk to \(m.from) about this picture")
            }
            .padding(.bottom, 26).opacity(1 - away)
        }
        .presentationBackground(.clear)
        // on a Mac, Escape closes it
        .closesOnEscape { dismiss() }
        .preferredColorScheme(.dark)
    }

    /// One picture or video, as big as the screen.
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
        PictureImage(m: m, p: p, side: 1600, fill: false)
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

/// A video, full screen: its first frame while the file is fetched from his computer, with how much has come,
/// then the video, playing from the start, with its sound as the phone plays sound. A tap plays or pauses it;
/// below it, the button that does the same and the bar to move through it. A swipe up or down closes the viewer,
/// as for a picture.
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
    @State private var playing = false
    /// Where in it the player is, and how long it is, in seconds.
    @State private var at: Double = 0
    @State private var length: Double = 0
    @State private var scrubbing = false
    @State private var watch: Any?

    /// The file it plays from: the one on the phone, or the one the core has fetched.
    private var file: String? {
        if case .here(let path) = model.view.videos[video.id] { return path }
        return nil
    }

    var body: some View {
        ZStack {
            if let player {
                PlayerSurface(player: player)
            } else {
                PictureImage(m: m, p: p, side: 1600, fill: false)
                switch model.view.videos[video.id] {
                case .loading(let got):
                    ZStack {
                        Circle().stroke(.white.opacity(0.3), lineWidth: 3)
                        Circle().trim(from: 0, to: got).stroke(.white, style: StrokeStyle(lineWidth: 3, lineCap: .round)).rotationEffect(.degrees(-90))
                    }
                    .frame(width: 44, height: 44).animation(.linear(duration: 0.25), value: got)
                    .accessibilityLabel("Loading the video")
                case .failed(let why):
                    VStack(spacing: 10) {
                        Text(why).font(.system(size: 14)).foregroundStyle(.white).multilineTextAlignment(.center)
                        Button("Try again") { model.openVideo(m, video) }.font(.system(size: 15, weight: .semibold)).foregroundStyle(.white).buttonStyle(.plain)
                    }
                    .padding(16).background(.black.opacity(0.6), in: RoundedRectangle(cornerRadius: 14)).padding(.horizontal, 32)
                default:
                    EmptyView()
                }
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
            if player != nil {
                HStack(spacing: 12) {
                    Button { toggle() } label: {
                        Image(systemName: playing ? "pause.fill" : "play.fill").font(.system(size: 18, weight: .semibold)).foregroundStyle(.white).frame(width: 44, height: 44)
                    }
                    .buttonStyle(.plain).accessibilityLabel(playing ? "Pause" : "Play").tip(playing ? "Pause" : "Play")
                    Text(time(at)).font(.system(size: 12, weight: .medium).monospacedDigit()).foregroundStyle(.white.opacity(0.8))
                    Slider(value: $at, in: 0...max(length, 0.1)) { editing in
                        scrubbing = editing
                        if !editing { player?.seek(to: CMTime(seconds: at, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero) }
                    }
                    .tint(.white)
                    .onChange(of: at) { _, now in
                        if scrubbing { player?.seek(to: CMTime(seconds: now, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero) }
                    }
                    Text(time(length)).font(.system(size: 12, weight: .medium).monospacedDigit()).foregroundStyle(.white.opacity(0.8))
                }
                .padding(.horizontal, 16).padding(.bottom, 150).opacity(1 - min(abs(pull) / 260, 1))
            }
        }
        .onAppear {
            model.openVideo(m, video)
            if let file { start(file) }
        }
        .onChange(of: file) { _, now in if let now, player == nil { start(now) } }
        .onChange(of: current) { _, now in
            if now { player?.play(); playing = player != nil } else { player?.pause(); playing = false }
        }
        .onDisappear { stop() }
        .onReceive(NotificationCenter.default.publisher(for: AVPlayerItem.didPlayToEndTimeNotification)) { note in
            // at its end it waits at the start, to play again
            guard let item = note.object as? AVPlayerItem, item == player?.currentItem else { return }
            playing = false
            player?.seek(to: .zero)
        }
    }

    private func start(_ path: String) {
        let player = AVPlayer(url: URL(fileURLWithPath: path))
        length = p.seconds ?? 0
        watch = player.addPeriodicTimeObserver(forInterval: CMTime(seconds: 0.25, preferredTimescale: 600), queue: .main) { now in
            MainActor.assumeIsolated {
                if !scrubbing { at = max(0, CMTimeGetSeconds(now)) }
                if let d = player.currentItem?.duration, d.isNumeric, CMTimeGetSeconds(d) > 0 { length = CMTimeGetSeconds(d) }
            }
        }
        self.player = player
        if current {
            player.play()
            playing = true
        }
    }

    private func stop() {
        if let watch { player?.removeTimeObserver(watch) }
        watch = nil
        player?.pause()
        player = nil
        playing = false
    }

    private func toggle() {
        guard let player else { return }
        if playing { player.pause() } else { player.play() }
        playing.toggle()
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
