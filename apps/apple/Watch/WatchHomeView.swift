import SwiftUI
import WatchKit

/// Root Apple Watch screen:
/// - If the tower asks "Who is that for?", presents the quick badge picker right away.
/// - Otherwise shows a Digital-Crown vertical page deck of active cards (open permissions/questions -> stalled ->
///   latest updates), each fitting above the fold with a Double Tap primary action and zero mid-word truncation,
///   plus one-tap Walkie-Talkie and Agents controls.
struct WatchHomeView: View {
    @EnvironmentObject private var session: WatchSessionModel
    @State private var selectedDetail: WatchCard?

    var body: some View {
        NavigationStack {
            ZStack(alignment: .top) {
                WatchColours.ground.ignoresSafeArea()
                if let asking = session.snapshot.asking {
                    WatchWhoForView(asking: asking)
                } else if !session.visibleCards.isEmpty {
                    TabView {
                        ForEach(session.visibleCards) { card in
                            WatchCardPage(card: card) {
                                selectedDetail = card
                            }
                        }
                        WatchTalkHubPage()
                    }
                    .tabViewStyle(.verticalPage)
                } else {
                    WatchTalkHubPage()
                }

                if let toast = session.toast {
                    Text(toast)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(WatchColours.ground)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 4)
                        .background(WatchColours.signal, in: Capsule())
                        .padding(.top, 2)
                        .transition(.move(edge: .top).combined(with: .opacity))
                }
            }
            .animation(.easeInOut(duration: 0.2), value: session.toast)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        session.showAgents = true
                    } label: {
                        Image(systemName: "person.2.fill")
                            .font(.system(size: 13, weight: .semibold))
                    }
                    .accessibilityLabel("Agents")
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        session.openWalkie(for: nil)
                    } label: {
                        Image(systemName: "mic.fill")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(WatchColours.signal)
                    }
                    .accessibilityLabel("Talk")
                }
            }
        }
        .sheet(item: $selectedDetail) { card in
            WatchCardDetailView(card: card)
                .environmentObject(session)
        }
        .sheet(isPresented: $session.showWalkie) {
            WalkieTalkieView(target: session.walkieTarget)
                .environmentObject(session)
        }
        .sheet(isPresented: $session.showAgents) {
            WatchAgentsListView()
                .environmentObject(session)
        }
        .onAppear {
            session.refresh()
        }
    }
}

/// Compact square agent badge matching the phone's `SquareBadge`.
struct WatchBadge: View {
    let text: String
    let colour: UInt8?
    var size: CGFloat = 22

    var body: some View {
        Text(text)
            .font(.system(size: size * 0.48, weight: .bold, design: .rounded))
            .foregroundStyle(WatchColours.ground)
            .minimumScaleFactor(0.7)
            .lineLimit(1)
            .frame(width: size, height: size)
            .background(WatchColours.team(colour), in: RoundedRectangle(cornerRadius: size * 0.3))
    }
}

/// Layer 1 wrist card: fits in one glance with no scrolling required to act.
private struct WatchCardPage: View {
    @EnvironmentObject private var session: WatchSessionModel
    let card: WatchCard
    let openDetail: () -> Void

    private var accent: Color {
        switch card.kind {
        case .permission, .question: WatchColours.ask
        case .stalled: WatchColours.ask
        case .update: WatchColours.signal
        }
    }

    private var primaryTitle: String {
        switch card.doubleTap {
        case .allow: return "Allow"
        case .confirm: return "Review"
        case .option(let idx):
            let i = Int(idx)
            if i < card.options.count {
                return "\u{2605} \(card.options[i])"
            }
            return "Choose"
        case .yourCall: return "Your call"
        case .poke: return "Poke"
        case .reply: return "Reply"
        }
    }

    private var primarySymbol: String {
        switch card.doubleTap {
        case .allow: "checkmark"
        case .confirm: "exclamationmark.triangle.fill"
        case .option: "checkmark.circle.fill"
        case .yourCall: "sparkles"
        case .poke: "hand.point.right.fill"
        case .reply: "mic.fill"
        }
    }

