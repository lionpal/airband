import SwiftUI

/// Settings, New agents: what a new agent airband starts is set to, for each coding tool, on all his computers.
/// Each setting is a menu of the tool's choices and "the tool's own" (nothing passed), made as he picks it, the
/// widest too. Everything on the page is the core's (`Desk.newAgents`); the page asks his computers again as it
/// opens.
struct NewAgentsSettings: View {
    @EnvironmentObject var model: RadioModel
    @State private var wrong: String?
    /// Counted up when the core's page changed: it is not part of the view the app redraws for, so a pick, or his
    /// computers answering, is drawn by this.
    @State private var drawn = 0

    var body: some View {
        // read on each redraw: as he picks, and as his computers answer
        let _ = drawn
        let _ = model.view.changes
        let page = model.desk.newAgents()
        Form {
            Section {
                Text(page.about).font(.system(size: 15)).foregroundStyle(Palette.soft)
            }
            if let note = page.note {
                Section { Text(note).foregroundStyle(.secondary) }
            }
            ForEach(page.tools, id: \.harness) { tool in
                Section(tool.name) {
                    ForEach(tool.settings, id: \.id) { setting in
                        Picker(setting.name, selection: Binding(
                            get: { setting.value ?? "" },
                            set: { set(tool.harness, setting.id, $0.isEmpty ? nil : $0) }
                        )) {
                            Text(setting.unset).tag("")
                            ForEach(setting.choices, id: \.id) { choice in Text(choice.name).tag(choice.id) }
                        }
                        .accessibilityIdentifier("default \(tool.harness) \(setting.id)")
                    }
                }
            }
            if let wrong {
                Section { Text(wrong).foregroundStyle(Palette.ask) }
            }
        }
        #if os(macOS)
        // a Mac's own form runs its rows together: grouped, as the phone draws it
        .formStyle(.grouped)
        #endif
        .navigationTitle(page.title)
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { model.fetch.async { model.desk.loadNewAgents(); DispatchQueue.main.async { drawn += 1; model.refresh() } } }
    }

    private func set(_ harness: String, _ setting: String, _ value: String?) {
        wrong = nil
        model.ask("That did not change.", { try model.desk.setNewAgentDefault(harness: harness, setting: setting, value: value) }) { _, problem in
            wrong = problem
            drawn += 1
            model.refresh()
        }
    }
}
