import SwiftUI

/// The + on a team's row: the New agent card, filled in as the team has it.
struct NewAgentButton: View {
    @EnvironmentObject var model: RadioModel
    let room: DeskRoom

    var body: some View {
        Button { model.askNewAgent(in: room.id) } label: {
            RoundIcon("plus", side: 34, glyph: 15, weight: .bold).foregroundStyle(Palette.ink)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("New agent in \(room.name)").tip("New agent in \(room.name)")
    }
}
