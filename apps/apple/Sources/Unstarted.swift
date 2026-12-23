// The agents a computer runs that it has not started since it restarted: a card above where he types, a row in
// the list of his agents, and the page both open, where he ticks the ones to start. A computer starts none by
// itself; each also starts when he messages it.
import SwiftUI

/// Which computer's agents the page is open for.
struct UnstartedAsk: Identifiable {
    let id = UUID()
    let computer: String
}

/// Above where he types: that a computer restarted, how many of its agents are not running, the way to choose
/// which to start, and a way to close it.
struct UnstartedCard: View {
    @EnvironmentObject var model: RadioModel
    let shown: DeskUnstarted

    var body: some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(shown.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink).lineLimit(1)
                Text(shown.line).font(.footnote).foregroundStyle(Palette.soft).lineLimit(2)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button("Choose") { model.unstartedAsk = UnstartedAsk(computer: shown.computer) }
                .font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ground)
                .padding(.horizontal, 14).frame(minHeight: 36).background(Palette.ink, in: Capsule())
                .buttonStyle(.plain).accessibilityIdentifier("unstarted-choose")
            Button { model.putAwayUnstarted(shown.computer) } label: {
                RoundIcon("xmark", side: 32, glyph: 12, weight: .bold)
            }
            .buttonStyle(.plain).accessibilityLabel("Close")
        }
        .padding(.horizontal, 12).padding(.vertical, 9).frosted(RoundedRectangle(cornerRadius: 14)).padding(.horizontal, 8)
        .accessibilityIdentifier("unstarted-card")
    }
}

