import SwiftUI

extension View {
    /// While `on` (a rename's alert is up), the field he starts editing has all its text selected, so what he types
    /// takes the old name's place. An alert's field is the system's own and takes no selection from SwiftUI: it is
    /// found as it starts editing.
    func selectsAllWhenEditing(_ on: Bool) -> some View {
        #if os(iOS)
        onReceive(NotificationCenter.default.publisher(for: UITextField.textDidBeginEditingNotification)) { note in
            guard on, let field = note.object as? UITextField else { return }
            // after the field has placed its own caret
            DispatchQueue.main.async { field.selectAll(nil) }
        }
        #else
        // a Mac's alert field selects its text as it takes focus by itself
        self
        #endif
    }
}
