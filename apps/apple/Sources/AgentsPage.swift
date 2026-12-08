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
                                    AgentCard(agent: agent, workers: page.agents.filter { $0.reportsTo == agent.name }.map(\.name), reload: { await load() })
                                } label: {
                                    AgentCardRow(agent: agent)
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
