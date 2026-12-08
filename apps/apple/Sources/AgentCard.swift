import PhotosUI
import SwiftUI

/// An agent defined in memory, as a card: who it is, what it does, how it's doing (docs/design/ux.md, Agent
/// cards). Like an ID badge, not a game: its picture or initials, its name and what it is for, when and where it
/// runs, what it may decide, asks first and never does, its team, its last and next run, and what he can do.

/// Its picture, else its initials, square with round corners. The picture is fetched once per version and kept.
struct AgentAvatar: View {
    @EnvironmentObject var model: RadioModel
    let name: String
    let version: String?
    var size: CGFloat = 40
    @State private var image: UIImage?

    var body: some View {
        Group {
            if let image {
                Image(uiImage: image).resizable().scaledToFill()
            } else {
                Text(Self.initials(name)).font(.system(size: size * 0.4, weight: .semibold)).foregroundStyle(Palette.ink)
                    .frame(maxWidth: .infinity, maxHeight: .infinity).background(Palette.raised)
            }
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: size * 0.24))
        .accessibilityHidden(true)
        .task(id: "\(name)|\(version ?? "")") { image = await AvatarCache.shared.image(name: name, version: version, desk: model.desk) }
    }

    static func initials(_ name: String) -> String {
        let words = name.split(whereSeparator: { $0 == " " || $0 == "-" || $0 == "_" }).prefix(2)
        return words.compactMap(\.first).map { String($0).uppercased() }.joined()
    }
}

/// The agents' pictures, by name and version: fetched from his computers once, then from here.
actor AvatarCache {
    static let shared = AvatarCache()
    private var kept: [String: UIImage] = [:]

    func image(name: String, version: String?, desk: Desk?) async -> UIImage? {
        guard let version, let desk else { return nil }
        let key = name + "|" + version
        if let had = kept[key] { return had }
        let got = await Task.detached { try? desk.definedAvatar(name: name) }.value
        guard let got, let image = UIImage(data: got.jpeg) else { return nil }
        kept[key] = image
        return image
    }

    func forget(name: String) {
        kept = kept.filter { !$0.key.hasPrefix(name + "|") }
    }
}

/// The compact card: a row in the Agents tree, a worker under its lead.
struct AgentCardRow: View {
    let agent: DefinedAgent

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            if agent.depth > 0 {
                HStack(spacing: 0) {
                    Color.clear.frame(width: CGFloat(agent.depth - 1) * 18)
                    Image(systemName: "arrow.turn.down.right").font(.system(size: 12, weight: .medium)).foregroundStyle(Palette.dim)
                }
                .padding(.top, 12)
                .accessibilityHidden(true)
            }
            AgentAvatar(name: agent.name, version: agent.avatar, size: 36)
            VStack(alignment: .leading, spacing: 2) {
                Text([agent.name, agent.purpose.map { Self.short($0) }].compactMap { $0 }.joined(separator: " · "))
                    .font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ink).lineLimit(1)
                Text(agent.compactLine).font(.system(size: 13)).foregroundStyle(agent.state == .running ? Palette.soft : agent.state.colour).lineLimit(1)
                if let computer = agent.computer {
                    Text("on \(computer)").font(.system(size: 13)).foregroundStyle(Palette.dim).lineLimit(1)
                }
            }
        }
        .accessibilityElement(children: .combine)
    }

    /// What it is for, cut to a few words for the row.
    static func short(_ purpose: String) -> String {
        let first = purpose.split(separator: ".").first.map(String.init) ?? purpose
        return first.count > 40 ? String(first.prefix(38)) + "…" : first
    }
}

