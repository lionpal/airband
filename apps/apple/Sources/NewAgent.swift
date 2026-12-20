import SwiftUI

/// The New chat card: which computer and which of its coding tools (each as the account it uses there now), as
/// tiles on the card itself, two to a row, one picked from the start; then the folder it works in and its
/// settings, rows that slide to their choices. Agent Builder's card picks a coding tool. Opened from a team, everything starts as that team has it; nothing starts until
/// he presses Start.
struct NewAgentSheet: View {
    /// How many recent folders are offered.
    private static let recentShown = 8
    /// The coding tool he started his last new agent with, by id.
    @AppStorage("airband.newAgent.tool") private var lastTool = ""
    /// The coding tool he started his last new chat with, as the card lists it ([`DeskChatStart.id`]).
    @AppStorage("airband.newChat.start") private var lastStart = ""
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    /// The team it was opened from, by its room id: the agent joins it where it works, unless he picks elsewhere.
    let room: String?
    var helper = false
    /// Agent Builder's tool, computer and settings shown one by one, to change: closed until he taps Change.
    @State private var customizing = false
    @State private var available: [CodingTool] = []
    @State private var settingsReady = false
    private var tools: [CodingTool] { helper ? available : model.usedTools }
    @State private var path: [Step] = []
    @State private var computer = ""
    @State private var tool = ""
    /// The coding tools a chat can start with on the computer picked, and the one picked, by id.
    @State private var starts: [DeskChatStart] = []
    @State private var startPicked = ""
    @State private var startsLoading = false
    @State private var recent: [DeskRecent] = []
    /// The folder new projects are made in on that computer, whole and as he reads it; empty from an older one.
    @State private var projects = ""
    @State private var projectsShown = ""
    @State private var loading = false
    /// A folder he chose. Nothing, from a team on its own computer, is the team's own folder.
    @State private var place: Place?
    @State private var name = ""
    /// The tool's settings for a new agent, with his defaults chosen, and what he changed of them (setting → choice).
    @State private var settings: [DeskSetting] = []
    @State private var picks: [String: String] = [:]
    /// What he changed is kept as his default for new chats of this tool, as he starts it: on until he unticks it.
    @State private var keepAsDefault = true
    @State private var starting = false
    @State private var attempt: UUID?
    @State private var checking = false
    @State private var wrong: String?

    /// Where the agent is to work.
    struct Place: Equatable {
        var folder: String
        var shown: String
        /// The folder's own name, as the computer listed it (`DeskFolder.name`); nothing when it was never
        /// listed as one inside another, such as his home folder.
        var called: String?
        /// A new folder is made inside it, called as the team is.
        var make = false
        /// A team works there already: the agent joins it, and its name is not his to change here.
        var team = false
        /// The team's name, as the computer has it or would give it there. Empty for a new folder: he names it.
        var name = ""
    }

    /// The pages the card slides to.
    enum Step: Hashable { case computer, tool, account, folder, walk, setting(String) }

    private var picked: DeskChatStart? { starts.first { $0.id == startPicked } }

    private var team: DeskRoom? { room.flatMap { id in (model.view.listed + model.view.rooms).first { $0.id == id } } }
    /// The computer the team is on: one of its agents' ([`DeskMember.station`]), or his only one.
    private var teamComputer: String? { team.flatMap { $0.members.lazy.compactMap(\.station).first } ?? (team != nil ? model.onlyComputer : nil) }
    /// The agent joins the team where it works: opened from a team, on its computer, with no other folder chosen.
    private var teamOnComputer: Bool {
        team?.members.contains { ($0.station ?? model.onlyComputer) == computer } == true
    }
    private var inTeam: Bool { teamOnComputer && place == nil }
    /// What the computer will call a new team: the core names it by the computer's own rule.
    private var teamCalled: String { teamName(written: name) }
    private var ready: Bool {
        !starting && !computer.isEmpty && (helper ? (tools.isEmpty || !tool.isEmpty) : picked != nil) && (helper ? (!tool.isEmpty && settingsReady) : (inTeam || (place != nil && !teamCalled.isEmpty)))
    }
    private func inProjects(_ p: Place) -> Bool { p.make && !projects.isEmpty && p.folder == projects }
    private var newInProjects: Place { Place(folder: projects, shown: projectsShown, make: true) }

