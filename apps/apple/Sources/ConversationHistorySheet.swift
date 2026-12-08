import SwiftUI

struct ConversationHistorySheet: View {
    @EnvironmentObject private var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    let agent: String
    @State private var history: ConversationHistory?
    @State private var selected: ConversationPoint?
    @State private var error: String?
    @State private var applying = false

    var body: some View {
        NavigationStack {
            List {
                if let error {
                    Text(error)
                    Button("Reload replies") { load() }
                } else if let selected {
                    Section("Continue after this reply") { Text(selected.preview) }
                    Section {
                        Button("Rewind here") { apply(.rewind, selected) }
                            .fontWeight(.semibold)
                        Button("Fork from here") { apply(.fork, selected) }
                    } footer: {
                        Text("Rewind archives the original chat. Fork keeps both chats open. Both use the files currently in your workspace. Tools without native rewind continue from recent conversation text recorded by Airband.")
                    }
                    Button("Choose another reply") { self.selected = nil }
                    if applying { ProgressView() }
                } else if let history {
                    if history.points.isEmpty {
                        Text("There are no completed replies to rewind to yet.")
                    } else {
                        Section("Choose a reply to continue after") {
                            ForEach(history.points, id: \.id) { point in
                                Button { selected = point } label: { Text(point.preview).foregroundStyle(.primary) }
                            }
                        }
                    }
                } else {
                    ProgressView("Loading replies…")
                }
            }
            .disabled(applying)
            .navigationTitle("Rewind conversation")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }.disabled(applying)
                }
            }
        }
        .interactiveDismissDisabled(applying)
        .onAppear { load() }
    }

    private func load() {
        history = nil
        selected = nil
        error = nil
        model.ask("The tower could not load earlier replies.", { try model.desk.conversationHistory(agent: agent) }) {
            history = $0
            error = $1
        }
    }

    private func apply(_ action: HistoryAction, _ point: ConversationPoint) {
        guard !applying, let history else { return }
        applying = true
        model.ask("Could not continue from this reply.", {
            try model.desk.continueFrom(agent: agent, revision: history.revision, point: point.id, action: action)
        }) { id, wrong in
            applying = false
            if let id {
                dismiss()
                model.look(agent: id)
            } else {
                error = wrong
            }
        }
    }
}
