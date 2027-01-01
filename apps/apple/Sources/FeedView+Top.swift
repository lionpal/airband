// The top of the chat: its header, the row of teams, and what shows before there is anything to show.
import SwiftUI
import UniformTypeIdentifiers

extension FeedView {
    // MARK: top

    var header: some View {
        HStack(spacing: 10) {
            if model.paired && !wide {
                // everyone, each team and each agent in it, to pick one to look at and talk to
                Button { model.showAgents(true) } label: {
                    RoundIcon("line.3.horizontal", side: 40, glyph: 17, weight: .semibold)
                }
                .buttonStyle(.plain).accessibilityLabel("Agents").tip("Agents")
            }
            let logo = HStack(spacing: 0) {
                // at home, talking straight to the computer: the plane under the waves gives way to a house
                ZStack {
                    Image("Mark").resizable().opacity(model.view.near ? 0 : 1)
                    if model.view.near { HomeMark() }
                }
                .frame(width: 30, height: 30).clipShape(RoundedRectangle(cornerRadius: 7))
                .animation(.easeInOut(duration: 0.25), value: model.view.near)
                .accessibilityLabel(model.view.near ? "On your home network" : "")
                ViewThatFits(in: .horizontal) {
                    Text("airband").font(.system(size: 26, weight: .bold)).tracking(-0.6).lineLimit(1).fixedSize()
                        .padding(.leading, 10)
                    Color.clear.frame(width: 0, height: 0)
                }
            }
            if model.paired && !wide {
                Button { model.showAgents(true) } label: { logo }
                    .buttonStyle(.plain).accessibilityLabel("airband")
            } else if model.loaded && !model.paired {
                Button { showSetup = true } label: { logo }
                    .buttonStyle(.plain).accessibilityLabel("airband. Pairing.")
            } else {
                logo.accessibilityElement(children: .combine).accessibilityLabel("airband")
            }
            // search, beside the name: every computer's chat, the newest lines first
            if model.paired {
                Button { showSearch = true } label: { RoundIcon("magnifyingglass", side: 34, glyph: 15, weight: .semibold) }
                    .buttonStyle(.plain).accessibilityLabel("Search").tip("Search")
            }
            // some of his computers cannot be reached and another can: the rest works as usual, so a small sign
            // rather than the banner, which is kept for when none can
            if case .someAway = model.view.unreachable { AwaySign() }
            Spacer(minLength: 4)
            if model.paired {
                #if os(iOS)
                MicrophonePicker(route: model.voice.micRoute)
                #endif
                // Poke: set going again whoever has stopped without finishing, with their badges in it. Faint
                // until someone has. Keeps its word on one line and drops extra badges first when tight.
                if model.online { Button { model.poke() } label: {
                    ViewThatFits(in: .horizontal) {
                        pokePill(badges: 3)
                        pokePill(badges: 2)
                        pokePill(badges: 0)
                    }
                    .animation(.snappy(duration: 0.2), value: model.view.poking)
                }
                .layoutPriority(1)
                .buttonStyle(PressedStyle()).disabled(model.view.poked.isEmpty || model.view.poking == .sending).opacity(model.view.poked.isEmpty && !pokedNow ? 0.3 : 1)
                .onChange(of: model.view.poking) { _, now in
                    switch now {
                    case .done:
                        pokedNow = true
                        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { pokedNow = false }
                    case .failed(let why):
                        model.notice = .error(why.joined(separator: " "))
                    default: break
                    }
                }
                .accessibilityLabel(model.view.poked.isEmpty ? "Poke" : "Poke " + model.view.poked.map(\.callsign).joined(separator: ", "))
                .accessibilityHint("Tells every agent that has stopped without finishing to keep going") }
            }
            #if os(iOS)
            if pad && model.paired {
                // an iPad's way to the grid of agents at work, and back to the chat; Command-G with a keyboard
                Button { grid.on.toggle() } label: {
                    RoundIcon(padGrid ? "bubble.left.and.bubble.right" : "square.grid.2x2", side: 40, glyph: 17, weight: .semibold)
                }
                .buttonStyle(.plain)
                .keyboardShortcut("g", modifiers: .command)
                .accessibilityLabel(padGrid ? "Chat" : "Grid")
            }
            #endif
        }
        .padding(.leading, 8).padding(.trailing, 12).padding(.top, 2).padding(.bottom, 6)
    }

