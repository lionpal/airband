// A new client added from one he already has (docs/pairing-from-phone.md): the code one device shows, the
// question the other asks, and his clients. Every word and every rule is the core's (`JoinView`, `ClientsView`):
// these screens draw what it says, its stage choosing only the layout, and check that the owner is here before a
// yes the core says needs it.
import LocalAuthentication
import SwiftUI

/// The code to scan, drawn from the core's squares: black on white, with a quiet margin of four squares, each
/// square on whole pixels so a camera reads its edges. As large as it is given room for.
struct JoinQRView: View {
    let qr: JoinQr
    /// What it is, for VoiceOver: the core's title over it.
    let label: String
    @Environment(\.displayScale) private var scale

    var body: some View {
        Canvas(rendersAsynchronously: false) { context, size in
            let side = min(size.width, size.height)
            let count = Int(qr.size)
            let across = CGFloat(count + 8)
            // whole pixels to a square; what is left over is margin
            let cell = max(1, (side * scale / across).rounded(.down)) / scale
            let drawn = cell * CGFloat(count)
            let origin = CGPoint(x: ((size.width - drawn) / 2 * scale).rounded() / scale, y: ((size.height - drawn) / 2 * scale).rounded() / scale)
            context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(.white))
            var dark = Path()
            for row in 0..<count {
                for column in 0..<count where qr.dots[row * count + column] {
                    dark.addRect(CGRect(x: origin.x + CGFloat(column) * cell, y: origin.y + CGFloat(row) * cell, width: cell, height: cell))
                }
            }
            context.fill(dark, with: .color(.black))
        }
        .aspectRatio(1, contentMode: .fit)
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .accessibilityElement()
        .accessibilityLabel(label)
        .accessibilityAddTraits(.isImage)
        .accessibilityIdentifier("join-qr")
    }
}

extension Words {
    /// The words around adding a device and his clients that no view of the core's carries: its Settings rows, the
    /// first run's way in, what the unlock says it is for. The core's, for this kind of device.
    static let join = joinWords(on: .here)
}

/// The device's own unlock, before a yes the core says needs it: Face ID or the passcode on a phone, Touch ID or
/// the password on a Mac.
enum OwnerCheck {
    /// Whether the owner unlocked it. Cancelled, failed, or with no way to unlock set up: no.
    @MainActor static func passed(_ reason: String) async -> Bool {
        #if DEBUG
        // development only: `-airband.devOwner yes|no` answers in place of the unlock, for the UI tests
        if let dev = Dev.text("devOwner") { return dev == "yes" }
        #endif
        let context = LAContext()
        do {
            return try await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
        } catch {
            return false
        }
    }
}

/// An adding as the core says it stands: its words, the code to scan or to compare, his computers as they take
/// it, and the core's buttons. `close` is called once it has been cancelled or closed here.
struct JoinPanel: View {
    @EnvironmentObject var model: RadioModel
    let view: JoinView
    /// Smaller, inside another screen (a Mac's last first-run screen).
    var compact = false
    /// On a screen that shows a code by itself, its Cancel has nothing to leave: it is not drawn there.
    var cancelWhileShowing = true
    let close: () -> Void
    @State private var copied = false
    @State private var unlocking = false

