// The Mac's grid: every agent at work or waiting on him, each a small live window on its own chat, grouped by
// team, the way a wall of cameras shows every room at once. One click opens that agent's chat. Who is shown is the
// core's typed state alone (`AgentState`): working, or asking him. The grid lays itself out by the window's width.
import SwiftUI

/// Whether the grid is up in place of the chat: the toolbar's button and the View menu's item both turn it.
final class MacGrid: ObservableObject {
    static let shared = MacGrid()
    @Published var on = UserDefaults.standard.bool(forKey: "airband.mac.grid") {
        didSet { UserDefaults.standard.set(on, forKey: "airband.mac.grid") }
    }
}

/// The window's screen: the chat, with the grid over it while it is up. The chat stays underneath, so its menus,
/// sheets and place are as he left them when he comes back.
struct MacRoot: View {
    @EnvironmentObject var model: RadioModel
    @ObservedObject var grid = MacGrid.shared
    private var showing: Bool { grid.on && model.paired }

    var body: some View {
        ZStack {
            FeedView()
                .opacity(showing ? 0 : 1)
                .allowsHitTesting(!showing)
                .accessibilityHidden(showing)
            if showing {
                AgentGrid { agent in
                    model.look(agent: agent)
                    grid.on = false
                }
            }
        }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button { grid.on.toggle() } label: {
                    Image(systemName: showing ? "bubble.left.and.bubble.right" : "square.grid.2x2")
                }
                .help(showing ? "Chat" : "Grid")
                .disabled(!model.paired)
            }
        }
    }
}

/// Every agent working or waiting on him, by team.
struct AgentGrid: View {
    @EnvironmentObject var model: RadioModel
    let open: (String) -> Void

    /// An agent belongs on the grid while it is at work or has something waiting on him.
    static func shown(_ agent: DeskMember) -> Bool { agent.state == .working || agent.state == .asking }

    private var teams: [(room: DeskRoom, agents: [DeskMember])] {
        model.view.rooms.compactMap { room in
            let agents = room.members.filter(Self.shown)
            return agents.isEmpty ? nil : (room, agents)
        }
    }

    var body: some View {
        let teams = teams
        Group {
            if teams.isEmpty {
                Text("No agents at work right now.")
                    .font(.system(size: 15, weight: .medium)).foregroundStyle(Palette.quiet)
            } else {
                ScrollView { stack(teams) }
            }
        }
        // the whole window: the grid's columns are worked out from its width
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Palette.ground)
        .foregroundStyle(Palette.ink)
        #if DEBUG
        // development only: `-airband.devGridShot <file>` draws the grid into a PNG a few seconds after it opens,
        // for a screenshot (the window's own picture, DevShot, comes out blank with a lazy grid in it)
        .task {
            guard let file = Dev.text("devGridShot") else { return }
            try? await Task.sleep(for: .seconds(6))
            let renderer = ImageRenderer(content: stack(self.teams).frame(width: 1100).background(Palette.ground).foregroundStyle(Palette.ink).environmentObject(model).environment(\.colorScheme, .dark))
            renderer.scale = 2
            if let image = renderer.nsImage, let png = image.pngData() { try? png.write(to: URL(fileURLWithPath: file)) }
        }
        #endif
    }

    /// Each team's name in its colour, and its agents' boxes under it, as many to a row as the width takes.
    private func stack(_ teams: [(room: DeskRoom, agents: [DeskMember])]) -> some View {
        VStack(alignment: .leading, spacing: 22) {
            ForEach(teams, id: \.room.id) { team in
                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 8) {
                        RoundedRectangle(cornerRadius: 2).fill(Palette.team(team.room.colour)).frame(width: 4, height: 16)
                        Text(team.room.name).font(.system(size: 15, weight: .semibold))
                    }
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 300), spacing: 12)], spacing: 12) {
                        ForEach(team.agents, id: \.id) { agent in
                            GridBox(agent: agent, colour: team.room.colour) { open(agent.id) }
                        }
                    }
                }
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// One agent: who it is, then the newest of its chat with the newest at the bottom, and its question with the
/// answers to tap while it is asking. The border breathes while it works and is amber while it waits on him.
private struct GridBox: View {
    @EnvironmentObject var model: RadioModel
    let agent: DeskMember
    let colour: UInt8?
    let open: () -> Void
    @State private var breath = false

