import SwiftUI

/// Where a picker is shown: the same one is the body of a first-run screen and of a Settings page.
enum ChoiceMode {
    /// First run: a choice is noted, and anything it has to fetch is fetched at the end.
    case onboarding
    /// Settings: a change is confirmed, then made at once.
    case settings
}

/// One thing he can choose, as a card: a mark, what it is, one line about it, and when it is the one chosen
/// (or being set up) whatever else it needs underneath.
struct ChoiceCard<Extra: View>: View {
    let title: String
    let subtitle: String
    let chosen: Bool
    var open = false
    /// A small picture after the tick, by its name among the app's images: a coding tool's mark.
    var mark: String?
    /// A small word after its name: "Backup" on the one that hears him while the listening model gets ready.
    var tag: String?
    var licenseUrl: String?
    let tap: () -> Void
    @ViewBuilder var extra: () -> Extra

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 16) {
                Button(action: tap) {
                    HStack(spacing: 12) {
                        Image(systemName: chosen ? "checkmark.circle.fill" : "circle").font(.system(size: 22))
                            .foregroundStyle(chosen ? Palette.ink : Palette.dim)
                        if let mark, UIImage(named: mark) != nil {
                            Image(mark).resizable().scaledToFit().frame(width: 24, height: 24).foregroundStyle(Palette.ink)
                        }
                        VStack(alignment: .leading, spacing: 2) {
                            HStack(spacing: 6) {
                                Text(title).font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.ink)
                                if let tag {
                                    Text(tag).font(.system(size: 11, weight: .bold, design: .rounded)).foregroundStyle(Palette.ink)
                                        .padding(.horizontal, 6).frame(minHeight: 18).background(Palette.raised, in: Capsule())
                                }
                            }
                            if !subtitle.isEmpty { Text(subtitle).font(.system(size: 14)).foregroundStyle(Palette.soft) }
                        }
                        Spacer(minLength: 0)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain).accessibilityAddTraits(chosen ? .isSelected : [])
                // for the UI tests (apps/apple/UITests), which check a page's choices are still there once it is shown
                .accessibilityIdentifier("choice")
                if let licenseUrl, let url = URL(string: licenseUrl) {
                    Link(destination: url) {
                        HStack(spacing: 3) {
                            Text("License")
                            Image(systemName: "arrow.up.right")
                        }
                        .font(.footnote).foregroundStyle(Palette.soft)
                        .frame(minHeight: 44).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).fixedSize(horizontal: true, vertical: false)
                    .accessibilityLabel("License for \(title)")
                    .accessibilityHint("Opens in your browser")
                    .accessibilityIdentifier("model-license")
                }
            }
            if chosen || open { extra() }
        }
        .padding(.horizontal, 14).padding(.vertical, 13)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(chosen ? Palette.ink : Palette.raised, lineWidth: 2))
    }
}

extension ChoiceCard where Extra == EmptyView {
    /// A card with its name alone: a coding tool.
    init(title: String, chosen: Bool, mark: String? = nil, tap: @escaping () -> Void) {
        self.init(title: title, subtitle: "", chosen: chosen, open: false, mark: mark, tap: tap) { EmptyView() }
    }
}

/// What a service needs before it can be used: its key unless one is already kept, and anything else it is
/// told. "Use it" has the core test the key with its service first (a request that costs nothing); a key that does not pass is not kept.
struct ServiceEntry: View {
    @EnvironmentObject var model: RadioModel
    let choice: Choice
    /// A new key if he typed one, and the settings he changed. Calls back with what is wrong, or nil.
    let use: (String?, [String: String], @escaping (String?) -> Void) -> Void
    @State private var key = ""
    @State private var told: [String: String] = [:]
    @State private var more = false
    @State private var checking = false
    @State private var wrong: String?
    /// He asked to put in another key in place of the one kept. The kept one is never shown.
    @State private var replacing = false
    @FocusState private var typing: Bool
    @Environment(\.reveal) private var reveal

