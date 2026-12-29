import SwiftUI

/// Everyone, each team, and each agent in it, as a list to pick from: what he picks is all the feed shows, and
/// who hears what he says next. Each row carries the same dot as the teams bar.
struct AgentsMenu: View {
    @EnvironmentObject var model: RadioModel
    let place: MenuPlace
    let openSetup: () -> Void
    /// Some of it is on screen. While none is (the drawer closed), the list is kept as it is and not drawn again.
    var live = true

    var body: some View {
        AgentsList(model: model, shows: MenuShows(model.view), live: live, place: place, openSetup: openSetup).equatable()
            // the page of his agents is opened from the model, which this watches and the list does not
            .sheet(isPresented: $model.showAgentsPage) { AgentsPage().environmentObject(model) }
    }
}

/// Everything of what the desk shows that the list of agents is drawn from. The model says it changed many
/// times a second while agents work (each new line, each word he is heard saying), and nearly none of that is
/// in the list: the list is drawn again only when this changes.
struct MenuShows: Equatable {
    let listed: [DeskRoom]
    let rooms: [DeskRoom]
    let workers: [DeskReport]
    let dormant: [DefinedAgent]
    let archived: [DeskArchived]
    let hidden: [DeskArchived]
    let stations: [DeskComputer]
    let room: String?
    let only: String?
    let online: Bool
    let demo: Bool

    init(_ view: Screen) {
        (listed, rooms, workers, dormant, archived, hidden) = (view.listed, view.rooms, view.workers, view.dormant, view.archived, view.hidden)
        (stations, room, only, online, demo) = (view.stations, view.focus.room, view.focus.agent, view.online, view.demo)
    }
}

/// The list itself. It reads the model without watching it: `shows` holds all it draws, and it is the same
/// list while that is the same.
private struct AgentsList: View, Equatable {
    // off screen it is the same list whatever changed; coming on screen it is drawn once with what there is now
    nonisolated static func == (a: AgentsList, b: AgentsList) -> Bool { a.live == b.live && (!b.live || (a.shows == b.shows && a.place === b.place)) }
    let model: RadioModel
    let shows: MenuShows
    let live: Bool
    @Environment(\.dismiss) private var dismiss
    /// Done with the list once he picked from it: on a phone it goes away. On a Mac it is the window's own side,
    /// and dismissing there would close the window itself.
    private func closeList() {
        #if os(iOS)
        dismiss()
        #endif
    }
    /// Where the list was scrolled to, kept by the screen that opens it, so it opens there again.
    let place: MenuPlace
    let openSetup: () -> Void
    /// The team an agent is being held over, while he drags one.
    @State private var over: String?
    /// The agent a new team is being named for.
    @State private var founding: DeskMember?
    /// The team he is renaming, and the name he is typing for it.
    @State private var renaming: DeskRoom?
    @State private var newName = ""
    /// The agent he is renaming; its name is typed in `newName` too.
    @State private var naming: DeskMember?
    /// The agent he is about to have its computer take over.
    @State private var taking: DeskMember?
    /// The agent he is about to end.
    @State private var ending: EndSessionChoice?
    /// An agent given back to a terminal: what carries it on there, shown for him to copy.
    @State private var givenBack: DeskGivenBack?
    @State private var newTeam = ""
    /// Why the agent he dragged did not move, in the core's words, while it is shown.
    @State private var notMoved: String?
    /// The list of the agents he put away is open.
    @State private var archivedOpen = false
    /// The list of the agents he hid is open.
    @State private var hiddenOpen = false
    /// Which list he tapped Remove all on (true: the hidden one), while he confirms.
    @State private var removingAll: Bool?
    /// The leads whose workers he opened, by row id ("lead:<name>" for one listed nowhere).
    @State private var leadsOpen: Set<String> = []
    /// The agent he is about to move to another of his computers, and which.
    @State private var movingTo: ComputerMove?
    /// Where the list is scrolled to, while it is open.
    @State private var position = ScrollPosition(idType: MenuRow.self)
    /// The list is moving, under his finger or after it: nothing else moves it then.
    @State private var scrolling = false
    /// How far down the list is, and until when it is put back there if it moves by itself.
    @State private var hold = MenuHold()

    struct ComputerMove {
        let agent: DeskMember
        let to: DeskComputer
    }

    /// The small line under an agent's name, after its model: how hard it thinks, and "terminal" for one the
    /// computer knows runs in a terminal of his (it only gets messages from outside until it is taken over).
    /// One in its own tool's app is not called a terminal. The computer is a small picture at the end of the
    /// row, not more words.
    private func under(_ agent: DeskMember) -> [String] {
        [agent.effort, agent.terminal ? "terminal" : ""].filter { !$0.isEmpty }
    }

