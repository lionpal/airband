// The few pieces of UIKit the shared screens name, said in AppKit's words on a Mac: pictures, colours, fonts and
// the clipboard. Each does what the phone's does for the way the screens use it, and no more. What only a phone
// has (the car, haptics, background time) is not here: the screens leave it out on a Mac (`#if os(iOS)`).
import AppKit
import AVFoundation
import SwiftUI

typealias UIImage = NSImage
typealias UIColor = NSColor
typealias UIFont = NSFont
typealias UIBezierPath = NSBezierPath

extension NSImage {
    convenience init(cgImage: CGImage) {
        self.init(cgImage: cgImage, size: NSSize(width: cgImage.width, height: cgImage.height))
    }
    var cgImage: CGImage? { cgImage(forProposedRect: nil, context: nil, hints: nil) }
    /// Pixels to a point, as the phone's picture says it: what its first bitmap holds over its size.
    var scale: CGFloat {
        guard size.width > 0, let rep = representations.first, rep.pixelsWide > 0 else { return 1 }
        return CGFloat(rep.pixelsWide) / size.width
    }
    func pngData() -> Data? { bitmap?.representation(using: .png, properties: [:]) }
    func jpegData(compressionQuality: CGFloat) -> Data? { bitmap?.representation(using: .jpeg, properties: [.compressionFactor: compressionQuality]) }
    private var bitmap: NSBitmapImageRep? { cgImage.map(NSBitmapImageRep.init(cgImage:)) }
}

extension NSColor {
    static var tertiarySystemFill: NSColor { .quaternaryLabelColor }
    static var secondarySystemBackground: NSColor { .controlBackgroundColor }
    static var systemBackground: NSColor { .windowBackgroundColor }
}

extension Image {
    init(uiImage: NSImage) { self.init(nsImage: uiImage) }
}

extension Color {
    init(uiColor: NSColor) { self.init(nsColor: uiColor) }
}

/// How a picture is drawn: at how many pixels to a point.
final class UIGraphicsImageRendererFormat {
    var scale: CGFloat = NSScreen.main?.backingScaleFactor ?? 2
    static func `default`() -> UIGraphicsImageRendererFormat { UIGraphicsImageRendererFormat() }
}

/// Draws a picture of a given size, at once, into a bitmap: the phone's renderer, for the screens that make
/// their own (a badge, a smaller photo). The origin is at the bottom left, as AppKit's is; what the screens draw
/// with it fills the picture or sits in its middle, so it comes out the same.
final class UIGraphicsImageRenderer {
    let size: CGSize
    let format: UIGraphicsImageRendererFormat
    init(size: CGSize, format: UIGraphicsImageRendererFormat = .default()) {
        self.size = size
        self.format = format
    }

    struct Context {
        let cgContext: CGContext
        func fill(_ rect: CGRect) { NSBezierPath(rect: rect).fill() }
    }

    func image(_ draw: (Context) -> Void) -> NSImage {
        let width = max(1, Int((size.width * format.scale).rounded())), height = max(1, Int((size.height * format.scale).rounded()))
        guard let cg = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return NSImage(size: size) }
        cg.scaleBy(x: format.scale, y: format.scale)
        let previous = NSGraphicsContext.current
        NSGraphicsContext.current = NSGraphicsContext(cgContext: cg, flipped: false)
        draw(Context(cgContext: cg))
        NSGraphicsContext.current = previous
        guard let made = cg.makeImage() else { return NSImage(size: size) }
        return NSImage(cgImage: made, size: size)
    }
}

extension NSBezierPath {
    convenience init(roundedRect rect: CGRect, cornerRadius: CGFloat) {
        self.init(roundedRect: rect, xRadius: cornerRadius, yRadius: cornerRadius)
    }
}

/// The clipboard, as the screens read and write it.
struct UIPasteboard {
    static let general = UIPasteboard()
    private var board: NSPasteboard { .general }
    var changeCount: Int { board.changeCount }
    var string: String? {
        get { board.string(forType: .string) }
        nonmutating set {
            board.clearContents()
            if let newValue { board.setString(newValue, forType: .string) }
        }
    }
    /// Whether it holds text or a link, read from what kinds it holds and not from what it says.
    var hasStrings: Bool { board.types?.contains(.string) == true }
    var hasURLs: Bool { board.types?.contains(.URL) == true }
}

/// What only a phone's screens say, taken as a Mac says it: a cover over the whole screen is a sheet over the
/// window, its buttons drawn as the window's are, and a navigation bar's title has the one way it is shown.
extension View {
    func fullScreenCover<Content: View>(isPresented: Binding<Bool>, onDismiss: (() -> Void)? = nil, @ViewBuilder content: @escaping () -> Content) -> some View {
        sheet(isPresented: isPresented, onDismiss: onDismiss) { content().windowButtons() }
    }
    func fullScreenCover<Item: Identifiable, Content: View>(item: Binding<Item?>, onDismiss: (() -> Void)? = nil, @ViewBuilder content: @escaping (Item) -> Content) -> some View {
        sheet(item: item, onDismiss: onDismiss) { content($0).windowButtons() }
    }
    func navigationBarTitleDisplayMode(_ mode: NavigationBarItem.TitleDisplayMode) -> some View { self }
    /// A Mac's text fields never capitalise by themselves.
    func textInputAutocapitalization(_ style: TextInputAutocapitalization?) -> some View { self }
}

struct TextInputAutocapitalization {
    static let never = TextInputAutocapitalization()
}

enum NavigationBarItem {
    enum TitleDisplayMode { case automatic, inline, large }
}

/// A video's picture and nothing else, filling its space at the video's own shape: an AppKit view with the
/// player's layer, where the phone has a UIKit one.
struct VideoSurface: NSViewRepresentable {
    let player: AVPlayer
    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        let layer = AVPlayerLayer(player: player)
        layer.videoGravity = .resizeAspect
        view.layer = layer
        view.wantsLayer = true
        return view
    }
    func updateNSView(_ view: NSView, context: Context) { (view.layer as? AVPlayerLayer)?.player = player }
}

/// Whether he asked for less motion, from the Mac's own setting.
enum UIAccessibility {
    static var isReduceMotionEnabled: Bool { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }
}