    private func runPrimary() {
        switch card.doubleTap {
        case .allow:
            session.tapCard(card, action: "allow", label: "Allowed")
        case .confirm:
            // Risky/destructive permission: never auto-approve on Double Tap; open detail to review & tap.
            WKInterfaceDevice.current().play(.retry)
            openDetail()
        case .option(let idx):
            let i = Int(idx)
            let name = i < card.options.count ? card.options[i] : "Option \(idx + 1)"
            session.tapCard(card, action: "option", index: idx, label: name)
        case .yourCall:
            session.tapCard(card, action: "your_call", label: "Your call")
        case .poke:
            session.pokeAgent(card.agentId, callsign: card.callsign)
        case .reply:
            session.openWalkie(for: WalkieTarget(
                re: card.kind == .question ? card.id : nil,
                agentId: card.agentId.isEmpty ? nil : card.agentId,
                callsign: card.callsign,
                badge: card.badge,
                colour: card.colour
            ))
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            // 1-line header: badge + agent name + Read Aloud speaker toggle
            HStack(spacing: 6) {
                WatchBadge(text: card.badge, colour: card.colour, size: 22)
                Text(card.callsign)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(WatchColours.ink)
                    .lineLimit(1)
                Spacer(minLength: 2)
                Button {
                    session.toggleSpeak(card)
                } label: {
                    Image(systemName: session.speakingCardId == card.id ? "speaker.wave.2.fill" : "speaker.wave.1")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(session.speakingCardId == card.id ? WatchColours.signal : WatchColours.soft)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Listen")
            }

            // Layer 1 smart preview (max 4 lines, already sentence/question-clipped in Rust).
            Button(action: openDetail) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(card.preview)
                        .font(.system(size: 14, weight: card.kind == .permission ? .semibold : .regular))
                        .foregroundStyle(WatchColours.ink)
                        .lineLimit(4)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    if card.truncated || card.hasMoreOnPhone || card.options.count > 1 {
                        Text(card.hasMoreOnPhone ? "More \u{00B7} full on iPhone" : "Tap for more")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundStyle(accent.opacity(0.9))
                    }
                }
            }
            .buttonStyle(.plain)

            Spacer(minLength: 2)

            // Pinned action row: Primary action bound to watchOS Double Tap + secondary quick mic / more.
            HStack(spacing: 6) {
                Button(action: runPrimary) {
                    Label(primaryTitle, systemImage: primarySymbol)
                        .font(.system(size: 13, weight: .bold))
                        .lineLimit(1)
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .tint(card.doubleTap == .confirm ? WatchColours.ask : accent)
                .foregroundStyle(WatchColours.ground)
                .handGestureShortcut(.primaryAction)

                if card.doubleTap != .reply {
                    Button {
                        session.openWalkie(for: WalkieTarget(
                            re: card.kind == .question ? card.id : nil,
                            agentId: card.agentId.isEmpty ? nil : card.agentId,
                            callsign: card.callsign,
                            badge: card.badge,
                            colour: card.colour
                        ))
                    } label: {
                        Image(systemName: "mic.fill")
                            .font(.system(size: 13, weight: .bold))
                    }
                    .buttonStyle(.bordered)
                    .tint(WatchColours.raised)
                    .frame(width: 40)
                    .accessibilityLabel("Reply by voice")
                }
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 4)
        .onAppear {
            if card.hasMoreOnPhone {
                session.advertiseHandoff(agentId: card.agentId, messageId: card.id)
            }
        }
    }
}

/// Layer 2 & 3 detail view: Crown-scrollable full short summary, every option / permission button,
/// silent quick chips, Read Aloud, and "Open on iPhone" Handoff.
private struct WatchCardDetailView: View {
    @EnvironmentObject private var session: WatchSessionModel
    @Environment(\.dismiss) private var dismiss
    let card: WatchCard

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 6) {
                    WatchBadge(text: card.badge, colour: card.colour, size: 22)
                    Text(card.callsign)
                        .font(.system(size: 13, weight: .semibold))
                        .lineLimit(1)
                }

                Text(card.fullShort.isEmpty ? card.preview : card.fullShort)
                    .font(.system(size: 14))
                    .foregroundStyle(WatchColours.ink)
                    .fixedSize(horizontal: false, vertical: true)

                // Listen aloud
                Button {
                    session.toggleSpeak(card)
                } label: {
                    Label(session.speakingCardId == card.id ? "Stop reading" : "Read aloud", systemImage: "speaker.wave.2.fill")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)

