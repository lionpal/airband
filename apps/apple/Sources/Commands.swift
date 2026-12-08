// The commands and skills of the agent his words go to, as its tool lists them: shown right above the box he types
// in while it holds "/" and the start of a name; those of every agent in view, each with its agent, when his words
// go to no one agent. And the agents he can pick while he types an "@" word. The core decides what is offered and
// in what order (`DeskView.commands`, `DeskView.mentions`); this only shows it.
import SwiftUI

/// The list above the box. A tap puts "/name " in the box, for him to add what it is given. It is as tall as five of
/// its rows, or as the room above the box when that is less (`most`), and scrolls for the rest. When none of them
/// runs from here, they are shown quieter under the line that says so, with Take over when the agent can be.
struct CommandList: View {
    @EnvironmentObject var model: RadioModel
    let list: CommandsView
    /// The most it may take, top to bottom: the room the chat has above the box.
    let most: CGFloat
    let pick: (CommandOffer) -> Void
    /// How tall each row it has drawn is, by its place in the list.
    @State private var rows: [Int: CGFloat] = [:]
    @State private var taking: DeskMember?

    private static let shown = 5
    private static let heading: CGFloat = 34

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(list.title).font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.quiet)
                .padding(.horizontal, 16).frame(height: Self.heading, alignment: .bottom).padding(.bottom, 2)
            if list.asking && list.items.isEmpty {
                ProgressView().tint(Palette.soft).frame(maxWidth: .infinity, minHeight: 44)
            } else if let note = list.note {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    let agent = list.takeOver.flatMap { model.member($0)?.agent }
                    // while it is being taken over, that is what it says, and then why not if it was not
                    Text(agent?.takingOverLine ?? note).font(.system(size: 15)).foregroundStyle(Palette.soft)
                        .frame(maxWidth: .infinity, alignment: .leading).fixedSize(horizontal: false, vertical: true)
                    if let agent, !agent.beingTakenOver {
                        Button("Take over") { taking = agent }.font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 16).padding(.bottom, 14)
            }
            if !list.items.isEmpty {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(Array(list.items.enumerated()), id: \.offset) { i, c in
                            Button { pick(c) } label: { row(c) }.buttonStyle(.plain)
                                .background(GeometryReader { g in Color.clear.preference(key: RowHeights.self, value: [i: g.size.height]) })
                        }
                    }
                    .padding(.bottom, 6)
                }
                .onPreferenceChange(RowHeights.self) { rows.merge($0) { $1 } }
                .frame(height: height)
                .scrollBounceBehavior(.basedOnSize)
            }
        }
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 22))
        .padding(.horizontal, 8)
        .transition(.opacity)
        .takeOverAlert($taking)
    }

    /// Five rows, or every row when there are fewer, within the room there is under the heading.
    private var height: CGFloat {
        let count = min(list.items.count, Self.shown)
        let five = (0..<count).reduce(CGFloat(6)) { $0 + (rows[$1] ?? 46) }
        return max(46, min(five, most - Self.heading - 2))
    }

    private func row(_ c: CommandOffer) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 6) {
                Text("/" + c.name).font(.system(size: 16, weight: .semibold)).foregroundStyle(c.runs ? Palette.ink : Palette.soft).lineLimit(1)
                if let hint = c.hint { Text(hint).font(.system(size: 14)).foregroundStyle(Palette.quiet).lineLimit(1) }
                Spacer(minLength: 8)
                if let a = c.agent {
                    AgentTag(agent: a)
                } else if let kind = c.kind {
                    Text(kind).font(.system(size: 12, weight: .medium)).foregroundStyle(Palette.quiet)
                }
            }
            if !c.about.isEmpty {
                Text(c.about).font(.system(size: 13)).foregroundStyle(Palette.soft).lineLimit(1)
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 6)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// The heights of the rows a list has drawn, by their place in it.
private struct RowHeights: PreferenceKey {
    static let defaultValue: [Int: CGFloat] = [:]
    static func reduce(value: inout [Int: CGFloat], nextValue: () -> [Int: CGFloat]) { value.merge(nextValue()) { $1 } }
}

/// The tile in the + panel that opens the same list: as if he had typed "/".
struct CommandsTile: View {
    let title: String
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            HStack(spacing: 10) {
                Image(systemName: "slash.circle").font(.system(size: 18, weight: .semibold))
                Text(title).font(.system(size: 16, weight: .semibold))
                Spacer()
            }
            .padding(.horizontal, 16).frame(maxWidth: .infinity, minHeight: 54)
            .background(Palette.raised, in: RoundedRectangle(cornerRadius: 16))
        }
        .buttonStyle(.plain)
    }
}

/// An agent beside a command of its: its badge and its name.
private struct AgentTag: View {
    let agent: AgentPick

    var body: some View {
        HStack(spacing: 5) {
            Badge(text: agent.badge, colour: agent.colour, size: 16, agent: agent.id)
            Text(agent.callsign).font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.soft).lineLimit(1)
        }
        .fixedSize()
    }
}

/// The agents whose names hold the "@" word he is typing, right above the box. A tap takes him to that agent, so
/// his words go to it, and takes the word out of the box. As tall as five rows, or the room there is.
struct MentionList: View {
    let list: MentionsView
    let most: CGFloat
    let pick: (MentionOffer) -> Void

    private static let row: CGFloat = 48

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(list.items, id: \.agent.id) { m in
                    Button { pick(m) } label: {
                        HStack(spacing: 10) {
                            Badge(text: m.agent.badge, colour: m.agent.colour, size: 24, agent: m.agent.id)
                            Text(m.agent.callsign).font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ink).lineLimit(1)
                            Spacer(minLength: 8)
                        }
                        .padding(.horizontal, 16).frame(height: Self.row)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Send to \(m.agent.callsign)")
                }
            }
            .padding(.vertical, 4)
        }
        .frame(height: max(Self.row, min(CGFloat(min(list.items.count, 5)) * Self.row + 8, most)))
        .scrollBounceBehavior(.basedOnSize)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 22))
        .padding(.horizontal, 8)
        .transition(.opacity)
    }
}