    var body: some View {
        NavigationStack(path: $path) {
            Form {
                if helper {
                    Section {
                        Text("Tell Agent Builder what to automate. It drafts the agent for you to approve.")
                            .listRowBackground(Palette.card)
                    }
                    Section {
                        link(.folder, "Folder", value: place?.shown, placeholder: "None (general)", id: "new-agent-folder", loading: loading && place == nil)
                    } header: {
                        if model.view.stations.count > 1, let host = model.view.stations.first(where: { $0.id == computer })?.name {
                            Text("On \(host)")
                        }
                    }
                }
                if !helper {
                    tiles("Computer", id: "new-agent-computers") {
                        ForEach(model.view.stations, id: \.id) { s in
                            PickTile(chosen: s.id == computer, id: "new-agent-computer-\(s.id)", tap: { pickComputer(s.id) }) {
                                RadioModel.glyph(s.picture).image.frame(width: 20, height: 20).foregroundStyle(Palette.ink)
                            } words: {
                                Text(s.name).foregroundStyle(Palette.ink).lineLimit(2)
                            }
                        }
                    }
                    tiles("Coding agent", id: "new-agent-accounts", loading: startsLoading && starts.isEmpty) {
                        ForEach(starts, id: \.id) { s in
                            PickTile(chosen: s.id == startPicked, id: "new-agent-start-\(s.tool)", tap: { pickStart(s.id) }) {
                                ToolMark(tool: s.tool, size: 20)
                            } words: {
                                VStack(alignment: .leading, spacing: 1) {
                                    Text(s.toolName).foregroundStyle(Palette.ink).lineLimit(1)
                                    Text(accountLabel(s)).font(.footnote)
                                        .foregroundStyle(s.label.isEmpty ? Palette.quiet : Palette.soft).lineLimit(1).truncationMode(.middle)
                                }
                            }
                        }
                    }
                    if starts.isEmpty && !startsLoading && !computer.isEmpty {
                        Section { Text("This computer has no coding agents airband can start.").foregroundStyle(Palette.quiet).listRowBackground(Palette.card) }
                    }
                }
                if !helper || customizing {
                Section {
                    if helper { link(.computer, "Computer", value: model.view.stations.first { $0.id == computer }?.name, id: "new-agent-computer") }
                    if helper, !tools.isEmpty { link(.tool, "Coding agent", value: tools.first { $0.id == tool }?.name, id: "new-agent-tool") }
                    if !helper { link(.folder, "Folder", value: folderShown, id: "new-agent-folder", loading: loading && place == nil && !inTeam) }
                    if !helper, let place, !place.team {
                        HStack {
                            Text("Team")
                            TextField("Name", text: $name).multilineTextAlignment(.trailing).foregroundStyle(Palette.soft)
                                .textInputAutocapitalization(.never).autocorrectionDisabled()
                        }
                        .listRowBackground(Palette.card)
                    }
                }
                // MARK: Settings: the core's defaults for a new agent of this tool on this computer
                // (`RadioModel.agentDefaults`, from the PC's pc/agent-defaults). None are listed in Swift.
                if !settings.isEmpty {
                    Section {
                        ForEach(settings, id: \.id) { s in
                            link(.setting(s.id), s.name, value: chosen(in: s), id: "new-agent-setting-\(s.id)")
                        }
                    }
                }
                }
                if let wrong {
                    Section { Text(wrong).foregroundStyle(.red).listRowBackground(Palette.card) }
                }
            }
            .disabled(starting)
            .formStyle(.grouped).scrollContentBackground(.hidden).background(Palette.ground.ignoresSafeArea())
            .safeAreaInset(edge: .bottom, spacing: 0) { startButton }
            .navigationTitle(helper ? "New agent" : "New chat").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(starting ? "Close" : "Cancel") { attempt = nil; dismiss() }.foregroundStyle(Palette.soft) } }
            #if os(iOS)
            .toolbarBackground(Palette.ground, for: .navigationBar)
            #endif
            .navigationDestination(for: Step.self) { step in page(step).environmentObject(model) }
        }
        .preferredColorScheme(.dark)
        .presentationSizing(.page)
        .onAppear(perform: fill)
        // the computers and tools can become known after the card opens: filled then, as on opening
        .onChange(of: model.view.stations) { _, _ in if computer.isEmpty { fill() } }
        .onDisappear { attempt = nil }
        .task(id: attempt) {
            // Count from the tap, even when the computer has yet to answer the folder request.
            // Slow coding tools (like Antigravity) can take over 60 seconds to boot.
            guard let id = attempt else { return }
            do {
                try await Task.sleep(for: .seconds(5))
                guard attempt == id else { return }
                checking = true
                // Just past the core's 130 s wait so the core answer wins cleanly instead of racing.
                try await Task.sleep(for: .seconds(130))
            } catch { return }
            finish(id, agent: nil, problem: nil, label: launchLabel)
        }
        .onChange(of: model.view.tools) { _, _ in if helper && tool.isEmpty { tool = firstTool; loadSettings() } }
    }

    // MARK: The card's rows

    private var folderShown: String? {
        if let place { return place.make ? "New folder in \(place.shown)" : place.shown }
        return inTeam ? team?.name : nil
    }

    /// A row that slides to its choices: what it is, and what is chosen.
    private func link(_ step: Step, _ title: String, value: String?, placeholder: String = "Choose", id: String, loading: Bool = false) -> some View {
        NavigationLink(value: step) {
            HStack {
                Text(title).foregroundStyle(Palette.ink)
                Spacer(minLength: 12)
                if loading { ProgressView().controlSize(.small) } else { Text(value ?? placeholder).foregroundStyle(value == nil ? Palette.quiet : Palette.soft).lineLimit(1).truncationMode(.head) }
            }
        }
        .listRowBackground(Palette.card)
        .accessibilityIdentifier(id).accessibilityValue(value ?? "")
    }

    /// Where Agent Builder runs, in one line: "Claude Code on Mac mini · Opus · Bypass".
    private var runsOn: String {
        let place = [tools.first { $0.id == tool }?.name, model.view.stations.first { $0.id == computer }?.name].compactMap { $0 }
        let head = place.count == 2 ? "\(place[0]) on \(place[1])" : place.joined()
        let values = settings.map { chosen(in: $0) }.filter { v in
            !v.isEmpty && v.caseInsensitiveCompare("Tool's default") != .orderedSame && v.caseInsensitiveCompare("Tool\u{2019}s default") != .orderedSame && v.caseInsensitiveCompare("Default") != .orderedSame
        }
        return ([head] + values).filter { !$0.isEmpty }.joined(separator: " \u{00B7} ")
    }

    private var startButton: some View {
        VStack(spacing: 8) {
            Button(action: start) {
                Text(starting ? "Starting\u{2026}" : "Start").font(.system(size: 18, weight: .semibold))
                    .foregroundStyle(Palette.goWords(ready || starting)).frame(maxWidth: 520, minHeight: 56).frame(maxWidth: .infinity)
                    .background(Palette.goFill(ready || starting), in: RoundedRectangle(cornerRadius: 18))
                    .animation(.easeOut(duration: 0.15), value: ready)
            }
            .buttonStyle(.plain).disabled(!ready).accessibilityIdentifier("new-agent-start")
            if helper && starting {
                Text("This can take a minute. You can close this and it\u{2019}ll open when ready.")
                    .font(.footnote).foregroundStyle(Palette.soft).multilineTextAlignment(.center)
            } else if checking {
                Text("This can take a minute. You can close this without stopping it.")
                    .font(.footnote).foregroundStyle(Palette.soft).multilineTextAlignment(.center)
            } else {
                keepRow.disabled(starting)
            }
            if helper && !customizing && !runsOn.isEmpty {
                HStack(spacing: 6) {
                    Text(runsOn).font(.footnote).foregroundStyle(Palette.soft).lineLimit(2)
                    if !starting { Button("Change") { customizing = true }.font(.footnote.weight(.medium)).accessibilityIdentifier("new-agent-change") }
                }
            }
        }
        .padding(.horizontal, 20).padding(.vertical, 12).frame(maxWidth: 560).frame(maxWidth: .infinity).background(Palette.ground)
    }

    /// The settings he changed from his defaults for this tool (setting → choice).
    private var changed: [String: String] {
        picks.filter { id, pick in settings.first { $0.id == id }.map { $0.choices.first(where: \.chosen)?.id != pick } ?? false }
    }

    /// Under the button when he changed a setting: keep it as the default for new chats of this tool, ticked.
    @ViewBuilder private var keepRow: some View {
        if !changed.isEmpty, let name = tools.first(where: { $0.id == tool })?.name ?? picked?.toolName {
            Button { keepAsDefault.toggle() } label: {
                HStack(spacing: 8) {
                    Image(systemName: keepAsDefault ? "checkmark.square.fill" : "square").font(.system(size: 17))
                        .foregroundStyle(keepAsDefault ? Palette.read : Palette.quiet)
                    Text("Save as default for new \(name) chats").font(.footnote).foregroundStyle(Palette.soft)
                }
                .frame(minHeight: 32).contentShape(Rectangle())
            }
            .buttonStyle(.plain).accessibilityIdentifier("new-agent-keep-default")
            .accessibilityAddTraits(keepAsDefault ? .isSelected : [])
        }
    }

    /// What a setting is set to: his change, or the default the core gave.
    private func chosen(in s: DeskSetting) -> String {
        if let pick = picks[s.id], let c = s.choices.first(where: { $0.id == pick }) { return c.name }
        return s.now
    }

    // MARK: The pages it slides to

    @ViewBuilder private func page(_ step: Step) -> some View {
        switch step {
        case .computer:
            choices("Computer", model.view.stations.map { Choice(id: $0.id, name: $0.name, glyph: RadioModel.glyph($0.picture)) }, chosen: computer, pick: pickComputer)
        case .tool:
            choices("Coding agent", tools.map { Choice(id: $0.id, name: $0.name, asset: Marks.tool($0.id)) }, chosen: tool) { pick in
                guard pick != tool else { return }
                tool = pick
                loadSettings()
            }
        case .account:
            accounts
        case .folder:
            folders
        case .walk:
            FolderWalk(computer: computer, allowNew: !helper) { chosen in
                place = chosen
                // a folder that is there gives the team its name; a new one is named by him
                name = chosen.name
                path = []
            }
        case .setting(let id):
            if let s = settings.first(where: { $0.id == id }) {
                let now = picks[s.id] ?? s.choices.first(where: \.chosen)?.id ?? ""
                choices(s.name, s.choices.map { Choice(id: $0.id, name: $0.name) }, chosen: now) { pick in
                    picks[s.id] = pick
                }
            }
        }
    }

    /// Pick the computer: its tools and folders are asked for again, and the folder chosen on another is let go.
    private func pickComputer(_ pick: String) {
        guard pick != computer else { return }
        computer = pick
        (recent, projects, projectsShown) = ([], "", "")
        if helper { loadSettings() } else { loadStarts() }
        (place, name) = (nil, "")
        load()
    }

    /// A few things to pick as tiles, two to a row, under their title.
    private func tiles<Content: View>(_ title: String, id: String, loading: Bool = false, @ViewBuilder content: () -> Content) -> some View {
        Section {
            LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) { content() }
                // the list rounds each section's corners: kept clear of them, so a picked tile's edge is not cut
                .padding(6).listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                .accessibilityElement(children: .contain).accessibilityIdentifier(id)
        } header: {
            HStack(spacing: 8) {
                Text(title)
                if loading { ProgressView().controlSize(.mini) }
            }
        }
    }

    /// One of a few things to pick, with its mark.
    struct Choice {
        var id: String
        var name: String
        var glyph: Glyph?
        var asset: String?
    }

    /// A page of choices, the chosen one checked: a tap picks it and slides back to the card.
    private func choices(_ title: String, _ all: [Choice], chosen: String, pick: @escaping (String) -> Void) -> some View {
        Form {
            Section {
                ForEach(all, id: \.id) { c in
                    Button {
                        pick(c.id)
                        path = []
                    } label: {
                        HStack(spacing: 12) {
                            if let glyph = c.glyph { glyph.image.frame(width: 22) }
                            if let asset = c.asset, UIImage(named: asset) != nil { Image(asset).resizable().scaledToFit().frame(width: 20, height: 20) }
                            Text(c.name).foregroundStyle(Palette.ink)
                            Spacer()
                            if c.id == chosen { Image(systemName: "checkmark").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.signal) }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).listRowBackground(Palette.card)
                    .accessibilityAddTraits(c.id == chosen ? .isSelected : [])
                }
            }
        }
        .formStyle(.grouped).scrollContentBackground(.hidden).background(Palette.ground.ignoresSafeArea())
        .navigationTitle(title).navigationBarTitleDisplayMode(.inline)
    }

    // The Accounts page may still know who was using this tool while the tower checks
    // again. This label never supplies an account id to the launch request.
    private func accountLabel(_ start: DeskChatStart) -> String {
        if !start.label.isEmpty { return start.label }
        if let cached = model.accountStations.first(where: { $0.station == computer })?.accounts
            .first(where: { $0.harness == start.tool && $0.live }), !cached.label.isEmpty {
            return "Last used \(cached.label)"
        }
        return "Use current login"
    }

    /// A tool as the card says it: "Claude Code · you@example.com", or its name alone when it has no account in use.
    static func called(_ s: DeskChatStart) -> String {
        s.label.isEmpty ? s.toolName : "\(s.toolName) \u{00B7} \(s.label)"
    }

    /// The computer's coding tools, one row each: its mark, its name, who makes it and the account it uses there
    /// now. A tap picks the tool, and the chat starts as that account.
    private var accounts: some View {
        Form {
            Section {
                ForEach(starts, id: \.id) { s in
                    Button {
                        pickStart(s.id)
                        path = []
                    } label: {
                        ChatStartRow(start: s, accountLabel: accountLabel(s), chosen: s.id == startPicked).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).listRowBackground(Palette.card)
                    .accessibilityIdentifier("new-agent-start-\(s.tool)")
                    .accessibilityAddTraits(s.id == startPicked ? .isSelected : [])
                }
            }
            if starts.isEmpty && !startsLoading {
                Section { Text("This computer has no coding agents airband can start.").foregroundStyle(Palette.quiet).listRowBackground(Palette.card) }
            }
        }
        .formStyle(.grouped).scrollContentBackground(.hidden).background(Palette.ground.ignoresSafeArea())
        .navigationTitle("Coding agent").navigationBarTitleDisplayMode(.inline)
    }

    /// Pick how the chat starts: its tool comes with it, and that tool's settings are asked for again.
    private func pickStart(_ id: String) {
        guard let s = starts.first(where: { $0.id == id }) else { return }
        startPicked = id
        if s.tool != tool {
            tool = s.tool
            loadSettings()
        }
    }

    /// The computer's coding tools, asked again whenever he picks another computer. The one picked first is the one
    /// he started his last chat with, else the tool he used last, else the first with an account in use.
    private func loadStarts() {
        starts = []
        startPicked = ""
        guard !computer.isEmpty else { return }
        startsLoading = true
        let asked = computer
        model.chatStarts(on: computer) { found, failed in
            guard asked == computer else { return }
            startsLoading = false
            starts = found ?? []
            if let failed { wrong = failed }
            let first = starts.first { $0.id == lastStart } ?? starts.first { $0.tool == lastTool } ?? starts.first { $0.live } ?? starts.first
            if let first { pickStart(first.id) } else { tool = "" }
            #if DEBUG
            // development only: `-airband.devNewAgent account` opens the list of coding agents, for a screenshot
            if Dev.text("devNewAgent") == "account" { path = [.account] }
            #endif
        }
    }

    /// Where it works: the team's own folder, the folders his coding tools worked in lately, a new one in the
    /// projects folder, or any other, walked to.
    private var folders: some View {
        Form {
            Section {
                if helper {
                    folderRow("None (general)", chosen: place == nil) { (place, name) = (nil, "") }
                }
                if let team, teamOnComputer {
                    folderRow(team.name, chosen: inTeam) { (place, name) = (nil, "") }
                }
                if !helper, !projects.isEmpty {
                    folderRow("New folder in \(projectsShown)", chosen: place.map(inProjects) ?? false) { (place, name) = (newInProjects, "") }
                }
                ForEach(recent.prefix(Self.recentShown), id: \.folder) { r in
                    folderRow(r.shown, chosen: place?.folder == r.folder && place?.make == false) {
                        (place, name) = (Place(folder: r.folder, shown: r.shown, team: r.team), r.name)
                    }
                }
                if loading && recent.isEmpty { ProgressView().frame(maxWidth: .infinity).listRowBackground(Palette.card) }
            }
            Section {
                NavigationLink(value: Step.walk) { Text("Choose another folder").foregroundStyle(Palette.ink) }
                    .listRowBackground(Palette.card).disabled(computer.isEmpty)
            }
        }
        .formStyle(.grouped).scrollContentBackground(.hidden).background(Palette.ground.ignoresSafeArea())
        .navigationTitle("Folder").navigationBarTitleDisplayMode(.inline)
    }

    private func folderRow(_ title: String, chosen: Bool, tap: @escaping () -> Void) -> some View {
        Button {
            tap()
            path = []
        } label: {
            HStack(spacing: 12) {
                Image(systemName: "folder").foregroundStyle(Palette.quiet).frame(width: 22)
                Text(title).foregroundStyle(Palette.ink).lineLimit(1).truncationMode(.head)
                Spacer()
                if chosen { Image(systemName: "checkmark").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.signal) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain).listRowBackground(Palette.card).accessibilityAddTraits(chosen ? .isSelected : [])
    }

    // MARK: Filling it in

    /// The tool he used last, when he still uses it; else the only one.
    private var firstTool: String {
        if tools.contains(where: { $0.id == lastTool }) { return lastTool }
        return model.onlyTool?.id ?? ""
    }

    /// From where he opened it: the team's computer, else his only one; the tool he used last.
    private func fill() {
        if computer.isEmpty { computer = teamComputer ?? (helper ? (model.view.mainComputer ?? model.view.stations.first?.id) : nil) ?? model.onlyComputer ?? "" }
        if helper {
            if tool.isEmpty { tool = firstTool }
            loadSettings()
        } else if starts.isEmpty {
            loadStarts()
        }
        load()
    }

    private func load() {
        if helper {
            available = []
            tool = ""
            settings = []
            settingsReady = false
            if !computer.isEmpty {
                let asked = computer
                model.ask("Could not load coding agents.", { try self.model.desk.computerTools(computer: asked) }) { found, failed in
                    guard computer == asked else { return }
                    available = found ?? []
                    wrong = failed ?? (available.isEmpty ? "This computer has no coding agents available." : nil)
                    tool = [lastTool, model.onlyTool?.id].compactMap { $0 }.first { id in available.contains { $0.id == id } } ?? available.first?.id ?? ""
                    loadSettings()
                }
            }
        }
        // with no computer picked there is nowhere to list folders from yet
        guard !computer.isEmpty else { (recent, projects, projectsShown, loading) = ([], "", "", false); return }
        loading = true
        let asked = computer
        model.recentFolders(on: computer) { found, _ in
            guard asked == computer else { return }
            loading = false
            // folders that cannot be read leave only the team's own and walking to one
            (recent, projects, projectsShown) = found.map { ($0.folders, $0.projects, $0.projectsShown) } ?? ([], "", "")
            // nowhere he has worked yet, and no team to join: a new folder in the projects folder, which he names
            if !helper, let found, found.folders.isEmpty, !found.projects.isEmpty, place == nil, !inTeam { (place, name) = (newInProjects, "") }
            #if DEBUG
            // development only: `-airband.devNewAgent pick` chooses the first folder, `walk` opens the walk to
            // another, `start` chooses the first and starts an agent there. For a screenshot.
            let dev = Dev.text("devNewAgent")
            if dev == "walk" { path = [.folder, .walk] }
            if dev == "pick" || dev == "start", let first = recent.first {
                (place, name) = (Place(folder: first.folder, shown: first.shown, team: first.team), first.name)
                if dev == "start" { start() }
            }
            // `make` asks for a new folder in his home folder, called as the team is, and starts an agent there
            if dev == "make" {
                model.folders(on: computer, under: "") { home, _ in
                    guard let home else { return }
                    (place, name) = (Place(folder: home.path, shown: home.shown, make: true), "attic")
                    start()
                }
            }
            #endif
        }
    }

    /// The tool's settings on that computer, with his defaults: changing the computer or the tool asks again.
    private func loadSettings() {
        settingsReady = false
        settings = []
        picks = [:]
        guard !computer.isEmpty, !tool.isEmpty else { settings = []; return }
        let asked = (computer, tool)
        model.ask("Could not load these settings.", { try self.model.desk.agentDefaults(computer: asked.0, tool: asked.1) }) { found, failed in
            guard asked == (computer, tool) else { return }
            settings = found ?? []
            settingsReady = failed == nil
            wrong = failed
        }
    }

    private func start() {
        guard ready else { return }
        (starting, wrong) = (true, nil)
        if !tool.isEmpty { lastTool = tool }
        if !helper, let picked { lastStart = picked.id }
        if keepAsDefault, !tool.isEmpty {
            let (harness, kept) = (tool, changed)
            for (setting, value) in kept {
                model.ask("That was not saved as your default.", { try self.model.desk.setNewAgentDefault(harness: harness, setting: setting, value: value) }) { _, problem in if let problem { model.notice = .warning(problem) } }
            }
        }
        let id = UUID()
        attempt = id
        let label = launchLabel
        let radio = model
        let startedOnly = radio.only
        radio.beginLaunch(id: id, label: label)
        if helper {
            let (station, harness, folder, settings) = (computer, tool, place?.folder, picks)
            radio.ask("Agent Builder did not start.", { try radio.desk.startNamedAgentChat(computer: station, tool: harness, folder: folder, settings: settings) }) { result, failed in
                let chat = result ?? nil
                let sheetOpen = attempt == id
                radio.completeLaunch(id: id, agent: chat, error: failed, sheetOpen: sheetOpen, startedOnly: startedOnly)
                guard sheetOpen else { return }
                finish(id, agent: chat, problem: failed, label: label)
            }
            return
        }
        guard let picked else { radio.completeLaunch(id: id, agent: nil, error: nil, sheetOpen: true, startedOnly: startedOnly); return }
        let folder = place.map { DeskCardFolder(path: $0.folder, shown: $0.shown, make: $0.make, name: teamCalled) }
        radio.startChat(in: room, folder: folder, on: computer, start: picked, settings: picks) { agent, problem in
            let sheetOpen = attempt == id
            radio.completeLaunch(id: id, agent: agent, error: problem, sheetOpen: sheetOpen, startedOnly: startedOnly)
            guard sheetOpen else { return }
            finish(id, agent: agent, problem: problem, label: label)
        }
    }

    private var launchLabel: String {
        if helper { return "Agent Builder" }
        let target = teamCalled.trimmingCharacters(in: .whitespacesAndNewlines)
        return target.isEmpty ? "new chat" : "new chat in \(target)"
    }

    /// Update the open sheet when its launch finishes or times out. Keeps the sheet open with an error on
    /// timeout instead of dropping the user back on the homepage.
    private func finish(_ id: UUID, agent: String?, problem: String?, label: String) {
        guard attempt == id else { return }
        attempt = nil
        checking = false
        if let problem {
            (starting, wrong) = (false, problem)
            return
        }
        if agent != nil {
            dismiss()
            return
        }
        model.completeLaunch(id: id, agent: nil, error: nil, sheetOpen: true, startedOnly: model.only)
        let title = label.prefix(1).uppercased() + label.dropFirst()
        (starting, wrong) = (false, "\(title) did not appear in time. Check the agent list or try again.")
    }
}

