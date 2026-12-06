import SwiftUI

struct SetupView: View {
    @EnvironmentObject var model: RadioModel
    @ObservedObject private var push = Push.shared
    @Environment(\.dismiss) private var dismiss
    // development only: `-airband.devAccounts 1` (or 2) opens the accounts page, for a screenshot
    @State private var showAccounts = (Dev.number("devAccounts") > 0)
    // development only: `-airband.devPage Voice` opens Settings on that page (`Connection` too, or `Settings` for the list itself)
    @State private var devPage = Dev.text("devPage")
    @State private var scanning = false
    /// The core has been told this is open, and not yet that it closed.
    @State private var opened = false
    /// The computer he tapped the ✕ of, while he confirms.
    @State private var forgetting: DeskComputer?

    /// The job whose page was asked for at launch, in development only.
    private var devJob: ChoiceJob? { model.jobs.first { $0.job.title == devPage }?.job }

    private func choicePage(_ job: ChoiceJob) -> some View {
        ChoicePage(title: job.title, headline: job.headline) { ChoicePicker(job: job, mode: .settings) }.environmentObject(model)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    // one row for each job the core lists, opening the same picker the first run showed; what writes
                    // the summaries sits last, right above how it is told to write them
                    ForEach(model.jobs.filter { $0.job != .reads } + model.jobs.filter { $0.job == .reads }, id: \.job) { job in
                        NavigationLink {
                            choicePage(job.job)
                        } label: {
                            row(job.job.title, job.chosen)
                        }
                    }
                    NavigationLink("Summary instructions") { SummaryBriefPage().environmentObject(model) }
                }
                Section {
                    NavigationLink {
                        ChoicePage(title: "Coding agents", headline: Headline.tools) {
                            VStack(alignment: .leading, spacing: 14) {
                                Text("Check the ones you use.").font(.system(size: 15)).foregroundStyle(Palette.soft)
                                ToolsPicker(single: false)
                            }
                        }
                        .environmentObject(model)
                    } label: {
                        row("Coding agents", model.usedTools.map(\.name).joined(separator: ", "))
                    }
                    // the accounts those agents run under, on each computer
                    if model.paired && (!model.view.demo || Dev.number("devAccounts") > 0) {
                        NavigationLink("Accounts") { AccountsView().environmentObject(model) }
                    }
                }
                Section {
                    Toggle("Show whole messages", isOn: $model.showWhole)
                } footer: {
                    Text("Messages read aloud stay short.")
                }
                // his computers, each with an ✕ to forget it, and the way to pair another under them
                Section {
                    if model.view.severalComputers {
                        Picker("Default computer", selection: Binding(get: { model.view.mainComputer ?? "" }, set: { model.setMainComputer($0) })) {
                            if model.view.mainComputer == nil { Text("Not chosen").tag("") }
                            ForEach(model.computers, id: \.self) { c in Label(c.name, glyph: RadioModel.glyph(c.picture)).tag(c.id) }
                        }
                    }
                    ForEach(model.computers, id: \.id) { c in
                        HStack(spacing: 12) {
                            PicturePicker(computer: c) { model.setPicture($0, of: c.id) }
                                .accessibilityIdentifier("picture \(c.id)")
                            if !model.view.demo {
                                Button { forgetting = c } label: {
                                    Image(systemName: "xmark").font(.system(size: 12, weight: .bold)).foregroundStyle(.secondary)
                                        .frame(width: 28, height: 28).background(Color(.tertiarySystemFill), in: Circle())
                                }
                                .buttonStyle(.borderless).accessibilityLabel("Forget \(c.name)")
                            }
                        }
                    }
                    // every way to pair another device, on one page; and the phones and apps paired already
                    NavigationLink {
                        AddDevicePage(invites: invites, scan: { scanning = true }, close: { dismiss() }).environmentObject(model)
                    } label: { Label(Words.join.add, systemImage: "plus") }
                    if model.paired && (!model.view.demo || Dev.text("devJoin") != nil) {
                        NavigationLink { ClientsPage().environmentObject(model) } label: { Label(Words.join.clients, systemImage: "iphone") }
                    }
                    if model.view.demo {
                        Button("Leave the demo", role: .destructive) { model.leaveDemo() }
                    }
                    if let notice = model.notice { NoticeText(notice: notice, font: .body) }
                } header: {
                    Text("Computers")
                } footer: {
                    if model.view.severalComputers { Text(RadioModel.mainComputerNote) }
                }
                .confirmationDialog(forgetting.map { "Forget \($0.name)?" } ?? "", isPresented: Binding(get: { forgetting != nil }, set: { if !$0 { forgetting = nil } }), titleVisibility: .visible, presenting: forgetting) { c in
                    Button("Forget", role: .destructive) { model.forget(c.id) }
                } message: { _ in
                    Text("Its agents leave this \(DeviceKind.here.word). Pair it again any time.")
                }
                if model.paired && !model.view.demo {
                    Section {
                        NavigationLink("Connection") { ConnectionPage().environmentObject(model) }
                        if push.denied {
                            Button("Turn on notifications") { SystemSettings.open(.notifications) }
                        }
                    }
                }
                if !model.computers.isEmpty && !model.view.demo {
                    Section {
                        // off until he turns it on; on, his computers are introduced to each other
                        Toggle("Agents on your computers can message each other", isOn: Binding(get: { model.settings?.peers == true }, set: { model.desk.setPeers(on: $0); model.refresh() }))
                        // off until he turns it on; on, an agent there is started without a card (his chat still says so)
                        if model.settings?.peers == true {
                            Toggle("Agents can start agents", isOn: Binding(get: { model.settings?.peersStart == true }, set: { model.desk.setPeersStart(on: $0); model.refresh() }))
                            // off until he turns it on; on, a session can be moved from one computer to another
                            Toggle("Computers can take sessions from each other", isOn: Binding(get: { model.settings?.peersMove == true }, set: { model.desk.setPeersMove(on: $0); model.refresh() }))
                        }
                    } header: {
                        Text("Experimental")
                    }
                }
                if let ways = model.settings?.contact {
                    Section {
                        SupportRow(ways: ways)
                    } header: {
                        Text("Support")
                    }
                }
                Section {
                    Link("Privacy policy", destination: URL(string: "https://airband.dev/privacy")!)
                    Link("Terms", destination: URL(string: "https://airband.dev/terms")!)
                    NavigationLink("Acknowledgments") {
                        List(acknowledgments(), id: \.self) { Text($0) }.navigationTitle("Acknowledgments").navigationBarTitleDisplayMode(.inline)
                    }
                }
            }
            #if os(macOS)
            // in sections, as on the phone
            .formStyle(.grouped)
            #endif
            .fullScreenCover(isPresented: $scanning) { ScanSheet().environmentObject(model) }
            // development only: a page opened at launch for a screenshot
            .navigationDestination(isPresented: Binding(get: { devJob != nil }, set: { if !$0 { devPage = nil } })) {
                if let job = devJob { choicePage(job) }
            }
            // development only: `-airband.devPage Clients` opens Settings on the list of his clients
            .navigationDestination(isPresented: Binding(get: { devPage == "Clients" }, set: { if !$0 { devPage = nil } })) { ClientsPage().environmentObject(model) }
            // development only: `-airband.devPage AddDevice` opens Settings on the ways to add a device
            .navigationDestination(isPresented: Binding(get: { devPage == "AddDevice" }, set: { if !$0 { devPage = nil } })) {
                AddDevicePage(invites: invites, scan: { scanning = true }, close: { dismiss() }).environmentObject(model)
            }
            .navigationDestination(isPresented: Binding(get: { devPage == "Connection" }, set: { if !$0 { devPage = nil } })) { ConnectionPage().environmentObject(model) }
            .navigationDestination(isPresented: $showAccounts) { AccountsView().environmentObject(model) }
            .navigationTitle("Settings").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        }
        // while Settings is open the core says what its choices show. On the stack, not its list: a page pushed
        // over the list (Listening, Speaking) makes the list disappear, and the core would empty that page
        #if os(macOS)
        // a sheet over the window: as big as a Mac's settings, which it would otherwise squeeze to its content
        .frame(minWidth: 540, idealWidth: 600, minHeight: 620, idealHeight: 720)
        #endif
        .onAppear { if !opened { opened = true; model.settingsShown(true) } }
        .onDisappear { if !scanning { opened = false; model.settingsShown(false) } }
    }
}
extension SetupView {
    /// He can invite a new device: one of his computers is paired here. In the demo, only for development's
    /// pretend adding (`-airband.devJoin`).
    var invites: Bool { !model.computers.isEmpty && (!model.view.demo || Dev.text("devJoin") != nil) }

