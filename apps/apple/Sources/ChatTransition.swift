import SwiftUI
#if os(iOS)
import UIKit
#endif

/// Continuous motion belongs to the stage. The feed only needs to know when a pull starts or ends.
@Observable final class SwipeBack {
    var drag: CGFloat = 0 {
        didSet { if (drag > 0) != pulling { pulling = drag > 0 } }
    }
    private(set) var pulling = false
    private(set) var returnID: UUID?
    var finishing: Bool { returnID != nil }

    static func commits(distance: CGFloat, width: CGFloat, flung: CGFloat, cancelled: Bool) -> Bool {
        !cancelled && distance > 0 && width > 0 && flung > -Drawer.fling &&
            (distance > width * Drawer.far || flung > Drawer.fling)
    }

    func beginReturn(_ id: UUID, width: CGFloat) {
        returnID = id
        if pulling { drag = width }
    }

    func reset() {
        returnID = nil
        drag = 0
    }

    /// Keep a captured Home snapshot at its exact unstretched size anchored at the top-left when only the
    /// container's height changes (keyboard rising or dropping); discard it if the width changed (rotation).
    static func backdropFrame(captured: CGSize, in bounds: CGRect) -> CGRect? {
        guard captured.width > 0, captured.height > 0, abs(captured.width - bounds.width) <= 2 else { return nil }
        return CGRect(origin: .zero, size: captured)
    }
}

/// Keep a single live chat, including its controls. Revealing it through a growing opening keeps
/// the rows at their final widths, so the text never wraps again as the page opens.
struct SwipeBackStage<Chat: View>: View {
    let back: SwipeBack
    let chosen: String
    let enabled: Bool
    @ViewBuilder let chat: Chat
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.scenePhase) private var scene
    @State private var entered = false
    @State private var source: CGFloat = 0.5
    @State private var height: CGFloat = 0
    /// How far the screen runs on below the chat (the home indicator's strip): what the chat draws there, the
    /// Latest button and the colours of a recording, is not cut off.
    @State private var below: CGFloat = 0

    var body: some View {
        #if os(iOS)
        let detail = chosen != "all"
        let moving = detail && enabled && !still
        // When sliding back under his finger (`back.pulling`), slide the chat off the right edge instead of
        // collapsing it to opacity 0 (which flashed a black screen when no backdrop snapshot was available).
        let collapsed = moving && (!entered || (back.finishing && !back.pulling))
        let pull = moving ? back.drag : 0
        let anchor = UnitPoint(x: 0.5, y: source)
        ZStack {
            HomeBackdrop(detail: detail, available: enabled && !still && scene == .active)
                .zIndex(detail ? -1 : 1)
                .accessibilityHidden(true)
                .allowsHitTesting(false)
            chat
                .background(Palette.ground)
                .clipShape(StageOpening(radius: collapsed || pull > 0 ? 20 : 0, scale: collapsed ? 0.12 : 1, anchor: source, below: below))
                .opacity(collapsed ? 0 : 1)
                .scaleEffect(collapsed ? 0.94 : 1 - min(0.08, pull / 2000), anchor: anchor)
                .offset(x: pull)
                .allowsHitTesting(!back.finishing)
        }
        .clipShape(StageOpening(radius: 0, scale: 1, anchor: source, below: below))
        .simultaneousGesture(SpatialTapGesture().onEnded { tap in
            if !detail, height > 0 { source = min(0.93, max(0.07, tap.location.y / height)) }
        }, isEnabled: !detail && enabled && !still)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { h in
            // Only needed on Home to compute the tap-origin anchor; ignore keyboard height changes on detail pages.
            if !detail, abs(height - h) > 0.5 { height = h }
        }
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.bottom } action: { inset in
            // Only track the home-indicator strip (< 100pt), never the keyboard safe area,
            // so rising/hiding the keyboard never rebuilds SwipeBackStage or mutates its clipShape.
            if inset < 100, abs(below - inset) > 0.5 { below = inset }
        }
        .onChange(of: detail, initial: true) { was, now in
            if now && !was && enabled && !still {
                withAnimation(.smooth(duration: 0.29)) { entered = true }
            } else {
                entered = now
            }
        }
        #else
        chat.offset(x: back.drag)
        #endif
    }
}

/// The opening the chat shows through: its own frame and the strip of screen under it, closed towards `anchor`
/// (a share of its height) as `scale` falls from one.
struct StageOpening: Shape {
    var radius: CGFloat
    var scale: CGFloat
    let anchor: CGFloat
    let below: CGFloat

    var animatableData: AnimatablePair<CGFloat, CGFloat> {
        get { AnimatablePair(radius, scale) }
        set { (radius, scale) = (newValue.first, newValue.second) }
    }

    func frame(in rect: CGRect) -> CGRect {
        let pivot = rect.minY + rect.height * anchor
        let top = pivot + (rect.minY - pivot) * scale
        let bottom = pivot + (rect.maxY + below - pivot) * scale
        return CGRect(x: rect.minX, y: top, width: rect.width, height: max(0, bottom - top))
    }

    func path(in rect: CGRect) -> Path {
        RoundedRectangle(cornerRadius: radius, style: .continuous).path(in: frame(in: rect))
    }
}

#if os(iOS)
/// A single noninteractive copy of the visible Home area, including the actual scroll position.
/// Take it from the previous frame before UIKit commits the new page. Never construct a second
/// set of message rows, buttons or media players on the first movement of the finger.
private struct HomeBackdrop: UIViewRepresentable {
    let detail: Bool
    let available: Bool

    final class Surface: UIView {
        var wasHome = false
        var capturedSize: CGSize = .zero
        var picture: UIView? {
            didSet {
                oldValue?.removeFromSuperview()
                if let picture {
                    picture.autoresizingMask = []
                    addSubview(picture)
                } else {
                    capturedSize = .zero
                }
            }
        }
        override func layoutSubviews() {
            super.layoutSubviews()
            if let picture {
                if let frame = SwipeBack.backdropFrame(captured: capturedSize, in: bounds) {
                    if picture.frame != frame { picture.frame = frame }
                } else {
                    self.picture = nil
                }
            }
        }
    }

    func makeUIView(context: Context) -> Surface {
        let surface = Surface()
        surface.clipsToBounds = true
        return surface
    }

    func updateUIView(_ surface: Surface, context: Context) {
        defer { surface.wasHome = available && !detail }
        guard available else {
            surface.picture = nil
            return
        }
        guard detail else {
            // Content or the height of the composer may have changed while we were away.
            // Dissolve the preview over the refreshed feed instead of cutting between them.
            if !surface.wasHome, let preview = surface.picture {
                UIView.animate(withDuration: 0.14) {
                    preview.alpha = 0
                } completion: { _ in
                    if surface.picture === preview { surface.picture = nil }
                }
            }
            return
        }
        guard surface.wasHome, let window = surface.window, !surface.bounds.isEmpty,
              window.rootViewController?.presentedViewController == nil else { return }
        let area = surface.convert(surface.bounds, to: window)
        let picture = window.resizableSnapshotView(from: area, afterScreenUpdates: false, withCapInsets: .zero)
        let size = surface.bounds.size
        picture?.frame = CGRect(origin: .zero, size: size)
        surface.capturedSize = size
        surface.picture = picture
    }
}
#endif