    private var kept: Bool { choice.hasKey && !replacing }
    private var ready: Bool { !checking && !(choice.key && !kept && key.isBlank) }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !choice.voices.isEmpty {
                VoiceGrid(choices: choice.voices, chosen: told[voiceSetting()] ?? choice.voice) { told[voiceSetting()] = $0.name }
            }
            if choice.key {
                if kept {
                    HStack {
                        Text("Uses the key you already gave").font(.system(size: 14)).foregroundStyle(Palette.soft)
                        Spacer()
                        Button("Change key") { replacing = true; typing = true }.font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
                    }
                } else {
                    SecureField(choice.keyName, text: $key).textContentType(.password).font(.system(size: 16)).focused($typing)
                        .padding(.horizontal, 12).frame(minHeight: 44).background(Palette.field, in: RoundedRectangle(cornerRadius: 10))
                }
            }
            let asks = choice.asks.filter { choice.voices.isEmpty || $0.field != voiceSetting() }
            if !asks.isEmpty {
                if more {
                    ForEach(asks, id: \.field) { ask in
                        TextField(ask.usual.isEmpty ? ask.question : "\(ask.question): \(ask.usual)", text: Binding(get: { told[ask.field] ?? "" }, set: { told[ask.field] = $0 })).focused($typing)
                            .textInputAutocapitalization(.never).autocorrectionDisabled().font(.system(size: 15))
                            .padding(.horizontal, 12).frame(minHeight: 40).background(Palette.field, in: RoundedRectangle(cornerRadius: 10))
                    }
                } else {
                    Button("More settings") { more = true }.font(.system(size: 14, weight: .medium)).foregroundStyle(Palette.quiet).buttonStyle(.plain)
                }
            }
            Button(action: tryIt) {
                HStack(spacing: 8) { Text("Use it"); if checking { ProgressView().controlSize(.small) } }
                    .font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.goWords(ready))
                    .frame(maxWidth: .infinity, minHeight: 44).background(Palette.goFill(ready), in: RoundedRectangle(cornerRadius: 12))
            }
            .buttonStyle(.plain).disabled(!ready)
            if let wrong { Text(wrong).font(.system(size: 13)).foregroundStyle(.red) }
        }
        // once the keyboard has taken its room, as the system says
        #if os(iOS)
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardDidShowNotification)) { _ in
            if typing { reveal(choice.id) }
        }
        #endif
        #if os(macOS)
        // no keyboard rises on a Mac to bring it up: the card opening does. Return in its fields is "Use it"
        .onAppear { DispatchQueue.main.async { reveal(choice.id) } }
        .onSubmit { if ready { tryIt() } }
        .preference(key: FieldFocused.self, value: typing)
        #endif
        // what came of trying the key is under the button: bring it into view once it is laid out
        .onChange(of: wrong) { _, now in
            if now != nil { DispatchQueue.main.async { reveal(choice.id) } }
        }
        #if DEBUG
        // development only: with `-airband.devOpen <service>`, the key in AIRBAND_DEV_KEY and the settings in
        // AIRBAND_DEV_SETTINGS ("region=<a region>") are filled in and "Use it" is pressed, to see the key tried
        .onAppear {
            guard Dev.text("devOpen") == choice.id, let dev = ProcessInfo.processInfo.environment["AIRBAND_DEV_KEY"] else { return }
            key = dev
            for pair in (ProcessInfo.processInfo.environment["AIRBAND_DEV_SETTINGS"] ?? "").split(separator: ",") {
                let parts = pair.split(separator: "=", maxSplits: 1).map(String.init)
                if parts.count == 2 { told[parts[0]] = parts[1]; more = true }
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { tryIt() }
        }
        #endif
    }

    /// Have the key tried and, if it passes, kept and the service used.
    private func tryIt() {
        (checking, wrong) = (true, nil)
        let fresh = key.trimmed
        use(fresh.orNone, told.filter { !$0.value.isBlank }) { problem in
            (checking, wrong) = (false, problem)
            if problem == nil { key = ""; replacing = false }
        }
    }
}

