// Drawing on a picture: a picture full screen, to zoom into and move around, with a pen. What he draws is
// drawn onto the picture when he is done, and that picture is the one sent: in the tray in place of the one
// he drew on, or, for a picture in the chat, as a new one in the tray for his next message.
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

/// The colours the pen draws in. Pink first: it shows on almost any picture.
enum PenColour: CaseIterable, Identifiable {
    case pink, red, yellow, green, blue, white, black
    var id: Self { self }

    var name: String {
        switch self {
        case .pink: "Pink"
        case .red: "Red"
        case .yellow: "Yellow"
        case .green: "Green"
        case .blue: "Blue"
        case .white: "White"
        case .black: "Black"
        }
    }

    /// Red, green and blue, in sRGB.
    private var rgb: (CGFloat, CGFloat, CGFloat) {
        switch self {
        case .pink: (1, 0x2D / 255, 0x95 / 255)
        case .red: (1, 0x3B / 255, 0x30 / 255)
        case .yellow: (1, 0xD6 / 255, 0x0A / 255)
        case .green: (0x30 / 255, 0xD1 / 255, 0x58 / 255)
        case .blue: (0x0A / 255, 0x84 / 255, 1)
        case .white: (1, 1, 1)
        case .black: (0, 0, 0)
        }
    }
    var color: Color { Color(.sRGB, red: rgb.0, green: rgb.1, blue: rgb.2) }
    var cg: CGColor { CGColor(srgbRed: rgb.0, green: rgb.1, blue: rgb.2, alpha: 1) }
}

/// One line he drew: its points as fractions of the picture's width and height, and its width as a fraction of
/// the picture's long side, so it lands in the same place at any size the picture is shown or sent.
struct PenStroke: Equatable {
    var points: [CGPoint]
    let colour: PenColour
    let width: CGFloat
}

enum Markup {
    /// How wide the pen draws, in points on the screen.
    static let pen: CGFloat = 5

    /// The picture in this file, no larger on its long side than a photo is sent, turned the way it is seen.
    static func picture(_ path: String) -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: Int(Prepare.rules.photoLongSide),
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }

    /// The picture with his lines drawn on it, as a JPEG, for the core to make ready as it does any photo.
    static func flatten(_ picture: CGImage, _ strokes: [PenStroke]) -> Data? {
        let (width, height) = (CGFloat(picture.width), CGFloat(picture.height))
        guard width > 0, height > 0, let space = CGColorSpace(name: CGColorSpace.displayP3),
              let context = CGContext(data: nil, width: picture.width, height: picture.height, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
        else { return nil }
        context.draw(picture, in: CGRect(x: 0, y: 0, width: width, height: height))
        context.setLineCap(.round)
        context.setLineJoin(.round)
        // the picture's origin is at its bottom left, the lines' at the top left
        func at(_ p: CGPoint) -> CGPoint { CGPoint(x: p.x * width, y: (1 - p.y) * height) }
        for stroke in strokes {
            guard let first = stroke.points.first else { continue }
            context.setStrokeColor(stroke.colour.cg)
            context.setLineWidth(stroke.width * max(width, height))
            context.beginPath()
            context.move(to: at(first))
            // one touch is a dot: a line of no length, with its round ends
            (stroke.points.count > 1 ? stroke.points.dropFirst() : [first]).forEach { context.addLine(to: at($0)) }
            context.strokePath()
        }
        guard let drawn = context.makeImage() else { return nil }
        let data = NSMutableData()
        guard let out = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(out, drawn, [kCGImageDestinationLossyCompressionQuality: 0.95] as CFDictionary)
        return CGImageDestinationFinalize(out) ? data as Data : nil
    }
}

/// A picture full screen, with the pen. Its buttons are in a bar of their own above the picture: Close on the
/// left; on the right the pen, while it is on its colour and Undo, and Done once he has drawn. Close shuts it, and
/// so does a swipe down (or up) while the pen is off, or Escape on a Mac. Pen off: pinch to zoom, drag to move
/// around. Pen on: a finger, or the mouse, draws. Done hands over the picture with his lines on it. Opened from a
/// picture in the chat (`reply`), a bar under it has the microphone and the keyboard, as the viewer has.
struct MarkupScreen: View {
    /// The picture's file.
    let path: String
    /// The pen is on from the start.
    var drawing = false
    let close: () -> Void
    let done: (Data) -> Void
    /// The microphone and the keyboard under the picture: his message about it, with his lines when he drew.
    var reply: ViewerReply?
    @EnvironmentObject var model: RadioModel
    @State private var picture: CGImage?
    @State private var strokes: [PenStroke] = []
    @State private var pen = false
    @State private var colour: PenColour = .pink
    @State private var choosing = false
    @State private var pull: CGFloat = 0
    @State private var finishing = false
    private var away: Double { min(abs(pull) / 260, 1) }

