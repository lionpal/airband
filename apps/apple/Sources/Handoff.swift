import SwiftUI

/// What opened the Hand off card: the agent, by id.
struct HandoffAsk: Identifiable {
    let id = UUID()
    let agent: String
}

/// The Hand off card: an agent's work goes to a new session, which may be of another coding tool, with other
/// settings, on another of his computers, or the same again with a fresh context. It is the New chat card's
/// tiles and rows, opened as the agent runs now: picking another computer lists that computer's coding tools,
/// and picking another tool shows that tool's settings with his defaults. Ticked, the agent is first asked to
/// save its work and write a handoff note; an agent whose account is out of usage cannot, and the box is off.
struct HandoffSheet: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    let agent: String
    /// The agent as it runs now, once its computer has said.
    @State private var now: DeskHandoffNow?
    @State private var computer = ""
    @State private var starts: [DeskChatStart] = []
    @State private var startPicked = ""
    @State private var startsLoading = false
    @State private var tool = ""
    @State private var settings: [DeskSetting] = []
    @State private var settingsLoading = false
    @State private var picks: [String: String] = [:]
    @State private var note = true
    /// For an agent kept in memory: the new session becomes that agent. Unticked, it is an agent of its own.
    @State private var becomes = true
    @State private var path: [String] = []
    @State private var sending = false
    @State private var wrong: String?

    private var picked: DeskChatStart? { starts.first { $0.id == startPicked } }
    private var ready: Bool { !sending && now != nil && picked != nil && !settingsLoading }
    private var asksNote: Bool { note && now?.canNote == true }

    var body: some View {
        NavigationStack(path: $path) {
            Form {
                if let now {
                    tiles("Computer", id: "handoff-computers") {
                        ForEach(now.computers, id: \.id) { c in
                            PickTile(chosen: c.id == computer, id: "handoff-computer-\(c.id)", tap: { pickComputer(c.id) }) {
                                RadioModel.glyph(c.picture).image.frame(width: 20, height: 20).foregroundStyle(Palette.ink)
                            } words: {
                                Text(c.name).foregroundStyle(Palette.ink).lineLimit(2)
                            }
                        }
                    }
                    tiles("Coding agent", id: "handoff-accounts", loading: startsLoading && starts.isEmpty) {
                        ForEach(starts, id: \.id) { s in
                            PickTile(chosen: s.id == startPicked, id: "handoff-start-\(s.tool)", tap: { pickStart(s.id) }) {
                                ToolMark(tool: s.tool, size: 20)
                            } words: {
                                VStack(alignment: .leading, spacing: 1) {
                                    Text(s.toolName).foregroundStyle(Palette.ink).lineLimit(1)
                                    Text(s.label.isEmpty ? "No account in use" : s.label).font(.footnote)
                                        .foregroundStyle(s.label.isEmpty ? Palette.quiet : Palette.soft).lineLimit(1).truncationMode(.middle)
                                }
                            }
                        }
                    }
                    if starts.isEmpty && !startsLoading {
                        Section { Text("This computer has no coding agents airband can start.").foregroundStyle(Palette.quiet).listRowBackground(Palette.card) }
                    }
                    if !settings.isEmpty {
                        Section {
                            ForEach(settings, id: \.id) { s in
                                NavigationLink(value: s.id) {
                                    HStack {
                                        Text(s.name).foregroundStyle(Palette.ink)
                                        Spacer(minLength: 12)
                                        Text(chosen(in: s)).foregroundStyle(Palette.soft).lineLimit(1)
                                    }
                                }
                                .listRowBackground(Palette.card)
                                .accessibilityIdentifier("handoff-setting-\(s.id)").accessibilityValue(chosen(in: s))
                            }
                        }
                    }
                    Section {
                        Button { note.toggle() } label: {
                            HStack(spacing: 10) {
                                Image(systemName: asksNote ? "checkmark.square.fill" : "square").font(.system(size: 20))
                                    .foregroundStyle(asksNote ? Palette.read : Palette.quiet)
                                Text("Ask it to write a handoff first").foregroundStyle(now.canNote ? Palette.ink : Palette.quiet)
                                Spacer()
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain).disabled(!now.canNote).listRowBackground(Palette.card)
                        .accessibilityIdentifier("handoff-note").accessibilityAddTraits(asksNote ? .isSelected : [])
                        if let name = now.definedAs {
                            Button { becomes.toggle() } label: {
                                HStack(spacing: 10) {
                                    Image(systemName: becomes ? "checkmark.square.fill" : "square").font(.system(size: 20))
                                        .foregroundStyle(becomes ? Palette.read : Palette.quiet)
                                    Text("The new session replaces \(name)").foregroundStyle(Palette.ink)
                                    Spacer()
                                }
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain).listRowBackground(Palette.card)
                            .accessibilityIdentifier("handoff-becomes").accessibilityAddTraits(becomes ? .isSelected : [])
                        }
                    } footer: {
                        Text(footer(now))
                    }
                } else if wrong == nil {
                    Section { ProgressView().frame(maxWidth: .infinity).listRowBackground(Color.clear) }
                }
                if let wrong {
                    Section { Text(wrong).foregroundStyle(.red).listRowBackground(Palette.card) }
                }
            }
            .disabled(sending)
            .formStyle(.grouped).scrollContentBackground(.hidden).background(Palette.ground.ignoresSafeArea())
            .safeAreaInset(edge: .bottom, spacing: 0) { go }
            .navigationTitle(now.map { "Hand off \($0.callsign)" } ?? "Hand off").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.foregroundStyle(Palette.soft) } }
            #if os(iOS)
            .toolbarBackground(Palette.ground, for: .navigationBar)
            #endif
            .navigationDestination(for: String.self) { id in page(id) }
        }
        .preferredColorScheme(.dark)
        .presentationSizing(.page)
        .onAppear(perform: open)
    }

    /// What the tick box does, and what becomes of the agent, under it.
    private func footer(_ now: DeskHandoffNow) -> String {
        let first = now.canNote
            ? (asksNote
                ? "It saves its work, pushes its branch and writes a note. The new session gets everything you said, word for word, and the note."
                : "It stops now. The new session gets the conversation.")
            : now.noNote
        let file = now.definedAs.map { becomes ? " \($0)\u{2019}s file is changed to run this way." : " The new session is an agent of its own: \($0)\u{2019}s file is left as it is." } ?? ""
        return first + " Uncommitted work goes with it, and this session is archived once the new one runs." + file
    }

    private var go: some View {
        Button(action: send) {
            Text(sending ? "Handing off\u{2026}" : "Hand off").font(.system(size: 18, weight: .semibold))
                .foregroundStyle(Palette.goWords(ready || sending)).frame(maxWidth: 520, minHeight: 56).frame(maxWidth: .infinity)
                .background(Palette.goFill(ready || sending), in: RoundedRectangle(cornerRadius: 18))
        }
        .buttonStyle(.plain).disabled(!ready).accessibilityIdentifier("handoff-go")
        .padding(.horizontal, 20).padding(.vertical, 12).frame(maxWidth: 560).frame(maxWidth: .infinity).background(Palette.ground)
    }

    /// A few things to pick as tiles, two to a row, under their title: as the New chat card has them.
    private func tiles<Content: View>(_ title: String, id: String, loading: Bool = false, @ViewBuilder content: () -> Content) -> some View {
        Section {
            LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) { content() }
                .padding(6).listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                .accessibilityElement(children: .contain).accessibilityIdentifier(id)
        } header: {
            HStack(spacing: 8) {
                Text(title)
                if loading { ProgressView().controlSize(.mini) }
            }
        }
    }

    /// What a setting is set to: his change, or what the card filled in.
    private func chosen(in s: DeskSetting) -> String {
        if let pick = picks[s.id], let c = s.choices.first(where: { $0.id == pick }) { return c.name }
        return s.now
    }

    /// One setting's choices, the chosen one checked: a tap picks it and slides back.
    @ViewBuilder private func page(_ id: String) -> some View {
        if let s = settings.first(where: { $0.id == id }) {
            let nowPicked = picks[s.id] ?? s.choices.first(where: \.chosen)?.id ?? ""
            Form {
                Section {
                    ForEach(s.choices, id: \.id) { c in
                        Button {
                            picks[s.id] = c.id
                            path = []
                        } label: {
                            HStack {
                                Text(c.name).foregroundStyle(Palette.ink)
                                Spacer()
                                if c.id == nowPicked { Image(systemName: "checkmark").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.signal) }
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain).listRowBackground(Palette.card)
                        .accessibilityAddTraits(c.id == nowPicked ? .isSelected : [])
                    }
                }
            }
            .formStyle(.grouped).scrollContentBackground(.hidden).background(Palette.ground.ignoresSafeArea())
            .navigationTitle(s.name).navigationBarTitleDisplayMode(.inline)
        }
    }

    // MARK: Filling it in

    /// The agent as it runs now: its computer and tool are picked, and its settings chosen.
    private func open() {
        guard now == nil else { return }
        let id = agent
        model.ask("Couldn\u{2019}t read this agent.", { try self.model.desk.handoffNow(agent: id) }) { found, failed in
            guard let found else { wrong = failed; return }
            now = found
            note = found.canNote
            computer = found.computer
            loadStarts()
        }
    }

    /// Another computer: its coding tools and accounts are asked for.
    private func pickComputer(_ pick: String) {
        guard pick != computer else { return }
        computer = pick
        wrong = nil
        loadStarts()
    }

    /// The computer's coding tools. The agent's own tool stays picked where that computer has it; else the first
    /// with an account in use.
    private func loadStarts() {
        (starts, startPicked, tool, settings, picks) = ([], "", "", [], [:])
        startsLoading = true
        let asked = computer
        model.chatStarts(on: computer) { found, failed in
            guard asked == computer else { return }
            startsLoading = false
            starts = found ?? []
            if let failed { wrong = failed }
            let first = starts.first { $0.tool == now?.tool } ?? starts.first { $0.live } ?? starts.first
            if let first { pickStart(first.id) }
        }
    }

    /// Another coding tool: its settings are asked for, with his defaults.
    private func pickStart(_ id: String) {
        guard let s = starts.first(where: { $0.id == id }) else { return }
        startPicked = id
        guard s.tool != tool else { return }
        tool = s.tool
        loadSettings()
    }

    /// The tool's settings on that computer. For the agent's own tool they are chosen as the agent has them now;
    /// for another, as his defaults for new chats of it.
    private func loadSettings() {
        (settings, picks, settingsLoading) = ([], [:], true)
        let asked = (computer, tool)
        model.ask("Could not load these settings.", { try self.model.desk.agentDefaults(computer: asked.0, tool: asked.1) }) { found, failed in
            guard asked == (computer, tool) else { return }
            settingsLoading = false
            settings = found ?? []
            if let failed { wrong = failed }
            guard let now, now.tool == tool else { return }
            for s in settings {
                if let has = now.settings[s.id], s.choices.contains(where: { $0.id == has }) { picks[s.id] = has }
            }
        }
    }

    /// Hand it off: its computer answers once it has taken the ask, and says the rest in the agent's chat.
    private func send() {
        guard ready, let now, let picked else { return }
        (sending, wrong) = (true, nil)
        // every setting as the card shows it, so the new session runs as he saw it
        var chosen: [String: String] = [:]
        for s in settings {
            if let id = picks[s.id] ?? s.choices.first(where: \.chosen)?.id { chosen[s.id] = id }
        }
        let (id, to, asks) = (agent, computer == now.computer ? nil : computer, asksNote)
        let (harness, account) = (picked.tool, picked.account)
        model.ask("It was not handed off.", { try self.model.desk.handOff(agent: id, computer: to, tool: harness, account: account, settings: chosen, note: asks, apart: !becomes) }) { _, failed in
            sending = false
            if let failed { wrong = failed; return }
            dismiss()
        }
    }
}