/// A field among the choices has the keys: the first run's Return is then the field's.
struct FieldFocused: PreferenceKey {
    static let defaultValue = false
    static func reduce(value: inout Bool, nextValue: () -> Bool) { value = value || nextValue() }
}

/// Bring the card with this id to the top of the scrolling area it is in. Whatever scrolls the choosers
/// (the first run, a Settings page) supplies it.
private struct RevealKey: EnvironmentKey {
    static let defaultValue: (String) -> Void = { _ in }
}
extension EnvironmentValues {
    var reveal: (String) -> Void {
        get { self[RevealKey.self] }
        set { self[RevealKey.self] = newValue }
    }
}

/// Opens the services that are not among the few shown first.
struct MoreServices: View {
    @Binding var shown: Bool
    var body: some View {
        if !shown {
            Button("More services") { withAnimation(.snappy(duration: 0.2)) { shown = true } }
                .font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
                .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading).padding(.horizontal, 2)
        }
    }
}

/// Fetching a model that runs on the phone, shown inside its card.
private struct Fetching: View {
    @EnvironmentObject var model: RadioModel
    let label: String
    let progress: Double?
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let progress { ProgressView(value: progress).tint(Palette.ink) } else { ProgressView().controlSize(.small) }
            HStack {
                Text(label).font(.system(size: 13)).foregroundStyle(Palette.soft)
                Spacer()
                // a download the system put off can sit for good: he can stop it, and what came is kept
                if progress != nil { Button("Stop") { model.desk.stopModelFetch() }.font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain) }
            }
        }
    }
}

/// The words a job is introduced and asked about with, on the first run and in Settings alike. What can be
/// chosen for it, and how each choice stands, is the core's to say.
extension ChoiceJob {
    /// Its page in Settings.
    var title: String {
        switch self {
        case .reads: return "Summaries & routing"
        case .ears: return "Listening"
        case .voice: return "Voice"
        }
    }
    var headline: String {
        switch self {
        case .reads: return "Summaries and Auto routing."
        case .ears: return "Talk to your agents."
        case .voice: return "Your agents talk back."
        }
    }
    /// What the list is a list of.
    var label: String {
        switch self {
        case .reads: return "Model for summaries and Auto"
        case .ears: return "Model that writes down what you say"
        case .voice: return "Model that speaks"
        }
    }
    /// What Settings asks before it changes to `name`: "Download it (65 MB) and listen with it?"
    func asks(_ name: String, download megabytes: UInt32?) -> String {
        let fetch = megabytes.map { "Download \(name) (\($0) MB) and " }
        switch self {
        case .reads: return "Have \(name) summarize messages and pick recipients on Auto?"
        case .ears: return fetch.map { $0 + "listen with it?" } ?? "Listen with \(name) on this \(DeviceKind.here.word)?"
        case .voice: return fetch.map { $0 + "speak with it?" } ?? "Speak with \(name) on this \(DeviceKind.here.word)?"
        }
    }
}

/// Everything he can choose for one job, as cards: the one chosen is marked, and tapping another chooses it.
/// The same view is the body of that job's first-run screen and of its Settings page. It draws what the core
/// lists (`RadioModel.choices`), which the core says again whenever any of it changes, fetching included; what
/// it decides is only how a card opens.
struct ChoicePicker: View {
    @EnvironmentObject var model: RadioModel
    let job: ChoiceJob
    let mode: ChoiceMode
    @State private var open: String?
    @State private var asking: Choice?
    @State private var more = false
    @State private var wrong: String?

    private var all: [Choice] { model.choices(job) }
    /// The computers that said no to what writes his summaries, each with why.
    private var refused: [DeskReachLine] { model.view.intents.first { $0.kind == .reads }?.computers ?? [] }

    private enum Row: Identifiable {
        case single(Choice)
        case paired(title: String, account: Choice, apiKey: Choice)