    /// One layout variant of the Poke button: up to `badges` stacked avatars beside a non-wrapping label.
    private func pokePill(badges: Int) -> some View {
        let showBadges = badges > 0 && !model.view.poked.isEmpty && !pokedNow
        return HStack(spacing: 8) {
            if showBadges {
                BadgePile(agents: model.view.poked, most: badges, step: 12, size: 20, ground: Palette.raised)
            }
            // on its way: a small spinner; done: a tick for a moment; then the button as it was
            if model.view.poking == .sending {
                ProgressView().controlSize(.small).tint(Palette.ink)
            } else if pokedNow {
                Image(systemName: "checkmark").font(.system(size: 13, weight: .bold)).foregroundStyle(Palette.signal)
            }
            Text(pokedNow ? "Poked" : "Poke")
                .font(.system(size: 15, weight: .semibold))
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)
        }
        .padding(.leading, showBadges ? 10 : 16).padding(.trailing, 16).frame(minHeight: 40)
        .background(Palette.raised, in: RoundedRectangle(cornerRadius: 13))
        .fixedSize(horizontal: true, vertical: false)
    }

    /// The team he is in: the one he picked, or the team of the agent he is looking at.
    var team: DeskRoom? {
        if model.room != nil { return model.room(model.room) }
        if let only = model.only { return model.teamOf(only) }
        return nil
    }
    /// The agent he opened that is in no team: one he put away or hid, opened from the list. Its chip and menu
    /// show in the bar, so he can bring it back.
    var apart: DeskArchived? {
        guard team == nil, let only = model.only else { return nil }
        return (model.view.archived + model.view.hidden).first { $0.id == only }
    }
    /// He is in a chat of its own, a team's or an agent's, put away or hidden ones included: the way back to
    /// everyone's (the half button, the swipe from the left edge) is there.
    var awayFromAll: Bool { team != nil || apart != nil || model.only != nil }
    /// How many unread things are outside the team he is in: shown on the way back to all of them.
    private var elsewhere: UInt32 { model.view.unreadElsewhere }
    /// What is selected, as a key for the current chat view.
    var chosen: String { model.only.map { "agent:" + $0 } ?? model.room.map { "team:" + $0 } ?? "all" }

    /// The flat top bar below the header: back button, current chat identity flat on the background, and a
    /// right-side dropdown menu for settings/actions. No horizontal scrolling strip.
    var teams: some View {
        HStack(spacing: 10) {
            if awayFromAll {
                Button { goBack() } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundStyle(Palette.ink)
                        .frame(width: 34, height: 34)
                        .contentShape(Rectangle())
                }
                .overlay(alignment: .topTrailing) { Unread(count: elsewhere).offset(x: 4, y: 0) }
                .buttonStyle(.plain)
                .accessibilityLabel(elsewhere > 0 ? "All teams, \(elsewhere) unread" : "All teams")
            }

            if let team, let only = model.only, let agent = team.members.first(where: { $0.id == only }) {
                // Inside one agent's chat: flat avatar, name, clickable group subtitle, and right-side actions menu.
                let title = agent.agentCard.name.isEmpty ? (agent.number.isEmpty ? agent.callsign : agent.number) : agent.agentCard.name
                HStack(spacing: 9) {
                    ZStack(alignment: .bottomTrailing) {
                        Badge(text: agent.badge, colour: team.colour, size: 28, agent: agent.id)
                        StateDot(state: agent.state, working: false)
                            .id("\(agent.state)")
                            .padding(1)
                            .background(Palette.ground, in: Circle())
                            .offset(x: 2, y: 2)
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(title)
                            .font(.system(size: 16, weight: .semibold))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                        HStack(spacing: 5) {
                            Button { model.look(room: team.id) } label: {
                                HStack(spacing: 4) {
                                    Circle().fill(Palette.team(team.colour)).frame(width: 6, height: 6)
                                    Text(team.name)
                                        .font(.system(size: 12, weight: .medium))
                                        .foregroundStyle(Palette.quiet)
                                        .lineLimit(1)
                                }
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(team.unread > 0 ? "\(team.name), \(team.unread) unread" : team.name)
                            if !agent.model.isEmpty {
                                Text("\u{00B7} \(agent.model)")
                                    .font(.system(size: 12))
                                    .foregroundStyle(Palette.dim)
                                    .lineLimit(1)
                            }
                        }
                    }
                }
                Spacer(minLength: 4)
                Button { model.mediaAsked = MediaAsk(agent: agent.id, title: title) } label: {
                    RoundIcon("photo.on.rectangle.angled", side: 34, glyph: 15, weight: .semibold).foregroundStyle(Palette.ink)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Shared media").tip("Shared media")
                if let menu = model.view.agentMenu, menu.agent == agent.id {
                    AgentMenuButton(menu: menu, chip: "\(title) \(agent.state) \(agent.badge) \(String(describing: team.colour)) \(agent.unread)") {
                        RoundIcon("ellipsis", side: 34, glyph: 15, weight: .semibold).foregroundStyle(Palette.ink)
                    }
                }
            } else if let only = model.only, let worker = model.view.workers.first(where: { $0.id == only }) {
                // Inside a worker agent tucked under a lead: flat avatar, name, lead subtitle, and actions menu.
                let title = worker.agentCard.name.isEmpty ? worker.callsign : worker.agentCard.name
                HStack(spacing: 9) {
                    ZStack(alignment: .bottomTrailing) {
                        Badge(text: worker.badge, colour: team?.colour, size: 28, agent: worker.id)
                        StateDot(state: worker.state, working: false)
                            .id("\(worker.state)")
                            .padding(1)
                            .background(Palette.ground, in: Circle())
                            .offset(x: 2, y: 2)
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(title)
                            .font(.system(size: 16, weight: .semibold))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                        if !worker.lead.isEmpty {
                            Text("reports to \(worker.lead)")
                                .font(.system(size: 12))
                                .foregroundStyle(Palette.quiet)
                                .lineLimit(1)
                        }
                    }
                }
                Spacer(minLength: 4)
                Button { model.mediaAsked = MediaAsk(agent: worker.id, title: title) } label: {
                    RoundIcon("photo.on.rectangle.angled", side: 34, glyph: 15, weight: .semibold).foregroundStyle(Palette.ink)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Shared media").tip("Shared media")
                if let menu = model.view.agentMenu, menu.agent == worker.id {
                    AgentMenuButton(menu: menu, chip: "\(title) \(worker.state) \(worker.badge)") {
                        RoundIcon("ellipsis", side: 34, glyph: 15, weight: .semibold).foregroundStyle(Palette.ink)
                    }
                }
            } else if let team {
                // Inside a group/team view: flat group name, compact Agents dropdown, + new chat, and settings menu.
                HStack(spacing: 8) {
                    StateDot(state: team.state, working: team.working).id("\(team.state)" + (team.working ? "+" : ""))
                    Text(team.name)
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                        .padding(.bottom, 2)
                        .overlay(alignment: .bottom) { Capsule().fill(Palette.team(team.colour)).frame(height: 2) }
                    if !team.members.isEmpty {
                        Menu {
                            ForEach(team.members, id: \.id) { agent in
                                let short = agent.number.isEmpty ? agent.callsign : agent.number
                                Button {
                                    model.look(room: team.id, agent: agent.id)
                                } label: {
                                    Text(agent.unread > 0 ? "\(short) (\(agent.unread))" : short)
                                }
                            }
                        } label: {
                            HStack(spacing: 3) {
                                Text("\(team.members.count)")
                                    .font(.system(size: 12, weight: .semibold))
                                Image(systemName: "chevron.down")
                                    .font(.system(size: 10, weight: .bold))
                            }
                            .foregroundStyle(Palette.quiet)
                            .padding(.horizontal, 8).padding(.vertical, 4)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("\(team.members.count) agents in \(team.name)")
                    }
                }
                Spacer(minLength: 4)
                NewAgentButton(room: team)
                if let menu = model.view.teamMenu, menu.room == team.id {
                    TeamMenuButton(menu: menu, team: team) {
                        RoundIcon("ellipsis", side: 34, glyph: 15, weight: .semibold).foregroundStyle(Palette.ink)
                    }
                }
            } else if let apart {
                // An archived or hidden agent opened from the list: flat avatar + name and its right-side menu.
                HStack(spacing: 9) {
                    Badge(text: apart.badge, colour: nil, size: 28, agent: apart.id)
                    Text(apart.callsign)
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                }
                Spacer(minLength: 4)
                Button { model.mediaAsked = MediaAsk(agent: apart.id, title: apart.callsign) } label: {
                    RoundIcon("photo.on.rectangle.angled", side: 34, glyph: 15, weight: .semibold).foregroundStyle(Palette.ink)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Shared media").tip("Shared media")
                if let menu = model.view.agentMenu, menu.agent == apart.id {
                    AgentMenuButton(menu: menu, chip: "\(apart.callsign) \(apart.badge)") {
                        RoundIcon("ellipsis", side: 34, glyph: 15, weight: .semibold).foregroundStyle(Palette.ink)
                    }
                }
            } else {
                // Homepage: just the draggable pinned agent faces, or a very light hint when none are pinned.
                if !model.view.pinned.isEmpty {
                    PinnedBar(pins: model.view.pinned)
                } else {
                    Button { model.showAgents(true) } label: {
                        Text("Pin a chat to see it here")
                            .font(.system(size: 13))
                            .foregroundStyle(Palette.dim)
                            .frame(minHeight: 34)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("all agents")
                    .accessibilityIdentifier("home-pin-hint")
                    .accessibilityHint("Pin a chat from Agents to see it here")
                    .accessibilityAddTraits(.isSelected)
                    Spacer(minLength: 4)
                }
            }
        }
        .padding(.horizontal, 12)
        .padding(.top, 4)
        .padding(.bottom, 8)
    }

    var unpaired: some View {
        VStack(spacing: 18) {
            Spacer()
            Words.howToPair(size: 16, colour: Palette.ink)
                .font(.system(size: 17)).multilineTextAlignment(.center).foregroundStyle(Palette.quiet)
            #if os(iOS)
            Button { showScan = true } label: {
                Label(Words.scanCode, systemImage: "qrcode.viewfinder").font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.ground)
                    .padding(.horizontal, 26).frame(minHeight: 52).background(Palette.ink, in: RoundedRectangle(cornerRadius: 16))
            }
            .buttonStyle(.plain)
            Button(Words.pasteLink) { model.pairPasted() }
                .font(.system(size: 15)).foregroundStyle(Palette.quiet).frame(minHeight: 44)
            #else
            // a Mac has no camera to scan with: the link is the one way in
            Button { model.pairPasted() } label: {
                Label(Words.pasteLink, systemImage: "doc.on.clipboard").font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.ground)
                    .padding(.horizontal, 26).frame(minHeight: 52).background(Palette.ink, in: RoundedRectangle(cornerRadius: 16))
            }
            .buttonStyle(.plain)
            #endif
            Button(Words.tryDemo) { model.tryDemo() }
                .font(.system(size: 15)).foregroundStyle(Palette.quiet).frame(minHeight: 44)
            if let notice = model.notice { NoticeText(notice: notice) }
            Spacer()
        }
        .padding(32)
    }

    /// Paired, every computer heard from, and no agent anywhere, on the chat of everyone: the way to start one.
    /// Not while what he sent or said is still to be dealt with, or a notification he opened is being found.
    var noAgents: Bool {
        model.view.noAgents && model.room == nil && model.only == nil && model.view.sending.isEmpty && model.view.takes.isEmpty && model.view.opening == nil
    }

    /// One line and the button that starts an agent. The microphone below stays: what he says can start one too.
    private var zeroAgents: some View {
        VStack(spacing: 18) {
            Image("Mark").resizable().frame(width: 64, height: 64).clipShape(RoundedRectangle(cornerRadius: 15))
                .accessibilityHidden(true)
            Text(Hints.noAgents).font(.system(size: 19, weight: .semibold)).multilineTextAlignment(.center)
            Button { model.askNewAgent(in: model.room) } label: {
                Label(Hints.newAgent, systemImage: "plus").font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.ground)
                    .padding(.horizontal, 24).frame(minHeight: 52).background(Palette.ink, in: RoundedRectangle(cornerRadius: 16))
            }
            .buttonStyle(PressedStyle()).accessibilityIdentifier("zero-new-agent")
        }
    }

    /// Nothing to show, said in the middle of where it would be: the computer cannot be reached and what to try,
    /// or simply that nobody has reported yet.
    var blank: some View {
        VStack(spacing: 10) {
            Spacer()
            if model.connecting {
                ProgressView().controlSize(.large).tint(Palette.quiet).padding(.bottom, 4)
                Text(Words.connecting).font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.quiet)
            } else if model.online {
                if noAgents {
                    zeroAgents
                } else if model.view.rooms.isEmpty && !model.view.noAgents {
                    // a computer has answered and another not yet: its agents may be on their way, so nothing is
                    // said until every one has
                    ProgressView().controlSize(.large).tint(Palette.quiet)
                } else {
                    Text("No messages yet").font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.quiet)
                }
            } else {
                Image(systemName: "wifi.slash").font(.system(size: 26, weight: .medium)).foregroundStyle(Palette.dim).padding(.bottom, 4)
                Text(model.cannotReach).font(.system(size: 19, weight: .semibold))
                (Text("Check it\u{2019}s awake and online.\nThen run ") + Text("airband status").font(.system(size: 15, weight: .medium, design: .monospaced)).foregroundColor(Palette.ink) + Text(" on it."))
                    .font(.system(size: 16)).foregroundStyle(Palette.quiet).multilineTextAlignment(.center).lineSpacing(3)
                Button { model.reconnect() } label: {
                    Label("Try again", systemImage: "arrow.clockwise").font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ground)
                        .padding(.horizontal, 20).frame(minHeight: 46).background(Palette.ink, in: RoundedRectangle(cornerRadius: 15))
                }
                .buttonStyle(.plain).padding(.top, 12)
            }
            Spacer()
        }
        .frame(maxWidth: .infinity).padding(.horizontal, 32)
    }
}


