import SwiftUI

/// An agent as a card, like an ID badge (docs/design/ux.md, Agent cards): compact in the agents list and under
/// its lead, whole at the top of its chat and on the Agents page. Whole: its picture, name and what it is for;
/// what it is working on and did lately; its computer, when it runs, its team and its state. Compact (`.helper`):
/// one tight row so a list of many agents stays short.
struct AgentIDCard: View {
    enum Size { case whole, helper }

    /// The one model, read and not watched: this is drawn again when what it is given changes, not each time
    /// anything anywhere in the app does. A list of many agents has one of these in every row.
    private var model: RadioModel { RadioModel.shared }
    let card: DeskAgentCard
    /// Its team's place in the list of team colours: its badge is drawn on it.
    let colour: UInt8?
    /// Its state, in a word, and the colour it is said in.
    let state: (words: String, colour: Color)
    var size: Size = .whole
    var horizontalInset: CGFloat = 12
    /// Extra room kept at the trailing edge of a compact card for overlaid controls (pin, checkmark).
    var trailingReserve: CGFloat = 0
    var sessionWorkers: Int = 0
    /// What it is doing right now, as the agents list says it in green: only while it works, never its last event.
    var doing: String? = nil
    /// The picture is bigger, and taps to change it: the top of its own page.
    var picking: (() -> Void)? = nil

    var body: some View {
        switch size {
        case .whole: whole
        case .helper: helper
        }
    }

    private var whole: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack(spacing: 10) {
                if let picking {
                    Button(action: picking) { picture(52) }.buttonStyle(.plain)
                        .accessibilityLabel("Change \(card.name)'s picture").accessibilityIdentifier("agent-card-picture")
                } else {
                    picture(42)
                }
                Text(card.name).font(.system(size: 19, weight: .semibold)).foregroundStyle(Palette.ink)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
            if let purpose = card.purpose, !purpose.isEmpty {
                Text(purpose).font(.subheadline).foregroundStyle(Palette.ink)
                    .fixedSize(horizontal: false, vertical: true)
            }
            // what it is doing now is green, as in the agents list; otherwise what it did lately, quietly
            if let now = doing, !now.isEmpty {
                Text(now).font(.footnote).foregroundStyle(Palette.signal.opacity(0.9))
                    .fixedSize(horizontal: false, vertical: true)
            } else if let activity = card.lately ?? card.workingOn {
                Text(activity).font(.footnote).foregroundStyle(Palette.soft)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                if let computer = card.computer, picking == nil {
                    Label { Text(computer) } icon: { Self.glyph(of: computer).image }
                }
                Spacer(minLength: 0)
                status
            }
            .font(.caption).foregroundStyle(Palette.soft)
        }
        .padding(.horizontal, horizontalInset).padding(.vertical, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 22))
        .overlay(RoundedRectangle(cornerRadius: 22).strokeBorder(Palette.raised, lineWidth: 1))
        .accessibilityElement(children: picking == nil ? .combine : .contain)
        .accessibilityIdentifier("agent-card")
    }

    private var helper: some View {
        HStack(spacing: 10) {
            picture(34)
            VStack(alignment: .leading, spacing: 2) {
                Text(card.name).font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ink).lineLimit(1)
                if let now = doing, !now.isEmpty {
                    Text(now).font(.footnote).foregroundStyle(Palette.signal.opacity(0.9)).lineLimit(1)
                } else if let line = card.purpose ?? card.workingOn ?? card.lately {
                    Text(line).font(.footnote).foregroundStyle(Palette.soft).lineLimit(1)
                }
            }
            .layoutPriority(1)
            Spacer(minLength: 6)
            status.font(.caption)
        }
        .padding(.vertical, 8).padding(.leading, horizontalInset).padding(.trailing, horizontalInset + trailingReserve)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Palette.raised, lineWidth: 1))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("agent-card-helper")
    }

    /// Its picture in memory, else its badge on its team's colour.
    @ViewBuilder private func picture(_ side: CGFloat) -> some View {
        if let name = card.definedAs {
            AgentAvatar(name: name, version: card.avatar, size: side, badge: (card.badge, colour))
        } else {
            SquareBadge(text: card.badge, fill: Palette.team(colour), size: side)
        }
    }

    private var status: some View {
        let reports = model.view.workers.filter { $0.lead.caseInsensitiveCompare(card.name) == .orderedSame }
        let names = Set(card.workers.map { $0.lowercased() } + reports.map { ($0.agentCard.definedAs ?? $0.callsign).lowercased() })
        let count = max(names.count, sessionWorkers)
        let working = reports.contains { $0.state == .working }
        let colour = working ? Palette.signal : state.colour
        return HStack(spacing: 5) {
            Circle().fill(colour).frame(width: 7, height: 7)
            if count > 0 {
                Image(systemName: "person.2")
                Text(String(count)).monospacedDigit()
            }
        }
        .fixedSize()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel([state.words, count > 0 ? "\(count) subagents" : "", working ? "Subagent working" : ""].filter { !$0.isEmpty }.joined(separator: ", "))
    }

    /// The picture of the computer it is on, by its name.
    @MainActor static func glyph(of computer: String) -> Glyph {
        RadioModel.glyph(RadioModel.shared.computers.first { $0.name == computer }?.picture ?? .plain)
    }

    static let words = agentCardWords()
}

extension AgentIDCard {
    /// A listed agent's card, with its state from the chat.
    init(member: DeskMember, colour: UInt8?, size: Size = .whole, trailingReserve: CGFloat = 0) {
        self.init(card: member.agentCard, colour: colour, state: Self.state(member.state), size: size, trailingReserve: trailingReserve, sessionWorkers: Int(member.subagents),
                  doing: member.state == .working ? member.takingOverLine ?? member.doing : nil)
    }

    /// An agent's state, as the card says it.
    static func state(_ s: AgentState) -> (words: String, colour: Color) {
        let words = RadioModel.spoken(state: s)
        let colour: Color = switch s {
        case .asking: Palette.ask
        case .working: Palette.signal
        case .stalled: Palette.soft
        case .idle: Palette.soft
        }
        return (words.prefix(1).uppercased() + words.dropFirst(), colour)
    }

    /// An agent defined in memory, as the Agents page has it.
    init(defined: DefinedAgent, size: Size = .whole, horizontalInset: CGFloat = 12, picking: (() -> Void)? = nil) {
        self.init(card: defined.agentCard, colour: nil, state: (defined.state.words, defined.state.colour), size: size, horizontalInset: horizontalInset, picking: picking)
    }
}
