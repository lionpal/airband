// Who is at work, at the foot of the chat, where a chat shows who is typing: their badges, a word, and three dots
// going. What one of them is doing now comes up over its badge, typed out (the Ticker), one at a time.
import SwiftUI

struct WorkingFoot: View {
    let workers: [DeskWorker]
    @ObservedObject var ticker: Ticker
    /// How many badges are drawn; past that, the count says the rest.
    private let most = 5
    /// How far along each badge sits from the one before (they overlap).
    private let step: CGFloat = 16
    /// The height of the bubble's one line, kept free over the badges.
    private static let bubbleRoom: CGFloat = 26
    /// All of it: the bubble's room, the badges' line under it, and the room between and above them. Kept at
    /// the foot of the chat whether anyone is at work or not.
    static let height: CGFloat = 2 + bubbleRoom + 6 + 24

    var body: some View {
        let shown = Array(workers.prefix(most))
        VStack(alignment: .leading, spacing: 6) {
            // what the one whose turn it is is doing, over its own badge. Its room is kept whether it is there or
            // not, so the badges under it never move as it comes, goes, or its words change
            ZStack(alignment: .bottomLeading) {
                if let who = ticker.who, let at = shown.firstIndex(where: { $0.id == who }) {
                    DoingBubble(text: ticker.shown, tail: .bottom)
                        .offset(x: CGFloat(at) * step)
                        .transition(.opacity)
                }
            }
            .frame(height: Self.bubbleRoom, alignment: .bottomLeading)
            HStack(spacing: 10) {
                BadgePile(agents: workers, most: most, step: step)
                Text(words).font(.system(size: 14, weight: .medium)).foregroundStyle(Palette.quiet).lineLimit(1)
                Dots()
            }
            .frame(height: 24)
        }
        .padding(.leading, 6).padding(.top, 2)
        .animation(.easeOut(duration: 0.18), value: ticker.who)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(words)
    }

    private var words: String {
        workingWords(callsigns: workers.map(\.callsign), subagents: workers.reduce(0) { $0 + $1.subagents })
    }
}

/// Three dots that rise and fade in turn, a layer the system animates (LayerMotion). Still, with Reduce Motion on.
private struct Dots: View {
    var body: some View {
        LayerMotion.dots(colour: Palette.signal).frame(width: 23, height: 10)
    }
}

/// Agents' badges, overlapping, each ringed in the colour behind it so the next one reads apart: the first `most`
/// of them, then how many more as a tile of its own. The working line and the Poke button both draw it.
struct BadgePile: View {
    let agents: [DeskWorker]
    var most = 5
    /// How far along each badge sits from the one before.
    var step: CGFloat = 16
    var size: CGFloat = 22
    /// What is behind the pile: the ring round each badge is this colour.
    var ground: Color = Palette.ground

    var body: some View {
        let corner = size * 7 / 22
        HStack(spacing: -(size - step)) {
            ForEach(Array(agents.prefix(most)), id: \.id) { a in
                Badge(text: a.badge, colour: a.colour, size: size, agent: a.id)
                    .background(Palette.ground, in: RoundedRectangle(cornerRadius: size * 0.3))
                    .overlay(RoundedRectangle(cornerRadius: corner).strokeBorder(ground, lineWidth: 2).padding(-1))
            }
            // past `most`, how many more, as the last tile
            if agents.count > most {
                Text("+\(agents.count - most)").font(.system(size: size / 2, weight: .bold)).foregroundStyle(Palette.soft)
                    .lineLimit(1).fixedSize(horizontal: true, vertical: false)
                    .padding(.horizontal, size / 4.4).frame(minWidth: size, minHeight: size)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: corner))
                    .overlay(RoundedRectangle(cornerRadius: corner).strokeBorder(ground, lineWidth: 2).padding(-1))
            }
        }
    }
}