/// Pinned agent avatars on the homepage bar: tap to open, long-press and drag to reorder around each other.
private struct PinnedBar: View {
    @EnvironmentObject var model: RadioModel
    let pins: [DeskPin]
    @State private var dragging: String?

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(pins, id: \.agent) { pin in
                    Button {
                        dragging = nil
                        model.look(agent: pin.agent)
                    } label: {
                        PinnedAgent(pin: pin)
                            .opacity(dragging == pin.agent ? 0.45 : 1)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("\(pin.callsign), \(RadioModel.spoken(state: pin.state))\(pin.unread > 0 ? ", \(pin.unread) unread" : "")")
                    .onDrag {
                        dragging = pin.agent
                        Haptics.tap()
                        return NSItemProvider(object: pin.agent as NSString)
                    } preview: {
                        PinnedAgent(pin: pin)
                            .padding(4)
                    }
                    .onDrop(of: [.text], delegate: PinReorderDrop(target: pin.agent, dragging: $dragging) { from, to in
                        withAnimation(.snappy(duration: 0.2)) {
                            model.movePin(from, to: to)
                        }
                        Haptics.tap()
                    })
                }
            }
            .padding(.horizontal, 4)
            .padding(.vertical, 2)
            .animation(.snappy(duration: 0.2), value: pins.map(\.agent))
        }
        .scrollClipDisabled(true)
        .onDisappear { dragging = nil }
    }
}

