import SwiftUI
#if os(iOS)
import UIKit
#endif

/// The accounts his agents run under, by computer and in it by coding tool: how much of each is used, and a tap to move every
/// session on that computer to another one. Signing in to a new account is done at the computer. With one computer its
/// tools are listed here; with several, each computer is a row that opens its own page.
struct AccountsView: View {
    @EnvironmentObject var model: RadioModel

    /// The computer whose accounts to open on at once, when he has several (from a line whose failure is the
    /// account's); nothing to open on the list.
    var opening: String? = nil
    @State private var opened = false
    /// It opened on that computer once: going back to the list stays there.
    @State private var wentOnce = false

    private var computers: [ComputerAccounts] { accountsByComputer(accounts: model.accountStations) }

    var body: some View {
        Group {
            if computers.count > 1 {
                Form {
                    Section {
                        ForEach(computers, id: \.station) { c in
                            NavigationLink {
                                ComputerAccountsPage(station: c.station, title: c.name).environmentObject(model)
                            } label: {
                                // drawn as the chat's headers draw a computer, so every picture shows, the
                                // cat and the other drawn ones included, at one width so the names line up
                                HStack(spacing: 14) {
                                    model.icon(of: c.station).image.font(.system(size: 17, weight: .regular))
                                        .foregroundStyle(Palette.signal).frame(width: 30)
                                    Text(c.name)
                                }
                                .accessibilityElement(children: .combine)
                            }
                        }
                    }
                }
            } else {
                Form {
                    if let only = computers.first {
                        AccountsState(station: only.station)
                        ComputerAccountsSections(computer: only)
                    }
                }
            }
        }
        #if os(macOS)
        .formStyle(.grouped)
        #endif
        .navigationTitle("Accounts").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if computers.count == 1, let only = computers.first {
                ToolbarItem(placement: .primaryAction) { CheckAgain(station: only.station) }
            }
        }
        .task(id: computers.count == 1 ? computers.first?.station : nil) {
            if computers.count == 1, let only = computers.first { model.loadAccounts(station: only.station, fresh: false) }
        }
        .onAppear {
            if !wentOnce, computers.count > 1, let opening, computers.contains(where: { $0.station == opening }) { opened = true; wentOnce = true }
        }
        .onChange(of: computers.map(\.station)) { _, now in
            if !wentOnce, now.count > 1, let opening, now.contains(opening) { opened = true; wentOnce = true }
        }
        .navigationDestination(isPresented: $opened) {
            if let opening, let c = computers.first(where: { $0.station == opening }) {
                ComputerAccountsPage(station: c.station, title: c.name).environmentObject(model)
            }
        }
    }
}

/// One computer's accounts, on a page of its own: when he has several.
struct ComputerAccountsPage: View {
    @EnvironmentObject var model: RadioModel
    let station: String
    let title: String

    var body: some View {
        Form {
            AccountsState(station: station)
            // read again from the model each time, so a switch shows at once
            if let c = accountsByComputer(accounts: model.accountStations).first(where: { $0.station == station }) {
                ComputerAccountsSections(computer: c)
            }
        }
        #if os(macOS)
        .formStyle(.grouped)
        #endif
        .navigationTitle(title).navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .primaryAction) { CheckAgain(station: station) } }
        .task(id: station) { model.loadAccounts(station: station, fresh: false) }
    }
}

/// What went wrong with the last switch, and the wait for the first answer.
private struct AccountsState: View {
    @EnvironmentObject var model: RadioModel

    let station: String

    var body: some View {
        if let problem = model.accountReadProblems[station] ?? model.accountsProblem[station] {
            Section { Text(problem).foregroundStyle(.red) }
        }
        if model.accountReads[station] != nil {
            let hasList = model.accounts.contains { $0.station == station }
            Section { Text(hasList ? "Gathering usage…" : "Loading accounts…").foregroundStyle(.secondary) }
        }
    }
}

/// Ask this computer again now.
private struct CheckAgain: View {
    @EnvironmentObject var model: RadioModel

    let station: String

    var body: some View {
        if model.accountReads[station] != nil { ProgressView() } else {
            Button { model.loadAccounts(station: station, fresh: true) } label: { Image(systemName: "arrow.clockwise") }.accessibilityLabel("Check again").tip("Check again")
        }
    }
}

/// One computer's tools, each a section under its name with its accounts in it, the one in use first; then the way to
/// add one.
private struct ComputerAccountsSections: View {
    @EnvironmentObject var model: RadioModel
    let computer: ComputerAccounts
    /// The account he tapped, with its tool's name, while he confirms the switch.
    @State private var asking: (row: AccountRow, tool: String)?

    /// A tool's accounts, the one in use first. Apart from the view: inline, the expression took the compiler on
    /// CI's runner too long to check.
    private func inUseFirst(_ rows: [AccountRow]) -> [AccountRow] {
        let live: [AccountRow] = rows.filter { $0.entry.live }
        let rest: [AccountRow] = rows.filter { !$0.entry.live }
        return live + rest
    }