    /// How many of its newest lines are drawn: more than fit, so the box is always full to its top.
    private static let lines: UInt32 = 8
    private static let height: CGFloat = 280
    private var working: Bool { agent.state == .working }
    private var asking: Bool { agent.state == .asking }

    var body: some View {
        let lines = model.desk.recent(agent: agent.id, last: Self.lines)
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Badge(text: agent.badge, colour: colour, size: 22)
                Text(agent.callsign).font(.system(size: 14, weight: .semibold)).lineLimit(1)
                Spacer(minLength: 4)
                StateDot(state: agent.state)
            }
            .padding(.horizontal, 12).padding(.vertical, 10)
            VStack(alignment: .leading, spacing: 8) {
                ForEach(lines, id: \.id) { m in GridLine(m: m) }
                if working, let doing = agent.doing, !doing.isEmpty {
                    Text(doing).font(.system(size: 12)).foregroundStyle(Palette.quiet).lineLimit(1)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 12).padding(.bottom, 12)
            // the newest at the bottom; what does not fit goes off the top, faded
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
            .clipped()
            .overlay(alignment: .top) {
                LinearGradient(colors: [Palette.card, Palette.card.opacity(0)], startPoint: .top, endPoint: .bottom).frame(height: 28).allowsHitTesting(false)
            }
        }
        .frame(height: Self.height)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 16))
        .overlay {
            RoundedRectangle(cornerRadius: 16)
                .strokeBorder(asking ? Palette.ask.opacity(0.6) : working ? Palette.signal.opacity(breath ? 0.7 : 0.15) : Palette.raised, lineWidth: 1.5)
        }
        .contentShape(RoundedRectangle(cornerRadius: 16))
        .onTapGesture(perform: open)
        .onAppear { breathe(working) }
        .onChange(of: working) { _, now in breathe(now) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(agent.callsign), \(RadioModel.spoken(state: agent.state))")
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(named: "Open chat", open)
    }

    /// The border's slow pulse while it works; still otherwise.
    private func breathe(_ on: Bool) {
        if on {
            withAnimation(.easeInOut(duration: 1.4).repeatForever(autoreverses: true)) { breath = true }
        } else {
            withAnimation(.default) { breath = false }
        }
    }
}

/// One line of an agent's chat, small: what it said on the left, what he said on the right, and a question
/// still waiting on him with its answers.
private struct GridLine: View {
    @EnvironmentObject var model: RadioModel
    let m: ChatMessage

    private var text: AttributedString {
        (try? AttributedString(markdown: m.text, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))) ?? AttributedString(m.text)
    }

    var body: some View {
        if m.his {
            Text(text).font(.system(size: 12.5)).lineLimit(3)
                .padding(.horizontal, 10).padding(.vertical, 6)
                .background(Palette.raised, in: RoundedRectangle(cornerRadius: 12))
                .frame(maxWidth: .infinity, alignment: .trailing)
        } else if m.open {
            VStack(alignment: .leading, spacing: 8) {
                Text(text).font(.system(size: 13, weight: .semibold)).lineLimit(5)
                    .frame(maxWidth: .infinity, alignment: .leading)
                // a question that takes several answers is answered in its chat, where they can be marked
                if !m.multiple { answers }
            }
            .padding(10)
            .background(Palette.field, in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(Palette.ask.opacity(0.45), lineWidth: 1))
        } else {
            Text(text).font(.system(size: 12.5)).foregroundStyle(m.needsYou ? Palette.ink : Palette.soft).lineLimit(4)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    /// The question's answers as the core gives them, each sent with one click as on the phone: side by side, or
    /// one under another when they do not fit.
    private var answers: some View {
        let buttons = answerButtons(permission: m.permission, options: m.options, recommended: m.recommended).filter { $0.tapped != .yourCall }
        let row = ForEach(buttons.indices, id: \.self) { i in
            let b = buttons[i]
            Button { model.tap(m, b.tapped) } label: {
                Text(b.words).font(.system(size: 12, weight: .semibold)).lineLimit(1)
                    .padding(.horizontal, 10).frame(minHeight: 26)
                    .background(b.recommended ? Palette.signal : Palette.raised, in: Capsule())
                    .foregroundStyle(b.recommended ? Palette.ground : Palette.ink)
            }
            .buttonStyle(.plain)
        }
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: 6) { row }
            VStack(alignment: .leading, spacing: 6) { row }
        }
    }
}
