import SwiftUI

/// An agent as a card, like an ID badge (docs/design/ux.md, Agent cards): the same in the agents list, at the top
/// of its chat and on the Agents page. Whole: its picture, name and what it is for; what it is working on and did
/// lately; its computer, when it runs, its team and its state. A helper under its lead is the same card in one
/// row, so a lead with many helpers stays short.
struct AgentIDCard: View {
    enum Size { case whole, helper }

    let card: DeskAgentCard
    /// Its team's place in the list of team colours: its badge is drawn on it.
    let colour: UInt8?
    /// Its state, in a word, and the colour it is said in.
    let state: (words: String, colour: Color)
    var size: Size = .whole
    /// The picture is bigger, and taps to change it: the top of its own page.
    var picking: (() -> Void)? = nil

    var body: some View {
        switch size {
        case .whole: whole
        case .helper: helper
        }
    }

    private var whole: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 14) {
                if let picking {
                    Button(action: picking) { picture(76) }.buttonStyle(.plain)
                        .accessibilityLabel("Change \(card.name)'s picture").accessibilityIdentifier("agent-card-picture")
                } else {
                    picture(56)
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(card.name).font(.system(size: picking == nil ? 20 : 26, weight: .bold)).foregroundStyle(Palette.ink).lineLimit(1)
                    if let purpose = card.purpose, !purpose.isEmpty {
                        Text(purpose).font(.system(size: picking == nil ? 13 : 15)).foregroundStyle(Palette.soft).lineLimit(picking == nil ? 2 : nil)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .layoutPriority(1)
                Spacer(minLength: 0)
            }
            if card.workingOn != nil || card.lately != nil {
                VStack(alignment: .leading, spacing: 4) {
                    if let on = card.workingOn { said(Self.words.workingOn, on) }
                    if let lately = card.lately { said(Self.words.lately, lately) }
                }
                .font(.system(size: 13)).lineSpacing(1)
                .padding(.vertical, 10).padding(.horizontal, 12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Self.inner, in: RoundedRectangle(cornerRadius: 14))
            }
            HStack(spacing: 12) {
                foot
                Spacer(minLength: 6)
                stateWord
            }
            .font(.system(size: 12)).foregroundStyle(Palette.soft).lineLimit(1)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 22))
        .overlay(RoundedRectangle(cornerRadius: 22).strokeBorder(Palette.raised, lineWidth: 1))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("agent-card")
    }

    private var helper: some View {
        HStack(spacing: 12) {
            picture(36)
            VStack(alignment: .leading, spacing: 2) {
                Text(card.name).font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ink).lineLimit(1)
                if let line = card.workingOn ?? card.lately {
                    Text(line).font(.system(size: 12)).foregroundStyle(Palette.soft).lineLimit(1)
                }
            }
            .layoutPriority(1)
            Spacer(minLength: 6)
            stateWord.font(.system(size: 12))
        }
        .padding(.vertical, 10).padding(.horizontal, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Palette.raised, lineWidth: 1))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("agent-card-helper")
    }

    /// Its picture in memory, else its badge on its team's colour.
    @ViewBuilder private func picture(_ side: CGFloat) -> some View {
        if let name = card.definedAs, let version = card.avatar {
            AgentAvatar(name: name, version: version, size: side, badge: (card.badge, colour))
        } else {
            SquareBadge(text: card.badge, fill: Palette.team(colour), size: side)
        }
    }

    private func said(_ title: String, _ text: String) -> some View {
        (Text(title + " ").foregroundStyle(Palette.quiet) + Text(text).foregroundStyle(Palette.ink)).fixedSize(horizontal: false, vertical: true)
    }

    /// The card's foot: its computer, as its picture and name; when it runs, else its tool; its team.
    @ViewBuilder private var foot: some View {
        if let computer = card.computer {
            HStack(spacing: 5) {
                Self.glyph(of: computer).image.font(.system(size: 12))
                Text(computer)
            }
            .layoutPriority(1)
        }
        if let runs = card.runs ?? card.tool.split(separator: "\u{b7}").first.map({ $0.trimmingCharacters(in: .whitespaces) }), !runs.isEmpty {
            Text(runs.prefix(1).uppercased() + runs.dropFirst())
        }
        if let team = card.team, size == .whole {
            HStack(spacing: 5) {
                RoundedRectangle(cornerRadius: 2.5).fill(Palette.team(colour)).frame(width: 9, height: 9)
                Text(team)
            }
        }
    }

    /// A dot and a word: its state when it is not simply on (paused, waiting for his Allow), in the ask colour;
    /// else what it is doing.
    private var stateWord: some View {
        let words = card.stateLine.map { $0.prefix(1).uppercased() + $0.dropFirst() } ?? state.words
        let colour = card.stateLine == nil ? state.colour : Palette.ask
        return HStack(spacing: 6) {
            Circle().fill(colour).frame(width: 7, height: 7)
            Text(words).fontWeight(.semibold).foregroundStyle(colour)
        }
        .lineLimit(1)
        // the state is said whole: the words beside it give way first
        .fixedSize()
    }

    /// The picture of the computer it is on, by its name.
    @MainActor static func glyph(of computer: String) -> Glyph {
        RadioModel.glyph(RadioModel.shared.computers.first { $0.name == computer }?.picture ?? .plain)
    }

    static let words = agentCardWords()
    /// The box for what it is working on and did lately, a little lighter than the card.
    static let inner = Color(red: 0.110, green: 0.122, blue: 0.122)
}

extension AgentIDCard {
    /// A listed agent's card, with its state from the chat.
    init(member: DeskMember, colour: UInt8?, size: Size = .whole) {
        self.init(card: member.agentCard, colour: colour, state: Self.state(member.state), size: size)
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
    init(defined: DefinedAgent, size: Size = .whole, picking: (() -> Void)? = nil) {
        self.init(card: defined.agentCard, colour: nil, state: (defined.state.words, defined.state.colour), size: size, picking: picking)
    }
}
