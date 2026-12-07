// Away with the thumb holding the phone: a swipe in from either edge closes what is open, as going back does.
// (A half button once hung off one edge for this; it got in the way of what was under it, and is gone.)
import SwiftUI

extension View {
    /// A swipe in from either edge closes what this is: the same gesture as going back.
    func swipeInToClose(_ close: @escaping () -> Void) -> some View {
        modifier(SwipeInToClose(close: close))
    }
}

private struct SwipeInToClose: ViewModifier {
    let close: () -> Void
    /// How near the edge a swipe starts, and how far it goes, to count.
    private static let edge: CGFloat = 28
    private static let far: CGFloat = 80

    func body(content: Content) -> some View {
        GeometryReader { g in
            content.simultaneousGesture(DragGesture(minimumDistance: 20, coordinateSpace: .local).onEnded { v in
                let fromLeft = v.startLocation.x < Self.edge && v.translation.width > Self.far
                let fromRight = v.startLocation.x > g.size.width - Self.edge && v.translation.width < -Self.far
                if abs(v.translation.width) > abs(v.translation.height) && (fromLeft || fromRight) { close() }
            })
        }
    }
}