/// The full card: tapped in the tree.
struct AgentCard: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    let agent: DefinedAgent
    /// The agents that report to it straight, by name.
    let workers: [String]
    let reload: () async -> Void
    @State private var wrong: String?
    @State private var working = false
    @State private var picking: PhotosPickerItem?
    @State private var shownVersion: String?

    var body: some View {
        List {
            Section {
                HStack(alignment: .top, spacing: 14) {
                    PhotosPicker(selection: $picking, matching: .images) {
                        AgentAvatar(name: agent.name, version: shownVersion ?? agent.avatar, size: 64)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Change \(agent.name)'s picture")
                    .accessibilityIdentifier("agent-card-picture")
                    VStack(alignment: .leading, spacing: 4) {
                        Text(agent.name).font(.system(size: 22, weight: .semibold))
                        if let purpose = agent.purpose, !purpose.isEmpty {
                            Text(purpose).font(.system(size: 15)).foregroundStyle(Palette.soft)
                        }
                    }
                }
                .padding(.vertical, 4)
                // running as it was while a change to its file waits on his Allow: it says so, in the ask colour
                if agent.state == .running, agent.card != nil, let why = agent.why, !why.isEmpty {
                    Label(why, systemImage: "hand.raised").foregroundStyle(DefinedState.asking.colour)
                }
                if agent.state != .running {
                    Label(agent.stateLine, systemImage: agent.state == .asking ? "hand.raised" : agent.state == .paused ? "pause.circle" : "exclamationmark.triangle")
                        .foregroundStyle(agent.state.colour)
                }
            }
            Section {
                if !agent.when.isEmpty { LabeledContent("Runs", value: agent.whenLine) }
                if let computer = agent.computer ?? agent.computers.first { LabeledContent("Where", value: computer) }
                if let last = agent.lastRun { LabeledContent("Last run", value: last.line) }
                if let said = agent.lastRun?.said { Text(said).font(.system(size: 14)).foregroundStyle(Palette.soft) }
                if let next = agent.nextRun { LabeledContent("Next run", value: Date(timeIntervalSince1970: TimeInterval(next) / 1000).formatted(.relative(presentation: .named))) }
            }
            if !agent.may.isEmpty || !agent.asks.isEmpty || !agent.never.isEmpty {
                Section {
                    rules("May decide", agent.may.map { ($0, false) })
                    rules("Asks you", agent.asks.map { ($0, false) })
                    rules("Never", agent.never.map { ($0.says, $0.kept) })
                }
            }
            if agent.reportsTo != nil || !workers.isEmpty {
                Section("Team") {
                    if let lead = agent.reportsTo { LabeledContent("Reports to", value: lead) }
                    if !workers.isEmpty {
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 6) {
                                ForEach(workers, id: \.self) { w in
                                    Text(w).font(.system(size: 13, weight: .medium)).padding(.horizontal, 10).padding(.vertical, 5)
                                        .background(Palette.raised, in: Capsule())
                                }
                            }
                        }
                    }
                }
            }
            Section {
                if let card = agent.card {
                    Button("Allow") { change("It was not sent.") { try $0.tap(messageId: card, tapped: .allow) } }.disabled(working)
                    Button("Deny", role: .destructive) { change("It was not sent.") { try $0.tap(messageId: card, tapped: .deny) } }.disabled(working)
                }
                if agent.state == .running || agent.state == .paused {
                    let pausing = agent.state == .running
                    Button(pausing ? "Pause" : "Run again") { change("It did not change.") { try $0.pauseDefined(name: agent.name, paused: pausing) } }.disabled(working)
                }
                if let chat = agent.agent {
                    Button("Open its chat") {
                        model.look(agent: chat)
                        model.showAgentsPage = false
                    }
                }
            }
            if let wrong {
                Section { Text(wrong).foregroundStyle(Color.red) }
            }
            Section {
                NavigationLink("Its file") { DefinedFileView(name: agent.name) }
                if let tool = [agent.harness, agent.model].compactMap({ $0 }).joined(separator: " · ").nilIfEmpty {
                    LabeledContent("Tool", value: tool)
                }
            }
        }
        .navigationTitle(agent.name)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .onChange(of: picking) { _, item in if let item { setPicture(item) } }
    }

    @ViewBuilder private func rules(_ title: String, _ lines: [(String, Bool)]) -> some View {
        if !lines.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.soft)
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(line.0).font(.system(size: 15))
                        if line.1 {
                            Image(systemName: "lock.fill").font(.system(size: 11)).foregroundStyle(Palette.soft)
                                .accessibilityLabel("airband enforces this")
                        }
                    }
                }
            }
            .padding(.vertical, 2)
        }
    }

    /// One change to the agent: the page read again once it is made, or what went wrong shown here.
    private func change(_ fallback: String, _ call: @escaping (Desk) throws -> Void) {
        guard let desk = model.desk else { return }
        working = true
        wrong = nil
        model.ask(fallback, { try call(desk) }) { _, failed in
            working = false
            if let failed {
                wrong = failed
            } else {
                Task {
                    await reload()
                    dismiss()
                }
            }
        }
    }

    /// The picture he picked, cut square from its middle and made 256 pixels, as a JPEG small enough to send.
    private func setPicture(_ item: PhotosPickerItem) {
        guard let desk = model.desk else { return }
        working = true
        wrong = nil
        let name = agent.name
        Task {
            defer { working = false; picking = nil }
            guard let data = try? await item.loadTransferable(type: Data.self), let picked = UIImage(data: data), let jpeg = Self.square(picked) else {
                wrong = "That picture could not be read."
                return
            }
            model.ask("The picture was not saved.", { try desk.setDefinedAvatar(name: name, jpeg: jpeg) }) { _, failed in
                if let failed {
                    wrong = failed
                } else {
                    Task {
                        await AvatarCache.shared.forget(name: name)
                        await reload()
                    }
                }
            }
        }
    }

    static func square(_ image: UIImage) -> Data? {
        let side: CGFloat = 256
        let size = image.size
        let scale = side / min(size.width, size.height)
        let drawn = CGSize(width: size.width * scale, height: size.height * scale)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let made = UIGraphicsImageRenderer(size: CGSize(width: side, height: side), format: format).image { _ in
            image.draw(in: CGRect(x: (side - drawn.width) / 2, y: (side - drawn.height) / 2, width: drawn.width, height: drawn.height))
        }
        for quality in [0.85, 0.7, 0.5, 0.35] {
            if let jpeg = made.jpegData(compressionQuality: quality), jpeg.count <= 256 * 1024 { return jpeg }
        }
        return nil
    }
}