    /// One row of the settings list: what it is, and what is chosen for it now.
    func row(_ title: String, _ now: String) -> some View {
        HStack { Text(title); Spacer(); Text(now).foregroundStyle(.secondary).lineLimit(1) }
    }
}

/// Under Support in Settings: a text to the person who makes airband, and WhatsApp where the catalogue gives him a
/// number for it, side by side and as wide as each other. The WhatsApp link opens WhatsApp where it is installed,
/// its web page where not.
struct SupportRow: View {
    let ways: ContactWays

    var body: some View {
        HStack(spacing: 12) {
            ContactRow(note: ways.text, wide: true)
            if let whatsapp = ways.whatsapp, let url = URL(string: whatsapp.url) {
                Link(destination: url) { ContactLabel(text: whatsapp.label, wide: true) }
            }
        }
        // each its own button: a row of a Settings list otherwise takes a tap anywhere on it for every button in it
        .buttonStyle(.bordered)
    }
}

/// What a button to write to him says: across the whole of its half of the row when `wide`.
struct ContactLabel: View {
    let text: String
    let wide: Bool

    var body: some View {
        if wide {
            Text(text).lineLimit(1).minimumScaleFactor(0.8).frame(maxWidth: .infinity)
        } else {
            Text(text)
        }
    }
}