    var body: some View {
        VStack(spacing: 0) {
            VStack(spacing: 0) {
                ViewerTopBar(close: close) {
                    PenTools(drawing: $pen, colour: $colour, strokes: $strokes, choosing: $choosing)
                    if !strokes.isEmpty {
                        Button { finish() } label: {
                            Text("Done").font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ground)
                                .padding(.horizontal, 18).frame(height: 38).background(Palette.ink, in: Capsule())
                                .frame(height: 52)
                        }
                        .buttonStyle(.plain).disabled(finishing).keyboardShortcut(.defaultAction)
                    }
                }
                // the colours, in the bar under its buttons: they open there and never over the picture
                if pen && choosing {
                    PenColours(colour: $colour, choosing: $choosing)
                        .frame(maxWidth: .infinity, alignment: .trailing).padding(.horizontal, 8).padding(.bottom, 6)
                        .background(Palette.ground)
                        .overlay(alignment: .bottom) { Rectangle().fill(Palette.raised).frame(height: 1) }
                        .transition(.opacity)
                }
            }
            .animation(.snappy(duration: 0.2), value: choosing)
            .opacity(1 - away)
            ZStack {
                Color.black.opacity(1 - 0.75 * away)
                if let picture {
                    MarkupCanvas(picture: picture, strokes: $strokes, drawing: pen, colour: colour, pull: $pull, close: close)
                } else {
                    ProgressView().tint(.white).frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            // a zoomed picture stops at the bars
            .clipped()
            if let reply {
                ViewerReplyBar(reply: ViewerReply(to: reply.to) { way, _ in send(way) }).opacity(1 - away)
            }
        }
        .task {
            pen = drawing
            let path = path
            picture = await Task.detached(priority: .userInitiated) { Markup.picture(path) }.value
        }
        .presentationBackground(.clear)
        .closesOnEscape { close() }
        .preferredColorScheme(.dark)
        #if os(macOS)
        .frame(minWidth: 720, minHeight: 560)
        #endif
    }

    /// His lines drawn onto the picture, off the main thread, and handed over.
    private func finish() {
        guard let picture, !finishing else { return }
        finishing = true
        let strokes = strokes
        Task {
            let drawn = await Task.detached(priority: .userInitiated) { Markup.flatten(picture, strokes) }.value
            if let drawn { done(drawn) } else { model.notice = .error("The drawing could not be added.") }
            close()
        }
    }

    /// The microphone or the keyboard: his message about the picture, with his lines drawn on it when he drew.
    private func send(_ way: ViewerReply.Way) {
        guard let reply, !finishing else { return }
        guard let picture, !strokes.isEmpty else { return reply.start(way, nil) }
        finishing = true
        let strokes = strokes
        Task {
            let drawn = await Task.detached(priority: .userInitiated) { Markup.flatten(picture, strokes) }.value
            finishing = false
            guard let drawn else { return model.notice = .error("The drawing could not be added.") }
            reply.start(way, drawn)
        }
    }
}

/// A round symbol in a picture's bar, raised as the app's small buttons are, with a finger's worth around it to
/// hit. On: light, as a switch that is on.
struct ViewerGlyph: View {
    let symbol: String
    var on = false
    var body: some View {
        Image(systemName: symbol).font(.system(size: 15, weight: .bold)).foregroundStyle(on ? Palette.ground : Palette.ink)
            .frame(width: 40, height: 40).background(on ? Palette.ink : Palette.raised, in: Circle())
            .frame(width: 50, height: 52)
    }
}

/// The pen, and while it is on, its colour and Undo. The colour button opens the colours (`PenColours`).
private struct PenTools: View {
    @Binding var drawing: Bool
    @Binding var colour: PenColour
    @Binding var strokes: [PenStroke]
    @Binding var choosing: Bool

    var body: some View {
        HStack(spacing: 0) {
            if drawing {
                Button { _ = strokes.popLast() } label: { ViewerGlyph(symbol: "arrow.uturn.backward") }
                    .buttonStyle(.plain).disabled(strokes.isEmpty).opacity(strokes.isEmpty ? 0.4 : 1)
                    .keyboardShortcut("z", modifiers: .command).accessibilityLabel("Undo").tip("Undo")
                Button { choosing.toggle() } label: {
                    Circle().fill(colour.color).frame(width: 22, height: 22).overlay(Circle().strokeBorder(Palette.ink, lineWidth: 2))
                        .frame(width: 40, height: 40).background(Palette.raised, in: Circle()).frame(width: 50, height: 52)
                }
                .buttonStyle(.plain).accessibilityLabel("Color").accessibilityValue(colour.name).tip("Color")
            }
            Button {
                drawing.toggle()
                choosing = false
            } label: { ViewerGlyph(symbol: "pencil.tip", on: drawing) }
                .buttonStyle(.plain).accessibilityLabel("Draw").accessibilityAddTraits(drawing ? .isSelected : []).tip("Draw")
        }
        .animation(.snappy(duration: 0.2), value: drawing)
    }
}

/// The pen's colours in a row: a tap picks one and closes the row.
private struct PenColours: View {
    @Binding var colour: PenColour
    @Binding var choosing: Bool

