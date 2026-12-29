// The menu at the top of one agent's own chat, in place of its Stop button: drawn from the core's
// `DeskAgentMenu`, which decides what is in it, what can be picked and what asks him first.
import SwiftUI

/// What the menu shows beyond the core's `DeskAgentMenu`, read from the model once for each drawing of the chat's
/// top. The menu is drawn again only when this or the menu changes: an open menu that is drawn again goes back
/// to its top, and the model changes many times a second while an agent works.
struct AgentMenuShown: Equatable {
    var callsign: String
    var definedAs: String?
    var definedId: String?
    var builder: DeskBuilderLink?
    var held: Bool
    /// The teams it can move to, as (id, name), and why it cannot move when it cannot.
    var rooms: [[String]]
    var cannotMove: String
    var ending: Bool
    /// What its chip is drawn from, so the chip changes with it.
    var chip: String
}

struct AgentMenuButton<Look: View>: View {
    @EnvironmentObject var model: RadioModel
    let menu: DeskAgentMenu
    /// What the chip is drawn from, as words: the chip is drawn again when these change.
    var chip: String = ""
    /// What opens it: the chip of the agent he is looking at, so it is plain whose menu it is.
    @ViewBuilder var look: () -> Look

    var body: some View {
        let agent = model.member(menu.agent)?.agent
        let ending = model.endingAgents.contains(menu.agent)
        let shown = AgentMenuShown(
            callsign: agent?.callsign ?? model.view.hidden.first { $0.id == menu.agent }?.callsign ?? menu.agent,
            definedAs: agent?.definedAs ?? model.view.workers.first { $0.id == menu.agent }?.agentCard.definedAs,
            definedId: agent?.definedId,
            builder: model.view.builder,
            held: agent?.held == true,
            rooms: agent.map { agent in model.view.rooms.filter { agent.moveTo.contains($0.id) }.map { [$0.id, $0.name] } } ?? [],
            cannotMove: agent?.cannotMove ?? "",
            ending: ending,
            chip: chip)
        AgentMenuDrawn(model: model, menu: menu, shown: shown, look: look()).equatable()
    }
}

/// The menu itself. It does not follow the model: it is given what it shows, and asks the model only to act.
struct AgentMenuDrawn<Look: View>: View, Equatable {
    let model: RadioModel
    let menu: DeskAgentMenu
    let shown: AgentMenuShown
    let look: Look
    /// A choice that asks him first, until he answers.
    @State private var ending: EndSessionChoice?
    @State private var history = false
    @State private var taking: DeskMember?
    @State private var givenBack: DeskGivenBack?
    /// The name he is typing for it, while the box to rename it is open.
    @State private var renaming = false
    @State private var newName = ""
    /// The name he is typing for a new team to move it to, while that box is open.
    @State private var founding = false
    @State private var newTeam = ""
    /// He chose Restart chat: the core's question, asked first, as it ends the chat's process and starts it again.
    @State private var restarting: DeskRestartQuestion?
    /// Loaded off the main thread so opening or redrawing an agent page never waits on the core mutex.
    @State private var endMode: DeskEndMode?
    @State private var endUnavailable: String?

    private var callsign: String { shown.callsign }

    static func == (a: Self, b: Self) -> Bool { a.menu == b.menu && a.shown == b.shown }

    private static func isSecondary(_ item: DeskMenuItem) -> Bool {
        switch item {
        case .takeOver, .giveBack, .archive, .unarchive, .hide, .show, .restart, .end, .remove: return true
        default: return false
        }
    }

