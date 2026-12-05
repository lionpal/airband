// What he copied: a small paste button over the attach button while the clipboard holds something he has not
// pasted, and the chip of what he pasted by the box until it goes with his next message. The core says when each
// shows and joins what he pasted to his words; this reads the clipboard only when he taps the system's own paste
// button, so iOS never asks to allow pasting.
import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
import UIKit
#else
import AppKit
#endif

extension RadioModel {
    /// Tell the core what the clipboard holds, without reading it: its change count, and whether it holds text or
    /// a link.
    func checkClipboard() {
        let board = UIPasteboard.general
        desk.clipboard(change: Int64(board.changeCount), hasText: board.hasStrings || board.hasURLs)
    }
    /// He tapped paste: what the clipboard held goes with his next message.
    func paste(_ text: String) {
        desk.paste(text: text, change: Int64(UIPasteboard.general.changeCount))
    }
    /// He put what the clipboard holds aside: the paste button goes until it changes.
    func putPasteAside() {
        desk.putPasteAside(change: Int64(UIPasteboard.general.changeCount))
    }
}

/// The paste button: the system's own, so reading the clipboard asks nothing. A long press puts it aside.
struct PasteOffer: View {
    @EnvironmentObject var model: RadioModel

    var body: some View {
        // text, or a link copied on its own (some apps put only the link on the clipboard)
        Group {
        #if os(iOS)
        RoundPaste(side: 40, background: UIColor(Palette.raised), glyph: UIColor(Palette.ink)) { providers in
            Task { @MainActor in
                var parts: [String] = []
                for provider in providers {
                    if let text = await Self.text(of: provider) { parts.append(text) }
                }
                if !parts.isEmpty { model.paste(parts.joined(separator: "\n")) }
            }
        }
        .frame(width: 40, height: 40)
        #else
        // a Mac asks nothing of a click that reads the clipboard: a round button of the same look
        Button {
            let board = NSPasteboard.general
            if let text = board.string(forType: .string) ?? board.string(forType: .URL), !text.isEmpty { model.paste(text) }
        } label: {
            Image(systemName: "doc.on.clipboard").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink)
                .frame(width: 40, height: 40).background(Palette.raised, in: Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Paste")
        #endif
        }
        .contextMenu { Button("Hide", systemImage: "eye.slash") { model.putPasteAside() } }
        .accessibilityHint("Adds what you copied to your next message")
    }
}

/// What he pasted, by the box: its host or first line, and a cross to take it off. Alone, an arrow sends it as
/// the message.
struct PastedChip: View {
    @EnvironmentObject var model: RadioModel
    let pasted: DeskPasted
    /// Its own send button, as the tray's: hidden while the microphone or the text box sends it along.
    var sends = true

    var body: some View {
        HStack(spacing: 10) {
            HStack(spacing: 8) {
                Image(systemName: pasted.link ? "link" : "doc.on.clipboard").font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.soft)
                Text(pasted.shown).font(.system(size: 15, weight: .medium)).foregroundStyle(Palette.ink).lineLimit(1).truncationMode(.middle)
                Button { model.desk.unpaste() } label: {
                    RoundIcon("xmark", side: 22, glyph: 10, weight: .heavy).foregroundStyle(Palette.ink)
                        .frame(width: 36, height: 36) // a finger's worth to hit
                }
                .buttonStyle(.plain).accessibilityLabel("Remove").tip("Remove")
            }
            .padding(.leading, 14).padding(.trailing, 2).frame(height: 44)
            .frosted(Capsule(), strength: 0.8)
            .accessibilityElement(children: .contain)
            .accessibilityLabel(pasted.link ? "Link" : "Pasted text")
            .accessibilityValue(pasted.shown)
            Spacer(minLength: 0)
            if sends {
                Button { model.send("") } label: {
                    Image(systemName: "arrow.up").font(.system(size: 19, weight: .bold)).foregroundStyle(Palette.ground)
                        .frame(width: 46, height: 46).background(Palette.ink, in: Circle())
                }
                .buttonStyle(.plain).accessibilityLabel("Send what you pasted").tip("Send what you pasted")
            }
        }
        .padding(.horizontal, 16)
    }
}

extension PasteOffer {
    /// What one pasted item says: its text when it has some, else the link.
    static func text(of provider: NSItemProvider) async -> String? {
        if provider.canLoadObject(ofClass: NSString.self) {
            let text: String? = await withCheckedContinuation { done in _ = provider.loadObject(ofClass: NSString.self) { object, _ in done.resume(returning: object as? String) } }
            if let text, !text.isEmpty { return text }
        }
        if provider.canLoadObject(ofClass: URL.self) {
            return await withCheckedContinuation { done in _ = provider.loadObject(ofClass: URL.self) { url, _ in done.resume(returning: url?.absoluteString) } }
        }
        return nil
    }
}

#if os(iOS)
/// The system's own paste control, round: UIKit's, which takes a corner style, colours and any size (SwiftUI's
/// paste button is a pill at any size it allows). Reading the clipboard through it asks nothing.
struct RoundPaste: UIViewRepresentable {
    let side: CGFloat
    let background: UIColor
    let glyph: UIColor
    let pasted: ([NSItemProvider]) -> Void

    func makeUIView(context: Context) -> Holder {
        let holder = Holder()
        holder.pasted = pasted
        holder.pasteConfiguration = UIPasteConfiguration(acceptableTypeIdentifiers: [UTType.plainText.identifier, UTType.url.identifier])
        let config = UIPasteControl.Configuration()
        config.displayMode = .iconOnly
        config.cornerStyle = .capsule
        config.baseBackgroundColor = background
        config.baseForegroundColor = glyph
        let control = UIPasteControl(configuration: config)
        control.target = holder
        control.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(control)
        // as wide as it is tall: a capsule that is a circle
        NSLayoutConstraint.activate([
            control.centerXAnchor.constraint(equalTo: holder.centerXAnchor), control.centerYAnchor.constraint(equalTo: holder.centerYAnchor),
            control.widthAnchor.constraint(equalToConstant: side), control.heightAnchor.constraint(equalToConstant: side),
        ])
        return holder
    }
    func updateUIView(_ holder: Holder, context: Context) { holder.pasted = pasted }

    /// Where what is pasted lands.
    final class Holder: UIView {
        var pasted: ([NSItemProvider]) -> Void = { _ in }
        override func canPaste(_ itemProviders: [NSItemProvider]) -> Bool { true }
        override func paste(itemProviders: [NSItemProvider]) { pasted(itemProviders) }
    }
}
#endif
