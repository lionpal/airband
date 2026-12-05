// The Mac's window: the chat, or the grid of agents at work in its place (Sources/AgentGrid.swift).
import SwiftUI

/// The window's screen: the chat, with the grid over it while it is up. The chat stays underneath, so its menus,
/// sheets and place are as he left them when he comes back.
struct MacRoot: View {
    @EnvironmentObject var model: RadioModel
    @ObservedObject var grid = GridShown.shared
    private var showing: Bool { grid.on && model.paired }

    var body: some View {
        ZStack {
            FeedView()
                .opacity(showing ? 0 : 1)
                .allowsHitTesting(!showing)
                .accessibilityHidden(showing)
            if showing {
                AgentGrid { agent in
                    model.look(agent: agent)
                    grid.on = false
                }
            }
        }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button { grid.on.toggle() } label: {
                    Image(systemName: showing ? "bubble.left.and.bubble.right" : "square.grid.2x2")
                }
                .help(showing ? "Chat" : "Grid")
                .disabled(!model.paired)
            }
        }
    }
}
