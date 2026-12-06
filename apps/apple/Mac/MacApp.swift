// The Mac app's start: the phone's one screen in a window, laid out as on an iPad (his teams and agents down the
// left, the chat beside them), with the Mac's menus and keys. Everything else is the phone's own code and the
// same Rust core.
import AppKit
import SwiftUI
import UserNotifications

@main
struct AirbandMacApp: App {
    @NSApplicationDelegateAdaptor(MacDelegate.self) private var delegate
    @StateObject private var model = RadioModel.shared

    init() {
        Timings.markStart()
        Timings.mark("main")
        // as on the phone: the chat kept here is read, and each computer asked for what is new, before the window
        _ = RadioModel.shared
    }

    var body: some Scene {
        // one window, as the phone has one screen: a second would be a second chat of the same desk
        Window("airband", id: "main") {
            // the chat, or the grid of agents at work in its place (MacRoot.swift)
            MacRoot()
                .environmentObject(model)
                .onAppear { Timings.mark("shown") }
                .onOpenURL { model.open($0) }
                .tint(Palette.signal)
                .preferredColorScheme(.dark)
                // a button with no style of its own is its words, as on the phone, and not a Mac's grey bezel
                .buttonStyle(.borderless)
                // and a text field is the box the screen draws round it, with no bezel of the Mac's inside
                .textFieldStyle(.plain)
                // the list down the left and a chat beside it that keeps the phone's width at least
                .frame(minWidth: 720, minHeight: 520)
        }
        .defaultSize(width: 1100, height: 760)
        .windowToolbarStyle(.unifiedCompact(showsTitle: false))
        .commands { MacCommands(model: model) }
        // in the menu bar, with the window away: how many wait on him, Talk, and the speaker
        MenuBarExtra {
            MenuBarItems(model: model)
        } label: {
            MenuBarLabel(model: model)
        }
    }
}

/// The menu bar's icon, with the number of agents waiting on him beside it, as the Dock's.
struct MenuBarLabel: View {
    @ObservedObject var model: RadioModel
    var body: some View {
        let count = model.view.badge ?? 0
        HStack(spacing: 3) {
            Image(systemName: "dot.radiowaves.left.and.right")
            if count > 0 { Text(String(count)) }
        }
    }
}

/// The menu bar's menu: Talk, as the big button (again sends), and the speaker, as its button beside it.
struct MenuBarItems: View {
    @ObservedObject var model: RadioModel
    var body: some View {
        Button(model.listening ? "Send" : labelWords(label: .talk)) { Task { await model.talk() } }
            .disabled(!model.paired || (!model.micOpens && !model.listening))
        Toggle("Speaker", isOn: Binding(get: { model.calling }, set: { on in Task { await model.setCalling(on) } }))
            .disabled(!model.paired || model.listening)
    }
}

/// What the window's screen does for the menus: set while it is in front.
struct FeedActions {
    let newAgent: () -> Void
    let settings: () -> Void
}

extension FocusedValues {
    @Entry var feedActions: FeedActions?
}

/// The menus: the grid, a new agent, Settings, talking and typing, each with its key.
struct MacCommands: Commands {
    @ObservedObject var model: RadioModel
    @FocusedValue(\.feedActions) private var actions
    @ObservedObject var grid = GridShown.shared

    var body: some Commands {
        CommandGroup(before: .toolbar) {
            Button(grid.on ? "Show Chat" : "Show Grid") { grid.on.toggle() }
                .keyboardShortcut("g")
                .disabled(!model.paired)
        }
        CommandGroup(replacing: .newItem) {
            Button("New Agent") { actions?.newAgent() }
                .keyboardShortcut("n")
                .disabled(actions == nil || !model.paired)
        }
        CommandGroup(replacing: .appSettings) {
            Button("Settings…") { actions?.settings() }
                .keyboardShortcut(",")
                .disabled(actions == nil)
        }
        CommandMenu("Chat") {
            // as the big button: opens the microphone, and again sends what he said
            Button(model.listening ? "Send" : "Talk") { Task { await model.talk() } }
                .keyboardShortcut(.space, modifiers: .option)
                .disabled(!model.paired || (!model.micOpens && !model.listening))
            // as the keyboard button: the box he types in, focused
            Button("Type") { model.typeNow = true }
                .keyboardShortcut("t")
                .disabled(!model.paired || grid.on)
            Button("Everyone") { model.look() }
                .keyboardShortcut("0")
                .disabled(!model.paired)
        }
    }
}

/// The app's own start, on a Mac: an answer given on a notification comes here as on the phone.
final class MacDelegate: NSObject, NSApplicationDelegate {
    func applicationWillFinishLaunching(_ notification: Notification) {
        UNUserNotificationCenter.current().delegate = Push.shared
    }
    func applicationDidFinishLaunching(_ notification: Notification) {
        #if DEBUG
        DevShot.listen()
        #endif
        TalkKey.register()
        MacNotices.putOnDock()
    }
    /// The window closed is the app put away, as on the phone: it goes on, and the Dock brings the window back.
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }
}