/// Settings, Add a device: every way to pair another device, one to a section, each with the line that says when it
/// is the one. A phone scans a code, takes a link, or invites a new device; a Mac, with no camera, shows a code for
/// his phone in place of the scan. `scan` opens the camera; `close` closes Settings, once a link pasted paired.
struct AddDevicePage: View {
    @EnvironmentObject var model: RadioModel
    /// A new device can be invited: one of his computers is paired here.
    let invites: Bool
    var scan: () -> Void = {}
    let close: () -> Void

    var body: some View {
        Form {
            #if os(iOS)
            // the camera takes the code `airband pair` shows, and the one another of his airband apps shows
            Section {
                Button(action: scan) { Label(Words.join.scan, systemImage: "qrcode.viewfinder") }
            } footer: {
                Words.howToPair()
            }
            #else
            // a Mac has no camera to scan with: it shows a code for his phone to scan
            Section {
                NavigationLink {
                    JoinShowPage(role: .joiner, title: Words.join.showCode, paste: true)
                } label: { Label(Words.join.showCode, systemImage: "qrcode") }
            } footer: {
                Text(Words.join.showCodeNote)
            }
            #endif
            // a link sent here: `airband pair`'s, or an invitation from another of his devices. An invitation
            // pasted opens the adding where the scanner would
            Section {
                Button {
                    guard model.pairPasted() == nil else { return }
                    #if os(iOS)
                    if model.join != nil { scan() } else { close() }
                    #else
                    if model.join == nil { close() }
                    #endif
                } label: { Label(Words.join.paste, systemImage: "doc.on.clipboard") }
                if let notice = model.notice { NoticeText(notice: notice, font: .body) }
            } footer: {
                #if os(iOS)
                Text(Words.join.pasteNote)
                #else
                Words.howToPair() + Text(" Keep the link private.")
                #endif
            }
            // an invitation for a new device to scan, or paste: this one adds it to his computers
            if invites {
                Section {
                    NavigationLink {
                        JoinShowPage(role: .inviter, title: Words.join.pairNew)
                    } label: { Label(Words.join.pairNew, systemImage: "person.badge.plus") }
                } footer: {
                    Text(Words.join.pairNewNote)
                }
            }
        }
        #if os(macOS)
        .formStyle(.grouped)
        #endif
        .navigationTitle(Words.join.add).navigationBarTitleDisplayMode(.inline)
    }
}
