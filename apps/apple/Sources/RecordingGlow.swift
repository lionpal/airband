import SwiftUI

/// While the microphone records: colours that move slowly round the edge of the whole screen, the status bar's
/// part too, as Siri's do; or a wash of the same colours behind the recording buttons; or both. One slow turn of a
/// gradient that the GPU rotates (a rotation, under a mask that does not change): no timer, and nothing for the
/// processor to draw each frame. Still, with Reduce Motion on.
struct RecordingGlow: View {
    enum Style: String { case edge, bottom, both }
    let style: Style

    var body: some View {
        ZStack {
            if style != .bottom { RecordingEdge() }
            if style != .edge { RecordingWash() }
        }
        .allowsHitTesting(false)
        .ignoresSafeArea()
        .transition(.opacity)
        .accessibilityHidden(true)
    }

    /// The colours, round once and back to the first, so the turn has no seam.
    static let colours: [Color] = [
        Color(red: 0.36, green: 0.55, blue: 1.00), // blue
        Color(red: 0.70, green: 0.40, blue: 1.00), // violet
        Color(red: 1.00, green: 0.38, blue: 0.62), // pink
        Color(red: 1.00, green: 0.62, blue: 0.30), // orange
        Color(red: 0.32, green: 0.86, blue: 0.72), // green
        Color(red: 0.36, green: 0.55, blue: 1.00),
    ]
}

/// The colours turning slowly: a square that covers the whole of what it is laid over at any angle, rotated.
private struct Turning: View {
    /// One turn, in seconds.
    var period: Double = 7
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var turned = false

    var body: some View {
        GeometryReader { g in
            let side = (g.size.width * g.size.width + g.size.height * g.size.height).squareRoot()
            Rectangle()
                .fill(AngularGradient(colors: RecordingGlow.colours, center: .center))
                .frame(width: side, height: side)
                .rotationEffect(.degrees(turned ? 360 : 0))
                .position(x: g.size.width / 2, y: g.size.height / 2)
        }
        .onAppear {
            guard !still else { return }
            withAnimation(.linear(duration: period).repeatForever(autoreverses: false)) { turned = true }
        }
    }
}

/// Round the edge of the screen, following its rounded corners: a soft glow inside a thin bright line.
struct RecordingEdge: View {
    @State private var breathe = false
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Self.corner, style: .continuous)
        ZStack {
            Turning().mask(shape.strokeBorder(lineWidth: 26).blur(radius: 16)).opacity(breathe ? 0.85 : 0.55)
            Turning().mask(shape.strokeBorder(lineWidth: 3.5))
        }
        .compositingGroup()
        .onAppear {
            guard !still else { return }
            withAnimation(.easeInOut(duration: 1.6).repeatForever(autoreverses: true)) { breathe = true }
        }
    }

    /// The screen's corners: rounded on a phone with no Home button, square on one with.
    static var corner: CGFloat {
        #if os(iOS)
        let bottom = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first?.safeAreaInsets.bottom ?? 0
        return bottom > 0 ? 55 : 0
        #else
        return 10
        #endif
    }
}

/// Behind the recording buttons, at the foot of the screen: the colours, rising and fading out.
struct RecordingWash: View {
    /// How high it reaches from the bottom of the screen.
    var height: CGFloat = 300

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            // the point the colours turn round is below the screen, so only their sweep shows
            Turning(period: 9)
                .frame(height: height * 2.4)
                .offset(y: height * 0.7)
                .frame(height: height)
                .clipped()
                .mask(LinearGradient(stops: [.init(color: .clear, location: 0), .init(color: .black.opacity(0.35), location: 0.55), .init(color: .black.opacity(0.6), location: 1)], startPoint: .top, endPoint: .bottom))
        }
    }
}

extension FeedView {
    /// What shows while he records, and whether it shows now. Development builds can pick the style and show it
    /// without recording (`-airband.devGlow edge|bottom|both`), for a screenshot.
    var glow: (on: Bool, showsEdge: Bool, showsWash: Bool) {
        let dev = Dev.text("devGlow").flatMap(RecordingGlow.Style.init(rawValue:))
        let style = dev ?? RecordingGlow.chosen
        let on = model.listening || dev != nil
        return (on, on && style != .bottom, on && style != .edge)
    }
}

extension RecordingGlow {
    /// The style the app shows.
    static let chosen: Style = .bottom
}
