import SwiftUI

/// The + on a team's row: the New chat card, filled in as the team has it.
struct NewAgentButton: View {
    /// The one model, read and not watched: this is drawn again when what it is given changes, not each time
    /// anything anywhere in the app does. A list of many agents has one of these in every row.
    private var model: RadioModel { RadioModel.shared }
    let room: DeskRoom

    var body: some View {
        Button { model.askNewAgent(in: room.id) } label: {
            RoundIcon("plus", side: 34, glyph: 15, weight: .bold).foregroundStyle(Palette.ink)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("New chat in \(room.name)").tip("New chat in \(room.name)")
    }
}
