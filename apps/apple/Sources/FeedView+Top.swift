// The top of the chat: its header, the row of teams, and what shows before there is anything to show.
import SwiftUI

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
            let logo = HStack(spacing: 10) {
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
                    Color.clear.frame(width: 0, height: 0)
                }
            }
            if model.paired && !wide {
                Button { model.showAgents(true) } label: { logo }
                    .buttonStyle(.plain).accessibilityLabel("airband")
            } else if !model.paired {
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
                // until someone has.
                if model.online { Button { model.poke() } label: {
                    HStack(spacing: 8) {
                        if !model.view.poked.isEmpty && !pokedNow {
                            BadgePile(agents: model.view.poked, most: 3, step: 12, size: 20, ground: Palette.raised)
                        }
                        // on its way: a small spinner; done: a tick for a moment; then the button as it was
                        if model.view.poking == .sending {
                            ProgressView().controlSize(.small).tint(Palette.ink)
                        } else if pokedNow {
                            Image(systemName: "checkmark").font(.system(size: 13, weight: .bold)).foregroundStyle(Palette.signal)
                        }
                        Text(pokedNow ? "Poked" : "Poke").font(.system(size: 15, weight: .semibold))
                    }
                    .padding(.leading, model.view.poked.isEmpty || pokedNow ? 16 : 10).padding(.trailing, 16).frame(minHeight: 40)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 13))
                    .animation(.snappy(duration: 0.2), value: model.view.poking)
                }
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
    var awayFromAll: Bool { team != nil || apart != nil }
    /// How many unread things are outside the team he is in: shown on the way back to all of them.
    private var elsewhere: UInt32 { model.view.unreadElsewhere }
    /// What is selected, as the id of its chip: for scrolling the row to it.
    var chosen: String { model.only.map { "agent:" + $0 } ?? model.room.map { "team:" + $0 } ?? "all" }

    private func chip(_ label: String, on: Bool, dot: AgentState? = nil, working: Bool = false, colour: UInt8? = nil, badge: (String, UInt8?)? = nil, agent: String? = nil, unread: UInt32 = 0, opens: Bool = false) -> some View {
        HStack(spacing: 7) {
            if let dot { StateDot(state: dot, working: working).id("\(dot)" + (working ? "+" : "")) }
            if let badge { Badge(text: badge.0, colour: badge.1, size: 20, agent: agent) }
            Text(label).font(.system(size: 14, weight: on ? .semibold : .medium)).lineLimit(1)
                .padding(.bottom, 2).overlay(alignment: .bottom) { if let colour { Capsule().fill(Palette.team(colour)).frame(height: 2) } }
            if opens { Image(systemName: "chevron.down").font(.system(size: 11, weight: .bold)) }
            if !on { Unread(count: unread) }
        }
        .padding(.horizontal, 14).frame(minHeight: 40)
        .background(on ? Palette.ink : Palette.field, in: Capsule()).foregroundStyle(on ? Palette.ground : Palette.ink)
    }

    /// The teams bar: one cell per project, each showing what its agents are doing. Tap one to see only that team
    /// and keep what he says among them; tap it again for everyone.
    var teams: some View {
        ScrollViewReader { row in
        HStack(spacing: 6) {
        if team != nil || apart != nil {
            // back to all the teams: it stays where it is while the chips beside it scroll
            Button { goBack() } label: {
                Image(systemName: "chevron.left").font(.system(size: 14, weight: .bold)).frame(width: 40, height: 40).background(Palette.field, in: Circle())
            }
            // what the other teams have said since he last looked at them. It stays within the row's height:
            // the page below the header is cut at its top edge, and a count standing above it lost its top
            .overlay(alignment: .topTrailing) { Unread(count: elsewhere).offset(x: 6) }
            .buttonStyle(.plain).accessibilityLabel(elsewhere > 0 ? "All teams, \(elsewhere) unread" : "All teams")
            .padding(.leading, 8).background(Palette.ground).zIndex(2)
        }
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                if let team {
                    // inside a team: the team itself, then its agents. Looked at itself, its chip opens its menu (Rename,
                    // its colour, a new agent in it), as the core builds it
                    if model.only == nil, let menu = model.view.teamMenu, menu.room == team.id {
                        TeamMenuButton(menu: menu, team: team) {
                            chip(team.name, on: true, dot: team.state, working: team.working, colour: team.colour, unread: team.unread, opens: true)
                        }
                        .id("team:" + team.id)
                    } else {
                        Button { model.look(room: team.id) } label: {
                            chip(team.name, on: model.only == nil, dot: team.state, working: team.working, colour: team.colour, unread: team.unread)
                        }
                        .buttonStyle(.plain).id("team:" + team.id).accessibilityLabel(team.unread > 0 && model.only != nil ? "\(team.name), \(team.unread) unread" : team.name)
                    }
                    ForEach(team.members, id: \.id) { agent in
                        let short = agent.number.isEmpty ? agent.callsign : agent.number
                        // the one he is looking at opens its own menu (Stop, its settings, Rename, Move to, Take over,
                        // Archive, End), as the core builds it; the team's chip is the way back to all of them
                        if model.only == agent.id, let menu = model.view.agentMenu, menu.agent == agent.id {
                            AgentMenuButton(menu: menu, chip: "\(short) \(agent.state) \(agent.badge) \(String(describing: team.colour)) \(agent.unread)") {
                                chip(short, on: true, dot: agent.state, badge: (agent.badge, team.colour), agent: agent.id, unread: agent.unread, opens: true)
                            }
                            .id("agent:" + agent.id)
                        } else {
                            Button { model.look(room: team.id, agent: model.only == agent.id ? nil : agent.id) } label: {
                                chip(short, on: model.only == agent.id, dot: agent.state, badge: (agent.badge, team.colour), agent: agent.id, unread: agent.unread)
                            }
                            .buttonStyle(.plain).id("agent:" + agent.id).accessibilityLabel(agent.unread > 0 ? "\(agent.callsign), \(agent.unread) unread" : agent.callsign)
                        }
                    }
                } else if let apart {
                    // one he put away or hid: its own chip, opening its menu (Unarchive, Show, and the rest)
                    if let menu = model.view.agentMenu, menu.agent == apart.id {
                        AgentMenuButton(menu: menu, chip: "\(apart.callsign) \(apart.badge)") {
                            chip(apart.callsign, on: true, badge: (apart.badge, nil), agent: apart.id, opens: true)
                        }
                        .id("agent:" + apart.id)
                    } else {
                        chip(apart.callsign, on: true, badge: (apart.badge, nil), agent: apart.id).id("agent:" + apart.id)
                    }
                } else {
                    Button { model.look() } label: { chip("all", on: true) }
                        .buttonStyle(.plain).id("all").accessibilityLabel("all agents").accessibilityAddTraits(.isSelected)
                    // the agents he pinned, as the core gives them (on this view only): a tap opens its chat
                    ForEach(model.view.pinned, id: \.agent) { pin in
                        Button { model.look(agent: pin.agent) } label: { PinnedAgent(pin: pin) }
                            .buttonStyle(.plain).id("pin:" + pin.agent)
                            .accessibilityLabel("\(pin.callsign), \(RadioModel.spoken(state: pin.state))\(pin.unread > 0 ? ", \(pin.unread) unread" : "")")
                    }
                }
                ForEach(team == nil ? model.view.rooms : [], id: \.id) { room in
                    let on = model.room == room.id
                    Button {
                        model.look(room: on ? nil : room.id)
                    } label: {
                        chip(room.name, on: on, dot: room.state, working: room.working, colour: room.colour)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("\(room.name), \(RadioModel.spoken(state: room.state))\(room.subagents > 0 ? ", \(room.subagents) subagents" : "")")
                    .accessibilityAddTraits(on ? .isSelected : [])
                    .id("team:" + room.id)
                }
            }
            .padding(.leading, team != nil ? 0 : 8).padding(.trailing, 8)
        }
        .scrollClipDisabled(team == nil)
        if let team {
            // a new agent here, on this team's computer and in its folder: it stays where it is while the chips scroll
            NewAgentButton(room: team).padding(.trailing, 10).background(Palette.ground).zIndex(2)
        }
        }
        .padding(.bottom, 8)
        // the chip for where he is stays in view, however he got there
        .onChange(of: chosen) { _, now in row.scrollTo(now, anchor: .center) }
        }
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