    var body: some View {
        ForEach(computer.tools, id: \.harness) { tool in
            Section {
                ForEach(inUseFirst(tool.rows), id: \.key) { (r: AccountRow) in
                    Button { asking = (r, tool.name) } label: { AccountRowView(r: r) }
                        .buttonStyle(.plain).allowsHitTesting(!r.entry.live && model.switching == nil) // not disabled: that would fade the one in use
                        .accessibilityLabel(r.entry.live ? "\(r.shown), in use" : "Switch to \(r.shown)")
                        // The question is asked from the row he tapped, which is on screen. Asked from the foot of
                        // the list, it was never asked once a computer had more accounts than fit on the screen:
                        // a list makes only the rows in view, and a row not made asks nothing.
                        .modifier(SwitchAsked(asking: $asking, row: r, computer: computer.name))
                }
            } header: {
                Text(tool.name).font(.title3.weight(.semibold)).foregroundStyle(Palette.ink).textCase(nil)
            }
        }
        if let note = computer.note {
            Section { Text(note).foregroundStyle(.secondary) }
        }
        if !computer.tools.isEmpty || model.accounts.contains(where: { $0.station == computer.station }) {
            AddAccount()
        }
    }
}

/// Before a switch: asked first, as it moves every session on the computer at once, and warned when the account
/// has nothing left in one of its windows. An alert, not a dialog: a phone draws a dialog as a popover with no
/// Cancel, pointing anywhere.
private struct SwitchAsked: ViewModifier {
    @EnvironmentObject var model: RadioModel
    @Binding var asking: (row: AccountRow, tool: String)?
    let row: AccountRow
    let computer: String

    func body(content: Content) -> some View {
        content.alert(asking.map { "Switch \(computer)’s \($0.tool) to \($0.row.shown)?" } ?? "",
                      isPresented: Binding(get: { asking?.row.key == row.key }, set: { if !$0 { asking = nil } }),
                      presenting: asking) { a in
            Button("Switch", role: a.row.entry.usedUp == nil ? nil : .destructive) { model.useAccount(a.row.station, a.row.entry) }
            Button("Cancel", role: .cancel) {}
        } message: { a in
            if let limit = a.row.entry.usedUp {
                if let at = limit.resetsAt {
                    Text("Its \(limit.name) is used up until \(Date(ms: at), format: .dateTime.weekday(.abbreviated).hour().minute()).")
                } else {
                    Text("Its \(limit.name) is used up.")
                }
            }
        }
    }
}

extension AccountEntry {
    /// The first of its windows with nothing left, by how much of it is used.
    var usedUp: AccountLimit? { limits.first { $0.used >= 1 } }
}

/// One account: its name, a check on the one in use, and under it each allowance and how much of it is used.
private struct AccountRowView: View {
    @EnvironmentObject var model: RadioModel
    let r: AccountRow

    var body: some View {
        let a = r.entry
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text(r.shown).font(.body.weight(a.live ? .semibold : .regular)).lineLimit(1).truncationMode(.middle)
                Spacer(minLength: 8)
                if model.switching == RadioModel.Switching(station: r.station, account: a.id) {
                    ProgressView()
                } else if a.live {
                    Image(systemName: "checkmark").font(.body.weight(.semibold)).foregroundStyle(Palette.signal)
                }
            }
            if let problem = a.problem {
                Text(problem).font(.footnote).foregroundStyle(Palette.ask)
            }
            ForEach(a.limits, id: \.name) { limit in
                VStack(alignment: .leading, spacing: 4) {
                    GeometryReader { g in
                        ZStack(alignment: .leading) {
                            Capsule().fill(Palette.raised)
                            Capsule().fill(Self.colour(limit.used)).frame(width: max(6, g.size.width * limit.used))
                        }
                    }
                    .frame(height: 5)
                    HStack(spacing: 6) {
                        Text("\(limit.name) \(Int((limit.used * 100).rounded()))%")
                        if let at = limit.resetsAt {
                            Text("· resets \(Date(ms: at), format: .dateTime.weekday(.abbreviated).hour().minute())")
                        }
                    }
                    .font(.footnote).foregroundStyle(.secondary)
                }
            }
            .padding(.leading, 14)
        }
        .padding(.vertical, 4)
        .contentShape(Rectangle())
    }

    /// How much of an allowance used is most of it, and nearly all of it.
    private static let mostUsed = 0.75
    private static let nearlyAllUsed = 0.9

    /// Green with room, amber when most of it is gone, red when nearly all.
    private static func colour(_ used: Double) -> Color {
        used >= nearlyAllUsed ? .red : used >= mostUsed ? Palette.ask : Palette.signal
    }
}

/// How he adds an account: the command to run on his computer, which he can copy.
private struct AddAccount: View {
    @EnvironmentObject var model: RadioModel
    private static let command = "airband accounts add"
    @State private var copied = false

    var body: some View {
        Section {
            Button {
                UIPasteboard.general.string = Self.command
                // copied here to paste on the computer: the paste button does not offer it back
                model.putPasteAside()
                copied = true
            } label: {
                HStack {
                    Text(Self.command).font(.system(.body, design: .monospaced)).foregroundStyle(.primary)
                    Spacer(minLength: 8)
                    Image(systemName: copied ? "checkmark" : "doc.on.doc").foregroundStyle(.secondary)
                }
            }
            .buttonStyle(.plain).accessibilityLabel(copied ? "Copied" : "Copy \(Self.command)")
        } header: {
            Text("Add an account")
        } footer: {
            Text("Run it on your computer.")
        }
    }
}

extension AccountRow {
    /// One account on one computer.
    var key: String { station + "/" + entry.harness + "/" + entry.id }
}
