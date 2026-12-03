// The way back, or away, for the thumb holding the phone: half a see-through button hanging off the middle of one
// edge. Drag it across and it snaps to the other edge, which is kept, so it suits either hand.
import SwiftUI

/// Which edge the half button hangs on, as he last put it.
enum EdgeSide: String {
    case left, right
    static let key = "airband.edgeSide"
}

struct EdgeBack: View {
    @AppStorage(EdgeSide.key) private var side: EdgeSide = .left
    let label: String
    let action: () -> Void
    /// How far he has dragged it, while he drags.
    @State private var drag: CGFloat = 0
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
                .offset(x: drag)
                .position(x: left ? Self.tapped.width / 2 : g.size.width - Self.tapped.width / 2, y: g.size.height / 2)
                .onTapGesture { action() }
                // across the screen, it goes to the other edge and stays there
                .gesture(DragGesture(minimumDistance: 10).onChanged { v in drag = v.translation.width }.onEnded { v in
                    let across = left ? v.translation.width > g.size.width / 3 : v.translation.width < -g.size.width / 3
                    withAnimation(.snappy(duration: 0.25)) {
                        if across { side = left ? .right : .left }
                        drag = 0
                    }
                })
                .accessibilityElement().accessibilityLabel(label).accessibilityAddTraits(.isButton)
                .accessibilityAction { action() }
        }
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
