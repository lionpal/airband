// The menu on the chip of the team he is looking at: drawn from the core's `DeskTeamMenu`, which decides what is
// in it (Rename, its colour, a new agent in it); the words are the core's (`agentWords`).
import SwiftUI

/// The core's words for the menu, read once.
private let teamMenuWords = agentWords()

struct TeamMenuButton<Look: View>: View {
    @EnvironmentObject var model: RadioModel
    let menu: DeskTeamMenu
    let team: DeskRoom
    /// What opens it: the chip of the team he is looking at, so it is plain whose menu it is.
    @ViewBuilder var look: () -> Look
    /// The name he is typing for it, while the box to rename it is open.
    @State private var renaming = false
    @State private var newName = ""
    private var words: DeskAgentWords { teamMenuWords }

    var body: some View {
        Menu {
            ForEach(Array(menu.items.enumerated()), id: \.offset) { _, item in
                switch item {
                case .rename:
                    Button { newName = team.name; renaming = true } label: { Label(words.renameTeam, systemImage: "pencil") }
                case .colour(let choices):
                    Picker(selection: Binding(get: { choices.first(where: \.chosen)?.place }, set: { if let place = $0 { model.recolourTeam(menu.room, place) } })) {
                        ForEach(choices, id: \.place) { c in
                            Label { Text(TeamColours.name(c.place)) } icon: { Image(uiImage: TeamColours.swatch(c.place)) }.tag(Optional(c.place))
                        }
                    } label: {
                        Label(words.colour, systemImage: "paintpalette")
                    }
                    .pickerStyle(.menu)
                case .newAgent:
                    // as the team's own + does: with several coding tools in use, it asks which; with none known yet,
                    // the core picks (an empty list of tools would leave nothing to tap)
                    if model.onlyTool == nil, !model.usedTools.isEmpty {
                        Menu {
                            ForEach(model.usedTools, id: \.id) { tool in
                                Button(tool.name) { model.newAgent(in: menu.room, tool: tool) }
                            }
                        } label: { Label(words.newAgent, systemImage: "plus") }
                    } else {
                        Button { model.newAgent(in: menu.room) } label: { Label(words.newAgent, systemImage: "plus") }
                    }
                }
            }
        } label: {
            look()
        }
        .buttonStyle(.plain)
        .accessibilityLabel(team.name).accessibilityHint(agentNamed(callsign: team.name).menu)
        .accessibilityIdentifier("team menu")
        // the colour it is drawn in, said as it is named in the menu
        .accessibilityValue(team.colour.map(TeamColours.name) ?? "")
        .alert(words.renameTeam, isPresented: $renaming) {
            TextField(words.name, text: $newName).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button(words.rename) { model.renameTeam(team, to: newName) }
            Button(words.cancel, role: .cancel) {}
        } message: {
            Text(words.renameTeamLine)
        }
    }
}