    @ViewBuilder private func menuRow(_ item: DeskMenuItem) -> some View {
        switch item {
        case .stop: EmptyView()
        case .createAgent:
            if let builder = shown.builder {
                if builder.ready, let id = builder.agent {
                    Button { model.look(agent: id) } label: { Label("Open Agent Builder", systemImage: "wand.and.stars") }
                } else {
                    Button {} label: { Label("Starting Agent Builder…", systemImage: "hourglass") }.disabled(true)
                }
            } else {
                Button { model.createAgent(from: menu.agent) } label: { Label("Create agent", systemImage: "wand.and.stars") }
            }
        case .setting(let setting):
            Menu {
                ForEach(setting.choices, id: \.id) { choice in
                    Button {
                        model.setSetting(menu.agent, setting.id, choice.id, confirmed: true)
                    } label: {
                        if choice.chosen { Label(choice.name, systemImage: "checkmark") } else { Text(choice.name) }
                    }
                    .disabled(!setting.editable || choice.chosen)
                }
                if let note = setting.note { Text(note) }
            } label: {
                Text("\(setting.name) \u{00B7} \(setting.now)")
            }
            .accessibilityIdentifier(setting.id == "airband.send_now" ? "agent-can-interrupt" : setting.id)
        case .rename:
            if let defined = shown.definedAs {
                Button { model.editAgentAsk = EditAgentAsk(name: defined, sessionId: menu.agent, definedId: shown.definedId) } label: { Label("Edit agent", systemImage: "person.crop.circle") }
            } else {
                Button { newName = callsign; renaming = true } label: { Label("Rename", systemImage: "pencil") }
            }
        case .move:
            Menu {
                ForEach(shown.rooms, id: \.self) { other in
                    Button(other[1]) { if let agent = model.member(menu.agent)?.agent { model.moveAgent(agent, to: .room(room: other[0])) } }
                }
                if !shown.cannotMove.isEmpty { Text(shown.cannotMove) }
                Button { newTeam = ""; founding = true } label: { Label("New team", systemImage: "plus") }
            } label: {
                Label("Move to", systemImage: "arrow.right.square")
            }
        case .takeOver:
            Button { taking = model.member(menu.agent)?.agent } label: { Label("Take over", systemImage: "arrow.down.to.line") }
        case .giveBack:
            Button { if let agent = model.member(menu.agent)?.agent { model.giveBack(agent) { givenBack = $0 } } } label: { Label("Give back to the terminal", systemImage: "arrow.up.to.line") }
        case .pin:
            Button { model.pin(menu.agent, true) } label: { Label("Pin", systemImage: "pin") }
        case .unpin:
            Button { model.pin(menu.agent, false) } label: { Label("Unpin", systemImage: "pin.slash") }
        case .archive:
            Button { model.archive(menu.agent, true) } label: { Label("Archive", systemImage: "archivebox") }
        case .unarchive:
            Button { model.archive(menu.agent, false) } label: { Label("Unarchive", systemImage: "tray.and.arrow.up") }
        case .hide:
            Button { model.hide(menu.agent, true) } label: { Label("Hide", systemImage: "eye.slash") }
        case .show:
            Button { model.hide(menu.agent, false) } label: { Label("Show", systemImage: "eye") }
        case .end: EmptyView()
        case .restart:
            // started again with its conversation, to pick up an update of its tool
            Button { restarting = model.desk?.restartQuestion(agent: menu.agent) } label: { Label("Restart chat", systemImage: "arrow.clockwise") }
        case .remove:
            Button(role: .destructive) { model.remove([menu.agent]) } label: { Label("Remove", systemImage: "trash") }
        }
    }

