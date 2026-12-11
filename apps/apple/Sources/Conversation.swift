import SwiftUI

// A conversation between agents on two of his computers, opened from one of its messages in the chat: who asked
// whom, each message in order, and where a task with no answer stands. The core fetches it and keeps it
// current while it is open (`view.thread`).

extension View {
    /// Shows the conversation he opened while the core has one open, and closes it when he puts it away.
    func conversationSheet(_ model: RadioModel) -> some View {
        sheet(isPresented: Binding(get: { model.view.thread != nil }, set: { if !$0 { model.closeThread() } })) {
            Conversation().joinSheet().environmentObject(model)
        }
    }
}

struct Conversation: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss

    private var turns: [ThreadTurn] { if case .here(let turns) = model.view.thread?.state { turns } else { [] } }
    /// The two agents talking, by the first message: who asked, then who was asked.
    private var title: String {
        guard let first = turns.first else { return "Conversation" }
        return "\(first.from.agent) and \(first.to.agent)"
    }

    var body: some View {
        NavigationStack {
            Group {
                switch model.view.thread?.state {
                case .here(let turns):
                    ScrollViewReader { proxy in
                        ScrollView {
                            VStack(alignment: .leading, spacing: 18) {
                                ForEach(turns, id: \.id) { t in Turn(t: t).id(t.id) }
                            }
                            .padding(.horizontal, 18).padding(.vertical, 14)
                            .frame(maxWidth: 640).frame(maxWidth: .infinity)
                        }
                        // opened at the message he tapped, not at the conversation's start
                        .onAppear { if let from = model.threadFrom, turns.contains(where: { $0.id == from }) { proxy.scrollTo(from, anchor: .top) } }
                    }
                case .failed(let why):
                    VStack(spacing: 12) {
                        Text("Couldn\u{2019}t load this conversation. \(why)").font(.system(size: 15)).foregroundStyle(Palette.ask).multilineTextAlignment(.center)
                        Button("Try again") { if let id = model.view.thread?.id { model.openThread(id: id) } }
                            .font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
                    }
                    .padding(24).frame(maxWidth: .infinity, maxHeight: .infinity)
                case .loading, nil:
                    ProgressView().tint(Palette.quiet).frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .background(Palette.ground.ignoresSafeArea())
            .navigationTitle(title).navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() }.foregroundStyle(Palette.soft) } }
            // on a Mac, Escape as well
            .closesOnEscape { dismiss() }
            #if os(iOS)
            .toolbarBackground(Palette.ground, for: .navigationBar)
            #endif
        }
        .preferredColorScheme(.dark)
    }
}

/// One message: who to whom, its words, and how its task stands when it has no answer.
private struct Turn: View {
    let t: ThreadTurn

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("\(t.from.computer) \u{00B7} \(t.from.agent) \u{2192} \(t.to.computer) \u{00B7} \(t.to.agent)")
                .font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.quiet)
            Prose(text: t.text).textSelection(.enabled)
            if let state = t.state {
                Text(Self.words(state)).font(.system(size: 13)).foregroundStyle(Palette.dim)
            }
        }
        .accessibilityElement(children: .combine)
    }

    static func words(_ state: PeerState) -> String {
        switch state {
        case .waiting: "Waiting"
        case .working: "Working"
        case .done: "Done"
        case .failed: "Failed"
        case .stopped: "Stopped"
        case .turnedDown: "Turned down"
        }
    }
}