    /// Group reports once for the list. Keep unlisted leads in their first-seen order.
    private struct Workers {
        var byAgent: [String: [DeskReport]] = [:]
        var byLead: [String: [DeskReport]] = [:]
        var leads: [String] = []

        init(_ reports: [DeskReport]) {
            for report in reports {
                if let agent = report.under {
                    byAgent[agent, default: []].append(report)
                } else {
                    if byLead[report.lead] == nil { leads.append(report.lead) }
                    byLead[report.lead, default: []].append(report)
                }
            }
        }
    }

    private func workersHeader(key: String, title: String, count: Int?, inset: CGFloat) -> some View {
        Button {
            withAnimation(.snappy(duration: 0.2)) { if leadsOpen.contains(key) { leadsOpen.remove(key) } else { leadsOpen.insert(key) } }
        } label: {
            HStack(spacing: 8) {
                Image(systemName: leadsOpen.contains(key) ? "chevron.down" : "chevron.right").font(.system(size: 11, weight: .semibold))
                Text(title).font(.system(size: 14, weight: .medium))
                if let count { Text("\(count)").font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.dim) }
                Spacer()
            }
            .foregroundStyle(Palette.soft).padding(.leading, inset).frame(minHeight: 36).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(count.map { "\(title), \($0) workers" } ?? title)
        .accessibilityIdentifier("workers-" + key)
    }

    private func workerRow(_ w: DeskReport, colour: UInt8?) -> some View {
        let on = model.only == w.id
        return Button {
            model.look(agent: on ? nil : w.id)
            closeList()
        } label: {
            AgentIDCard(card: w.agentCard, colour: colour, state: AgentIDCard.state(w.state), size: .helper, trailingReserve: on ? 24 : 0)
                .overlay(alignment: .trailing) { if on { Selected() } }
        }
        .buttonStyle(.plain)
        .padding(.leading, 22 + CGFloat(max(Int(w.depth), 1)) * 20).padding(.vertical, 3)
        .accessibilityAddTraits(on ? .isSelected : [])
        .id(MenuRow.agent(w.id))
    }

    /// An agent defined in memory, as a compact card row in the agents list; the full card opens in its chat and on
    /// the Agents page.
    /// What an agent is called under its team's row: its own name, which its computer keeps apart from the
    /// team's (`number`). One that only has a number keeps its whole name: a number alone is no name.
    static func own(_ agent: DeskMember) -> String {
        agent.number.isEmpty || Int(agent.number) != nil ? agent.callsign : agent.number
    }

