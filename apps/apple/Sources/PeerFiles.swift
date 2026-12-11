import SwiftUI

// Files between his agents, and the way to his accounts from a failure that is the account's. Under a line between
// two agents: who sent what to whom, each file by name and size, and of a secret transfer only how many, marked.
// On a request for leave that is a card for a secret transfer: each file with its size and fingerprint, then who
// sends them, where they go and why, with when the card is over; Allow and Deny are the request's own (Answers).
// The records and all their words are the core's (desk/peer_files.rs, desk/account_fix.rs); nothing here decides
// anything.

extension ChatMessage {
    /// The files this line between agents carried, when it carried any. In development `-airband.devPeerFiles YES`
    /// gives the demo's first report a transfer of two files and its second a secret one.
    @MainActor func transfer(_ model: RadioModel) -> DeskTransfer? {
        #if DEBUG
        if Dev.flag("devPeerFiles"), let sample = Self.devTransfer(id) { return sample }
        #endif
        return peer != nil ? model.desk.transfer(message: id) : nil
    }
    /// What the card for a secret transfer names, when this request for leave is one. In development
    /// `-airband.devPeerFiles YES` makes the demo's request for leave one.
    @MainActor func secretSend(_ model: RadioModel) -> DeskSecretSend? {
        #if DEBUG
        if Dev.flag("devPeerFiles"), permission, open { return Self.devSecret }
        #endif
        return permission ? model.desk.secretSend(message: id) : nil
    }

    #if DEBUG
    private static func devTransfer(_ id: String) -> DeskTransfer? {
        switch id {
        case "demo-line-tax":
            transferShown(transfer: PeerTransfer(from: PeerParty(computer: "Windows", agent: "demo shop one"), to: PeerParty(computer: "Mac mini", agent: "demo site one"), count: 2,
                files: [TransferFile(name: "header-sizes.csv", bytes: 3_400, kind: .file), TransferFile(name: "header.png", bytes: 182_000, kind: .picture)], secret: false, answer: false))
        case "demo-line-signup":
            transferShown(transfer: PeerTransfer(from: PeerParty(computer: "Mac mini", agent: "demo site one"), to: PeerParty(computer: "Windows", agent: "demo shop one"), count: 2, files: [], secret: true, answer: false))
        default: nil
        }
    }
    private static let devSecret = secretSendShown(card: SecretSend(approval: "dev-approval",
        files: [SecretFile(name: "env", bytes: 412, sha256: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"),
                SecretFile(name: "stripe-keys.json", bytes: 1_830, sha256: "3a7bd3e2360a3d29eea436fcfb7e44c735d117c42d1c1835420b6b9942dd4f1b")],
        marked: true, from: PeerParty(computer: "Windows", agent: "demo shop one"), to: PeerParty(computer: "Mac mini", agent: "demo site one"),
        reason: "the deploy there needs the Stripe keys", expires: UInt64(Date().addingTimeInterval(600).timeIntervalSince1970 * 1000)))
    #endif
}

/// Under a line between agents: who sent what to whom, and each file, or of a secret transfer only the mark.
struct TransferLine: View {
    let t: DeskTransfer

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Image(systemName: t.answer ? "arrowshape.turn.up.left" : "paperplane").font(.system(size: 11, weight: .semibold)).foregroundStyle(Palette.quiet)
                Text(t.line).font(.system(size: 13)).foregroundStyle(Palette.soft.opacity(0.85)).fixedSize(horizontal: false, vertical: true)
            }
            if t.secret {
                HStack(spacing: 5) {
                    Image(systemName: "lock.fill").font(.system(size: 10, weight: .bold))
                    Text(t.mark).font(.system(size: 12, weight: .semibold))
                }
                .foregroundStyle(Palette.ask).padding(.horizontal, 8).padding(.vertical, 3)
                .background(Palette.ask.opacity(0.14), in: RoundedRectangle(cornerRadius: 8))
            } else {
                ForEach(t.files.indices, id: \.self) { i in
                    let f = t.files[i]
                    HStack(spacing: 10) {
                        Image(systemName: f.kind == .picture ? "photo" : f.kind == .video ? "film" : "doc").font(.system(size: 16, weight: .semibold))
                            .foregroundStyle(Palette.soft).frame(width: 22)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(f.name).font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.ink).lineLimit(1).truncationMode(.middle)
                            Text(f.size).font(.system(size: 12)).foregroundStyle(Palette.ink.opacity(0.6))
                        }
                    }
                    .padding(.horizontal, 12).padding(.vertical, 7).frame(maxWidth: 300, minHeight: 48, alignment: .leading)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 14))
                    .accessibilityElement(children: .ignore).accessibilityLabel(f.spoken)
                }
            }
        }
        .padding(.top, 2)
        .accessibilityElement(children: .contain).accessibilityLabel(t.line)
        .accessibilityIdentifier("transfer")
    }
}