/// An agent's file, whole, and its notes: one tap below the card.
struct DefinedFileView: View {
    @EnvironmentObject var model: RadioModel
    let name: String
    @State private var file: DefinedFile?
    @State private var failed = false

    var body: some View {
        List {
            if let file {
                Section { Text(file.file).font(.system(size: 13, design: .monospaced)).textSelection(.enabled) }
                if !file.notes.isEmpty {
                    Section("Notes") {
                        ForEach(file.notes, id: \.path) { note in
                            VStack(alignment: .leading, spacing: 2) {
                                Text(note.path).font(.system(size: 14))
                                Text(Date(timeIntervalSince1970: TimeInterval(note.at)).formatted(date: .abbreviated, time: .shortened) + " · " + ByteCountFormatter.string(fromByteCount: Int64(note.size), countStyle: .file))
                                    .font(.system(size: 12)).foregroundStyle(Palette.soft)
                            }
                        }
                    }
                }
            } else if failed {
                Text("Its file could not be read from your computers.").foregroundStyle(Palette.soft)
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
        .navigationTitle("Its file")
        .task {
            guard let desk = model.desk else { failed = true; return }
            let name = name
            file = try? await Task.detached { try desk.definedFile(name: name) }.value
            failed = file == nil
        }
    }
}

extension DefinedAgent {
    /// When it runs, in words: "every 2 hours, and when asked".
    var whenLine: String {
        let parts = when.map(\.words)
        guard let first = parts.first else { return "" }
        return parts.count == 1 ? first : parts.dropLast().joined(separator: ", ") + " and " + parts.last!
    }
    var stateLine: String {
        switch state {
        case .broken: why.map { "Can't run: \($0)" } ?? "Can't run: its file does not read"
        case .refused: "You refused this version"
        default: state.words
        }
    }
    /// The compact card's second line: when it runs, and its last run.
    var compactLine: String {
        if state != .running { return stateLine }
        // a change to its file waits on him: the compact card says so first
        if card != nil { return "A change waits for you · runs as before" }
        return [whenLine.nilIfEmpty, lastRun.map { "last run " + $0.ago }].compactMap { $0 }.joined(separator: " · ")
    }
}

extension DefinedWhen {
    var words: String {
        switch self {
        case .every(let m) where m % 60 == 0: m == 60 ? "every hour" : "every \(m / 60) hours"
        case .every(let m): m == 1 ? "every minute" : "every \(m) minutes"
        case .cron: "on a set schedule"
        case .once(let at): "once, " + Date(timeIntervalSince1970: TimeInterval(at) / 1000).formatted(date: .abbreviated, time: .shortened)
        case .asked: "when asked"
        case .on: "when something it watches happens"
        }
    }
}

extension DefinedRun {
    var ago: String { Date(timeIntervalSince1970: TimeInterval(at) / 1000).formatted(.relative(presentation: .named)) }
    /// "20 minutes ago, failed".
    var line: String {
        switch state {
        case .done: ago
        case .quiet: ago + ", nothing to do"
        case .failed: ago + ", failed"
        case .skipped: ago + ", skipped"
        case .running, .waiting: "running now"
        }
    }
}

extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}


/// The card at the top of an agent's chat ([`DeskAgentCard`], the same on every host): its picture, name and
/// what it is for; its tool, where it is and its team; when it runs and how its last run went; its state when not
/// simply on. What it may decide, asks first and never does, and its team, one tap further.
struct AgentChatCard: View {
    let card: DeskAgentCard
    @State private var more = false
    private let words = agentCardWords()

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 12) {
                if let name = card.definedAs, let version = card.avatar {
                    AgentAvatar(name: name, version: version, size: 44)
                } else {
                    Text(card.badge).font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.ink)
                        .frame(width: 44, height: 44).background(Palette.raised, in: RoundedRectangle(cornerRadius: 10))
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(card.name).font(.system(size: 18, weight: .semibold)).foregroundStyle(Palette.ink)
                    if let purpose = card.purpose, !purpose.isEmpty {
                        Text(purpose).font(.system(size: 14)).foregroundStyle(Palette.soft)
                    }
                    Text([card.tool.nilIfEmpty, card.computer.map { "on \($0)" }, card.team].compactMap { $0 }.joined(separator: " \u{b7} "))
                        .font(.system(size: 13)).foregroundStyle(Palette.quiet).lineLimit(2)
                }
                Spacer(minLength: 0)
                if hasMore {
                    Button { withAnimation(.snappy(duration: 0.2)) { more.toggle() } } label: {
                        Image(systemName: more ? "chevron.up" : "chevron.down").font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(Palette.soft).frame(width: 32, height: 32)
                    }
                    .buttonStyle(.plain).accessibilityLabel(more ? "Less about it" : "More about it").accessibilityIdentifier("agent-chat-card-more")
                }
            }
            if let state = card.stateLine {
                Label(state, systemImage: "exclamationmark.circle").font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.ask)
            }
            if card.runs != nil || card.lastRunLine != nil || card.nextRun != nil {
                Text([card.runs.map { "\(words.runs) \($0)" }, card.lastRunLine.map { "\(words.lastRun.lowercased()) \($0)" }, card.nextRun.map { "\(words.nextRun.lowercased()) \(untilWords(at: $0))" }].compactMap { $0 }.joined(separator: " \u{b7} "))
                    .font(.system(size: 13)).foregroundStyle(Palette.soft)
            }
            if more {
                if let lead = card.reportsTo { line(words.reportsTo, [lead]) }
                if !card.workers.isEmpty { line(words.workers, card.workers) }
                if !card.may.isEmpty { line(words.may, card.may) }
                if !card.asks.isEmpty { line(words.asks, card.asks) }
                if !card.never.isEmpty {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(words.never).font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.quiet)
                        ForEach(card.never, id: \.says) { n in
                            HStack(spacing: 5) {
                                Text(n.says).font(.system(size: 14)).foregroundStyle(Palette.ink)
                                if n.kept { Image(systemName: "lock.fill").font(.system(size: 10)).foregroundStyle(Palette.quiet).accessibilityLabel(words.enforced) }
                            }
                        }
                    }
                }
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 16))
        .accessibilityIdentifier("agent-chat-card")
    }

    private var hasMore: Bool { card.reportsTo != nil || !card.workers.isEmpty || !card.may.isEmpty || !card.asks.isEmpty || !card.never.isEmpty }

    private func line(_ title: String, _ items: [String]) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.quiet)
            ForEach(items, id: \.self) { Text($0).font(.system(size: 14)).foregroundStyle(Palette.ink) }
        }
    }
}
