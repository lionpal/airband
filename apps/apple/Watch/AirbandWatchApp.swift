import AppIntents
import SwiftUI

@main
struct AirbandWatchApp: App {
    @StateObject private var session = WatchSessionModel.shared

    var body: some Scene {
        WindowGroup {
            WatchHomeView()
                .environmentObject(session)
                .tint(WatchColours.signal)
        }
    }
}

/// Watch Ultra Action Button / Siri shortcut: opens Airband on the wrist directly into Walkie-Talkie listening.
struct WatchTalkIntent: AppIntent {
    static var title: LocalizedStringResource = "Talk to airband"
    static var description = IntentDescription("Opens Walkie-Talkie on Apple Watch to speak to your agents.")
    static var openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        WatchSessionModel.shared.openWalkie(for: nil)
        return .result()
    }
}

struct WatchShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: WatchTalkIntent(),
            phrases: ["Talk to \(.applicationName)", "\(.applicationName) walkie talkie"],
            shortTitle: "Talk",
            systemImageName: "dot.radiowaves.left.and.right"
        )
    }
}