/// On a request for leave that would send secret files: what it sends, from whom, to whom and why, and when it
/// is over.
struct SecretSendCard: View {
    let s: DeskSecretSend

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Image(systemName: "lock.fill").font(.system(size: 14, weight: .semibold))
                Text(s.title).font(.system(size: 15, weight: .semibold))
            }
            .foregroundStyle(Palette.ask)
            // each file: only this card names them, so he knows what he allows
            ForEach(s.files.indices, id: \.self) { i in
                let f = s.files[i]
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(f.name).font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.ink).lineLimit(1).truncationMode(.middle)
                        Text(f.size).font(.system(size: 12)).foregroundStyle(Palette.ink.opacity(0.6))
                    }
                    Spacer(minLength: 8)
                    // read character by character, so set in a typeface that keeps them apart
                    Text(f.fingerprint).font(.system(size: 12, design: .monospaced)).foregroundStyle(Palette.soft)
                }
                .padding(.horizontal, 10).padding(.vertical, 6)
                .background(Palette.raised, in: RoundedRectangle(cornerRadius: 10))
                .accessibilityElement(children: .ignore).accessibilityLabel(f.spoken)
            }
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 14, verticalSpacing: 6) {
                ForEach(s.rows.indices, id: \.self) { i in
                    GridRow {
                        Text(s.rows[i].label).font(.system(size: 13)).foregroundStyle(Palette.quiet)
                        Text(s.rows[i].value).font(.system(size: 14)).foregroundStyle(Palette.ink).fixedSize(horizontal: false, vertical: true)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            Text("\(s.note) \(s.overAt) \(Date(timeIntervalSince1970: Double(s.expires) / 1000).formatted(date: .omitted, time: .shortened)).")
                .font(.system(size: 13)).foregroundStyle(Palette.soft.opacity(0.85)).fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, 14).padding(.vertical, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.ask.opacity(0.06), in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Palette.ask.opacity(0.35), lineWidth: 1))
        .accessibilityElement(children: .contain).accessibilityIdentifier("secret-send")
    }
}

/// Under a line that tells him of a failure that is the account's: his accounts on the computer it came from, a
/// tap away, since switching to another account is what fixes it.
struct AccountLink: View {
    /// Read, never watched: the line it heads draws again as its look changes (`RowLook`).
    private var model: RadioModel { RadioModel.shared }
    let m: ChatMessage

    var body: some View {
        if let problem = m.account {
            let fix = accountFix(problem: problem)
            Button { model.accountsAsked = AccountsAsk(station: m.station) } label: {
                Label(fix.label, systemImage: "person.crop.circle.badge.checkmark").font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.signal)
                    .frame(minHeight: 32)
            }
            .buttonStyle(.plain).accessibilityHint(fix.help).tip(fix.help)
        }
    }
}

/// He asked for his accounts on one computer, by its id (nothing when he has only one): Settings opens on them.
struct AccountsAsk: Identifiable, Equatable {
    let station: String?
    var id: String { station ?? "" }
}