    var body: some View {
        HStack(spacing: 2) {
            ForEach(PenColour.allCases) { c in
                Button {
                    colour = c
                    choosing = false
                } label: {
                    Circle().fill(c.color).frame(width: 28, height: 28)
                        .overlay(Circle().strokeBorder(Palette.ink, lineWidth: c == colour ? 3 : 1).opacity(c == colour ? 1 : 0.5))
                        .frame(width: 44, height: 44)
                }
                .buttonStyle(.plain).accessibilityLabel(c.name).accessibilityAddTraits(c == colour ? .isSelected : []).tip(c.name)
            }
        }
    }
}

/// The picture, fitted to the screen, with his lines over it.
private struct MarkupCanvas: View {
    let picture: CGImage
    @Binding var strokes: [PenStroke]
    let drawing: Bool
    let colour: PenColour
    @Binding var pull: CGFloat
    let close: () -> Void
    /// The line under his finger now.
    @State private var line: PenStroke?
    @State private var upDown: Bool?
    @State private var scale: CGFloat = 1
    @State private var settled: CGFloat = 1
    @State private var offset: CGSize = .zero
    @State private var rested: CGSize = .zero

    /// The picture's size, fitted whole inside `space`.
    private func fitted(in space: CGSize) -> CGSize {
        let (width, height) = (CGFloat(picture.width), CGFloat(picture.height))
        guard width > 0, height > 0, space.width > 0, space.height > 0 else { return .zero }
        let k = min(space.width / width, space.height / height)
        return CGSize(width: width * k, height: height * k)
    }

    var body: some View {
        GeometryReader { space in
            let fit = fitted(in: space.size)
            ZStack {
                Image(decorative: picture, scale: 1).resizable()
                Canvas { context, size in
                    for stroke in strokes + [line].compactMap({ $0 }) { draw(stroke, in: context, size: size) }
                }
            }
            .frame(width: fit.width, height: fit.height)
            .contentShape(Rectangle())
            // the pen: a line follows the finger, in the picture's own fractions. Zoomed in, it draws as wide on
            // the screen and so finer on the picture
            .gesture(DragGesture(minimumDistance: 0).onChanged { g in
                guard fit.width > 0, fit.height > 0 else { return }
                let p = CGPoint(x: min(max(g.location.x / fit.width, 0), 1), y: min(max(g.location.y / fit.height, 0), 1))
                if line == nil {
                    line = PenStroke(points: [p], colour: colour, width: Markup.pen / max(fit.width, fit.height) / scale)
                } else {
                    line?.points.append(p)
                }
            }.onEnded { _ in
                if let line { strokes.append(line) }
                line = nil
            }, isEnabled: drawing)
            .scaleEffect(scale).offset(offset)
            .offset(y: pull).scaleEffect(1 - min(abs(pull) / 1600, 0.12))
            .frame(width: space.size.width, height: space.size.height)
        }
        .contentShape(Rectangle())
        .gesture(MagnifyGesture().onChanged { g in scale = min(max(settled * g.magnification, 1), 6) }.onEnded { _ in
            settled = scale
            if scale == 1 { withAnimation(.snappy) { offset = .zero }; rested = .zero }
        }, isEnabled: !drawing)
        // zoomed in, a drag moves the picture; not zoomed, a drag up or down takes it away and closes it, and
        // springs back when it was not far enough
        .simultaneousGesture(DragGesture(minimumDistance: 12).onChanged { g in
            if scale > 1 {
                offset = CGSize(width: rested.width + g.translation.width, height: rested.height + g.translation.height)
            } else {
                if upDown == nil { upDown = abs(g.translation.height) > abs(g.translation.width) }
                if upDown == true { pull = g.translation.height }
            }
        }.onEnded { g in
            if scale > 1 { rested = offset; return }
            let going = upDown == true && (abs(pull) > 110 || abs(g.predictedEndTranslation.height) > 500)
            upDown = nil
            if going { close() } else { withAnimation(.snappy) { pull = 0 } }
        }, isEnabled: !drawing)
        .simultaneousGesture(TapGesture(count: 2).onEnded {
            withAnimation(.snappy) {
                scale = scale > 1 ? 1 : 2.5
                offset = .zero
            }
            settled = scale
            rested = .zero
        }, isEnabled: !drawing)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Picture")
        .accessibilityValue(strokes.isEmpty ? "" : strokes.count == 1 ? "1 line drawn" : "\(strokes.count) lines drawn")
        .accessibilityIdentifier("markup")
    }

    private func draw(_ stroke: PenStroke, in context: GraphicsContext, size: CGSize) {
        guard let first = stroke.points.first else { return }
        let width = stroke.width * max(size.width, size.height)
        func at(_ p: CGPoint) -> CGPoint { CGPoint(x: p.x * size.width, y: p.y * size.height) }
        if stroke.points.count == 1 {
            let c = at(first)
            context.fill(Path(ellipseIn: CGRect(x: c.x - width / 2, y: c.y - width / 2, width: width, height: width)), with: .color(stroke.colour.color))
            return
        }
        var path = Path()
        path.addLines(stroke.points.map(at))
        context.stroke(path, with: .color(stroke.colour.color), style: StrokeStyle(lineWidth: width, lineCap: .round, lineJoin: .round))
    }
}
