import SwiftUI

/// One of his computers in Settings, a section of its own: headed by its icon and name, then each coding tool
/// connected there as the account it uses now, its accounts, its icon to change, and the way to forget it. How
/// it is reached is said only when it cannot be.
struct ComputerSection: View {
    @EnvironmentObject var model: RadioModel
    let computer: DeskComputer
    /// It is the computer new chats start on, and he has several.
    let main: Bool
    let forget: () -> Void

    /// Its coding tools that have an account in use, as the accounts page has them.
    private var tools: [ToolAccounts] {
        (accountsByComputer(accounts: model.accountStations.filter { $0.station == computer.id }).first?.tools ?? [])
            .filter { tool in tool.rows.contains { $0.entry.live } }
    }
    private var count: Int { (accountsByComputer(accounts: model.accountStations.filter { $0.station == computer.id }).first?.tools ?? []).reduce(0) { $0 + $1.rows.count } }

    var body: some View {
        Section {
            if !tools.isEmpty {
                LazyVGrid(columns: [GridItem(.flexible(), spacing: 8), GridItem(.flexible(), spacing: 8)], spacing: 8) {
                    ForEach(tools, id: \.harness) { tool in
                        let live = tool.rows.first { $0.entry.live }
                        HStack(spacing: 8) {
                            ToolMark(tool: tool.harness, size: 18)
                            VStack(alignment: .leading, spacing: 1) {
                                Text(tool.name).font(.subheadline).foregroundStyle(Palette.ink).lineLimit(1)
                                Text(live?.shown ?? "").font(.caption).foregroundStyle(Palette.soft).lineLimit(1).truncationMode(.middle)
                            }
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 10).padding(.vertical, 8)
                        .background(Palette.raised, in: RoundedRectangle(cornerRadius: 12))
                    }
                }
                .padding(.vertical, 4)
            }
            if !model.view.demo {
                NavigationLink {
                    ComputerAccountsPage(station: computer.id, title: computer.name).environmentObject(model)
                } label: {
                    HStack {
                        Text("Accounts")
                        Spacer()
                        if count > 0 { Text("\(count)").foregroundStyle(.secondary) }
                    }
                }
                .accessibilityIdentifier("accounts \(computer.id)")
            }
            NameRow(computer: computer)
            IconRow(computer: computer) { model.setPicture($0, of: computer.id) }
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
            }
        } header: {
            HStack(spacing: 8) {
                RadioModel.glyph(computer.picture).image.font(.system(size: 17))
                Text(computer.name).font(.title3.weight(.bold)).foregroundStyle(Palette.ink).textCase(nil)
                if main {
                    Text("Default").font(.caption.weight(.semibold)).foregroundStyle(Palette.signal).textCase(nil)
                        .padding(.horizontal, 7).padding(.vertical, 1)
                        .overlay(Capsule().strokeBorder(Palette.signal, lineWidth: 1))
                }
            }
            .padding(.bottom, 2)
        }
        .task(id: computer.id) { model.loadAccounts(station: computer.id, fresh: false) }
    }
}

/// A computer's name, as a row: what he types is what this device calls it, everywhere; emptied, its own again.
private struct NameRow: View {
    @EnvironmentObject var model: RadioModel
    let computer: DeskComputer
    @State private var name = ""

    var body: some View {
        HStack {
            Text("Name")
            TextField(computer.name, text: $name)
                .multilineTextAlignment(.trailing).foregroundStyle(.secondary)
                .submitLabel(.done)
                .onSubmit { model.desk.renameComputer(computer: computer.id, name: name); model.refresh() }
                .accessibilityIdentifier("name \(computer.id)")
        }
        .onAppear { name = computer.name }
        .onChange(of: computer.name) { _, now in name = now }
    }
}

/// A computer's icon, as a row: tap to pick another from the grid.
private struct IconRow: View {
    let computer: DeskComputer
    let pick: (ComputerPicture) -> Void
    @State private var open = false

    var body: some View {
        Button { open = true } label: {
            HStack {
                Text("Icon").foregroundStyle(.primary)
                Spacer()
                RadioModel.glyph(computer.picture).image.font(.system(size: 17)).foregroundStyle(.secondary)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("picture \(computer.id)")
        .popover(isPresented: $open) {
            PictureGrid(chosen: computer.picture) { picture in
                pick(picture)
                open = false
            }
            .presentationCompactAdaptation(.popover)
        }
    }
}