    var body: some View {
        VStack(alignment: .leading, spacing: compact ? 12 : 18) {
            Text(view.title).font(.system(size: compact ? 20 : 30, weight: .bold)).tracking(compact ? -0.3 : -0.6).foregroundStyle(Palette.ink)
                .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("join-title").accessibilityAddTraits(.isHeader)
            if !view.body.isEmpty {
                Text(view.body).font(.system(size: compact ? 15 : 16)).foregroundStyle(Palette.soft).fixedSize(horizontal: false, vertical: true)
            }
            if let qr = view.qr {
                JoinQRView(qr: qr, label: view.title)
                    .frame(maxWidth: compact ? 200 : 340).frame(maxWidth: .infinity)
                    .padding(.vertical, compact ? 0 : 6)
            }
            if let link = view.link, let copy = view.copy {
                Button {
                    UIPasteboard.general.string = link
                    // copied here to paste on the new device: the paste button does not offer it back
                    model.putPasteAside()
                    copied = true
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: copied ? "checkmark" : "doc.on.doc").font(.system(size: 14, weight: .semibold))
                        Text(copied ? Words.join.copied : copy).font(.system(size: 15, weight: .semibold))
                    }
                    .foregroundStyle(Palette.ink).frame(maxWidth: .infinity, minHeight: 44).background(Palette.raised, in: RoundedRectangle(cornerRadius: 12))
                }
                .buttonStyle(.plain)
            }
            if let code = view.code {
                Text(code).font(.system(size: compact ? 34 : 44, weight: .semibold, design: .monospaced)).foregroundStyle(Palette.ink)
                    .frame(maxWidth: .infinity).padding(.vertical, compact ? 10 : 16)
                    .background(Palette.card, in: RoundedRectangle(cornerRadius: 16))
                    .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Palette.raised, lineWidth: 1))
                    .accessibilityIdentifier("join-code")
            }
            if view.stage == .working && view.computers.isEmpty {
                HStack(spacing: 10) {
                    ProgressView()
                    Text(Words.join.asking).font(.system(size: 15)).foregroundStyle(Palette.soft)
                }
            }
            if !view.computers.isEmpty {
                VStack(alignment: .leading, spacing: 10) {
                    ForEach(view.computers, id: \.name) { c in
                        HStack(spacing: 10) {
                            Image(systemName: c.added ? "checkmark.circle.fill" : "circle.dotted").foregroundStyle(c.added ? Palette.signal : Palette.quiet)
                            Text(c.name).font(.system(size: 16, weight: .semibold))
                            Spacer(minLength: 8)
                            Text(c.state).font(.system(size: 14)).foregroundStyle(Palette.quiet).multilineTextAlignment(.trailing)
                        }
                    }
                }
                .padding(16).background(Palette.card, in: RoundedRectangle(cornerRadius: 16))
            }
            buttons
        }
    }

    @ViewBuilder private var buttons: some View {
        let over = view.stage == .done || view.stage == .failed
        if let yes = view.yes {
            big(yes) { say() }.disabled(unlocking)
            small(view.no) { cancel() }
        } else if over {
            big(view.no) { cancel() }
        } else if cancelWhileShowing || view.stage != .showing {
            small(view.no) { cancel() }
        }
    }

    /// The main button, as the first run's.
    private func big(_ words: String, _ act: @escaping () -> Void) -> some View {
        Button(action: act) {
            Text(words).font(.system(size: 18, weight: .semibold)).foregroundStyle(Palette.ground)
                .frame(maxWidth: .infinity, minHeight: 56).background(Palette.ink, in: RoundedRectangle(cornerRadius: 18))
        }
        .buttonStyle(.plain).padding(.top, compact ? 0 : 8)
    }
    /// The other, as the first run's Back.
    private func small(_ words: String, _ act: @escaping () -> Void) -> some View {
        Button(words, action: act)
            .font(.system(size: 15, weight: .medium)).foregroundStyle(Palette.quiet).buttonStyle(.plain)
            .frame(maxWidth: .infinity, minHeight: 30)
    }

    /// His yes: after the device's own unlock where the core says it needs one, and only if he passed it.
    private func say() {
        let owner = view.owner, reason = Words.join.ownerAdd
        unlocking = true
        Task { @MainActor in
            defer { unlocking = false }
            if owner, !(await OwnerCheck.passed(reason)) { return }
            model.desk.joinYes()
            model.refresh()
        }
    }

    private func cancel() {
        model.desk.joinCancel()
        model.refresh()
        close()
    }
}

/// An adding drawn as a page of its own, at the first run's sizes, with the core's view as it stands now.
struct JoinPage: View {
    @EnvironmentObject var model: RadioModel
    let close: () -> Void

    var body: some View {
        ScrollView {
            if let view = model.join {
                JoinPanel(view: view, close: close).padding(.top, 24)
            }
        }
        .scrollIndicators(.hidden)
        .padding(.horizontal, 24).padding(.bottom, 16)
        .frame(maxWidth: 560).frame(maxWidth: .infinity, maxHeight: .infinity)
        #if os(macOS)
        .frame(minWidth: 460, minHeight: 620)
        #endif
        .darkPage()
    }
}

/// A code shown here, as the new device (`joiner`) or as the one inviting it (`inviter`): asked of the core when
/// this appears, and cancelled when it goes, but for an invitation still waiting for the new device (`waits`): he
/// may leave to send its link, and once the new device comes the adding is drawn wherever he is (`joinSheet`). A
/// new device's own code is scanned in front of it: nothing to leave for. What it shows after is the adding's.
struct JoinShow: View {
    @EnvironmentObject var model: RadioModel
    let role: Role
    var compact = false
    /// Cancel or Done: for the screen it is on. Nothing: a new code is shown in place of one that ended.
    var close: (() -> Void)?

