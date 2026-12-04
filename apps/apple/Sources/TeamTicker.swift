import SwiftUI

/// Shows what the agents at work are doing, one at a time: picks one, types its latest step out quickly, holds it
/// for a moment, takes it away, and moves on. Nothing here is kept or read aloud.
@MainActor final class Ticker: ObservableObject {
    /// The agent whose step is showing, by id.
    @Published var who: String?
    @Published var shown = ""
    private var turn = 0
    /// The last step shown for each agent, by ideam.
    private var told: [String: String] = [:]

    func run(_ workers: @escaping () -> [DeskWorker]) async {
        while !Task.isCancelled {
            // only what is new: a step a team is still on is shown once, not typed out again and again
            let busy = workers().filter { $0.doing != nil && told[$0.id] != $0.doing }
            guard !busy.isEmpty, !UIAccessibility.isReduceMotionEnabled else {
                try? await Task.sleep(for: .milliseconds(700))
                continue
            }
            let pick = busy[turn % busy.count]
            turn += 1
            told[pick.id] = pick.doing
            shown = ""
            who = pick.id
            for letter in pick.doing ?? "" {
                shown.append(letter)
                try? await Task.sleep(for: .milliseconds(18))
            }
            try? await Task.sleep(for: .milliseconds(1700))
            who = nil
            try? await Task.sleep(for: .milliseconds(900))
        }
    }
}
/// The bubble itself: small, with a tail up to the chip it comes out of and a caret after the last letter.
struct DoingBubble: View {
    let text: String
    /// It hangs from the chip's right end and grows leftwards, for a chip near the right edge of the screen.
    var right = false
    /// Where its tail is: up to the chip it comes out of, or off the side of the screen its chip has scrolled to.
    var tail: Edge = .top
    @State private var caret = true

    var body: some View {
        // as wide as its words, up to most of a phone's width, whatever the width of the chip above it
        HStack(spacing: 0) {
            if right { Spacer(minLength: 0) }
            bubble
            if !right { Spacer(minLength: 0) }
        }
        #if os(iOS)
        .frame(width: min(300, UIScreen.main.bounds.width - 44))
        #else
        .frame(width: 300)
        #endif
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private var bubble: some View {
        HStack(spacing: 2) {
            Text(text).font(.system(size: 12, weight: .medium)).foregroundStyle(Palette.soft).lineLimit(1).truncationMode(.tail)
            Rectangle().fill(Palette.signal).frame(width: 1.5, height: 12).opacity(caret ? 1 : 0)
                .onAppear { withAnimation(.linear(duration: 0.01).delay(0.35).repeatForever(autoreverses: true)) { caret = false } }
        }
        .padding(.horizontal, 9).padding(.vertical, 5)
        .background(Color(red: 0.118, green: 0.129, blue: 0.133), in: RoundedRectangle(cornerRadius: 9))
        .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(Color(red: 0.18, green: 0.192, blue: 0.2), lineWidth: 1))
        .overlay(alignment: tail == .top ? (right ? .topTrailing : .topLeading) : tail == .bottom ? .bottomLeading : (tail == .trailing ? .trailing : .leading)) {
            Rectangle().fill(Color(red: 0.118, green: 0.129, blue: 0.133)).frame(width: 7, height: 7).rotationEffect(.degrees(45))
                .offset(x: tail == .top ? (right ? -12 : 12) : tail == .bottom ? 8 : (tail == .trailing ? 3.5 : -3.5), y: tail == .top ? -3.5 : tail == .bottom ? 3.5 : 0)
        }
    }
}
