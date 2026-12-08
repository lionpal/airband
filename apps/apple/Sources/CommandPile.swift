// The commands of several agents at once (everyone's chat, or a team's), each shown once per team: a pile of the
// badges of its agents that have it, with the team's name. Picking one that several have asks which of them runs
// it; one that one agent has goes to it at once. The rows, the agents to ask about and where his words then go
// are the core's (`Desk.command_rows`, `command_agents`, `pick_command`); this only shows them.
import SwiftUI

/// The list of rows, and the second step once he picked a row several agents have.
struct CommandPileList: View {
    @EnvironmentObject var model: RadioModel
    let rows: [DeskCommandRow]
    let title: String
    /// The most it may take, top to bottom.
    let most: CGFloat
    /// What the box is to hold once a row and its agent are picked.
    let picked: (String) -> Void
    /// The row he picked whose agents he is asked to pick from, with them.
    @State private var asking: (row: DeskCommandRow, agents: [DeskCommandAgent])?

    private static let row: CGFloat = 54
    private static let heading: CGFloat = 34

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let asking {
                // the second step: which of its agents runs it, and the way back to the commands
                HStack(spacing: 8) {
                    Button { self.asking = nil } label: {
                        Image(systemName: "chevron.left").font(.system(size: 13, weight: .bold)).foregroundStyle(Palette.soft).frame(width: 28, height: 28)
                    }
                    .buttonStyle(.plain).accessibilityLabel("Back to the commands")
                    Text(asking.row.which).font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.quiet).lineLimit(1)
                }
                .padding(.horizontal, 10).frame(height: Self.heading, alignment: .bottom).padding(.bottom, 2)
                list(count: asking.agents.count) {
                    ForEach(asking.agents, id: \.agent.id) { a in
                        Button { picked(model.desk.pickCommand(row: asking.row, agent: a.agent.id)) } label: {
                            HStack(spacing: 10) {
                                Badge(text: a.agent.badge, colour: a.agent.colour, size: 24, agent: a.agent.id)
                                Text(a.agent.callsign).font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ink).lineLimit(1)
                                if let computer = a.computer {
                                    Text(computer).font(.system(size: 13)).foregroundStyle(Palette.quiet).lineLimit(1)
                                }
                                Spacer(minLength: 8)
                            }
                            .padding(.horizontal, 16).frame(height: 48).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Run it on \(a.agent.callsign)\(a.computer.map { ", on \($0)" } ?? "")")
                    }
                }
            } else {
                Text(title).font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.quiet)
                    .padding(.horizontal, 16).frame(height: Self.heading, alignment: .bottom).padding(.bottom, 2)
                list(count: rows.count) {
                    ForEach(Array(rows.enumerated()), id: \.offset) { _, r in
                        Button { pick(r) } label: { row(r) }.buttonStyle(.plain)
                    }
                }
            }
        }
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 22))
        .padding(.horizontal, 8)
        .transition(.opacity)
        .onChange(of: rows.map(\.name)) { _, _ in asking = nil }
    }

    private func list<Content: View>(count: Int, @ViewBuilder _ content: () -> Content) -> some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) { content() }.padding(.bottom, 6)
        }
        .frame(height: max(48, min(CGFloat(min(count, 5)) * Self.row + 6, most - Self.heading - 2)))
        .scrollBounceBehavior(.basedOnSize)
    }

    /// A row he picked: asked which agent runs it when several have it, else straight to its one.
    private func pick(_ r: DeskCommandRow) {
        let agents = model.desk.commandAgents(row: r)
        if agents.isEmpty { picked(model.desk.pickCommand(row: r, agent: nil)) } else { asking = (r, agents) }
    }

    private func row(_ r: DeskCommandRow) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 6) {
                Text("/" + r.name).font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ink).lineLimit(1)
                if let hint = r.hint { Text(hint).font(.system(size: 14)).foregroundStyle(Palette.quiet).lineLimit(1) }
                Spacer(minLength: 8)
                Pile(agents: r.agents)
                Text(r.team).font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.soft).lineLimit(1).fixedSize()
            }
            if !r.about.isEmpty {
                Text(r.about).font(.system(size: 13)).foregroundStyle(Palette.soft).lineLimit(1)
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 6)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("/\(r.name), \(r.team), \(r.agents.map(\.callsign).joined(separator: ", "))")
        .accessibilityIdentifier("command-row")
    }
}

/// The badges of the agents that have a command, each over the one before: at most four, and how many more.
private struct Pile: View {
    let agents: [AgentPick]
    private static let most = 4

    var body: some View {
        HStack(spacing: -6) {
            ForEach(Array(agents.prefix(Self.most).enumerated()), id: \.offset) { _, a in
                Badge(text: a.badge, colour: a.colour, size: 18, agent: a.id)
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Palette.card, lineWidth: 1.5))
            }
            if agents.count > Self.most {
                Text("+\(agents.count - Self.most)").font(.system(size: 11, weight: .semibold)).foregroundStyle(Palette.quiet).padding(.leading, 9)
            }
        }
        .fixedSize()
    }
}
