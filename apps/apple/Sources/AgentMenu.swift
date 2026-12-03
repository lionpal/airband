// The menu at the top of one agent's own chat, in place of its Stop button: drawn from the core's
// `DeskAgentMenu`, which decides what is in it, what can be picked and what asks him first.
import SwiftUI

struct AgentMenuButton: View {
    @EnvironmentObject var model: RadioModel
    let menu: DeskAgentMenu
    /// A choice that asks him first, until he answers.
    @State private var confirming: (setting: String, choice: DeskSettingChoice, ask: DeskConfirm)?
    @State private var ending = false
    @State private var taking: DeskMember?
    @State private var givenBack: DeskGivenBack?

    private var callsign: String { model.member(menu.agent)?.agent.callsign ?? "" }

    var body: some View {
        Menu {
            ForEach(Array(menu.items.enumerated()), id: \.offset) { _, item in
                switch item {
                case .stop:
                    Button { model.desk.askStop(agent: menu.agent) } label: { Label("Stop\u{2026}", systemImage: "stop.fill") }
                case .setting(let setting):
                    Menu {
                        ForEach(setting.choices, id: \.id) { choice in
                            Button {
                                if let ask = choice.asksFirst { confirming = (setting.id, choice, ask) } else { model.setSetting(menu.agent, setting.id, choice.id, confirmed: false) }
                            } label: {
                                if choice.chosen { Label(choice.name, systemImage: "checkmark") } else { Text(choice.name) }
                            }
                            .disabled(!setting.editable || choice.chosen)
                        }
                        if let note = setting.note { Text(note) }
                    } label: {
                        Text("\(setting.name) \u{00B7} \(setting.now)")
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
                case .end:
                    Button(role: .destructive) { ending = true } label: { Label("End\u{2026}", systemImage: "xmark.circle") }
                }
            }
        } label: {
            RoundIcon("ellipsis", side: 40, glyph: 16, weight: .bold).foregroundStyle(Palette.ink)
        }
        .accessibilityLabel(callsign)
        .alert(confirming?.ask.title ?? "", isPresented: Binding(get: { confirming != nil }, set: { if !$0 { confirming = nil } })) {
            Button(confirming?.ask.yes ?? "") {
                if let c = confirming { model.setSetting(menu.agent, c.setting, c.choice.id, confirmed: true) }
                confirming = nil
            }
            Button("Cancel", role: .cancel) { confirming = nil }
        }
        .alert("End \(callsign)?", isPresented: $ending) {
            Button("End", role: .destructive) { if let agent = model.member(menu.agent)?.agent { model.end(agent) } }
            Button("Cancel", role: .cancel) {}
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
