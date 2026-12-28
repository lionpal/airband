import SwiftUI

/// His Agents page: the agents defined in memory, the same on every computer, as one tree, each worker under the
/// agent it reports to. Opened from the agents list, beside Settings. An agent opens to what it is for, where it
/// runs, Allow or Deny while it waits on him, Pause or Run, its chat, and its file and notes.
struct AgentsPage: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    @State private var page: DefinedAgents? = RadioModel.shared.cachedDefinedAgents
    @State private var creating = false
    @State private var loading = false
    /// What went wrong pausing them all, or running them again, while it is shown.
    @State private var wrong: String?
    @State private var working = false
    /// The agent whose own page is open, by name.
    @State private var opened: [String] = []

    var body: some View {
        NavigationStack(path: $opened) {
            List {
                if let launch = model.pendingLaunch {
                    Section {
                        if let id = launch.ready {
                            Button {
                                model.pendingLaunch = nil
                                model.showAgentsPage = false
                                model.look(agent: id)
                            } label: {
                                HStack(spacing: 8) {
                                    Image(systemName: "wand.and.stars").foregroundStyle(Palette.signal)
                                    Text("Open \(launch.label)").foregroundStyle(Palette.ink)
                                    Spacer()
                                    Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(Palette.quiet)
                                }
                            }
                        } else {
                            HStack(spacing: 10) {
                                ProgressView().controlSize(.small).tint(Palette.signal)
                                Text("Starting \(launch.label). This can take a minute\u{2026}").foregroundStyle(Palette.soft)
                                Spacer()
                                Button { model.pendingLaunch = nil } label: {
                                    Image(systemName: "xmark").font(.caption.weight(.semibold)).foregroundStyle(Palette.quiet)
                                }
                                .buttonStyle(.plain).accessibilityLabel("Dismiss")
                            }
                        }
                    }
                }
                Section {
                    if page?.known == true && !model.view.demo {
                        Button("New agent") { creating = true }
                    }
                    if let page, page.agents.contains(where: { $0.state == .running }) {
                        Button("Pause all") { all(paused: true) }.disabled(working)
                    } else if let page, page.agents.contains(where: { $0.state == .paused }) {
                        Button("Run all again") { all(paused: false) }.disabled(working)
                    }
                } footer: {
                    if let wrong {
                        Text(wrong).foregroundStyle(Color.red)
                    } else {
                        Text("Agents defined in memory run on your computers, start their own workers, and report back to you here.")
                    }
                }
                if let page {
                    if !page.known {
                        Section {
                            Text("Update airband on your computers to see your agents here.").foregroundStyle(Palette.soft)
                        }
                    } else if page.agents.isEmpty {
                        Section {
                            Text("No agents are defined in memory yet.").foregroundStyle(Palette.soft)
                        }
                    } else {
                        // by team, by name; each lead's helpers under it, smaller
                        ForEach(Self.teams(page.agents, team: team(of:)), id: \.name) { team in
                            Section {
                                ForEach(team.agents, id: \.name) { agent in
                                    // the card is the button: no chevron beside it
                                    Button { opened.append(agent.name) } label: {
                                        AgentIDCard(card: agent.agentCard, colour: colour(of: team.name), state: (agent.state.words, agent.state.colour), size: agent.depth > 0 ? .helper : .whole)
                                            .padding(.leading, CGFloat(agent.depth) * 20)
                                    }
                                    .buttonStyle(.plain)
                                    // flush with the page's other rows, as wide as they are
                                    .listRowBackground(Color.clear).listRowSeparator(.hidden)
                                    .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
                                }
                            } header: {
                                if !team.name.isEmpty {
                                    HStack(spacing: 8) {
                                        RoundedRectangle(cornerRadius: 2).fill(Palette.team(colour(of: team.name))).frame(width: 4, height: 16)
                                        Text(team.name)
                                    }
                                }
                            }
                        }
                    }
                } else {
                    Section { ProgressView().frame(maxWidth: .infinity) }
                }
            }
            .navigationDestination(for: String.self) { name in
                if let page, let agent = page.agents.first(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) {
                    AgentCard(
                        agent: agent,
                        workers: page.agents.filter { $0.reportsTo?.caseInsensitiveCompare(agent.name) == .orderedSame },
                        onRenamed: { renamed in
                            if let idx = opened.lastIndex(of: name) { opened[idx] = renamed }
                        },
                        open: { opened.append($0) },
                        reload: { await load() }
                    )
                }
            }
            .refreshable { await load() }
            .navigationTitle("Agents")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .task { await load() }
        }
        .sheet(isPresented: $creating) {
            NewAgentSheet(room: nil, helper: true).environmentObject(model).joinSheet()
        }
        .closesOnEscape { dismiss() }
        #if os(macOS)
        .frame(minWidth: 540, minHeight: 520)
        #endif
    }

    /// The agents, by team: teams by name, a team's leads by name, and each lead's helpers under it by name.
    /// A helper is in its lead's team. Each agent's place under its lead is its `depth`.
    static func teams(_ agents: [DefinedAgent], team: (DefinedAgent) -> String?) -> [(name: String, agents: [DefinedAgent])] {
        let byName = { (a: DefinedAgent, b: DefinedAgent) in a.name.localizedCaseInsensitiveCompare(b.name) == .orderedAscending }
        let names = Set(agents.map { $0.name.lowercased() })
        let leads = agents.filter { $0.reportsTo.map { !names.contains($0.lowercased()) } ?? true }
        func under(_ lead: DefinedAgent, _ seen: Set<String>) -> [DefinedAgent] {
            agents.filter { $0.reportsTo?.lowercased() == lead.name.lowercased() && !seen.contains($0.name.lowercased()) }.sorted(by: byName)
                .flatMap { [$0] + under($0, seen.union([lead.name.lowercased(), $0.name.lowercased()])) }
        }
        var teams: [String: [DefinedAgent]] = [:]
        for lead in leads.sorted(by: byName) {
            teams[team(lead) ?? "", default: []] += [lead] + under(lead, [lead.name.lowercased()])
        }
        return teams.keys.sorted { $0.localizedCaseInsensitiveCompare($1) == .orderedAscending }.map { ($0, teams[$0] ?? []) }
    }

    /// The team an agent defined in memory works in: its card's, else the team its session is in now.
    private func team(of agent: DefinedAgent) -> String? {
        agent.agentCard.team ?? agent.agent.flatMap { model.member($0)?.team.name }
    }

    /// A team's colour, as the agents list gives it, by the team's name.
    private func colour(of team: String) -> UInt8? {
        model.view.rooms.first { $0.name == team }?.colour
    }

    /// Every running agent paused, or every paused one run again: each told in turn, the page read again after.
    private func all(paused: Bool) {
        guard let desk = model.desk, let page else { return }
        let names = page.agents.filter { $0.state == (paused ? .running : .paused) }.map(\.name)
        working = true
        wrong = nil
        model.ask(paused ? "Not every agent was paused." : "Not every agent runs again.", {
            for name in names { try desk.pauseDefined(name: name, paused: paused) }
        }) { _, failed in
            working = false
            wrong = failed
            Task { await load() }
        }
    }

    private func load() async {
        guard !loading else { return }
        loading = true
        defer { loading = false }
        guard let desk = model.desk else { return }
        if page == nil, let cached = await Task.detached(operation: { desk.cachedDefinedAgents() }).value {
            for agent in cached.agents { AvatarCache.shared.listed(name: agent.name, version: agent.avatar) }
            model.cachedDefinedAgents = cached
            page = cached
        }
        let latest = await Task.detached { desk.definedAgents() }.value
        if latest.known || page == nil {
            for agent in latest.agents { AvatarCache.shared.listed(name: agent.name, version: agent.avatar) }
            if latest.known { model.cachedDefinedAgents = latest }
            page = latest
        }
    }
}

extension DefinedState {
    var words: String {
        switch self {
        case .broken: "Its file does not read"
        case .asking: "Waiting for you to allow it"
        case .refused: "Refused"
        case .paused: "Paused"
        case .running: "Running"
        }
    }
    var colour: Color {
        switch self {
        case .running: Palette.signal
        case .asking: Palette.ask
        case .broken, .refused: Color.red
        case .paused: Palette.dim
        }
    }
}