        var id: String {
            switch self {
            case .single(let c): return c.id
            case .paired(_, let account, _): return account.id
            }
        }
    }

    private static func baseTitle(_ title: String) -> String {
        let suffix = ", with an api key"
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.lowercased().hasSuffix(suffix) {
            return String(trimmed.dropLast(suffix.count)).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return trimmed
    }

    private static func accountLabel(_ line: String) -> String {
        let stripped = line
            .replacingOccurrences(of: "Uses your ", with: "", options: .caseInsensitive)
            .replacingOccurrences(of: " login", with: " account", options: .caseInsensitive)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return stripped.isEmpty ? "Logged-in account" : stripped
    }

    /// For Summaries & routing, merge a model's logged-in account option and its API-key option into one card.
    private var rows: [Row] {
        guard job == .reads else {
            return all.filter { more || !$0.more || $0.chosen }.map(Row.single)
        }
        var consumed: Set<String> = []
        var out: [Row] = []
        for c in all {
            guard !consumed.contains(c.id) else { continue }
            let base = Self.baseTitle(c.title)
            let key = base.lowercased()
            let mate = all.first { $0.id != c.id && !consumed.contains($0.id) && $0.key != c.key && Self.baseTitle($0.title).lowercased() == key }
            if let mate {
                consumed.insert(c.id)
                consumed.insert(mate.id)
                let (account, apiKey) = c.key ? (mate, c) : (c, mate)
                if more || !account.more || !apiKey.more || account.chosen || apiKey.chosen {
                    out.append(.paired(title: base, account: account, apiKey: apiKey))
                }
            } else if more || !c.more || c.chosen {
                consumed.insert(c.id)
                out.append(.single(c))
            }
        }
        return out
    }

    var body: some View {
        VStack(spacing: 10) {
            ForEach(rows) { entry in
                switch entry {
                case .single(let c):
                    ChoiceCard(title: c.title, subtitle: c.line, chosen: c.chosen, open: open == c.id || c.isWorking, tag: c.backup ? "Backup" : nil, licenseUrl: c.licenseUrl) {
                        tapped(c)
                    } extra: {
                        extra(c)
                    }
                    // Settings: which one hears him while the listening model gets ready, picked from the same list
                    .modifier(BackupMenu(choice: c, shown: mode == .settings) { id in
                        wrong = nil
                        model.chooseBackup(job, id) { wrong = $0 }
                    })
                    .id(c.id)
                case .paired(let title, let account, let apiKey):
                    let active = apiKey.chosen ? apiKey : account
                    let isChosen = account.chosen || apiKey.chosen
                    let isOpen = open == account.id || open == apiKey.id || account.isWorking || apiKey.isWorking
                    let subtitle = apiKey.chosen
                        ? (apiKey.hasKey ? "API key" : "API key · needs key")
                        : (account.chosen ? Self.accountLabel(account.line) : "\(Self.accountLabel(account.line)) or API key")
                    ChoiceCard(title: title, subtitle: subtitle, chosen: isChosen, open: isOpen, licenseUrl: account.licenseUrl ?? apiKey.licenseUrl) {
                        if !isChosen {
                            open = isOpen ? nil : account.id
                        }
                    } extra: {
                        pairedExtra(account: account, apiKey: apiKey, active: active)
                    }
                    .id(account.id)
                }
            }
            MoreServices(shown: $more)
            ContactRow(note: model.jobs.first { $0.job == job }?.contact)
            if let wrong { Text(wrong).font(.system(size: 13)).foregroundStyle(.red).frame(maxWidth: .infinity, alignment: .leading) }
        }
        .onAppear {
            #if DEBUG
            // development only: `-airband.devOpen <service>` opens that service's card, as a tap on it would
            if let dev = Dev.text("devOpen") {
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.0) { if all.contains(where: { $0.id == dev }) { (open, more) = (dev, true) } }
            }
            #endif
        }
        .confirmationDialog(asking.map { job.asks($0.title, download: $0.megabytesToFetch) } ?? "", isPresented: $asking.isSet(), titleVisibility: .visible) {
            Button(asking?.megabytesToFetch == nil ? "Switch" : "Download") { if let c = asking { choose(c) } }
            Button("Cancel", role: .cancel) {}
        }
    }

