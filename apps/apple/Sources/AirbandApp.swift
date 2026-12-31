import AppIntents
import SwiftUI

// One screen: a feed. Everything his agents report or ask arrives in one stream, newest at the bottom, with what
// he said back. Above it, his teams and what each is doing. Below it, the talk button, with quick messages to its
// left and the keyboard to its right. The design is the one on airband.dev.
// The Mac app's start is its own (Mac/MacApp.swift), with the same screen in a window.

#if os(iOS)
@main
struct AirbandApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var model = RadioModel.shared

    init() {
        Timings.markStart()
        Timings.mark("main")
        // The chat kept on the phone is read, and each computer asked for what is new, before the system sets up
        // the window: the answer is on its way while the first screen is made, not only after.
        _ = RadioModel.shared
    }

    var body: some Scene {
        WindowGroup {
            FeedView()
                .environmentObject(model)
                .onAppear { Timings.mark("shown") }
                .onOpenURL { model.open($0) }
                .onContinueUserActivity(WatchWire.openMessageActivityType) { activity in
                    let agent = activity.userInfo?[WatchWire.activityAgentKey] as? String ?? ""
                    let message = activity.userInfo?[WatchWire.activityMessageKey] as? String
                    model.openFromWatch(agentId: agent, messageId: message)
                }
                .tint(Palette.signal)
                .preferredColorScheme(.dark)
        }
    }
}
#endif
/// "Hey Siri, talk to Airband", the Action button, or a Shortcut: open the microphone.
struct TalkIntent: AppIntent {
    static var title: LocalizedStringResource = "Talk to airband"
    static var description = IntentDescription("Opens the microphone so you can speak to your agents.")
    static var openAppWhenRun = false

    @MainActor func perform() async throws -> some IntentResult {
        await RadioModel.shared.talk()
        return .result()
    }
}
struct AirbandShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: TalkIntent(), phrases: ["Talk to \(.applicationName)", "\(.applicationName) radio"], shortTitle: "Talk", systemImageName: "dot.radiowaves.left.and.right")
    }
}
