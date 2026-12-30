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
    @State private var copiedLogs = false

    /// The job whose page was asked for at launch, in development only.
    private var devJob: ChoiceJob? { model.jobs.first { $0.job.title == devPage }?.job }

    private func choicePage(_ job: ChoiceJob) -> some View {
        ChoicePage(title: job.title, headline: job.headline) { ChoicePicker(job: job, mode: .settings) }.environmentObject(model)
    }

    var body: some View {
        NavigationStack {
            Form {
                // airband's own settings, first and with no heading: how it listens, speaks and sums up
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
                    Toggle(isOn: $model.showWhole) {
                        Text("Show whole messages")
                        Text("Read aloud they stay short")
                    }
                }
                // what every coding agent airband starts gets, on all his computers
                Section {
                    if model.view.severalComputers {
                        Picker("Default computer", selection: Binding(get: { model.view.mainComputer ?? "" }, set: { model.setMainComputer($0) })) {
                            if model.view.mainComputer == nil { Text("Not chosen").tag("") }
                            ForEach(model.computers, id: \.self) { c in Label(c.name, glyph: RadioModel.glyph(c.picture)).tag(c.id) }
                        }
                    }
                    NavigationLink { NewAgentsSettings().environmentObject(model) } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("New chats")
                            Text("Each tool's model, effort and mode").font(.footnote).foregroundStyle(.secondary)
                        }
                    }
                        .accessibilityIdentifier("settings-new-agents")
                } header: {
                    Text("Coding agents")
                }
                // each computer, a section of its own: its coding tools as the accounts they use there, its accounts,
                // its icon, and the way to forget it
                ForEach(model.computers, id: \.id) { c in
                    ComputerSection(computer: c, main: model.view.severalComputers && model.view.mainComputer == c.id) { forgetting = c }
                }
                Section {
                    NavigationLink {
                        AddComputerPage(scan: { scanning = true }, close: { dismiss() }).environmentObject(model)
                    } label: { Label(Words.join.addComputer, systemImage: "plus") }
                    if model.view.demo {
                        Button("Leave the demo", role: .destructive) { model.leaveDemo() }
                    }
                    if let notice = model.notice { NoticeText(notice: notice, font: .body) }
                }
                .confirmationDialog(forgetting.map { "Forget \($0.name)?" } ?? "", isPresented: Binding(get: { forgetting != nil }, set: { if !$0 { forgetting = nil } }), titleVisibility: .visible, presenting: forgetting) { c in
                    Button("Forget", role: .destructive) { model.forget(c.id) }
                } message: { _ in
                    Text("Its agents leave this \(DeviceKind.here.word). Pair it again any time.")
                }
                // his airband apps (this one, his phones, the Mac and PC apps), and the ways to add another
                Section {
                    if model.paired && (!model.view.demo || Dev.text("devJoin") != nil) {
                        // every one, right here: nothing to open to see them
                        ClientsPage(inline: true).environmentObject(model)
                    }
                    NavigationLink {
                        AddDevicePage(invites: invites, scan: { scanning = true }, close: { dismiss() }).environmentObject(model)
                    } label: { Label(Words.join.add, systemImage: "plus") }
                } header: {
                    Text(Words.join.devices)
                }
                if model.paired && !model.view.demo {
                    Section {
                        NavigationLink("Connection") { ConnectionPage().environmentObject(model) }
                        Button(copiedLogs ? "Copied logs" : "Copy logs") {
                            UIPasteboard.general.string = model.diagnostics()
                            model.putPasteAside()
                            copiedLogs = true
                        }
                        if push.denied {
                            Button("Turn on notifications") { SystemSettings.open(.notifications) }
                        }
                    }
                }
                if !model.computers.isEmpty && !model.view.demo {
                    Section {
                        // off until he turns it on; on, a computer that restarts starts chats again by itself
                        ResumeSwitch(computers: model.computers.map(\.id))
                        // off until he turns it on; on, his computers are introduced to each other
                        Toggle("Agents on your computers can message each other", isOn: Binding(get: { model.settings?.peers == true }, set: { model.desk.setPeers(on: $0); model.refresh() }))
                        // agents start agents without a card now (0.9.37): there is no switch for it
                        if model.settings?.peers == true {
                            // off until he turns it on; on, a session can be moved from one computer to another
                            Toggle("Computers can take sessions from each other", isOn: Binding(get: { model.settings?.peersMove == true }, set: { model.desk.setPeersMove(on: $0); model.refresh() }))
                        }
                        // off until he turns it on; on, each computer allows every request with Allow by itself
                        Toggle(isOn: Binding(get: { model.settings?.approveAll == true }, set: { model.desk.setApproveAll(on: $0); model.refresh() })) { SwitchLabel(title: "Approve everything", says: "Answers Allow to every request, secret files included.") }
                            .accessibilityIdentifier("approve-everything")
                        // off until he turns it on; on, each computer answers every question as his YOLO button does
                        Toggle(isOn: Binding(get: { model.settings?.yourCallAll == true }, set: { model.desk.setYourCallAll(on: $0); model.refresh() })) { SwitchLabel(title: "YOLO every question", says: "Every question is answered \u{201C}Do whatever you think is best.\u{201D}") }
                            .accessibilityIdentifier("yolo-every-question")
                        // off until he turns it on; on, each computer switches accounts and resumes when a usage limit is hit
                        Toggle(isOn: Binding(get: { model.settings?.autoSwitchAccounts == true }, set: { model.desk.setAutoSwitchAccounts(on: $0); model.refresh() })) { SwitchLabel(title: "Auto-switch accounts", says: "Switch accounts and resume when a usage limit is hit. Make sure you\u{2019}re logged into more than one account on each computer.") }
                            .accessibilityIdentifier("auto-switch-accounts")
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
            .fullScreenCover(isPresented: $scanning) { ScanSheet(onPaired: { dismiss() }).environmentObject(model) }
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
            // development only: `-airband.devPage AddComputer` opens Settings on the ways to add a computer
            .navigationDestination(isPresented: Binding(get: { devPage == "AddComputer" }, set: { if !$0 { devPage = nil } })) {
                AddComputerPage(scan: { scanning = true }, close: { dismiss() }).environmentObject(model)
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
        // the new device come to an invitation he left to send, while he is in Settings
        .joinSheet(free: !scanning)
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

/// Settings, Add a computer: a computer `airband pair` was run on. A phone scans the code it shows, or takes the link
/// it prints; a Mac, with no camera, takes the link. `scan` opens the camera; `close` closes Settings once paired.
struct AddComputerPage: View {
    @EnvironmentObject var model: RadioModel
    var scan: () -> Void = {}
    let close: () -> Void

    var body: some View {
        Form {
            Section {
                #if os(iOS)
                Button(action: scan) { Label(Words.join.scan, systemImage: "qrcode.viewfinder") }
                #endif
                PasteRow(label: Words.join.paste, scan: scan, close: close)
            } footer: {
                #if os(iOS)
                Words.howToPair()
                #else
                Words.howToPair() + Text(" Keep the link private.")
                #endif
            }
        }
        #if os(macOS)
        .formStyle(.grouped)
        #endif
        .navigationTitle(Words.join.addComputer).navigationBarTitleDisplayMode(.inline)
    }
}

/// Settings, Add a device: another of his airband apps. From here: an invitation for the new one. On the new one: a
/// phone scans the code the other shows, a Mac shows a code for his phone, and either takes an invitation pasted.
struct AddDevicePage: View {
    @EnvironmentObject var model: RadioModel
    /// A new device can be invited: one of his computers is paired here.
    let invites: Bool
    var scan: () -> Void = {}
    let close: () -> Void
    /// The invitation's page, and (on a Mac) the code for his phone, while open.
    @State private var inviting = false
    @State private var showing = false

    var body: some View {
        Form {
            if invites {
                Section {
                    // pushed by state, not by a link inside a pushed page: that link did not always open
                    Button { inviting = true } label: { Label(Words.join.pairNew, systemImage: "person.badge.plus") }
                }
            }
            Section {
                #if os(iOS)
                // the code a new device shows: this phone adds it to every computer it has
                Button(action: scan) { Label(Words.join.scan, systemImage: "qrcode.viewfinder") }
                #else
                Button { showing = true } label: { Label(Words.join.showCode, systemImage: "qrcode") }
                #endif
                PasteRow(label: Words.join.pasteInvite, scan: scan, close: close)
            }
        }
        #if os(macOS)
        .formStyle(.grouped)
        #endif
        .navigationDestination(isPresented: $inviting) { JoinShowPage(role: .inviter, title: Words.join.pairNew) }
        .navigationDestination(isPresented: $showing) { JoinShowPage(role: .joiner, title: Words.join.showCode, paste: true) }
        .navigationTitle(Words.join.add).navigationBarTitleDisplayMode(.inline)
    }
}

/// Pair from what is copied: a pairing link, or an invitation, which opens the adding where the scanner would. What
/// went wrong shows under it.
private struct PasteRow: View {
    @EnvironmentObject var model: RadioModel
    let label: String
    let scan: () -> Void
    let close: () -> Void

    var body: some View {
        Button {
            guard model.pairPasted() == nil else { return }
            #if os(iOS)
            if model.joinUp != nil { scan() } else { close() }
            #else
            if model.joinUp == nil { close() }
            #endif
        } label: { Label(label, systemImage: "doc.on.clipboard") }
        if let notice = model.notice { NoticeText(notice: notice, font: .body) }
    }
}

/// A switch's name with one line under it that says what it does.
private struct SwitchLabel: View {
    let title: String
    let says: String
    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
            Text(says).font(.footnote).foregroundStyle(.secondary)
        }
    }
}

/// "Restart chats by themselves" (after a computer restarts: terminal chats come back, and schedules and other
/// agents may start the chats airband runs), one switch for all his computers: on when every computer that
/// says has it on, and set on all of them at once. Not shown when none of them is new enough to say.
private struct ResumeSwitch: View {
    @EnvironmentObject var model: RadioModel
    let computers: [String]
    /// What each computer that answered says, by its id.
    @State private var said: [String: Bool] = [:]

    var body: some View {
        Group {
            if !said.isEmpty {
                Toggle(isOn: Binding(get: { said.values.allSatisfy { $0 } }, set: { set($0) })) { SwitchLabel(title: "Restart chats by themselves", says: "After a computer restarts, schedules and other agents can start chats again without you.") }
                    .tint(Palette.signal).accessibilityIdentifier("resume")
            }
        }
        .task(id: computers) {
            for computer in computers {
                model.ask("", { try self.model.desk.terminalChatsComeBack(station: computer, on: nil) }) { now, _ in
                    guard let now else { return }
                    said[computer] = now
                    // what he chose here is for every computer: one that was away when he chose, or was added
                    // since, is set to it when it answers
                    if let want = UserDefaults.standard.object(forKey: Self.chosen) as? Bool, want != now { set(want, on: [computer]) }
                }
            }
        }
    }

    /// What he last chose with this switch, kept on the phone.
    private static let chosen = "restart-chats-chosen"

    private func set(_ want: Bool, on some: [String]? = nil) {
        if some == nil { UserDefaults.standard.set(want, forKey: Self.chosen) }
        for computer in some ?? Array(said.keys) {
            said[computer] = want
            model.ask("It was not changed.", { try self.model.desk.terminalChatsComeBack(station: computer, on: want) }) { now, wrong in
                said[computer] = now ?? !want
                if let wrong { model.notice = .warning(wrong) }
            }
        }
    }
}
