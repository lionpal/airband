import SwiftUI
#if os(iOS)
import UIKit
#endif

// How the app looks: its colours, the frosted back of what sits over the chat, and the small pieces of look
// and behaviour that several screens share.

/// The colours. Dark first. Flat colours; a fade and a soft shadow only where something sits over the chat (the
/// bar, the tray, a picture opened). Each of the three accents means one thing.
enum Palette {
    static let ground = Colours.ground
    static let ink = Colours.ink
    /// Green: someone is working; and the answer an agent itself recommends.
    static let signal = Color(red: 0.24, green: 0.86, blue: 0.59)
    /// Amber: someone is waiting on him.
    static let ask = Colours.ask
    static let card = Color(red: 0.078, green: 0.090, blue: 0.086)
    static let raised = Color(red: 0.149, green: 0.161, blue: 0.165)
    static let field = Color(red: 0.102, green: 0.106, blue: 0.110)
    static let quiet = Color(red: TeamColours.none.0, green: TeamColours.none.1, blue: TeamColours.none.2)
    static let soft = Color(red: 0.788, green: 0.788, blue: 0.773)
    /// A button that cannot be pressed yet: its words, readable but quiet, on a raised fill, so it reads as waiting
    /// for something and not as broken. Ready, it is ground on ink.
    static func goWords(_ ready: Bool) -> Color { ready ? ground : soft.opacity(0.5) }
    static func goFill(_ ready: Bool) -> Color { ready ? ink : raised }
    static let dim = Color(red: 0.333, green: 0.341, blue: 0.353)
    /// Light blue: something to read in full.
    static let read = Color(red: 0.36, green: 0.80, blue: 0.95)
    /// A colour for each team, in the order the phone hands them out: blue, orange, violet, magenta, and last the
    /// two nearest the colours that already mean working and waiting. Checked as a set for telling apart,
    /// including by people who do not see red and green apart; a badge's letters say who it is in any case.
    static func team(_ place: UInt8?) -> Color { Color(uiColor: TeamColours.ui(place)) }
}
/// The back of something that sits over the chat: the chat shows through it, blurred and darkened enough that
/// what is on top still reads. `strength` is how much of the dark is laid over the blur; words need more than a button.
struct Frost<S: Shape>: ViewModifier {
    let shape: S
    let strength: Double
    let shown: Bool
    func body(content: Content) -> some View {
        content.background { if shown { shape.fill(.ultraThinMaterial).overlay(shape.fill(Palette.field.opacity(strength))).environment(\.colorScheme, .dark) } }
    }
}
extension View {
    func frosted<S: Shape>(_ shape: S, strength: Double = 0.5, shown: Bool = true) -> some View { modifier(Frost(shape: shape, strength: strength, shown: shown)) }
}
/// A small round button's face: one symbol on a raised circle. How big each is stays its caller's to say.
struct RoundIcon: View {
    let symbol: String
    let side: CGFloat
    let glyph: CGFloat
    let weight: Font.Weight
    init(_ symbol: String, side: CGFloat, glyph: CGFloat, weight: Font.Weight) {
        (self.symbol, self.side, self.glyph, self.weight) = (symbol, side, glyph, weight)
    }
    var body: some View {
        Image(systemName: symbol).font(.system(size: glyph, weight: weight)).frame(width: side, height: side).background(Palette.raised, in: Circle())
    }
}
extension View {
    /// What a small pop-up of the app's own holds: one flat raised colour over the whole of it, arrow and all,
    /// the light ink, and dark whatever the phone is set to. A ground drawn behind the contents alone leaves the
    /// system's glass showing around them.
    func darkPopover() -> some View {
        foregroundStyle(Palette.ink).preferredColorScheme(.dark).presentationBackground(Palette.raised)
    }
    /// A page of the app's own: the dark ground, the light ink, and dark whatever the phone is set to.
    func darkPage() -> some View {
        background(Palette.ground.ignoresSafeArea()).foregroundStyle(Palette.ink).preferredColorScheme(.dark)
    }
    /// A sheet's buttons drawn as the window draws them on a Mac: their words, with no grey bezel. A sheet does
    /// not take the window's button style (`MacApp`), so each sets it again. The phone's are as they were.
    @ViewBuilder func windowButtons() -> some View {
        #if os(macOS)
        buttonStyle(.borderless)
        #else
        self
        #endif
    }
}
extension Binding {
    /// Whether an optional holds something, for an alert or a sheet shown while it does. Set to false, it
    /// lets go of what it held.
    func isSet<T>() -> Binding<Bool> where Value == T? {
        Binding<Bool>(get: { wrappedValue != nil }, set: { if !$0 { wrappedValue = nil } })
    }
}

/// A button that answers his finger at once: a little smaller and dimmer while it is held down.
struct PressedStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 0.94 : 1).opacity(configuration.isPressed ? 0.8 : 1)
            .animation(.snappy(duration: 0.12), value: configuration.isPressed)
    }
}

/// The light tap he feels as something he did takes: on the phone. A Mac has nothing to feel it with.
enum Haptics {
    static func tap() {
        #if os(iOS)
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        #endif
    }
}

/// Where he gives the app a leave it was refused: the app's page of the phone's Settings, or its notifications.
/// On a Mac, the page of System Settings for each: the microphone's, and notifications'.
enum SystemSettings {
    enum Page { case microphone, notifications }
    static func open(_ page: Page) {
        #if os(iOS)
        let address = page == .microphone ? UIApplication.openSettingsURLString : UIApplication.openNotificationSettingsURLString
        if let url = URL(string: address) { UIApplication.shared.open(url) }
        #else
        let address = page == .microphone ? "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone" : "x-apple.systempreferences:com.apple.Notifications-Settings.extension"
        if let url = URL(string: address) { NSWorkspace.shared.open(url) }
        #endif
    }
}
