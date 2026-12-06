import SwiftUI

struct SetupView: View {
    @EnvironmentObject var model: RadioModel
    @ObservedObject private var push = Push.shared
    @Environment(\.dismiss) private var dismiss
    // development only: `-airband.devAccounts 1` opens the accounts page, for a screenshot
    @State private var showAccounts = Dev.flag("devAccounts")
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
                }
                Section {
                    Toggle("Show whole messages", isOn: $model.showWhole)
                } footer: {
                    Text("Messages read aloud stay short.")
                }
                #if os(macOS)
                Section {
                    OpenAtLogin()
                }
                #endif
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
                // his computers, each with an ✕ to forget it, and the way to pair another under them
                Section {
                    if model.view.severalComputers {
                        Picker("Default computer", selection: Binding(get: { model.view.mainComputer ?? "" }, set: { model.setMainComputer($0) })) {
                            if model.view.mainComputer == nil { Text("Not chosen").tag("") }
                            ForEach(model.computers, id: \.self) { c in Label(c.name, systemImage: RadioModel.symbol(c.picture)).tag(c.id) }
                        }
                    }
                    ForEach(model.computers, id: \.id) { c in
                        HStack(spacing: 12) {
                            Picker(selection: Binding(get: { c.picture }, set: { model.setPicture($0, of: c.id) })) {
                                ForEach(RadioModel.computerPictures, id: \.self) { picture in Image(systemName: RadioModel.symbol(picture)).tag(picture) }
                            } label: {
                                Text(c.name)
                            }
                            if !model.view.demo {
                                Button { forgetting = c } label: {
                                    Image(systemName: "xmark").font(.system(size: 12, weight: .bold)).foregroundStyle(.secondary)
                                        .frame(width: 28, height: 28).background(Color(.tertiarySystemFill), in: Circle())
                                }
                                .buttonStyle(.borderless).accessibilityLabel("Forget \(c.name)").tip("Forget \(c.name)")
                            }
                        }
                    }
                    #if os(iOS)
                    // the camera takes the code `airband pair` shows, and the one another of his airband apps shows
                    Button { scanning = true } label: { Label(Words.join.add, systemImage: "qrcode.viewfinder").font(.body.weight(.semibold)) }
                    // the other way in, for a link sent to the phone: smaller, under the scan. An invitation
                    // pasted opens the adding where the scanner would
                    Button(Words.pasteLink) {
                        if model.pairPasted() == nil { if model.join != nil { scanning = true } else { dismiss() } }
                    }
                    .font(.footnote).foregroundStyle(.secondary)
                    #else
                    // a Mac has no camera to scan with: it shows a code for his phone to scan, or takes a link
                    NavigationLink {
                        JoinShowPage(role: .joiner, title: Words.join.showCode, paste: true)
                    } label: { Label(Words.join.showCode, systemImage: "qrcode").font(.body.weight(.semibold)) }
                    Button {
                        if model.pairPasted() == nil && model.join == nil { dismiss() }
                    } label: { Label(Words.pasteLink, systemImage: "doc.on.clipboard").font(.body.weight(.semibold)) }
                    #endif
                    // an invitation for a new device to scan, or paste: this one adds it to his computers
                    if invites {
                        NavigationLink {
                            JoinShowPage(role: .inviter, title: Words.join.pairNew)
                        } label: { Label(Words.join.pairNew, systemImage: "person.badge.plus").font(.body.weight(.semibold)) }
                    }
                    if model.view.demo {
                        Button("Leave the demo", role: .destructive) { model.leaveDemo() }
                    }
                    if let problem = model.problem { Text(problem).foregroundStyle(.red) }
                } header: {
                    Text("Computers")
                } footer: {
                    VStack(alignment: .leading, spacing: 6) {
                        if model.view.severalComputers { Text(RadioModel.mainComputerNote) }
                        Words.howToPair() + Text(" Keep the link private.")
                    }
                }
                .confirmationDialog(forgetting.map { "Forget \($0.name)?" } ?? "", isPresented: Binding(get: { forgetting != nil }, set: { if !$0 { forgetting = nil } }), titleVisibility: .visible, presenting: forgetting) { c in
                    Button("Forget", role: .destructive) { model.forget(c.id) }
                } message: { _ in
                    Text("Its agents leave this \(DeviceKind.here.word). Pair it again any time.")
                }
                // in the demo only for development's pretend clients (`-airband.devJoin`)
                if model.paired && (!model.view.demo || Dev.text("devJoin") != nil) {
                    Section {
                        if !model.view.demo {
                            NavigationLink("Connection") { ConnectionPage().environmentObject(model) }
                            NavigationLink("Accounts") { AccountsView().environmentObject(model) }
                        }
                        NavigationLink(Words.join.clients) { ClientsPage().environmentObject(model) }
                        if push.denied {
                            Button("Turn on notifications") { SystemSettings.open(.notifications) }
                        }
                    }
                }
                Section {
                    ContactRow(note: model.settings?.contact, plain: true)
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