    private func namedCard(_ agent: DeskMember, colour: UInt8?) -> some View {
        let on = model.only == agent.id
        return Button {
            model.look(agent: on ? nil : agent.id)
            closeList()
        } label: {
            AgentIDCard(member: agent, colour: colour, size: .helper, trailingReserve: on ? 50 : 30)
                .overlay(alignment: .trailing) { if on { Selected().padding(.trailing, 24) } }
        }
        .buttonStyle(.plain)
        .overlay(alignment: .trailing) { PinToggle(agent: agent).padding(.trailing, 6) }
        .padding(.leading, 4).padding(.vertical, 3)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    /// A top-level named agent defined in memory whose session is not currently running: kept visible so he can
    /// always tap it to wake/start a new conversation.
    private func dormantCard(_ agent: DefinedAgent, colour: UInt8?) -> some View {
        let canStart = agent.state == .running || agent.state == .paused
        let badgeState: (String, Color) = agent.state == .running ? ("Not running", Palette.quiet) : (agent.state.words, agent.state.colour)
        return Button {
            closeList()
            if canStart {
                model.startDefinedAgent(agent)
            } else {
                model.editAgentAsk = EditAgentAsk(name: agent.name, sessionId: nil, definedId: agent.id.isEmpty ? nil : agent.id)
            }
        } label: {
            AgentIDCard(card: agent.agentCard, colour: colour, state: badgeState, size: .helper)
                .opacity(0.75)
        }
        .buttonStyle(.plain)
        .contextMenu {
            if canStart {
                Button {
                    closeList()
                    model.startDefinedAgent(agent)
                } label: { Label("Start conversation", systemImage: "bubble.left") }
            }
            Button {
                closeList()
                model.editAgentAsk = EditAgentAsk(name: agent.name, sessionId: nil, definedId: agent.id.isEmpty ? nil : agent.id)
            } label: { Label("Edit agent", systemImage: "person.crop.circle") }
        }
        .padding(.leading, 4).padding(.vertical, 3)
        .accessibilityLabel("\(agent.name), \(badgeState.0). Tap to start a conversation.")
        .id(MenuRow.agent("defined:" + agent.name.lowercased()))
    }

    /// An agent's task list. Development only: `-airband.devTasks YES` gives the first agent a list, for a screenshot.
    private func tasks(of agent: DeskMember) -> [AgentTask] {
        if Dev.flag("devTasks") && agent.id == model.view.rooms.first?.members.first?.id {
            return [AgentTask(title: "Read the importer", status: .done), AgentTask(title: "Skip rows with no date", status: .done),
                    AgentTask(title: "List the skipped rows at the end", status: .done), AgentTask(title: "Run the tests", status: .active),
                    AgentTask(title: "Open a pull request", status: .todo)]
        }
        return agent.tasks
    }

    /// An agent dropped on a team, or on one of its agents, joins that team.
    private func drop(_ ids: [String], on room: String) -> Bool {
        guard let agent = ids.first.flatMap({ model.member($0)?.agent }) else { return false }
        model.moveAgent(agent, to: .room(room: room)) { notMoved = $0 }
        return true
    }

    /// Every row the list draws under its teams, in order, the ones for what an agent's helpers are doing
    /// included: these come and go by themselves while his agents work.
    private var drawn: [MenuRow] {
        let workers = Workers(model.view.workers)
        var rows: [MenuRow] = []
        for room in model.view.listed {
            rows.append(.room(room.id))
            for agent in room.members {
                rows.append(.agent(agent.id))
                rows += (workers.byAgent[agent.id] ?? []).map { .agent($0.id) }
            }
        }
        return rows
    }
    /// Rows came or went above the one at the top of the list: the list stays on that row, and is not pushed up
    /// or down by them. A row that has itself gone gives its place to the nearest one before it.
    private func stay(_ old: [MenuRow], _ new: [MenuRow]) {
        guard !scrolling else { return }
        if let top = place.top {
            guard let was = old.firstIndex(of: top) else { return }
            guard let keep = old[...was].last(where: { new.contains($0) }), let now = new.firstIndex(of: keep) else { return }
            if keep != top || old[..<was] != new[..<now] {
                hold.until = nil
                position.scrollTo(id: keep, anchor: .top)
                return
            }
        }
        // nothing above the top row changed (an agent below it ended, say): the list is as far down as it was,
        // and is put back there if drawing the rows again moves it
        hold.until = Date().addingTimeInterval(0.8)
    }
    /// The list is `y` down now. Moved by nothing he did, just after its rows changed below the top one, it goes
    /// back to where it was.
    private func moved(to y: CGFloat) {
        if !scrolling, let until = hold.until, Date() < until, abs(y - hold.y) > 1 {
            position.scrollTo(y: hold.y)
        } else {
            hold.y = y
        }
    }

    /// The rows that can be at the top of the list, in order, as it shows them now.
    private var rows: [MenuRow] {
        var rows: [MenuRow] = []
        for room in model.view.listed {
            rows.append(.room(room.id))
            rows += room.members.map { .agent($0.id) }
        }
        if archivedOpen { rows += model.view.archived.map { .agent($0.id) } }
        if hiddenOpen { rows += model.view.hidden.map { .agent($0.id) } }
        return rows
    }

    /// The last row of an open archived or hidden list: forget every one in it, asked first.
    private func removeAll(hidden: Bool) -> some View {
        Button { removingAll = hidden } label: {
            Text("Remove all").font(.system(size: 14, weight: .medium)).foregroundStyle(Palette.ask)
                .padding(.leading, 22).padding(.horizontal, 14).frame(maxWidth: .infinity, minHeight: 40, alignment: .leading).contentShape(Rectangle())
        }
        .buttonStyle(.plain).accessibilityIdentifier(hidden ? "remove all hidden" : "remove all archived")
        .confirmationDialog(hidden ? "Remove every hidden chat?" : "Remove every archived chat?", isPresented: Binding(get: { removingAll == hidden }, set: { if !$0 { removingAll = nil } }), titleVisibility: .visible) {
            Button("Remove all", role: .destructive) { model.removeAll(hidden: hidden) }
        } message: {
            Text("They leave this list for good. One still running on your computer is ended.")
        }
    }

    var body: some View {
        let workers = Workers(model.view.workers)
        let listedTeamNames = Set(model.view.listed.map { $0.name.lowercased() })
        let ungroupedDormant = model.view.dormant.filter { d in
            guard let team = d.agentCard.team?.lowercased() else { return true }
            return !listedTeamNames.contains(team)
        }
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0, pinnedViews: [.sectionHeaders]) {
                ForEach(model.view.listed, id: \.id) { room in
                    let roomDormant = model.view.dormant.filter { $0.agentCard.team?.caseInsensitiveCompare(room.name) == .orderedSame }
                    // a team's own row stays at the top while its agents scroll, so each agent is listed by its own
                    // name as its computer keeps it apart from the team's (`number`), which the row above already says
                    Section {
                    ForEach(room.members, id: \.id) { agent in
                        let list = tasks(of: agent)
                        Group {
                        if agent.definedAs != nil {
                            namedCard(agent, colour: room.colour)
                        } else {
                        row(dot: agent.state, title: Self.own(agent), strong: false, on: model.only == agent.id, inset: 4, reserve: (agent.station == nil ? 24 : 46) + (list.isEmpty ? 0 : 24) + 24, colour: room.colour, badge: agent.badge, lead: agent.model, engine: under(agent), doing: agent.takingOverLine ?? agent.doing, avatar: agent.definedAs.map { ($0, agent.avatar) }) {
                            let was = model.only == agent.id
                            model.look(agent: was ? nil : agent.id)
                        }
                        // how far along its task list is, when it keeps one (tap for the list); which tool it is, and
                        // which computer it is on when there are several; then its pin
                        .overlay(alignment: .trailing) {
                            // the pin last, at the edge, away from the marks a tap on the row passes over
                            HStack(spacing: 0) {
                                TasksButton(tasks: list)
                                AgentMarks(agent: agent).allowsHitTesting(false)
                                PinToggle(agent: agent)
                            }
                            .padding(.trailing, 12)
                        }
                        }
                        }
                        // hold and drag it onto another team; or hold, and pick the team from the list
                        .draggable(agent.id) {
                            HStack(spacing: 8) {
                                Badge(text: agent.badge, colour: room.colour, agent: agent.id)
                                Text(agent.callsign).font(.system(size: 16, weight: .medium)).foregroundStyle(Palette.ink)
                            }
                            .padding(.horizontal, 12).padding(.vertical, 8).background(Palette.raised, in: RoundedRectangle(cornerRadius: 12))
                        }
                        .dropDestination(for: String.self) { ids, _ in drop(ids, on: room.id) } isTargeted: { over = $0 ? room.id : (over == room.id ? nil : over) }
                        .contextMenu {
                            // in the order of the menu at the top of its own chat
                            Section {
                                if agent.canStop {
                                    Button { model.stopAgent(agent.id) } label: { Label("Stop", systemImage: "stop.fill") }
                                }
                                if let defined = agent.definedAs {
                                    Button { model.editAgentAsk = EditAgentAsk(name: defined, sessionId: agent.id, definedId: agent.definedId) } label: { Label("Edit agent", systemImage: "person.crop.circle") }
                                } else if agent.renames {
                                    Button { newName = agent.callsign; naming = agent } label: { Label("Rename", systemImage: "pencil") }
                                }
                                Button { model.pin(agent.id, !agent.pinned) } label: { Label(agent.pinned ? "Unpin" : "Pin", systemImage: agent.pinned ? "pin.slash" : "pin") }
                            }
                            Section {
                                // the teams and computers it can go to, in one submenu so the menu stays short
                                Menu {
                                    ForEach(model.view.rooms.filter { agent.moveTo.contains($0.id) }, id: \.id) { other in
                                        Button(other.name) { model.moveAgent(agent, to: .room(room: other.id)) }
                                    }
                                    Button { newTeam = ""; founding = agent } label: { Label("New team", systemImage: "plus") }
                                    // its whole session to another of his computers: asked first, with its work or without
                                    if !agent.moveToComputers.isEmpty {
                                        Section("To another computer") {
                                            ForEach(agent.moveToComputers, id: \.id) { c in
                                                Button { movingTo = ComputerMove(agent: agent, to: c) } label: { Label(c.name, glyph: RadioModel.glyph(c.picture)) }
                                            }
                                        }
                                    }
                                    if !agent.cannotMove.isEmpty { Text(agent.cannotMove) }
                                } label: { Label("Move to", systemImage: "arrow.right.square") }
                                if agent.takeOver && !agent.beingTakenOver {
                                    Button { taking = agent } label: { Label("Take over from the terminal", systemImage: "arrow.down.to.line") }
                                }
                                if agent.givesBack {
                                    Button { model.giveBack(agent) { givenBack = $0 } } label: { Label("Give back to the terminal", systemImage: "arrow.up.to.line") }
                                }
                            }
                            Section {
                                if agent.archives {
                                    Button { model.archive(agent.id, true) } label: { Label("Archive", systemImage: "archivebox") }
                                    Button { model.hide(agent.id, true) } label: { Label("Hide", systemImage: "eye.slash") }
                                }
                                if agent.held {
                                    // the card opens over the chat, once the list has closed
                                    Button {
                                        let (radio, id) = (model, agent.id)
                                        closeList()
                                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.45) { radio.handoffAsk = HandoffAsk(agent: id) }
                                    } label: { Label("Hand off\u{2026}", systemImage: "arrow.triangle.branch") }
                                }
                                EndSessionButton(id: agent.id, name: agent.callsign, choice: $ending)
                            }
                        }
                        .id(MenuRow.agent(agent.id))
                        if agent.definedAs == nil {
                            ForEach(workers.byAgent[agent.id] ?? [], id: \.id) { w in workerRow(w, colour: room.colour) }
                        }
                    }
                    ForEach(roomDormant, id: \.name) { dormant in
                        dormantCard(dormant, colour: room.colour)
                    }
                    } header: {
                    row(dot: room.state, title: room.name, strong: true, on: model.room == room.id && model.only == nil, inset: 0, colour: room.colour) {
                        // a second tap on the one he is looking at goes back to everyone
                        let was = model.room == room.id && model.only == nil
                        model.look(room: was ? nil : room.id)
                    }
                    .contextMenu {
                        Button { newName = room.name; renaming = room } label: { Label("Rename team", systemImage: "pencil") }
                        Button { model.orgAsk = TeamOrgAsk(room: room) } label: { Label("Org & comms", systemImage: "person.2") }
                    }
                    .overlay { if over == room.id { RoundedRectangle(cornerRadius: 14).strokeBorder(Palette.team(room.colour), lineWidth: 2) } }
                    // a new agent for this team: the New agent card, filled in as the team has it
                    .overlay(alignment: .trailing) { NewAgentButton(room: room).padding(.trailing, 6) }
                    .dropDestination(for: String.self) { ids, _ in drop(ids, on: room.id) } isTargeted: { over = $0 ? room.id : (over == room.id ? nil : over) }
                    .padding(.top, 4)
                    // drawn over the agents that scroll under it while its team is at the top
                    .background(Palette.ground)
                    .id(MenuRow.room(room.id))
                    }
                }
                if !ungroupedDormant.isEmpty {
                    let grouped = Dictionary(grouping: ungroupedDormant) { $0.agentCard.team?.trimmingCharacters(in: .whitespacesAndNewlines) ?? "" }
                    let keys = grouped.keys.sorted { a, b in
                        if a.isEmpty != b.isEmpty { return !a.isEmpty }
                        return a.localizedCaseInsensitiveCompare(b) == .orderedAscending
                    }
                    ForEach(keys, id: \.self) { teamName in
                        Text(teamName.isEmpty ? "Not running" : teamName)
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(Palette.quiet)
                            .padding(.horizontal, 14).padding(.top, 14).padding(.bottom, 4)
                        ForEach(grouped[teamName] ?? [], id: \.name) { dormant in
                            dormantCard(dormant, colour: nil)
                        }
                    }
                }
                if model.view.online {
                    Button { model.askNewAgent(in: model.room) } label: {
                        HStack(spacing: 10) {
                            Image(systemName: "plus").font(.system(size: 15, weight: .semibold))
                            Text("New chat").font(.system(size: 16, weight: .medium))
                            Spacer()
                        }
                        .foregroundStyle(Palette.soft).padding(.horizontal, 14).frame(minHeight: 44)
                    }
                    .buttonStyle(.plain).padding(.top, 6)
                }
                // workers whose lead is listed nowhere he can see: under its name
                ForEach(workers.leads, id: \.self) { lead in
                    let reports = workers.byLead[lead] ?? []
                    workersHeader(key: "lead:" + lead, title: lead, count: reports.count, inset: 14)
                    if leadsOpen.contains("lead:" + lead) {
                        ForEach(reports, id: \.id) { w in
                            workerRow(w, colour: nil)
                        }
                    }
                }
                // the agents he put away, faded, at the very foot: closed until he opens it
                if !model.view.archived.isEmpty {
                    Button { withAnimation(.snappy(duration: 0.2)) { archivedOpen.toggle() } } label: {
                        HStack(spacing: 10) {
                            Image(systemName: archivedOpen ? "chevron.down" : "chevron.right").font(.system(size: 12, weight: .semibold))
                            Text("Archived").font(.system(size: 15, weight: .medium))
                            Text("\(model.view.archived.count)").font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.dim)
                            Spacer()
                        }
                        .foregroundStyle(Palette.soft).padding(.horizontal, 14).frame(minHeight: 44).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).padding(.top, 14).opacity(0.7)
                    .accessibilityLabel("Archived, \(model.view.archived.count)")
                    if archivedOpen {
                        ForEach(model.view.archived, id: \.id) { agent in
                            row(dot: nil, title: agent.callsign, strong: false, on: model.only == agent.id, inset: 4, badge: agent.badge) {
                                model.look(agent: agent.id)
                            }
                            .contextMenu {
                                Button { model.archive(agent.id, false) } label: { Label("Unarchive", systemImage: "tray.and.arrow.up") }
                                Button(role: .destructive) { model.remove([agent.id]) } label: { Label("Remove", systemImage: "trash") }
                            }
                            .opacity(0.55)
                            .id(MenuRow.agent(agent.id))
                        }
                        removeAll(hidden: false)
                    }
                }
                // the agents he hid, apart from the ones he put away: not followed at all, still running
                if !model.view.hidden.isEmpty {
                    Button { withAnimation(.snappy(duration: 0.2)) { hiddenOpen.toggle() } } label: {
                        HStack(spacing: 10) {
                            Image(systemName: hiddenOpen ? "chevron.down" : "chevron.right").font(.system(size: 12, weight: .semibold))
                            Text("Hidden").font(.system(size: 15, weight: .medium))
                            Text("\(model.view.hidden.count)").font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.dim)
                            Spacer()
                        }
                        .foregroundStyle(Palette.soft).padding(.horizontal, 14).frame(minHeight: 44).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).padding(.top, 6).opacity(0.7)
                    .accessibilityLabel("Hidden, \(model.view.hidden.count)")
                    if hiddenOpen {
                        ForEach(model.view.hidden, id: \.id) { agent in
                            row(dot: nil, title: agent.callsign, strong: false, on: model.only == agent.id, inset: 4, badge: agent.badge) {
                                model.look(agent: agent.id)
                            }
                            .contextMenu {
                                if let menu = model.desk.hiddenAgentMenu(agent: agent.id) {
                                    ForEach(Array(menu.items.enumerated()), id: \.offset) { _, item in
                                        switch item {
                                        case .show: Button("Show") { model.hide(agent.id, false) }
                                        case .archive: Button("Archive") { model.archive(agent.id, true) }
                                        case .remove: Button("Remove", role: .destructive) { model.remove([agent.id]) }
                                        default: EmptyView()
                                        }
                                    }
                                    EndSessionButton(id: agent.id, name: agent.callsign, choice: $ending)
                                }
                            }
                            .opacity(0.55)
                            .id(MenuRow.agent(agent.id))
                        }
                        removeAll(hidden: true)
                    }
                }
            }
            .padding(.horizontal, 12).padding(.top, 2).padding(.bottom, 10)
            .scrollTargetLayout()
        }
        // opened again, it is where he left it, put there before its first frame
        .scrollPosition($position, anchor: .top)
        .onAppear { if let top = place.opening(in: rows) { position.scrollTo(id: top, anchor: .top) } }
        .onChange(of: position.viewID(type: MenuRow.self)) { _, top in if let top { place.top = top } }
        .onChange(of: drawn) { old, new in stay(old, new) }
        .onScrollPhaseChange { _, phase in scrolling = phase != .idle; if scrolling { hold.until = nil } }
        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, y in moved(to: y) }
        .onDisappear { place.left(rows) }
        // "all agents" stays at the top, whatever the list is scrolled to: its rows go under it, and on a phone
        // under the strip the clock is in
        .safeAreaInset(edge: .top, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                row(dot: nil, title: "all agents", strong: true, on: model.room == nil && model.only == nil, inset: 0) {
                    model.look()
                }
                // a computer that restarted and has agents not started: the way to choose which to start,
                // here too once he closed the card
                ForEach(model.view.unstarted, id: \.computer) { shown in
                    Button {
                        let (radio, computer) = (model, shown.computer)
                        closeList()
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.45) { radio.unstartedAsk = UnstartedAsk(computer: computer) }
                    } label: {
                        HStack(spacing: 10) {
                            Image(systemName: "power").font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.soft)
                            Text("\(shown.title) \u{00B7} \(shown.agents.count) not running").font(.system(size: 15, weight: .medium)).foregroundStyle(Palette.soft).lineLimit(1)
                            Spacer(minLength: 0)
                            Image(systemName: "chevron.right").font(.system(size: 12, weight: .bold)).foregroundStyle(Palette.quiet)
                        }
                        .padding(.horizontal, 12).frame(minHeight: 44).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("unstarted-row")
                }
            }
            .padding(.horizontal, 12).padding(.top, 10).padding(.bottom, 4)
            .background(Palette.ground.ignoresSafeArea(edges: .top))
        }
        // Settings stays at the bottom, whatever the list above it is scrolled to
        .safeAreaInset(edge: .bottom, spacing: 0) {
            // the agents defined in memory, as a tree, beside Settings
            HStack(spacing: 0) {
                Button { model.showAgentsPage = true } label: {
                    HStack(spacing: 10) {
                        Image(systemName: "person.3").font(.system(size: 17, weight: .medium))
                        Text("Agents").font(.system(size: 17, weight: .medium))
                        Spacer()
                    }
                    .padding(.leading, 26).frame(minHeight: 52).contentShape(Rectangle())
                }
                // away off the screen's edge while the list is closed, it is nothing to touch or to read out
                .buttonStyle(.plain).accessibilityLabel("Agents page").accessibilityIdentifier(live ? "open-agents-page" : "agents-page-away").accessibilityHidden(!live)
                Button(action: openSetup) {
                    HStack(spacing: 10) {
                        Image(systemName: "gearshape").font(.system(size: 17, weight: .medium))
                        Text("Settings").font(.system(size: 17, weight: .medium))
                        Spacer()
                    }
                    .padding(.leading, 14).frame(minHeight: 52).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            .foregroundStyle(Palette.ink)
            .background(Palette.ground)
            .overlay(alignment: .top) { Rectangle().fill(Palette.raised).frame(height: 1) }
        }
        // workers to put under their leads: which session each lead runs in is asked of his computers
        // which session each lead runs in, and each named agent's picture, asked of his computers
        .task(id: model.view.workers.map(\.lead)) {
            guard let desk = model.desk, !model.view.demo else { return }
            _ = await Task.detached { desk.definedAgents() }.value
        }
        .darkPage()
        .takeOverAlert($taking)
        .alert("Carry it on in a terminal", isPresented: $givenBack.isSet()) {
            Button("Copy") { if let given = givenBack { UIPasteboard.general.string = given.command }; givenBack = nil }
            Button("Done", role: .cancel) { givenBack = nil }
        } message: {
            Text(givenBack?.command ?? "")
        }
        .confirmEnd($ending, model: model)
        .alert("New team", isPresented: $founding.isSet()) {
            TextField("Name", text: $newTeam).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button("Move") { if let agent = founding { model.moveAgent(agent, to: .new(name: newTeam)) }; founding = nil }
            Button("Cancel", role: .cancel) { founding = nil }
        } message: {
            Text(founding.map { "\($0.callsign) moves to it." } ?? "")
        }
        .alert("Move \(movingTo?.agent.callsign ?? "") to \(movingTo?.to.name ?? "")?", isPresented: $movingTo.isSet()) {
            Button("With its work") { if let m = movingTo { model.moveToComputer(m.agent, m.to, workspace: true) }; movingTo = nil }
            Button("Conversation only") { if let m = movingTo { model.moveToComputer(m.agent, m.to, workspace: false) }; movingTo = nil }
            Button("Cancel", role: .cancel) { movingTo = nil }
        } message: {
            Text(movingTo.map { m in
                let from = m.agent.station.map(model.computerName) ?? "its computer"
                return "It carries on there and ends on \(from) once it's running. Its work is its branch and what isn't committed yet."
            } ?? "")
        }
        .alert(notMoved ?? "", isPresented: $notMoved.isSet()) {
            Button("OK", role: .cancel) { notMoved = nil }
        }
        .selectsAllWhenEditing(renaming != nil || naming != nil)
        .alert("Rename team", isPresented: $renaming.isSet()) {
            TextField("Name", text: $newName).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button("Rename") { if let room = renaming { model.renameTeam(room, to: newName) }; renaming = nil }
            Button("Cancel", role: .cancel) { renaming = nil }
        } message: {
            Text("Its agents keep working in it.")
        }
        .alert("Rename agent", isPresented: $naming.isSet()) {
            TextField("Name", text: $newName).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button("Rename") { if let agent = naming { model.renameAgent(agent.id, to: newName, was: agent.callsign) }; naming = nil }
            Button("Cancel", role: .cancel) { naming = nil }
        } message: {
            Text("Say this name to talk to it.")
        }
    }

    private func row(dot: AgentState?, title: String, strong: Bool, on: Bool, inset: CGFloat, reserve: CGFloat = 0, colour: UInt8? = nil, badge: String? = nil, lead: String = "", engine: [String] = [], doing: String? = nil, avatar: (name: String, version: String?)? = nil, pick: @escaping () -> Void) -> some View {
        Button {
            // (every pick goes through look(), which lets go of a message he had picked)
            pick()
            closeList()
        } label: {
            HStack(spacing: 10) {
                if let dot { StateDot(state: dot).id(dot) }
                // an agent's badge on its team's colour; a team's own row carries the colour as a small mark
                // an agent defined in memory with a picture: the picture in place of its badge
                if let avatar { AgentAvatar(name: avatar.name, version: avatar.version, size: 22, badge: badge.map { ($0, colour) }) } else if let colour, let badge { Badge(text: badge, colour: colour) } else if let colour { RoundedRectangle(cornerRadius: 3).fill(Palette.team(colour)).frame(width: 10, height: 10) }
                // the name, with the model and thinking level it runs on small underneath, and the computer it is on
                // when there are several; then what it is doing in what room is left
                VStack(alignment: .leading, spacing: 0) {
                    // a long name goes onto a second line before it is cut: agents named alike differ at the end
                    Text(title).font(.system(size: strong ? 17 : 16, weight: strong ? .semibold : .regular).leading(.tight)).lineLimit(2).multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                    if !lead.isEmpty || !engine.isEmpty || doing != nil {
                        // one line, always: the model stays, and while it works what follows gives way to what it
                        // is doing, in green, and comes back when it stops. This line never changes the row's height.
                        HStack(spacing: 0) {
                            if !lead.isEmpty { Text(lead + " \u{b7} ").foregroundStyle(Palette.quiet) }
                            ZStack(alignment: .leading) {
                                Text(engine.joined(separator: " \u{b7} ")).foregroundStyle(Palette.quiet).opacity(doing == nil ? 1 : 0)
                                Text(doing ?? "").foregroundStyle(Palette.signal.opacity(0.9)).opacity(doing == nil ? 0 : 1)
                            }
                        }
                        .font(.system(size: 12, weight: .medium)).lineLimit(1)
                        .animation(.easeInOut(duration: 0.3), value: doing)
                    }
                }
                .layoutPriority(1)
                Spacer(minLength: 8)
                if on { Image(systemName: "checkmark").font(.system(size: 14, weight: .bold)).foregroundStyle(Palette.signal) }
            }
            // `reserve`: room kept at the end for marks laid over the row, so the name stops short of them
            // (room above and below, so a name on two lines does not touch the rows next to it)
            .padding(.leading, 14 + inset).padding(.trailing, 14 + reserve).padding(.vertical, 6)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            .background(on ? Palette.card : .clear, in: RoundedRectangle(cornerRadius: 14))
            .contentShape(RoundedRectangle(cornerRadius: 14))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title + engine.map { ", " + $0 }.joined() + (dot.map { ", " + RadioModel.spoken(state: $0) } ?? ""))
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// A row of the list of agents, by what it is: where the list is scrolled to is kept as the one at its top.
enum MenuRow: Hashable {
    case all
    case room(String)
    case agent(String)
}

/// How far down the list of agents is scrolled, kept without drawing anything again as it changes.
private final class MenuHold {
    var y: CGFloat = 0
    /// Until then, a move of the list that he did not make is undone.
    var until: Date?
}

/// Where the list of agents was scrolled to, kept while the app runs by the screen that opens it: the list is made
/// anew each time it opens, and opens here. Kept as the row at its top, not a distance, so it holds as rows come
/// and go.
@Observable final class MenuPlace {
    /// The row at the top of the list as he left it; none, the top of the list.
    var top: MenuRow?
    /// The rows as the list last showed them, in order: for the nearest one still there, once his is gone.
    @ObservationIgnored private var order: [MenuRow] = []

    /// The list closed, showing `rows`.
    func left(_ rows: [MenuRow]) { order = rows }

    /// The row to open at, of `rows`: the one he left at the top; when it is gone, the nearest of those around it
    /// that is still there; when none is, the top.
    func opening(in rows: [MenuRow]) -> MenuRow? {
        guard let top, !rows.contains(top) else { return top }
        guard let at = order.firstIndex(of: top) else { return nil }
        let present = Set(rows)
        for step in 1..<max(order.count, 1) {
            for i in [at - step, at + step] where order.indices.contains(i) && present.contains(order[i]) { return order[i] }
        }
        return nil
    }
}

/// The mark a chosen agent's card carries: the checkmark any chosen row in the list has, not a border.
private struct Selected: View {
    var body: some View {
        Image(systemName: "checkmark").font(.system(size: 14, weight: .bold)).foregroundStyle(Palette.signal).padding(.trailing, 14)
    }
}