/// The page: each agent not started, the one that worked latest first, with its team, its tool and when it last
/// worked. The ones that were at work when the computer restarted are ticked as it opens.
struct UnstartedSheet: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    let computer: String
    @State private var chosen = Set<String>()
    @State private var opened = false
    /// The idle ones are folded away until he opens them.
    @State private var idleOpen = false

    private var shown: DeskUnstarted? { model.view.unstarted.first { $0.computer == computer } }
    private var agents: [DeskUnstartedAgent] { shown?.agents ?? [] }
    private var working: [DeskUnstartedAgent] { agents.filter(\.active) }
    private var idle: [DeskUnstartedAgent] { agents.filter { !$0.active } }

    private func pick(_ agent: DeskUnstartedAgent) -> some View {
        Button { if !chosen.insert(agent.id).inserted { chosen.remove(agent.id) } } label: { row(agent) }
            .buttonStyle(.plain).listRowBackground(Palette.card)
            .accessibilityAddTraits(chosen.contains(agent.id) ? .isSelected : [])
    }

    /// A section's name, with the way to tick all of it or none.
    private func heading(_ name: String, _ these: [DeskUnstartedAgent]) -> some View {
        let all = these.allSatisfy { chosen.contains($0.id) }
        return HStack {
            Text("\(name) \u{00B7} \(these.count)").font(.footnote.weight(.semibold)).foregroundStyle(Palette.soft)
            Spacer()
            Button(all ? "Select none" : "Select all") {
                if all { chosen.subtract(these.map(\.id)) } else { chosen.formUnion(these.map(\.id)) }
            }
            .font(.footnote.weight(.semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
        }
        .textCase(nil)
    }

    var body: some View {
        NavigationStack {
            List {
                // the ones he was using when the computer restarted, ticked; then the idle ones, folded away: there
                // can be dozens of those
                if !working.isEmpty {
                    Section {
                        ForEach(working, id: \.id) { pick($0) }
                    } header: {
                        heading("Active", working)
                    }
                }
                if !idle.isEmpty {
                    Section {
                        if idleOpen || working.isEmpty {
                            ForEach(idle, id: \.id) { pick($0) }
                        }
                    } header: {
                        HStack {
                            if working.isEmpty {
                                heading("Idle", idle)
                            } else {
                                Button { withAnimation { idleOpen.toggle() } } label: {
                                    HStack(spacing: 6) {
                                        Text("Idle \u{00B7} \(idle.count)").font(.footnote.weight(.semibold)).foregroundStyle(Palette.soft)
                                        Image(systemName: idleOpen ? "chevron.down" : "chevron.right").font(.system(size: 11, weight: .bold)).foregroundStyle(Palette.quiet)
                                        Spacer()
                                    }
                                    .frame(minHeight: 32).contentShape(Rectangle())
                                }
                                .buttonStyle(.plain).accessibilityIdentifier("unstarted-idle")
                            }
                        }
                        .textCase(nil)
                    } footer: {
                        Text("The ones you leave stay in your list with their chats. Each starts when you message it.")
                    }
                }
            }
            .scrollContentBackground(.hidden).background(Palette.ground.ignoresSafeArea())
            .safeAreaInset(edge: .bottom, spacing: 0) { go }
            .navigationTitle(shown?.title ?? "Restarted")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            .toolbarBackground(Palette.ground, for: .navigationBar)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.foregroundStyle(Palette.soft) }
                // none of them: the card and the row in his agents go, and each still starts when he messages it
                ToolbarItem(placement: .confirmationAction) {
                    Button("Dismiss") { model.putAwayUnstarted(computer); dismiss() }.foregroundStyle(Palette.soft).accessibilityIdentifier("unstarted-dismiss")
                }
            }
        }
        .preferredColorScheme(.dark)
        .presentationSizing(.page)
        .onAppear {
            if !opened {
                opened = true
                chosen = Set(agents.filter(\.active).map(\.id))
            }
        }
    }

    private func row(_ agent: DeskUnstartedAgent) -> some View {
        HStack(spacing: 12) {
            Image(systemName: chosen.contains(agent.id) ? "checkmark.circle.fill" : "circle")
                .font(.system(size: 22)).foregroundStyle(chosen.contains(agent.id) ? Palette.ink : Palette.quiet)
            VStack(alignment: .leading, spacing: 2) {
                Text(agent.name).font(.system(size: 16, weight: .medium)).foregroundStyle(Palette.ink).lineLimit(1)
                Text(detail(agent)).font(.footnote).foregroundStyle(Palette.soft).lineLimit(1)
            }
            Spacer(minLength: 8)
            // how long ago it last worked, short enough to read down the list: "5m", "3h", "2d"
            if let at = agent.activeAt {
                Text(Self.ago(at)).font(.system(size: 15, weight: .medium).monospacedDigit()).foregroundStyle(agent.active ? Palette.ink : Palette.quiet)
            }
        }
        .frame(minHeight: 44).contentShape(Rectangle())
    }

    /// "ff photo · Antigravity", and that it was working when it was.
    private func detail(_ agent: DeskUnstartedAgent) -> String {
        var parts = [agent.team, agent.tool].filter { !$0.isEmpty }
        if agent.working { parts.append("was working") }
        return parts.joined(separator: " \u{00B7} ")
    }

    /// How long ago a moment was, in the fewest characters: "now", "5m", "3h", "2d", "4w".
    static func ago(_ ms: UInt64, now: Date = Date()) -> String {
        let minutes = max(0, Int(now.timeIntervalSince1970 - Double(ms) / 1000)) / 60
        switch minutes {
        case 0: return "now"
        case ..<60: return "\(minutes)m"
        case ..<(60 * 24): return "\(minutes / 60)h"
        case ..<(60 * 24 * 14): return "\(minutes / (60 * 24))d"
        default: return "\(minutes / (60 * 24 * 7))w"
        }
    }

    private var go: some View {
        Button {
            model.startUnstarted(Array(chosen))
            // he has chosen: the ones he left are not offered again
            model.putAwayUnstarted(computer)
            dismiss()
        } label: {
            Text(chosen.isEmpty ? "Start" : "Start \(chosen.count)").font(.system(size: 18, weight: .semibold))
                .foregroundStyle(Palette.goWords(!chosen.isEmpty)).frame(maxWidth: 520, minHeight: 56).frame(maxWidth: .infinity)
                .background(Palette.goFill(!chosen.isEmpty), in: RoundedRectangle(cornerRadius: 18))
        }
        .buttonStyle(.plain).disabled(chosen.isEmpty).padding(.horizontal, 16).padding(.vertical, 10)
        .background(Palette.ground).accessibilityIdentifier("unstarted-start")
    }
}