    var body: some View {
        Group {
            if let view = model.join {
                JoinPanel(view: view, compact: compact, cancelWhileShowing: close != nil) {
                    if let close { close() } else { start() }
                }
            } else {
                ProgressView().frame(maxWidth: .infinity, minHeight: compact ? 120 : 320)
            }
        }
        .joinHeld()
        // one shown already is drawn as it is: the invitation he left to send, or one a development switch showed.
        // An invitation that ran out while he was away, or one in the way of a new device's code, gives way to a
        // new code
        .onAppear {
            if let now = model.join, !(now.waits && (now.stage == .failed || role == .joiner)) { return }
            start()
        }
        .onDisappear {
            if let now = model.join, now.waits, now.stage == .showing { return }
            model.desk.joinCancel()
            model.refresh()
        }
    }

    private func start() {
        _ = model.desk.joinShow(role: role)
        model.refresh()
    }
}

/// Settings' page for a code shown here: the code for his phone (a Mac's, as the new device, with the link to
/// paste beside it), and an invitation (as the one inviting a new device).
struct JoinShowPage: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    let role: Role
    let title: String
    /// The link to paste is offered beside it: a pairing link, or an invitation from another of his devices.
    var paste = false
    @State private var wrong: String?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                JoinShow(role: role) { dismiss() }
                if paste && model.join?.stage == .showing {
                    Button {
                        wrong = model.pairPasted()
                        if wrong == nil && model.join == nil { dismiss() }
                    } label: {
                        Label(Words.pasteLink, systemImage: "doc.on.clipboard").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink)
                            .frame(maxWidth: .infinity, minHeight: 44).background(Palette.raised, in: RoundedRectangle(cornerRadius: 12))
                    }
                    .buttonStyle(.plain)
                    if let wrong { Text(wrong).font(.footnote).foregroundStyle(.red) }
                }
            }
            .padding(24)
            .frame(maxWidth: 560).frame(maxWidth: .infinity)
        }
        .darkPage()
        .navigationTitle(title).navigationBarTitleDisplayMode(.inline)
    }
}

extension View {
    /// This screen draws the adding: the chat's own sheet for it stays away while it is up.
    func joinHeld() -> some View { modifier(JoinHeld()) }
    /// An adding no screen up draws, as a sheet over this one while it is the top of those that can show it (the
    /// chat, Settings, a conversation, a new agent): a device pasted or scanned on the chat's own screen, or the
    /// new device come to an invitation he left to send it. `free`: nothing else covers this one.
    func joinSheet(free: Bool = true) -> some View { modifier(JoinSheet(free: free)) }
}
private struct JoinHeld: ViewModifier {
    @EnvironmentObject var model: RadioModel
    func body(content: Content) -> some View {
        content
            .onAppear { model.joinHeld += 1 }
            .onDisappear {
                model.joinHeld -= 1
                model.joinScreenLeft()
            }
    }
}
private struct JoinSheet: ViewModifier {
    @EnvironmentObject var model: RadioModel
    let free: Bool
    @State private var place = UUID()
    func body(content: Content) -> some View {
        content
            .onAppear { model.joinTops.append(place) }
            .onDisappear { model.joinTops.removeAll { $0 == place } }
            .sheet(isPresented: Binding(get: { free && model.joinUp != nil && model.joinHeld == 0 && model.joinTops.last == place }, set: { if !$0 { model.desk.joinCancel(); model.refresh() } })) {
                JoinPage {}.environmentObject(model).interactiveDismissDisabled()
            }
    }
}

extension RadioModel {
    /// The adding to draw wherever he is: any but an invitation still waiting for the new device.
    var joinUp: JoinView? { join.flatMap { $0.waits ? nil : $0 } }

    /// A screen that draws the adding went.
    func joinScreenLeft() {
        #if DEBUG
        // development only: `-airband.devArrive <seconds>`: that long after he leaves the demo's pretend invitation
        // (`-airband.devJoin inviter-showing`), its new device comes, for the UI test
        guard joinHeld == 0, join?.waits == true, let after = Dev.text("devArrive").flatMap(Double.init) else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + after) { [weak self] in
            self?.desk.demoJoinArrives()
            self?.refresh()
        }
        #endif
    }
}

/// Settings, Clients: every client paired with his computers, this one first, each with Disconnect but this one.
/// Asked of each computer as the page opens, off the main thread. `inline`: the rows alone, in Settings' own list,
/// so he sees them without a page to open.
struct ClientsPage: View {
    @EnvironmentObject var model: RadioModel
    var inline = false
    @State private var list: ClientsView?
    @State private var loading = false
    /// The row he tapped Disconnect on, while he confirms.
    @State private var asking: ClientRow?
    /// The one being disconnected.
    @State private var busy: String?
    /// What came of the last Disconnect, in the core's words.
    @State private var said: String?

    var body: some View {
        if inline { rows } else { page }
    }

