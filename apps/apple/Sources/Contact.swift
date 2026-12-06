// Writing to the person who makes airband, from the end of every list he picks from and from Settings. Who
// and what the message starts with are the core's; this opens a new text message with them. (Settings also
// offers WhatsApp beside it: `SupportRow`.)
//
// The system's message sheet comes from MessageUI, which is loaded only once a row that opens it is on screen
// (`Texts`). Linked with the app, it was loaded with everything it needs at every launch, before any of the
// app's own code ran: more than half the time the system took to start the app (in the simulator, 175 of 345
// ms; a bare SwiftUI app takes 160). Nothing else in the app uses it.
import SwiftUI
import UIKit

/// A row that opens a new text message to the person who makes airband: the one the core says for the list it
/// ends, or nothing when this build names no one.
struct ContactRow: View {
    let note: ContactNote?
    /// Drawn as one of the buttons under Support in Settings, as wide as the one beside it (`SupportRow`), not as
    /// a link under a list of cards.
    var wide = false
    @State private var writing: ContactNote?

    var body: some View {
        if let note {
            Button { open(note) } label: { ContactLabel(text: note.label, wide: wide) }
                .modifier(Look(wide: wide))
                // ready before he taps: loading it takes a moment
                .onAppear { DispatchQueue.global(qos: .utility).async { _ = Texts.sheet } }
                .sheet(isPresented: Binding(get: { writing != nil }, set: { if !$0 { writing = nil } })) {
                    if let writing { MessageSheet(note: writing).ignoresSafeArea() }
                }
        }
    }

    /// The message sheet where the phone can send texts; else the Messages app, with the same message.
    private func open(_ note: ContactNote) {
        if Texts.canSend {
            writing = note
            return
        }
        var parts = URLComponents()
        parts.scheme = "sms"
        parts.path = note.to
        if !note.body.isEmpty { parts.queryItems = [URLQueryItem(name: "body", value: note.body)] }
        if let url = parts.url { UIApplication.shared.open(url) }
    }

    private struct Look: ViewModifier {
        let wide: Bool
        func body(content: Content) -> some View {
            if wide {
                content
            } else {
                content.font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.quiet).buttonStyle(.plain)
                    .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading).padding(.horizontal, 2)
            }
        }
    }
}

/// MessageUI's sheet for a new text message (`MFMessageComposeViewController`), reached through the Objective-C
/// runtime once the framework is loaded: the app does not link it, so it costs nothing at launch.
enum Texts {
    /// The sheet's class, the first time it is asked for loading MessageUI. Nil only if the system has no
    /// MessageUI, which every iPhone has.
    static let sheet: UIViewController.Type? = {
        guard dlopen("/System/Library/Frameworks/MessageUI.framework/MessageUI", RTLD_NOW) != nil else { return nil }
        return NSClassFromString("MFMessageComposeViewController") as? UIViewController.Type
    }()

    /// `+[MFMessageComposeViewController canSendText]`: whether this phone can send a text from the sheet.
    static var canSend: Bool {
        guard let sheet else { return false }
        let ask = NSSelectorFromString("canSendText")
        guard let method = (sheet as AnyClass).method(for: ask) else { return false }
        return unsafeBitCast(method, to: (@convention(c) (AnyClass, Selector) -> Bool).self)(sheet, ask)
    }
}

/// The system's sheet for a new text message, filled in.
private struct MessageSheet: UIViewControllerRepresentable {
    let note: ContactNote
    @Environment(\.dismiss) private var dismiss

    func makeCoordinator() -> TextsDone { TextsDone { dismiss() } }
    func makeUIViewController(context: Context) -> UIViewController {
        // shown only once `Texts.canSend` said yes, so the class is there
        guard let sheet = Texts.sheet?.init() else { return UIViewController() }
        sheet.setValue([note.to], forKey: "recipients")
        sheet.setValue(note.body, forKey: "body")
        sheet.setValue(context.coordinator, forKey: "messageComposeDelegate")
        return sheet
    }
    func updateUIViewController(_ controller: UIViewController, context: Context) {}
}

/// The message sheet's delegate: it answers the one call of `MFMessageComposeViewControllerDelegate`, told when he
/// has sent the message or given up on it. (MessageUI asks nothing more of its delegate than that call.)
final class TextsDone: NSObject {
    let close: () -> Void
    init(_ close: @escaping () -> Void) { self.close = close }
    @objc(messageComposeViewController:didFinishWithResult:) func finished(_ controller: UIViewController, result: Int) { close() }
}
