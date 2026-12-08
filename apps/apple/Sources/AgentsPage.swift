import SwiftUI

/// His Agents page: the agents defined in memory, the same on every computer, as one tree, each worker under the
/// agent it reports to. Opened from the agents list, beside Settings. An agent opens to what it is for, where it
/// runs, Allow or Deny while it waits on him, Pause or Run, its chat, and its file and notes.
struct AgentsPage: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    @State private var page: DefinedAgents?
    @State private var loading = false
    /// Why agent teams did not turn off, or what went wrong pausing them all, while it is shown.
    @State private var wrong: String?
    @State private var working = false

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Toggle("Agent teams", isOn: Binding(get: { model.settings?.engine == true || page?.on == true }, set: { on in
                        wrong = nil
                        // off is refused while agents are on: the switch stays on and says which to pause
                        model.ask("Agent teams did not change.", { try model.desk?.setEngine(on: on) }) { _, failed in
                            wrong = failed
                            model.refresh()
                            Task { try? await Task.sleep(for: .seconds(2)); await load() }
                        }
                    }))
                    .accessibilityIdentifier("agents-page-switch")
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
                        Section {
                            ForEach(page.agents, id: \.name) { agent in
                                NavigationLink {
                                    DefinedAgentDetail(agent: agent, reload: { await load() })
                                } label: {
                                    DefinedRow(agent: agent)
                                }
                            }
                        }
                    }
                } else {
                    Section { ProgressView().frame(maxWidth: .infinity) }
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
        .closesOnEscape { dismiss() }
        #if os(macOS)
        .frame(minWidth: 540, minHeight: 520)
        #endif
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
        guard let desk = model.desk else { loading = false; return }
        page = await Task.detached { desk.definedAgents() }.value
        loading = false
    }
}

/// One agent in the tree: indented by how deep it is, with a line down from its lead.
private struct DefinedRow: View {
    let agent: DefinedAgent

    var body: some View {
        HStack(spacing: 10) {
            if agent.depth > 0 {
                HStack(spacing: 0) {
                    Color.clear.frame(width: CGFloat(agent.depth - 1) * 18)
                    Image(systemName: "arrow.turn.down.right").font(.system(size: 12, weight: .medium)).foregroundStyle(Palette.dim)
                }
                .accessibilityHidden(true)
            }
            Circle().fill(agent.state.colour).frame(width: 8, height: 8).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(agent.name).font(.system(size: 16, weight: agent.depth == 0 ? .semibold : .medium)).foregroundStyle(Palette.ink)
                    if agent.workers > 0 {
                        Text("\(agent.workers)").font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.dim)
                            .padding(.horizontal, 6).padding(.vertical, 1).background(Palette.raised, in: Capsule())
                    }
                }
                Text(agent.line).font(.system(size: 13)).foregroundStyle(Palette.soft).lineLimit(1)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

private struct DefinedAgentDetail: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    let agent: DefinedAgent
    let reload: () async -> Void
    @State private var file: DefinedFile?
    @State private var wrong: String?
    @State private var working = false

    var body: some View {
        List {
            Section {
                if let purpose = agent.purpose, !purpose.isEmpty {
                    Text(purpose)
                }
                LabeledContent("State", value: agent.state.words)
                if let computer = agent.computer { LabeledContent("Runs on", value: computer) }
                if let lead = agent.reportsTo { LabeledContent("Reports to", value: lead) }
                if agent.workers > 0 { LabeledContent("Workers", value: "\(agent.workers)") }
                if let why = agent.why, !why.isEmpty { Text(why).foregroundStyle(Palette.soft) }
            }
            Section {
                if let card = agent.card {
                    Button("Allow") { verdict(card, .allow) }.disabled(working)
                    Button("Deny", role: .destructive) { verdict(card, .deny) }.disabled(working)
                }
                if agent.state == .running || agent.state == .paused {
                    Button(agent.state == .paused ? "Run again" : "Pause") { pause(agent.state != .paused) }.disabled(working)
                }
                if let chat = agent.agent {
                    Button("Open its chat") {
                        model.look(agent: chat)
                        model.showAgentsPage = false
                    }
                }
            }
            if let wrong {
                Section { Text(wrong).foregroundStyle(Color.red) }
            }
            if let file {
                Section("Its file") {
                    Text(file.file).font(.system(size: 13, design: .monospaced)).textSelection(.enabled)
                }
                if !file.notes.isEmpty {
                    Section("Notes") {
                        ForEach(file.notes, id: \.path) { note in
                            VStack(alignment: .leading, spacing: 2) {
                                Text(note.path).font(.system(size: 14))
                                Text(Date(timeIntervalSince1970: TimeInterval(note.at)).formatted(date: .abbreviated, time: .shortened) + " · " + ByteCountFormatter.string(fromByteCount: Int64(note.size), countStyle: .file))
                                    .font(.system(size: 12)).foregroundStyle(Palette.soft)
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle(agent.name)
        .task {
            guard let desk = model.desk else { return }
            let name = agent.name
            file = try? await Task.detached { try desk.definedFile(name: name) }.value
        }
    }

    private func verdict(_ card: String, _ tapped: Tapped) {
        guard let desk = model.desk else { return }
        change("It was not sent.") { try desk.tap(messageId: card, tapped: tapped) }
    }

    private func pause(_ paused: Bool) {
        guard let desk = model.desk else { return }
        let name = agent.name
        change("It did not change.") { try desk.pauseDefined(name: name, paused: paused) }
    }

    /// One change to the agent: the page read again once it is made, or what went wrong shown here.
    private func change(_ fallback: String, _ call: @escaping () throws -> Void) {
        working = true
        model.ask(fallback, call) { _, failed in
            working = false
            if let failed {
                wrong = failed
            } else {
                Task {
                    await reload()
                    dismiss()
                }
            }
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

extension DefinedAgent {
    /// The line under its name: where it stands, and where it runs.
    var line: String {
        [state.words, computer ?? ""].filter { !$0.isEmpty }.joined(separator: " · ")
    }
}
