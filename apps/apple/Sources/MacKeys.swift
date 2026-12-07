// What a Mac adds to the shared screens for a pointer and a keyboard: a button drawn as a symbol alone says what
// it does when the pointer rests on it, and Escape closes a page laid over the window. On the phone and the iPad
// both are nothing, so nothing there changes.
import SwiftUI

extension View {
    /// What a button drawn as a symbol alone does, shown on a Mac when the pointer rests on it: the same words a
    /// screen reader says for it.
    @ViewBuilder func tip(_ text: String) -> some View {
        #if os(macOS)
        help(text)
        #else
        self
        #endif
    }

    /// Escape closes this page, on a Mac: a key no one sees, behind it.
    @ViewBuilder func closesOnEscape(_ close: @escaping () -> Void) -> some View {
        #if os(macOS)
        background {
            Button("", action: close).keyboardShortcut(.cancelAction)
                .frame(width: 0, height: 0).opacity(0).accessibilityHidden(true)
        }
        #else
        self
        #endif
    }
}