                // Permission buttons
                if card.kind == .permission {
                    Button {
                        session.tapCard(card, action: "allow", label: "Allowed")
                        dismiss()
                    } label: {
                        Label("Allow", systemImage: "checkmark")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(WatchColours.signal)
                    .foregroundStyle(WatchColours.ground)

                    if let always = card.alwaysLabel, !always.isEmpty {
                        Button {
                            session.tapCard(card, action: "always", label: "Always allowed")
                            dismiss()
                        } label: {
                            Text("Always: \(always)")
                                .font(.system(size: 12, weight: .semibold))
                                .lineLimit(2)
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.bordered)
                    }

                    Button(role: .destructive) {
                        session.tapCard(card, action: "deny", label: "Denied")
                        dismiss()
                    } label: {
                        Label("Deny", systemImage: "xmark")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                }

                // Question options
                if card.kind == .question {
                    ForEach(Array(card.options.enumerated()), id: \.offset) { idx, option in
                        let isRec = card.recommended.map { Int($0) == idx } ?? false
                        Button {
                            session.tapCard(card, action: "option", index: UInt32(idx), label: option)
                            dismiss()
                        } label: {
                            Text(isRec ? "\u{2605} \(option)" : option)
                                .font(.system(size: 13, weight: isRec ? .bold : .medium))
                                .lineLimit(2)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(isRec ? WatchColours.signal : WatchColours.raised)
                        .foregroundStyle(isRec ? WatchColours.ground : WatchColours.ink)
                    }

                    Button {
                        session.tapCard(card, action: "your_call", label: "Your call")
                        dismiss()
                    } label: {
                        Label("Your call", systemImage: "sparkles")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                }

                // Stalled poke
                if card.kind == .stalled {
                    Button {
                        session.pokeAgent(card.agentId, callsign: card.callsign)
                        dismiss()
                    } label: {
                        Label("Poke \(card.callsign)", systemImage: "hand.point.right.fill")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(WatchColours.ask)
                    .foregroundStyle(WatchColours.ground)
                }

                // Contextual voice reply
                Button {
                    dismiss()
                    session.openWalkie(for: WalkieTarget(
                        re: card.kind == .question ? card.id : nil,
                        agentId: card.agentId.isEmpty ? nil : card.agentId,
                        callsign: card.callsign,
                        badge: card.badge,
                        colour: card.colour
                    ))
                } label: {
                    Label("Reply by voice", systemImage: "mic.fill")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)

                // Quick silent chips for meetings / quiet rooms
                HStack(spacing: 6) {
                    ForEach(["Yes", "No", "Keep going"], id: \.self) { chip in
                        Button(chip) {
                            session.sendText(chip, target: WalkieTarget(
                                re: card.kind == .question ? card.id : nil,
                                agentId: card.agentId.isEmpty ? nil : card.agentId,
                                callsign: card.callsign,
                                badge: card.badge,
                                colour: card.colour
                            ))
                            dismiss()
                        }
                        .font(.system(size: 11, weight: .semibold))
                        .buttonStyle(.bordered)
                    }
                }

                // Layer 3: Handoff to iPhone for long messages
                if card.hasMoreOnPhone || card.truncated {
                    Button {
                        session.openOnPhone(card)
                        dismiss()
                    } label: {
                        Label("Open on iPhone", systemImage: "iphone")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                }
            }
            .padding(.horizontal, 6)
        }
    }
}

/// Clean Walkie-Talkie hub shown when nothing is waiting (and as the bottom page of the card deck).
private struct WatchTalkHubPage: View {
    @EnvironmentObject private var session: WatchSessionModel

    var body: some View {
        VStack(spacing: 10) {
            Spacer(minLength: 4)
            Button {
                session.openWalkie(for: nil)
            } label: {
                VStack(spacing: 6) {
                    Image(systemName: "mic.fill")
                        .font(.system(size: 28, weight: .bold))
                        .foregroundStyle(WatchColours.ground)
                        .frame(width: 64, height: 64)
                        .background(WatchColours.signal, in: Circle())
                    Text("Talk")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(WatchColours.ink)
                }
            }
            .buttonStyle(.plain)
            .handGestureShortcut(.primaryAction)

            if session.snapshot.stalledCount > 0 {
                Button {
                    session.pokeAll()
                } label: {
                    Label("Poke \(session.snapshot.stalledCount)", systemImage: "hand.point.right.fill")
                        .font(.system(size: 13, weight: .semibold))
                }
                .buttonStyle(.bordered)
                .tint(WatchColours.ask)
            } else if !session.snapshot.paired {
                Text("Pair a computer on iPhone")
                    .font(.system(size: 11))
                    .foregroundStyle(WatchColours.soft)
                    .multilineTextAlignment(.center)
            } else if !session.snapshot.online {
                Text("Connecting via iPhone\u{2026}")
                    .font(.system(size: 11))
                    .foregroundStyle(WatchColours.soft)
            }
            Spacer(minLength: 2)
        }
        .padding(.horizontal, 8)
    }
}

/// "Who is that for?" disambiguation picker right on the wrist.
private struct WatchWhoForView: View {
    @EnvironmentObject private var session: WatchSessionModel
    let asking: WatchWhoFor

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 8) {
                Text("Who is this for?")
                    .font(.system(size: 14, weight: .bold))
                    .foregroundStyle(WatchColours.ask)
                if !asking.text.isEmpty {
                    Text("\u{201C}\(asking.text)\u{201D}")
                        .font(.system(size: 12))
                        .foregroundStyle(WatchColours.soft)
                        .lineLimit(2)
                }
                ForEach(Array(asking.guesses.enumerated()), id: \.element.id) { idx, guess in
                    let button = Button {
                        session.choose(guess)
                    } label: {
                        HStack(spacing: 8) {
                            WatchBadge(text: guess.badge, colour: guess.colour, size: 22)
                            Text(guess.callsign)
                                .font(.system(size: 13, weight: .semibold))
                                .lineLimit(1)
                            Spacer()
                        }
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(idx == 0 ? WatchColours.signal : WatchColours.raised)
                    .foregroundStyle(idx == 0 ? WatchColours.ground : WatchColours.ink)

                    if idx == 0 {
                        button.handGestureShortcut(.primaryAction)
                    } else {
                        button
                    }
                }
                if asking.all {
                    Button("Send to all") { session.chooseAll() }
                        .buttonStyle(.bordered)
                }
                Button("Cancel", role: .cancel) { session.dropAsk() }
                    .buttonStyle(.plain)
                    .font(.system(size: 12))
                    .foregroundStyle(WatchColours.soft)
            }
            .padding(.horizontal, 6)
        }
    }
}

/// Compact agents list for direct single-agent Poke, Talk, or emergency Stop.
private struct WatchAgentsListView: View {
    @EnvironmentObject private var session: WatchSessionModel
    @Environment(\.dismiss) private var dismiss
    @State private var chosen: WatchAgent?