    /// The rows as Settings' list draws them, with what he is asked and told.
    private var rows: some View {
        Group {
            if let list {
                if list.rows.isEmpty { Text(list.empty).foregroundStyle(Palette.quiet) }
                ForEach(list.rows, id: \.id) { row($0) }
                if let note = list.note { Text(note).font(.system(size: 14)).foregroundStyle(Palette.quiet) }
            } else {
                HStack(spacing: 10) { ProgressView(); Text(Words.join.clients).foregroundStyle(Palette.quiet) }
            }
            if let said { Text(said).font(.system(size: 15)).foregroundStyle(Palette.soft).accessibilityIdentifier("clients-said") }
        }
        .confirmationDialog(asking?.disconnect?.title ?? "", isPresented: $asking.isSet(), titleVisibility: .visible, presenting: asking) { row in
            if let d = row.disconnect { Button(d.confirm, role: .destructive) { disconnect(row, d) } }
        } message: { row in
            Text(row.disconnect?.message ?? "")
        }
        .onAppear { if list == nil { load() } }
    }

    private var page: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                if let list {
                    if list.rows.isEmpty { Text(list.empty).font(.system(size: 15)).foregroundStyle(Palette.quiet).padding(.horizontal, 6) }
                    ForEach(list.rows, id: \.id) { row($0) }
                    if let note = list.note { Text(note).font(.system(size: 14)).foregroundStyle(Palette.quiet).padding(.horizontal, 6) }
                }
                if let said { Text(said).font(.system(size: 15)).foregroundStyle(Palette.soft).padding(.horizontal, 6).accessibilityIdentifier("clients-said") }
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .background(Palette.ground.ignoresSafeArea())
        .foregroundStyle(Palette.ink)
        .navigationTitle(list?.title ?? Words.join.clients).navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                if loading { ProgressView() } else {
                    Button { load() } label: { Image(systemName: "arrow.clockwise") }.accessibilityLabel("Check again").tip("Check again")
                }
            }
        }
        .confirmationDialog(asking?.disconnect?.title ?? "", isPresented: $asking.isSet(), titleVisibility: .visible, presenting: asking) { row in
            if let d = row.disconnect { Button(d.confirm, role: .destructive) { disconnect(row, d) } }
        } message: { row in
            Text(row.disconnect?.message ?? "")
        }
        .preferredColorScheme(.dark)
        .onAppear { if list == nil { load() } }
    }

    private func row(_ r: ClientRow) -> some View {
        HStack(spacing: 14) {
            Image(systemName: Self.symbol(r.icon)).font(.system(size: 22)).foregroundStyle(Palette.soft).frame(width: 34)
            VStack(alignment: .leading, spacing: 3) {
                Text(r.name).font(.system(size: 17, weight: .semibold)).lineLimit(1).truncationMode(.middle)
                Text([r.kind, r.computers].filter { !$0.isEmpty }.joined(separator: " \u{00B7} ")).font(.system(size: 13)).foregroundStyle(Palette.quiet)
                if !r.seen.isEmpty { Text(r.seen).font(.system(size: 13)).foregroundStyle(Palette.quiet) }
            }
            Spacer(minLength: 8)
            if busy == r.id {
                ProgressView()
            } else if let d = r.disconnect {
                Button(d.button) { asking = r }
                    .font(.system(size: 15, weight: .semibold)).foregroundStyle(.red).buttonStyle(.plain)
                    .disabled(busy != nil).accessibilityIdentifier("disconnect-\(r.id)")
            }
        }
        .padding(inline ? 0 : 16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(inline ? .clear : Palette.card, in: RoundedRectangle(cornerRadius: 20))
        .overlay(RoundedRectangle(cornerRadius: 20).stroke(r.you && !inline ? Palette.signal.opacity(0.45) : .clear, lineWidth: 1))
        .accessibilityElement(children: .contain)
    }

    /// The picture for the core's `icon`.
    static func symbol(_ icon: String) -> String {
        switch icon {
        case "phone": "iphone"
        case "mac": "laptopcomputer"
        case "pc": "pc"
        default: "display"
        }
    }

    private func load() {
        loading = true
        let desk = model.desk!
        model.fetch.async {
            let got = desk.clients()
            DispatchQueue.main.async {
                list = got
                loading = false
            }
        }
    }

    /// After the device's own unlock where the core says it needs one, and only if he passed it.
    private func disconnect(_ row: ClientRow, _ d: Disconnect) {
        Task { @MainActor in
            if d.owner, !(await OwnerCheck.passed(Words.join.ownerDisconnect)) { return }
            busy = row.id
            let desk = model.desk!
            model.fetch.async {
                let words = desk.disconnectClient(id: row.id)
                let now = desk.clients()
                DispatchQueue.main.async {
                    said = words
                    list = now
                    busy = nil
                }
            }
        }
    }
}