private struct PinReorderDrop: DropDelegate {
    let target: String
    @Binding var dragging: String?
    let move: (String, String) -> Void

    func dropEntered(info: DropInfo) {
        guard let from = dragging, from != target else { return }
        move(from, target)
    }

    func dropUpdated(info: DropInfo) -> DropProposal? {
        DropProposal(operation: .move)
    }

    func performDrop(info: DropInfo) -> Bool {
        dragging = nil
        return true
    }
}

/// The small sign by the logo while some of his computers cannot be reached and another can: a tap says which, and
/// tries again.
struct AwaySign: View {
    @EnvironmentObject var model: RadioModel
    @State private var open = false

    var body: some View {
        Button { open = true } label: {
            Image(systemName: "exclamationmark.triangle.fill").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ask)
                .frame(width: 32, height: 40).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(model.cannotReach)
        .accessibilityIdentifier("away-sign")
        .popover(isPresented: $open) {
            Button {
                model.reconnect()
                open = false
            } label: {
                HStack(spacing: 8) {
                    Text(model.cannotReach).foregroundStyle(Palette.ink).fixedSize(horizontal: false, vertical: true)
                    Image(systemName: "arrow.clockwise").font(.system(size: 13, weight: .bold)).foregroundStyle(Palette.soft)
                }
                .font(.system(size: 15, weight: .medium)).padding(16).frame(idealWidth: 280).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(model.cannotReach) Try again.")
            .presentationCompactAdaptation(.popover).darkPopover()
        }
        // once every computer answers again, or none does and the banner says so, the sign and what it opened go
        .onChange(of: model.view.unreachable) { _, now in if case .someAway = now {} else { open = false } }
    }
}