    /// One that needs something typed opens for it. Otherwise the first run takes it at once (a model is only
    /// noted, and fetched at the end), and Settings asks first.
    private func tapped(_ c: Choice) {
        // one this phone cannot run says why on its card, and is not chosen
        if case .cannotRun = c.state { return }
        // the one chosen is got ready by the button on its card
        if c.chosen && !(c.key && !c.hasKey) { return }
        if c.place == .service && (c.key || !c.asks.isEmpty) {
            open = open == c.id ? nil : c.id
        } else if mode == .onboarding {
            choose(c)
        } else {
            asking = c
        }
    }

    private func choose(_ c: Choice, key: String? = nil, settings: [String: String] = [:], done: @escaping (String?) -> Void = { _ in }) {
        wrong = nil
        model.choose(job, c.id, key: key, settings: settings, later: mode == .onboarding) { problem in
            if problem == nil { open = nil } else if open != c.id { wrong = problem }
            done(problem)
        }
    }

    /// What a card shows under its name when it is the one chosen, or is being set up.
    /// Settings, a listener that can hear him while the one he chose gets ready: the way to make it the backup,
    /// under "Use it", or to stop.
    @ViewBuilder private func backupButton(_ c: Choice) -> some View {
        if mode == .settings && (c.backup || c.canBackUp) {
            Button {
                wrong = nil
                model.chooseBackup(job, c.backup ? nil : c.id) { wrong = $0 }
                open = nil
            } label: {
                Text(c.backup ? "Stop using as backup" : "Use as backup")
                    .font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ink)
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(Palette.dim, lineWidth: 1))
            }
            .buttonStyle(.plain)
        }
    }

    @ViewBuilder private func pairedOption(title: String, subtitle: String, selected: Bool, tap: @escaping () -> Void) -> some View {
        Button(action: tap) {
            HStack(spacing: 10) {
                Image(systemName: selected ? "checkmark.circle.fill" : "circle")
                    .font(.system(size: 18))
                    .foregroundStyle(selected ? Palette.ink : Palette.dim)
                VStack(alignment: .leading, spacing: 1) {
                    Text(title).font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink)
                    Text(subtitle).font(.system(size: 13)).foregroundStyle(Palette.soft)
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 12).padding(.vertical, 10)
            .background(selected ? Palette.raised : Palette.field, in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(selected ? Palette.ink.opacity(0.6) : Color.clear, lineWidth: 1))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    @ViewBuilder private func pairedExtra(account: Choice, apiKey: Choice, active: Choice) -> some View {
        let keySelected = open == apiKey.id || (apiKey.chosen && open != account.id)
        let accountSelected = !keySelected && account.chosen
        VStack(alignment: .leading, spacing: 8) {
            pairedOption(
                title: Self.accountLabel(account.line),
                subtitle: "Uses your account’s usage limits.",
                selected: accountSelected
            ) {
                if account.chosen { open = nil } else { tapped(account) }
            }
            pairedOption(
                title: "API key",
                subtitle: "Can be faster. Use API credits if you have them.",
                selected: keySelected
            ) {
                open = apiKey.id
            }
            if let sends = (keySelected ? apiKey : account).sends {
                Text(sends).font(.system(size: 13)).foregroundStyle(Palette.soft).fixedSize(horizontal: false, vertical: true)
            }
            if open == apiKey.id || (apiKey.chosen && !apiKey.hasKey) {
                ServiceEntry(choice: apiKey) { key, settings, done in choose(apiKey, key: key, settings: settings, done: done) }
                    .id(apiKey.id)
            } else if apiKey.chosen && apiKey.hasKey {
                HStack {
                    Text("Uses saved key").font(.system(size: 13)).foregroundStyle(Palette.soft)
                    Spacer()
                    Button("Change key") { open = apiKey.id }.font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
                }
            }
            if active.chosen {
                if case .failed(let why) = active.state { Text(why).font(.system(size: 13)).foregroundStyle(.red) }
                if case .notReady(let why) = active.state { Text(why).font(.system(size: 13)).foregroundStyle(.red) }
                if let action = active.action {
                    Button(action) { choose(active) }.font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
                }
                ForEach(refused, id: \.computer) { line in
                    if case .refused(let reason) = line.state { Text("\(line.name): \(reason)").font(.system(size: 13)).foregroundStyle(.red) }
                }
            }
        }
    }

    @ViewBuilder private func extra(_ c: Choice) -> some View {
        // what leaves for whom: there before "Use it" or Continue agrees to it
        if let sends = c.sends, open == c.id || c.chosen { Text(sends).font(.system(size: 13)).foregroundStyle(Palette.soft).fixedSize(horizontal: false, vertical: true) }
        if open == c.id {
            // what he is typing stays on screen while it is tried
            ServiceEntry(choice: c) { key, settings, done in choose(c, key: key, settings: settings, done: done) }
            backupButton(c)
        } else if c.backup {
            backupButton(c)
        } else if case .working(let label, let fraction) = c.state {
            Fetching(label: label, progress: fraction)
        } else if c.chosen {
            if case .failed(let why) = c.state { Text(why).font(.system(size: 13)).foregroundStyle(.red) }
            if case .notReady(let why) = c.state { Text(why).font(.system(size: 13)).foregroundStyle(.red) }
            // what gets it ready, in the core's words: a download, an update, another try
            if let action = c.action {
                Button(action) { choose(c) }.font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
            }
            if job == .reads {
                if c.key && !c.hasKey {
                    Button("Enter API key") { open = c.id }.buttonStyle(.plain)
                }
                ForEach(refused, id: \.computer) { line in
                    if case .refused(let reason) = line.state { Text("\(line.name): \(reason)").font(.system(size: 13)).foregroundStyle(.red) }
                }
            }
            if !c.voices.isEmpty {
                VoiceGrid(choices: c.voices, chosen: c.voice) { voice in model.chooseVoice(voice.name) { wrong = $0 } }
            }
            if job == .voice && c.place == .service || c.key && c.hasKey {
                HStack {
                    if job == .voice && c.place == .service {
                        Button("Hear it") { model.sampleVoice { wrong = $0 } }.font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
                    }
                    Spacer()
                    if c.key && c.hasKey { Button("Change key") { open = c.id }.font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain) }
                }
            }
        }
    }
}

