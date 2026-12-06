import SwiftUI

/// What the app says in more than one place and the core does not: one copy of each. Words the core also says
/// (a button's, the car's) come from the core (`labelWords`, `answerButtons`); the ones here are the system's
/// side of things, and what the widgets show, which run without the core.
enum Words {
    static let scanCode = "Scan code"
    #if os(iOS)
    static let pasteLink = "Paste a link instead"
    #else
    // a Mac has no camera to scan with: the link is the way in
    static let pasteLink = "Paste link"
    #endif
    static let tryDemo = "Try the demo"
    /// What he does to a button: a finger's tap on the phone, a click on a Mac. At the start of a sentence.
    #if os(iOS)
    static let tap = "Tap"
    #else
    static let tap = "Click"
    #endif
    static let connecting = "Connecting"
    static let recordingUnplayable = "That recording could not be played."
    static let sampleUnplayable = "The sample could not be played."
    /// The Talk button outside the app: the tile and its widget, which run without the core.
    static let talk = "Talk"
    /// An agent waiting on him, by what it is called.
    static func needsYou(_ callsign: String) -> String { "\(callsign) needs you" }

    /// The command that pairs a computer, as he types it there.
    static func pairCommand(size: CGFloat? = nil, colour: Color? = nil) -> Text {
        let font: Font
        if let size { font = .system(size: size, weight: .medium, design: .monospaced) } else { font = .system(.footnote, design: .monospaced) }
        let command: Text = Text("airband pair").font(font)
        guard let colour else { return command }
        let coloured: Text = command.foregroundColor(colour)
        return coloured
    }
    /// How to pair a computer: run the command there, then scan the code it shows.
    static func howToPair(size: CGFloat? = nil, colour: Color? = nil) -> Text {
        #if os(iOS)
        Text("Run ") + pairCommand(size: size, colour: colour) + Text(" on your computer, then scan the code it shows.")
        #else
        Text("Run ") + pairCommand(size: size, colour: colour) + Text(" on your computer, copy the link it prints, then paste it here.")
        #endif
    }
}
