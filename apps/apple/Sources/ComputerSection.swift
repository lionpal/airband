import SwiftUI

/// One of his computers in Settings, a section of its own: first its icon and name (no heading above it), then each coding tool
/// connected there as the account it uses now (the way to all its accounts), its icon and name to change, and the way to forget it. How
/// it is reached is said only when it cannot be.
struct ComputerSection: View {
    @EnvironmentObject var model: RadioModel
    let computer: DeskComputer
    /// It is the computer new chats start on, and he has several.
    let main: Bool
    let forget: () -> Void

    /// Its accounts, by coding tool, as the accounts page has them: asked of the core once each time it is drawn.
    private var accounts: [ToolAccounts] {
        accountsByComputer(accounts: model.accountStations.filter { $0.station == computer.id }).first?.tools ?? []
    }

    var body: some View {
        let accounts = accounts
        // its coding tools that have an account in use, and how many accounts it has in all
        let tools = accounts.filter { tool in tool.rows.contains { $0.entry.live } }
        let count = accounts.reduce(0) { $0 + $1.rows.count }
        Section {
            // first, its icon and name, both his to change: the section has no heading of its own
            NameRow(computer: computer, main: main) { model.setPicture($0, of: computer.id) }
            if !model.view.demo {
                // its accounts in use, one small line each to the right: the tool's mark and the account
                NavigationLink {
                    ComputerAccountsPage(station: computer.id, title: computer.name).environmentObject(model)
                } label: {
                    HStack(alignment: .center) {
                        Text("Accounts")
                        Spacer(minLength: 12)
                        if tools.isEmpty {
                            if count > 0 { Text("\(count)").foregroundStyle(.secondary) }
                        } else {
                            VStack(alignment: .trailing, spacing: 3) {
                                ForEach(tools, id: \.harness) { tool in
                                    HStack(spacing: 5) {
                                        Text(tool.rows.first { $0.entry.live }?.shown ?? tool.name)
                                            .font(.footnote).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                                        ToolMark(tool: tool.harness, size: 13)
                                    }
                                }
                            }
                        }
                    }
                }
                .accessibilityIdentifier("accounts \(computer.id)")
            }
            // only when it cannot be reached, or cannot reach another of his, is it said, and why
            if !model.view.demo, let link = model.view.links.first(where: { $0.computer == computer.id }) {
                if link.down {
                    Text(link.line).font(.footnote).foregroundStyle(Color.red).accessibilityIdentifier("link \(computer.id)")
                }
                ForEach(link.toOthers.filter(\.down), id: \.to) { other in
                    Text("To \(other.to): \(other.line)").font(.footnote).foregroundStyle(Color.red)
                }
            }
            if !model.view.demo {
                Button("Forget this computer", role: .destructive, action: forget)
                    // red words, as on the phone: a Mac's form draws a button in the accent colour otherwise
                    .buttonStyle(.borderless).foregroundStyle(.red)
            }
        }
        .task(id: computer.id) { model.loadAccounts(station: computer.id, fresh: false) }
    }
}

/// A computer's icon and name, in one row: the icon opens the grid to pick another; what he types is what this
/// device calls it, everywhere; emptied, its own again.
private struct NameRow: View {
    @EnvironmentObject var model: RadioModel
    let computer: DeskComputer
    /// It is the computer new chats start on: marked so at the end of the row.
    let main: Bool
    let pick: (ComputerPicture) -> Void
    @State private var name = ""
    @State private var open = false

    var body: some View {
        HStack(spacing: 12) {
            Button { open = true } label: {
                RadioModel.glyph(computer.picture).image.font(.system(size: 17)).foregroundStyle(Palette.ink)
                    .frame(width: 34, height: 30)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 8))
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Icon")
            .accessibilityValue(RadioModel.pictures.first { $0.picture == computer.picture }?.name ?? "")
            .accessibilityIdentifier("picture \(computer.id)")
            .popover(isPresented: $open) {
                PictureGrid(chosen: computer.picture) { picture in
                    pick(picture)
                    open = false
                }
                .presentationCompactAdaptation(.popover)
            }
            TextField(computer.name, text: $name)
                // a Mac's form puts a field's label beside it: here the field is the whole row
                .labelsHidden()
                .font(.body.weight(.semibold))
                .submitLabel(.done)
                .onSubmit { model.desk.renameComputer(computer: computer.id, name: name); model.refresh() }
                .accessibilityIdentifier("name \(computer.id)")
            if main {
                Text("Default").font(.caption.weight(.semibold)).foregroundStyle(Palette.signal)
                    .padding(.horizontal, 7).padding(.vertical, 1)
                    .overlay(Capsule().strokeBorder(Palette.signal, lineWidth: 1))
            }
        }
        .onAppear { name = computer.name }
        .onChange(of: computer.name) { _, now in name = now }
    }
}