/// On a listening card in Settings, the way to make it his backup, or stop: the core says which it can be.
private struct BackupMenu: ViewModifier {
    let choice: Choice
    let shown: Bool
    let pick: (String?) -> Void

    func body(content: Content) -> some View {
        if shown && choice.backup {
            content.contextMenu { Button("Stop using as backup") { pick(nil) } }
        } else if shown && choice.canBackUp {
            content.contextMenu { Button("Use as backup") { pick(choice.id) } }
        } else {
            content
        }
    }
}

extension Choice {
    var isWorking: Bool { if case .working = state { return true } else { return false } }
    /// How much choosing it would fetch, when it would fetch anything.
    var megabytesToFetch: UInt32? {
        switch state {
        case .needsDownload(let megabytes), .stale(let megabytes): return megabytes
        default: return nil
        }
    }
}

/// A few voices to choose from: a tile each, with a clip to hear first where there is one. The clips are
/// fetched from where each is published, so they play before anything is downloaded or any key is given.
struct VoiceGrid: View {
    @EnvironmentObject var model: RadioModel
    let choices: [VoiceChoice]
    /// The `name` of the one chosen, or the row's usual one until he picks; the core says which.
    let chosen: String
    let pick: (VoiceChoice) -> Void

    var body: some View {
        LazyVGrid(columns: [GridItem(.flexible(), spacing: 8), GridItem(.flexible(), spacing: 8)], spacing: 8) {
            ForEach(choices, id: \.name) { choice in
                let on = chosen == choice.name
                HStack(spacing: 9) {
                    if !choice.preview.isEmpty {
                        Button { model.preview(choice) } label: {
                            Image(systemName: model.previewing == choice.name ? "stop.circle.fill" : "play.circle.fill").font(.system(size: 28))
                                .foregroundStyle(on ? Palette.ground : Palette.ink)
                        }
                        .buttonStyle(.plain).accessibilityLabel(model.previewing == choice.name ? "Stop \(choice.label)" : "Hear \(choice.label)").tip(model.previewing == choice.name ? "Stop \(choice.label)" : "Hear \(choice.label)")
                    }
                    Button { pick(choice) } label: {
                        VStack(alignment: .leading, spacing: 0) {
                            Text(choice.label).font(.system(size: 15, weight: .semibold))
                            if !choice.about.isEmpty { Text(choice.about).font(.system(size: 12)).lineLimit(1).minimumScaleFactor(0.8) }
                        }
                        .foregroundStyle(on ? Palette.ground : Palette.ink).frame(maxWidth: .infinity, minHeight: 30, alignment: .leading).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).accessibilityAddTraits(on ? .isSelected : [])
                }
                .padding(.horizontal, 10).padding(.vertical, 9)
                .background(on ? Palette.ink : Palette.raised, in: RoundedRectangle(cornerRadius: 12))
            }
        }
    }
}

