import SwiftUI

/// The first run. First the coding agent he uses most; then a screen for each job the core lists (what writes
/// his summaries, what listens, what speaks), each saying what it is for and letting him choose what does it,
/// with a choice already made that needs nothing from him. The last screen puts airband on his computer and
/// pairs the two. Nothing is downloaded until he has been through them.
///
/// The same picker is each job's Settings page (`Choices.swift`), so what he sees here is what he changes later.
/// Which screen he is on, how many there are and what its buttons do are the core's (`DeskSettings.firstRun`).
struct OnboardingView: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    @State private var scanning = false
    /// The core has been told this is open, and not yet that it closed.
    @State private var opened = false
    /// What runs on this phone and is not on it yet, asked about once before it is downloaded.
    @State private var downloads: DownloadAsk?
    @State private var wrong: String?
    /// The keyboard is up.
    @State private var typing = false
    /// A Mac shows the code for his phone to scan, in place of the first run's screens (`haveComputer`). Opened by
    /// `-airband.devJoin joiner-showing` too, for a screenshot.
    @State private var joining = Dev.text("devJoin") == "joiner-showing"
    /// Which command was copied a moment ago.
    @State private var copiedCommand: String?
    #if os(macOS)
    /// A field on the page has the keys: Return is the field's, not Continue's.
    @State private var editing = false
    #endif

    /// Where he is, as the core says: nothing until it has opened the first run.
    private var run: FirstRun? { model.settings?.firstRun }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if joining {
                // already using airband on his phone: only the code for the phone to scan, then what is this
                // device's own to choose
                ScrollView {
                    JoinShow(role: .joiner) { joining = false; if model.paired { joined() } }.padding(.top, 24)
                    #if os(macOS)
                    // away from the Mac his phone can't scan it: the invitation his phone made, pasted, does the same
                    if model.join?.stage == .showing {
                        Button {
                            wrong = model.pairPasted()
                        } label: {
                            Label(Words.pasteLink, systemImage: "doc.on.clipboard").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink)
                                .frame(maxWidth: .infinity, minHeight: 44).background(Palette.raised, in: RoundedRectangle(cornerRadius: 12))
                        }
                        .buttonStyle(.plain).keyboardShortcut("v").padding(.top, 18)
                        if let wrong { Text(wrong).font(.footnote).foregroundStyle(.red).padding(.top, 6) }
                    }
                    #endif
                }
                .scrollIndicators(.hidden)
            } else if let run { screen(run) }
        }
        #if os(iOS)
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in typing = true }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in typing = false }
        #endif
        #if os(macOS)
        .onPreferenceChange(FieldFocused.self) { editing = $0 }
        #endif
        .padding(.horizontal, 24).padding(.bottom, 16)
        .frame(maxWidth: 560).frame(maxWidth: .infinity, maxHeight: .infinity)
        #if os(macOS)
        // a sheet over the window: as big as Settings', which it would otherwise squeeze to its content
        .frame(minWidth: 540, idealWidth: 600, minHeight: 640, idealHeight: 720)
        #endif
        .darkPage()
        .interactiveDismissDisabled()
        .fullScreenCover(isPresented: $scanning) { ScanSheet().environmentObject(model) }
        // development only: `-airband.devStep 2` opens on that step, for a screenshot
        // The scanner covering it is not the first run closing: it would start again from its first screen
        .onAppear { if !opened { opened = true; model.desk.firstRunOpen(at: UInt32(max(0, Dev.number("devStep")))); model.refresh() } }
        .onDisappear { if !scanning { opened = false; model.desk.firstRunClose(); model.refresh() } }
        // paired from the first screen, by a code another of his devices showed: on to what is this device's own
        // to choose, what listens and what speaks
        .onChange(of: scanning) { _, open in if !open && model.paired && !model.view.demo && run?.done != true { joined() } }
        // paired on the computer's screen, by the scan or by a link, or in the demo: fetch what he chose and finish
        .onChange(of: run?.done == true) { _, done in if done { finish() } }
        .confirmationDialog(downloads?.title ?? "", isPresented: Binding(get: { downloads != nil }, set: { if !$0 { downloads = nil } }), titleVisibility: .visible) {
            Button(downloads?.button ?? "") { fetch() }
            // not now: each card in Settings offers its download
            Button("Not now", role: .cancel) { close(nil) }
        }
    }

    @ViewBuilder private func screen(_ run: FirstRun) -> some View {
            HStack(spacing: 6) {
                ForEach(0..<Int(run.steps), id: \.self) { i in Capsule().fill(i <= Int(run.at) ? Palette.ink : Palette.raised).frame(height: 4) }
            }
            .padding(.top, 18).padding(.bottom, 20)
            ScrollViewReader { page in
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    switch run.page {
                    case .tools:
                        headline(Headline.tools)
                        Text("airband runs on your computer. Which agent do you use there?").font(.system(size: 16)).foregroundStyle(Palette.soft).fixedSize(horizontal: false, vertical: true)
                        ToolsPicker(single: true)
                    case .job(let job):
                        headline(job.headline)
                        label(job.label)
                        ChoicePicker(job: job, mode: .onboarding).id(run.at)
                    case .computer:
                        computer(run.computer)
                    }
                }
                .padding(.bottom, 16)
            }
            .scrollIndicators(.hidden)
            .environment(\.reveal) { id in withAnimation(.snappy(duration: 0.25)) { page.scrollTo(id, anchor: .top) } }
            }
            if let wrong { Text(wrong).font(.footnote).foregroundStyle(.red).padding(.bottom, 10) }
            if !typing {
            Button(action: next) {
                HStack(spacing: 10) {
                    #if os(iOS)
                    if run.go == .scan { Image(systemName: "qrcode.viewfinder").font(.system(size: 19, weight: .semibold)) }
                    Text(run.go == .scan ? "Scan the code" : "Continue").font(.system(size: 18, weight: .semibold))
                    #else
                    // a Mac has no camera: the one way in is the link, pasted
                    if run.go == .scan { Image(systemName: "doc.on.clipboard").font(.system(size: 19, weight: .semibold)) }
                    Text(run.go == .scan ? Words.pasteLink : "Continue").font(.system(size: 18, weight: .semibold))
                    #endif
                }
                .foregroundStyle(Palette.goWords(run.canGo)).frame(maxWidth: .infinity, minHeight: 56)
                .background(Palette.goFill(run.canGo), in: RoundedRectangle(cornerRadius: 18))
                .animation(.easeOut(duration: 0.15), value: run.canGo)
            }
            .buttonStyle(.plain).disabled(!run.canGo)
            #if os(macOS)
            // Return goes on, unless a field has it; on the last screen the link is pasted as anywhere: ⌘V
            .keyboardShortcut(run.go == .scan ? KeyboardShortcut("v") : editing ? nil : KeyboardShortcut.defaultAction)
            #endif
            // on the first screen, whichever that is: he has airband on another device already, which adds this one, and
            // only what is this device's own is chosen
            if run.at == 0 && !model.paired {
                Button {
                    #if os(iOS)
                    scanning = true
                    #else
                    joining = true
                    #endif
                } label: {
                    Text(Words.join.already).font(.system(size: 18, weight: .semibold)).foregroundStyle(Palette.ink)
                        .frame(maxWidth: .infinity, minHeight: 56).background(Palette.raised, in: RoundedRectangle(cornerRadius: 18))
                }
                .buttonStyle(.plain).padding(.top, 10)
            }
            HStack {
                if run.back {
                    Button("Back") { withAnimation(.snappy(duration: 0.2)) { model.desk.firstRunBack(); model.refresh() } }
                    #if os(macOS)
                    .keyboardShortcut("[")
                    #endif
                }
                Spacer()
                // on a Mac the big button pastes it already
                #if os(iOS)
                let paste = run.paste
                #else
                let paste = false
                #endif
                if paste {
                    Button(Words.pasteLink) {
                        wrong = model.pairPasted()
                    }
                }
            }
            .font(.system(size: 15, weight: .medium)).foregroundStyle(Palette.quiet).padding(.top, 12).frame(minHeight: 30)
            }
    }

    private func headline(_ text: String) -> some View {
        Text(text).font(.system(size: 30, weight: .bold)).tracking(-0.6).foregroundStyle(Palette.ink).fixedSize(horizontal: false, vertical: true)
    }
    private func label(_ text: String) -> some View {
        Text(text).font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.quiet).padding(.top, 2)
    }

    /// The last step: put airband on his computer, then scan the code it shows.
    private func computer(_ setup: ComputerSetup) -> some View {
        VStack(alignment: .leading, spacing: 18) {
            headline("Last, your computer.")
            Text(setup.open).font(.system(size: 16)).foregroundStyle(Palette.soft).fixedSize(horizontal: false, vertical: true)
            VStack(alignment: .leading, spacing: 14) {
                commandBlock(label: setup.commandLabel, command: setup.command)
                #if os(iOS)
                HStack(spacing: 10) {
                    Button { copyCommand(setup.command) } label: {
                        tile(copiedCommand == setup.command ? "Copied" : "Copy")
                    }
                    .buttonStyle(.plain)
                    ShareLink(item: setup.command) { tile("Send to your computer") }.buttonStyle(.plain)
                }
                #else
                // this may be that computer: copy the command for Terminal, or open airband.dev
                HStack(spacing: 10) {
                    Button { copyCommand(setup.command) } label: {
                        tile(copiedCommand == setup.command ? said.copied : said.copy)
                    }
                    .buttonStyle(.plain)
                    Link(destination: URL(string: "https://airband.dev")!) { tile("Open airband.dev") }.buttonStyle(.plain)
                }
                #endif
                Rectangle().fill(Palette.raised).frame(height: 1)
                HStack(alignment: .center, spacing: 10) {
                    commandBlock(label: setup.altCommandLabel, command: setup.altCommand)
                    Button { copyCommand(setup.altCommand) } label: {
                        Text(copiedCommand == setup.altCommand ? "Copied" : "Copy")
                            .font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.ink)
                            .padding(.horizontal, 12).frame(minHeight: 34)
                            .background(Palette.raised, in: RoundedRectangle(cornerRadius: 10))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(16).background(Palette.card, in: RoundedRectangle(cornerRadius: 16))
            .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Palette.raised, lineWidth: 1))
            Text(setup.then).font(.system(size: 15)).foregroundStyle(Palette.soft).fixedSize(horizontal: false, vertical: true)
            if let note = setup.toolNote {
                Text(note).font(.system(size: 14)).foregroundStyle(Palette.quiet).fixedSize(horizontal: false, vertical: true)
            }
            #if os(macOS)
            if let here = said.computerHere { Text(here).font(.system(size: 15)).foregroundStyle(Palette.soft) }
            // beside the link to paste: the code his phone scans, for one who has airband there already
            JoinShow(role: .joiner, compact: true)
                .padding(16).background(Palette.card, in: RoundedRectangle(cornerRadius: 16))
                .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Palette.raised, lineWidth: 1))
            #endif
            // for someone with no computer to pair yet
            Button(Words.tryDemo) { model.tryDemo() }
                .font(.system(size: 15, weight: .medium)).foregroundStyle(Palette.quiet).buttonStyle(.plain)
        }
    }

    private func commandBlock(label: String, command: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.quiet)
            Text(command).font(.system(size: 14, weight: .medium, design: .monospaced)).foregroundStyle(Palette.signal)
                .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func copyCommand(_ command: String) {
        UIPasteboard.general.string = command
        copiedCommand = command
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
            if copiedCommand == command { copiedCommand = nil }
        }
    }
    #if os(macOS)
    /// The core's words for this kind of device.
    private var said: SettingsWords { settingsWords(kind: .here) }
    #endif
    private func tile(_ text: String) -> some View {
        Text(text).font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink).frame(maxWidth: .infinity, minHeight: 44).background(Palette.raised, in: RoundedRectangle(cornerRadius: 12))
    }

    private func next() {
        wrong = nil
        switch model.desk.firstRunGo() {
        case .moved: withAnimation(.snappy(duration: 0.2)) { model.refresh() }
        case .finish: finish()
        case .scan:
            #if os(iOS)
            scanning = true
            #else
            // nothing to paste yet: the sheet that says how to get the link
            if UIPasteboard.general.hasStrings { wrong = model.pairPasted() } else { scanning = true }
            #endif
        case .nothing: break
        }
    }

    /// Added by another of his devices: the first run goes on with this device's own choices, the last finishing it.
    private func joined() {
        model.desk.firstRunJoined()
        model.refresh()
    }

    /// Ask once to download what he chose that runs on this phone, with its size, then close.
    private func finish() {
        model.refresh()
        if let ask = model.settings?.downloads { downloads = ask } else { fetch() }
    }

    /// Close, and fetch the models he chose that run on this phone, one after another, and get them ready, while
    /// he uses the app: getting the listening model ready takes up to 15 minutes the first time, and the
    /// microphone shows how far it has got. What goes wrong is told where he is then.
    private func fetch() {
        let model = self.model
        model.finishChoices { problem in if let problem { model.notice = .error(problem) } }
        close(nil)
    }

    /// A download that failed or was put off does not keep him out: what he chose stays chosen and its card
    /// says how it stands. What went wrong is told where he lands, since this closes.
    private func close(_ problem: String?) {
        UserDefaults.standard.set(true, forKey: "airband.onboarded")
        if let problem { model.notice = .error(problem) }
        dismiss()
    }
}