    var body: some View {
        let primary = menu.items.filter { !Self.isSecondary($0) }
        let secondary = menu.items.filter { Self.isSecondary($0) }
        Menu {
            Section {
                if case .stop? = menu.items.first {
                    Button { model.stopAgent(menu.agent) } label: { Label("Stop", systemImage: "stop.fill") }
                }
                if menu.history {
                    Button { history = true } label: { Label("Rewind conversation…", systemImage: "arrow.uturn.backward") }
                }
                ForEach(Array(primary.enumerated()), id: \.offset) { _, item in
                    menuRow(item)
                }
            }
            // Separate Archive/Hide/Restart/Hand off/End below Pin/Unpin so destructive or hide actions aren't tapped by mistake.
            Section {
                ForEach(Array(secondary.enumerated()), id: \.offset) { _, item in
                    menuRow(item)
                }
                // its work to a new session: another tool, other settings, another computer, or a fresh context
                if shown.held {
                    Button { model.handoffAsk = HandoffAsk(agent: menu.agent) } label: { Label("Hand off\u{2026}", systemImage: "arrow.triangle.branch") }
                }
                if shown.ending {
                    Button {} label: { Label("Ending…", systemImage: "hourglass") }.disabled(true)
                } else if let mode = endMode {
                    Button(role: .destructive) { ending = EndSessionChoice(id: menu.agent, name: callsign, mode: mode) } label: { Label("End", systemImage: "xmark.circle") }
                } else if let why = endUnavailable {
                    Button { model.notice = .warning(why) } label: { Label("Why can’t I end this?", systemImage: "questionmark.circle") }
                }
            }
        } label: {
            look
        }
        .task(id: "\(menu.agent)|\(shown.held)|\(shown.ending)") {
            guard !shown.ending, let desk = model.desk else {
                endMode = nil
                endUnavailable = nil
                return
            }
            let agent = menu.agent
            let (mode, why) = await Task.detached { (desk.endMode(agent: agent), desk.endUnavailable(agent: agent)) }.value
            guard !Task.isCancelled else { return }
            endMode = mode
            endUnavailable = why
        }
        .buttonStyle(.plain)
        .accessibilityLabel(callsign).accessibilityHint("Its menu")
        .accessibilityIdentifier("agent menu")
        .sheet(isPresented: $history) { ConversationHistorySheet(agent: menu.agent) }
        .confirmEnd($ending, model: model)
        .alert(restarting?.title ?? "", isPresented: $restarting.isSet(), presenting: restarting) { question in
            Button("Cancel", role: .cancel) {}
            Button(question.confirm, role: .destructive) { model.restartAgent(menu.agent) }
        } message: { question in
            if let note = question.note { Text(note) }
        }
        .selectsAllWhenEditing(renaming)
        .alert("Rename agent", isPresented: $renaming) {
            TextField("Name", text: $newName).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button("Rename") { model.renameAgent(menu.agent, to: newName, was: callsign) }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Say this name to talk to it.")
        }
        .alert("New team", isPresented: $founding) {
            TextField("Name", text: $newTeam).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button("Move") { if let agent = model.member(menu.agent)?.agent { model.moveAgent(agent, to: .new(name: newTeam)) } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("\(callsign) moves to it.")
        }
        .takeOverAlert($taking)
        .alert("Carry it on in a terminal", isPresented: $givenBack.isSet()) {
            Button("Copy") { if let given = givenBack { UIPasteboard.general.string = given.command }; givenBack = nil }
            Button("Done", role: .cancel) { givenBack = nil }
        } message: {
            Text(givenBack?.command ?? "")
        }
    }
}

/// Where the box he types in would be, in the chat of an agent he hid: the way to follow it again.
struct HiddenFoot: View {
    @EnvironmentObject var model: RadioModel
    let agent: String
    var body: some View {
        Button { model.hide(agent, false) } label: {
            Label("Show", systemImage: "eye").font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ground)
                .padding(.horizontal, 22).frame(minHeight: 48).background(Palette.ink, in: RoundedRectangle(cornerRadius: 15))
        }
        .buttonStyle(.plain).padding(.vertical, 12)
    }
}

/// Where the box he types in would be, in the chat of an agent he put away: the way to bring it back.
struct ArchivedFoot: View {
    @EnvironmentObject var model: RadioModel
    let agent: String
    var body: some View {
        Button { model.archive(agent, false) } label: {
            Label("Unarchive", systemImage: "tray.and.arrow.up").font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ground)
                .padding(.horizontal, 22).frame(minHeight: 48).background(Palette.ink, in: RoundedRectangle(cornerRadius: 15))
        }
        .buttonStyle(.plain).padding(.vertical, 12)
    }
}


struct EndSessionChoice {
    let id: String
    let name: String
    let mode: DeskEndMode
}

struct EndSessionButton: View {
    @EnvironmentObject var model: RadioModel
    let id: String
    let name: String
    @Binding var choice: EndSessionChoice?

    var body: some View {
        if model.endingAgents.contains(id) {
            Button {} label: { Label("Ending…", systemImage: "hourglass") }.disabled(true)
        } else if let mode = model.desk?.endMode(agent: id) {
            Button(role: .destructive) {
                choice = EndSessionChoice(id: id, name: name, mode: mode)
            } label: { Label("End", systemImage: "xmark.circle") }
        } else if let why = model.desk?.endUnavailable(agent: id) {
            Button { model.notice = .warning(why) } label: { Label("Why can’t I end this?", systemImage: "questionmark.circle") }
        }
    }
}

extension View {
    func confirmEnd(_ choice: Binding<EndSessionChoice?>, model: RadioModel) -> some View {
        alert("End \(choice.wrappedValue?.name ?? "")?", isPresented: choice.isSet(), presenting: choice.wrappedValue) { selected in
            Button(selected.mode == .takeOver ? "Take over and end" : "End", role: .destructive) {
                model.end(selected.id, mode: selected.mode)
            }
            Button("Cancel", role: .cancel) {}
        } message: { selected in
            if selected.mode == .takeOver { Text("Airband will take over this session from its current terminal and then end it.") }
        }
    }
}