/// Walk a computer's folders to the one an agent should work in. It starts at his home folder and goes up from
/// there to the top of the disk, and into other disks.
struct FolderWalk: View {
    @EnvironmentObject var model: RadioModel
    let computer: String
    var allowNew = true
    let use: (NewAgentSheet.Place) -> Void
    @State private var here: DeskFolders?
    /// Each folder's own name by its path, as the listings it was inside gave it.
    @State private var named: [String: String] = [:]
    @State private var makeNew = false
    @State private var loading = false
    @State private var wrong: String?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text(here?.shown ?? " ").font(.system(size: 15)).foregroundStyle(Palette.soft).lineLimit(2).truncationMode(.head)
                VStack(spacing: 0) {
                    if let here {
                        if let up = here.up {
                            line("arrow.up", "Up", dim: true) { open(up) }
                        }
                        ForEach(here.folders, id: \.path) { folder in
                            Rectangle().fill(Palette.raised).frame(height: 1)
                            line("folder", folder.name, dim: false) { open(folder.path) }
                        }
                        if here.folders.isEmpty {
                            Rectangle().fill(Palette.raised).frame(height: 1)
                            Text("No folders inside this one").font(.system(size: 15)).foregroundStyle(Palette.quiet).frame(maxWidth: .infinity, minHeight: 48, alignment: .leading).padding(.horizontal, 14)
                        }
                    } else if loading {
                        ProgressView().tint(Palette.quiet).frame(maxWidth: .infinity, minHeight: 96)
                    }
                }
                .background(Palette.card, in: RoundedRectangle(cornerRadius: 14)).clipShape(RoundedRectangle(cornerRadius: 14))
                if allowNew {
                    Toggle("Make a new folder here", isOn: $makeNew).font(.system(size: 16)).foregroundStyle(Palette.ink).tint(Palette.signal)
                        .padding(.horizontal, 14).frame(minHeight: 52).background(Palette.card, in: RoundedRectangle(cornerRadius: 14))
                }
                if let wrong { Text(wrong).font(.system(size: 14)).foregroundStyle(.red) }
            }
            .padding(.horizontal, 20).padding(.top, 8).padding(.bottom, 20)
            .frame(maxWidth: 560).frame(maxWidth: .infinity)
        }
        .background(Palette.ground.ignoresSafeArea())
        .safeAreaInset(edge: .bottom, spacing: 0) {
            Button {
                if let here { use(NewAgentSheet.Place(folder: here.path, shown: here.shown, called: named[here.path], make: makeNew, team: here.hasTeam && !makeNew, name: makeNew ? "" : here.team)) }
            } label: {
                Text(makeNew ? "New folder in \(here?.shown ?? "")" : "Use \(here?.shown ?? "")").font(.system(size: 18, weight: .semibold)).lineLimit(1).truncationMode(.head)
                    .foregroundStyle(Palette.goWords(here != nil)).padding(.horizontal, 16).frame(maxWidth: 520, minHeight: 56).frame(maxWidth: .infinity)
                    .background(Palette.goFill(here != nil), in: RoundedRectangle(cornerRadius: 18))
            }
            .buttonStyle(.plain).disabled(here == nil).padding(.horizontal, 20).padding(.vertical, 12).frame(maxWidth: 560).frame(maxWidth: .infinity).background(Palette.ground)
        }
        .navigationTitle("Choose a folder").navigationBarTitleDisplayMode(.inline)
        #if os(iOS)
        .toolbarBackground(Palette.ground, for: .navigationBar)
        #endif
        .onAppear { if here == nil { open("") } }
    }

    private func line(_ symbol: String, _ text: String, dim: Bool, tap: @escaping () -> Void) -> some View {
        Button(action: tap) {
            HStack(spacing: 12) {
                Image(systemName: symbol).font(.system(size: 17)).foregroundStyle(dim ? Palette.soft : Palette.quiet).frame(width: 24)
                Text(text).font(.system(size: 16)).foregroundStyle(dim ? Palette.soft : Palette.ink).lineLimit(1)
                Spacer()
                if !dim { Image(systemName: "chevron.right").font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.dim) }
            }
            .padding(.horizontal, 14).frame(minHeight: 48).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func open(_ path: String) {
        (loading, wrong) = (true, nil)
        model.folders(on: computer, under: path) { found, problem in
            loading = false
            if let found {
                here = found
                found.folders.forEach { named[$0.path] = $0.name }
            } else { wrong = problem }
        }
    }
}

