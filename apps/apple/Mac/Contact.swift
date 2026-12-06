// Writing to the person who makes airband, on a Mac: Messages opens with the message the core says, as the phone
// opens it where it has no message sheet (Sources/Contact.swift).
import AppKit
import SwiftUI

/// A row that opens a new message to the person who makes airband, or nothing when this build names no one.
struct ContactRow: View {
    let note: ContactNote?
    /// Drawn as one of the buttons under Support in Settings, as wide as the one beside it (`SupportRow`), not as
    /// a link under a list of cards.
    var wide = false

    var body: some View {
        if let note {
            if wide {
                Button { open(note) } label: { ContactLabel(text: note.label, wide: true) }
            } else {
                Button(note.label) { open(note) }
                    .font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.quiet).buttonStyle(.plain)
                    .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading).padding(.horizontal, 2)
            }
        }
    }

    private func open(_ note: ContactNote) {
        var parts = URLComponents()
        parts.scheme = "sms"
        parts.path = note.to
        if !note.body.isEmpty { parts.queryItems = [URLQueryItem(name: "body", value: note.body)] }
        if let url = parts.url { NSWorkspace.shared.open(url) }
    }
}
