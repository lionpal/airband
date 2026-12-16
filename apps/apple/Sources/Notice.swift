import SwiftUI

/// A line he is told above the bar: its words, how to take them (the core's `NoteLevel`: news, done, worth
/// acting on, or a failure), and what a tap on it does besides taking it away. Each one is its own, so the same
/// words told again are a new notice and get their own few seconds.
struct Notice: Equatable, Identifiable {
    /// What a tap does, besides taking it away.
    enum Action: Equatable {
        case none
        /// The phone's Settings for airband, where the microphone is allowed.
        case openMicrophoneSettings
    }

    let id = UUID()
    let text: String
    let level: NoteLevel
    var action: Action = .none
    /// Local diagnostics (including the audio route) stay on the screen.
    var detail = ""

    static func info(_ text: String) -> Notice { Notice(text: text, level: .info) }
    static func done(_ text: String) -> Notice { Notice(text: text, level: .done) }
    static func warning(_ text: String) -> Notice { Notice(text: text, level: .warning) }
    static func error(_ text: String) -> Notice { Notice(text: text, level: .error) }

    /// The color its words are drawn in: red only for a failure.
    var color: Color {
        switch level {
        case .error: .red
        case .warning: .orange
        case .info, .done: .secondary
        }
    }

    /// What VoiceOver says: a failure, or something to act on, is said to be one before its words.
    var spoken: String {
        switch level {
        case .error: "Error: \(text)"
        case .warning: "Warning: \(text)"
        case .info, .done: text
        }
    }
}

/// A notice's words, drawn as its level says: done with a small green check.
struct NoticeText: View {
    let notice: Notice
    var font: Font = .footnote

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 5) {
            if notice.level == .done { Image(systemName: "checkmark").font(font.weight(.semibold)).foregroundStyle(Palette.signal) }
            Text(notice.text + notice.detail).font(font).foregroundStyle(notice.color)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(notice.spoken)
    }
}
