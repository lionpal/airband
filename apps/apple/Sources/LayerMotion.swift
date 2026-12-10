// Small marks that move for as long as they are on screen: the working line's three dots, the ring going out from
// a dot whose team is at work, the caret after the words in a bubble. Each is a Core Animation layer that the
// system animates by itself, on its own render server, once it has been told how. Drawn by SwiftUI instead, with a
// TimelineView or a repeatForever animation, every frame of them redrew the screen: with something always at work
// that was the screen drawn 60 or 120 times a second for as long as the app was open, and most of its battery.
import SwiftUI
import QuartzCore
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// A view that is one layer, set up by `build` with its sublayers and their animations. Built again only when its
/// size changes, so what is moving never jumps back to its start. With Reduce Motion on, `build` is told to keep
/// everything still.
struct LayerMotion: View {
    let build: (_ layer: CALayer, _ bounds: CGRect, _ still: Bool) -> Void
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        Host(build: build, still: still).allowsHitTesting(false).accessibilityHidden(true)
    }

    #if os(iOS)
    private struct Host: UIViewRepresentable {
        let build: (CALayer, CGRect, Bool) -> Void
        let still: Bool
        func makeUIView(context: Context) -> MotionView { MotionView() }
        func updateUIView(_ view: MotionView, context: Context) { view.set(build, still: still) }
    }
    final class MotionView: UIView {
        private var build: ((CALayer, CGRect, Bool) -> Void)?
        private var still = false
        private var builtFor: (CGRect, Bool)?
        override init(frame: CGRect) {
            super.init(frame: frame)
            backgroundColor = .clear
            isUserInteractionEnabled = false
        }
        required init?(coder: NSCoder) { nil }
        func set(_ build: @escaping (CALayer, CGRect, Bool) -> Void, still: Bool) {
            self.build = build
            if still != self.still { self.still = still; builtFor = nil }
            setNeedsLayout()
        }
        override func layoutSubviews() {
            super.layoutSubviews()
            guard let build, bounds.width > 0, builtFor.map({ $0.0 != bounds || $0.1 != still }) ?? true else { return }
            builtFor = (bounds, still)
            layer.sublayers?.forEach { $0.removeFromSuperlayer() }
            build(layer, bounds, still)
        }
    }
    #else
    private struct Host: NSViewRepresentable {
        let build: (CALayer, CGRect, Bool) -> Void
        let still: Bool
        func makeNSView(context: Context) -> MotionView { MotionView() }
        func updateNSView(_ view: MotionView, context: Context) { view.set(build, still: still) }
    }
    final class MotionView: NSView {
        private var build: ((CALayer, CGRect, Bool) -> Void)?
        private var still = false
        private var builtFor: (CGRect, Bool)?
        override init(frame: CGRect) {
            super.init(frame: frame)
            wantsLayer = true
        }
        required init?(coder: NSCoder) { nil }
        // drawn top down, as the phone's are
        override var isFlipped: Bool { true }
        func set(_ build: @escaping (CALayer, CGRect, Bool) -> Void, still: Bool) {
            self.build = build
            if still != self.still { self.still = still; builtFor = nil }
            needsLayout = true
        }
        override func layout() {
            super.layout()
            guard let build, let layer, bounds.width > 0, builtFor.map({ $0.0 != bounds || $0.1 != still }) ?? true else { return }
            builtFor = (bounds, still)
            layer.sublayers?.forEach { $0.removeFromSuperlayer() }
            build(layer, bounds, still)
        }
    }
    #endif
}

extension LayerMotion {
    /// A colour as a layer takes it.
    static func cg(_ colour: Color) -> CGColor {
        #if os(iOS)
        UIColor(colour).cgColor
        #else
        NSColor(colour).cgColor
        #endif
    }

    /// An animation that goes on for as long as its layer is there, the app sent away and brought back included.
    static func forever(_ animation: CAAnimation) -> CAAnimation {
        animation.repeatCount = .infinity
        animation.isRemovedOnCompletion = false
        return animation
    }

    /// Three dots that rise and brighten in turn, each a third of a beat after the one before.
    static func dots(colour: Color, size: CGFloat = 5, gap: CGFloat = 4, beat: Double = 1.2) -> LayerMotion {
        LayerMotion { layer, bounds, still in
            let y = bounds.midY
            for i in 0..<3 {
                let dot = CALayer()
                dot.backgroundColor = cg(colour)
                dot.cornerRadius = size / 2
                dot.bounds = CGRect(x: 0, y: 0, width: size, height: size)
                dot.position = CGPoint(x: size / 2 + CGFloat(i) * (size + gap), y: y)
                dot.opacity = still ? 0.68 : 0.35
                layer.addSublayer(dot)
                guard !still else { continue }
                let rise = CABasicAnimation(keyPath: "position.y")
                rise.fromValue = y
                rise.toValue = y - 2
                let light = CABasicAnimation(keyPath: "opacity")
                light.fromValue = 0.35
                light.toValue = 1
                let both = CAAnimationGroup()
                both.animations = [rise, light]
                both.duration = beat / 2
                both.autoreverses = true
                both.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
                // each one a third of a beat behind the one before
                both.timeOffset = (beat - Double(i) * beat / 3).truncatingRemainder(dividingBy: beat)
                dot.add(forever(both), forKey: "beat")
            }
        }
    }

    /// A ring going out from a dot of this diameter and fading as it goes.
    static func ring(colour: Color, diameter: CGFloat = 8, width: CGFloat = 2) -> LayerMotion {
        LayerMotion { layer, bounds, still in
            guard !still else { return }
            let ring = CAShapeLayer()
            ring.bounds = CGRect(x: 0, y: 0, width: diameter, height: diameter)
            ring.position = CGPoint(x: bounds.midX, y: bounds.midY)
            ring.path = CGPath(ellipseIn: ring.bounds, transform: nil)
            ring.fillColor = nil
            ring.strokeColor = cg(colour)
            ring.lineWidth = width
            ring.opacity = 0
            layer.addSublayer(ring)
            let grow = CABasicAnimation(keyPath: "transform.scale")
            grow.fromValue = 1
            grow.toValue = 2.4
            let fade = CABasicAnimation(keyPath: "opacity")
            fade.fromValue = 0.6
            fade.toValue = 0
            let both = CAAnimationGroup()
            both.animations = [grow, fade]
            both.duration = 1.6
            both.timingFunction = CAMediaTimingFunction(name: .easeOut)
            ring.add(forever(both), forKey: "out")
        }
    }

    /// A caret that blinks.
    static func caret(colour: Color) -> LayerMotion {
        LayerMotion { layer, bounds, still in
            let bar = CALayer()
            bar.backgroundColor = cg(colour)
            bar.frame = bounds
            layer.addSublayer(bar)
            guard !still else { return }
            let blink = CAKeyframeAnimation(keyPath: "opacity")
            blink.values = [1, 0]
            blink.keyTimes = [0, 0.5]
            blink.calculationMode = .discrete
            blink.duration = 0.72
            bar.add(forever(blink), forKey: "blink")
        }
    }
}
