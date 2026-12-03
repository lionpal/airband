// The way back, or away, for the thumb holding the phone: half a see-through button hanging off the middle of one
// edge. Drag it across and it snaps to the other edge; up or down and it stays at that height. Both are kept, so
// it suits either hand and any grip.
import SwiftUI

/// Which edge the half button hangs on, as he last put it.
enum EdgeSide: String {
    case left, right
    static let key = "airband.edgeSide"
    /// How far down the edge it hangs, from 0 (top) to 1 (bottom).
    static let heightKey = "airband.edgeHeight"
}

struct EdgeBack: View {
    @AppStorage(EdgeSide.key) private var side: EdgeSide = .left
    @AppStorage(EdgeSide.heightKey) private var height: Double = 0.5
    let label: String
    let action: () -> Void
    /// How far he has dragged it, while he drags.
    @State private var drag: CGSize = .zero
    /// How wide the tab is drawn, and the place a tap is taken in around it.
    private static let shown = CGSize(width: 26, height: 60)
    private static let tapped = CGSize(width: 44, height: 80)

    var body: some View {
        GeometryReader { g in
            let left = side == .left
            Image(systemName: left ? "chevron.left" : "chevron.right").font(.system(size: 14, weight: .bold)).foregroundStyle(Palette.ink.opacity(0.85))
                .frame(width: Self.shown.width, height: Self.shown.height)
                .background(Palette.raised.opacity(0.55), in: UnevenRoundedRectangle(topLeadingRadius: left ? 0 : 30, bottomLeadingRadius: left ? 0 : 30, bottomTrailingRadius: left ? 30 : 0, topTrailingRadius: left ? 30 : 0))
                .frame(width: Self.tapped.width, height: Self.tapped.height, alignment: left ? .leading : .trailing)
                .contentShape(Rectangle())
                .offset(drag)
                .position(x: left ? Self.tapped.width / 2 : g.size.width - Self.tapped.width / 2, y: y(in: g.size.height))
                .onTapGesture { action() }
                // across the screen, it goes to the other edge and stays there
                .gesture(DragGesture(minimumDistance: 10).onChanged { v in drag = v.translation }.onEnded { v in
                    let across = left ? v.translation.width > g.size.width / 3 : v.translation.width < -g.size.width / 3
                    // kept clear of the very top and bottom, where the bars are
                    let room = max(g.size.height - Self.tapped.height, 1)
                    let moved = (y(in: g.size.height) + v.translation.height - Self.tapped.height / 2) / room
                    withAnimation(.snappy(duration: 0.25)) {
                        if across { side = left ? .right : .left }
                        height = min(max(Double(moved), 0.1), 0.9)
                        drag = .zero
                    }
                })
                .accessibilityElement().accessibilityLabel(label).accessibilityAddTraits(.isButton)
                .accessibilityAction { action() }
        }
    }

    /// Where its middle is, down a space this tall.
    private func y(in tall: CGFloat) -> CGFloat {
        Self.tapped.height / 2 + CGFloat(height) * max(tall - Self.tapped.height, 0)
    }
}

extension View {
    /// A swipe in from the edge the half button is on closes what this is: the same gesture as going back.
    func swipeInToClose(_ close: @escaping () -> Void) -> some View {
        modifier(SwipeInToClose(close: close))
    }
}

private struct SwipeInToClose: ViewModifier {
    @AppStorage(EdgeSide.key) private var side: EdgeSide = .left
    let close: () -> Void
    /// How near the edge a swipe starts, and how far it goes, to count.
    private static let edge: CGFloat = 28
    private static let far: CGFloat = 80

    func body(content: Content) -> some View {
        GeometryReader { g in
            content.simultaneousGesture(DragGesture(minimumDistance: 20, coordinateSpace: .local).onEnded { v in
                let fromLeft = v.startLocation.x < Self.edge && v.translation.width > Self.far
                let fromRight = v.startLocation.x > g.size.width - Self.edge && v.translation.width < -Self.far
                if abs(v.translation.width) > abs(v.translation.height) && (side == .left ? fromLeft : fromRight) { close() }
            })
        }
    }
}