/// One coding tool a new chat can start with, as the card and its list show it: the tool's mark, its name and
/// who makes it, and under them the account it uses on that computer now.
/// A coding tool's mark, or a terminal for one airband has none of.
struct ToolMark: View {
    let tool: String
    var size: CGFloat = 26

    var body: some View {
        Group {
            if UIImage(named: Marks.tool(tool)) != nil { Image(Marks.tool(tool)).resizable().scaledToFit() } else { Image(systemName: "terminal").resizable().scaledToFit().padding(2) }
        }
        .frame(width: size, height: size).foregroundStyle(Palette.ink)
    }
}

/// One thing to pick on the card, as a tile: its mark beside its words, edged in the signal colour when picked.
struct PickTile<Mark: View, Words: View>: View {
    let chosen: Bool
    let id: String
    let tap: () -> Void
    @ViewBuilder let mark: () -> Mark
    @ViewBuilder let words: () -> Words

    var body: some View {
        Button(action: tap) {
            HStack(spacing: 10) {
                mark()
                words().font(.subheadline)
            }
            .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
            .padding(.horizontal, 12).padding(.vertical, 10)
            .background(Palette.card, in: RoundedRectangle(cornerRadius: 14))
            .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(chosen ? Palette.signal : Color.clear, lineWidth: 2))
            .contentShape(RoundedRectangle(cornerRadius: 14))
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier(id)
        .accessibilityAddTraits(chosen ? .isSelected : [])
        .animation(.easeOut(duration: 0.12), value: chosen)
    }
}

struct ChatStartRow: View {
    let start: DeskChatStart
    let accountLabel: String
    /// Ticked: the one picked, in the list.
    let chosen: Bool

    var body: some View {
        HStack(spacing: 12) {
            Group {
                if UIImage(named: Marks.tool(start.tool)) != nil { Image(Marks.tool(start.tool)).resizable().scaledToFit() } else { Image(systemName: "terminal").resizable().scaledToFit().padding(2) }
            }
            .frame(width: 26, height: 26).foregroundStyle(Palette.ink)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(start.toolName).foregroundStyle(Palette.ink)
                    if !start.maker.isEmpty { Text(start.maker).font(.footnote).foregroundStyle(Palette.quiet) }
                }
                .lineLimit(1)
                Text(accountLabel).font(.subheadline).foregroundStyle(start.label.isEmpty ? Palette.quiet : Palette.soft)
                    .lineLimit(1).truncationMode(.middle)
            }
            Spacer(minLength: 8)
            if chosen { Image(systemName: "checkmark").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.signal) }
        }
        .padding(.vertical, 2)
    }
}