    var body: some View {
        List {
            if session.snapshot.stalledCount > 0 {
                Button {
                    session.pokeAll()
                    dismiss()
                } label: {
                    Label("Poke \(session.snapshot.stalledCount) stalled", systemImage: "hand.point.right.fill")
                        .foregroundStyle(WatchColours.ask)
                }
            }
            ForEach(session.snapshot.agents) { agent in
                Button {
                    chosen = agent
                } label: {
                    HStack(spacing: 8) {
                        WatchBadge(text: agent.badge, colour: agent.colour, size: 22)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(agent.callsign)
                                .font(.system(size: 13, weight: .semibold))
                                .lineLimit(1)
                            Text(agent.doing ?? agent.state.capitalized)
                                .font(.system(size: 11))
                                .foregroundStyle(agent.state == "asking" || agent.state == "stalled" ? WatchColours.ask : WatchColours.soft)
                                .lineLimit(1)
                        }
                    }
                }
            }
        }
        .navigationTitle("Agents")
        .sheet(item: $chosen) { agent in
            ScrollView {
                VStack(spacing: 8) {
                    HStack(spacing: 6) {
                        WatchBadge(text: agent.badge, colour: agent.colour, size: 24)
                        Text(agent.callsign).font(.system(size: 14, weight: .bold)).lineLimit(1)
                    }
                    if let doing = agent.doing {
                        Text(doing).font(.system(size: 12)).foregroundStyle(WatchColours.soft)
                    }
                    Button {
                        chosen = nil
                        dismiss()
                        session.openWalkie(for: WalkieTarget(re: nil, agentId: agent.id, callsign: agent.callsign, badge: agent.badge, colour: agent.colour))
                    } label: {
                        Label("Talk", systemImage: "mic.fill").frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(WatchColours.signal)
                    .foregroundStyle(WatchColours.ground)
                    .handGestureShortcut(.primaryAction)

                    if agent.reaches {
                        Button {
                            session.pokeAgent(agent.id, callsign: agent.callsign)
                            chosen = nil
                            dismiss()
                        } label: {
                            Label("Poke", systemImage: "hand.point.right.fill").frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.bordered)
                        .tint(WatchColours.ask)
                    }

                    if agent.canStop {
                        Button(role: .destructive) {
                            session.stopAgent(agent.id, callsign: agent.callsign)
                            chosen = nil
                            dismiss()
                        } label: {
                            Label("Stop", systemImage: "stop.fill").frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.bordered)
                    }
                }
                .padding(.horizontal, 6)
            }
        }
    }
}