/// One Settings page: the same headline and picker as its onboarding screen.
struct ChoicePage<Picker: View>: View {
    let title: String
    let headline: String
    @ViewBuilder var picker: () -> Picker

    var body: some View {
        ScrollViewReader { page in
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Text(headline).font(.system(size: 26, weight: .bold)).tracking(-0.5).foregroundStyle(Palette.ink).fixedSize(horizontal: false, vertical: true)
                    picker()
                }
                .padding(.horizontal, 20).padding(.vertical, 16).frame(maxWidth: 560).frame(maxWidth: .infinity)
            }
            .environment(\.reveal) { id in withAnimation(.snappy(duration: 0.25)) { page.scrollTo(id, anchor: .top) } }
        }
        .navigationTitle(title).navigationBarTitleDisplayMode(.inline)
        .darkPage()
    }
}

/// The coding tools he uses: one is chosen on first run (`single`), and more are added in Settings. When several
/// can write his summaries with their sign-in and none is chosen for it, he is asked which.
struct ToolsPicker: View {
    @EnvironmentObject var model: RadioModel
    /// First run: choosing one replaces the choice. Settings: each is added or taken away, and one always stays.
    let single: Bool

    var body: some View {
        VStack(spacing: 10) {
            ForEach(model.settings?.codingTools ?? [], id: \.id) { tool in
                let on = model.tools.contains(tool.id)
                ChoiceCard(title: tool.name, chosen: on, mark: Marks.tool(tool.id)) {
                    if single {
                        model.tools = [tool.id]
                    } else if on {
                        // the core keeps the last one: he always uses some coding tool
                        model.tools.removeAll { $0 == tool.id }
                    } else {
                        model.tools.append(tool.id)
                    }
                }
            }
            ContactRow(note: model.settings?.toolsContact)
        }
        .confirmationDialog("Which sign-in writes your summaries?", isPresented: Binding(get: { !single && model.summaryTool?.ask == true }, set: { _ in }), titleVisibility: .visible) {
            ForEach((model.settings?.codingTools ?? []).filter { model.summaryTool?.can.contains($0.id) == true }, id: \.id) { tool in
                Button(tool.name) { model.setSummaryTool(tool.id) }
            }
        }
    }
}

/// The words the coding tools are introduced with, on the first run and in Settings alike.
enum Headline {
    static let tools = "All your coding agents on one channel."
}
