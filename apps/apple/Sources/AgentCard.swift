import PhotosUI
import UniformTypeIdentifiers
import SwiftUI

/// An agent defined in memory, as a card: who it is, what it does, how it's doing (docs/design/ux.md, Agent
/// cards). Like an ID badge, not a game: its picture or initials, its name and what it is for, when and where it
/// runs, what it may decide, asks first and never does, its team, its last and next run, and what he can do.

/// Its picture, else its initials, square with round corners. The picture is fetched once per version and kept.
struct AgentAvatar: View {
    /// The one model, read and not watched: this is drawn again when what it is given changes, not each time
    /// anything anywhere in the app does. A list of many agents has one of these in every row.
    private var model: RadioModel { RadioModel.shared }
    let name: String
    let version: String?
    var size: CGFloat = 40
    /// What shows until its picture is here, or when it has none: its badge on its team's colour. Without one,
    /// its initials.
    var badge: (text: String, colour: UInt8?)? = nil
    @ObservedObject private var cache = AvatarCache.shared
    @State private var loaded: (key: String, image: UIImage)?
    private var key: String { "\(name)|\(version ?? "")" }

    var body: some View {
        Group {
            if !cache.isRemoved(name: name, version: version),
               let image = cache.preview(name: name, version: version)
                   ?? (loaded?.key == key ? loaded?.image : nil)
                   ?? (version != nil ? cache.fallback(name: name) : nil) {
                Image(uiImage: image).resizable().scaledToFill()
            } else if let badge {
                SquareBadge(text: badge.text, fill: Palette.team(badge.colour), size: size)
            } else {
                Text(Self.initials(name)).font(.system(size: size * 0.4, weight: .semibold)).foregroundStyle(Palette.ink)
                    .frame(maxWidth: .infinity, maxHeight: .infinity).background(Palette.raised)
            }
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: size * 0.3))
        .accessibilityHidden(true)
        .task(id: key) {
            guard let version, let desk = model.desk else { return }
            // Already cached in memory or on disk for this exact version: never re-fetch on menu redraw.
            guard !cache.hasExact(name: name, version: version) else { return }
            let requested = key
            if let image = await cache.image(name: name, version: version, desk: desk), !Task.isCancelled {
                loaded = (requested, image)
            }
        }
    }

    static func initials(_ name: String) -> String {
        let words = name.split(whereSeparator: { $0 == " " || $0 == "-" || $0 == "_" }).prefix(2)
        return words.compactMap(\.first).map { String($0).uppercased() }.joined()
    }
}

/// The agents' pictures, by name and version: kept in a strong bounded in-memory cache (never evicted by
/// `NSCache` on memory pressure or backgrounding) and persisted on disk in the app's own folder so icons and
/// photos render immediately on cold launch and never reload or flop back to letters on menu redraws.
@MainActor
final class AvatarCache: ObservableObject {
    static let shared = AvatarCache(directory: RadioModel.ownFolder.appendingPathComponent("avatars", isDirectory: true))
    private static let maxEntries = 256
    private var kept: [String: UIImage] = [:]
    private var keptOrder: [String] = []
    /// Most recently known image per canonical agent name so a version update or transient fetch error never
    /// flashes back to initials while the refreshed image loads.
    private var lastByName: [String: UIImage] = [:]
    private let directory: URL?
    private var inFlight: [String: Task<UIImage?, Never>] = [:]
    @Published private var uploading: [String: UIImage] = [:]
    // A second computer can still list the previous version just after the first one saves.
    private struct Saved {
        let version: String
        let previous: Set<String?>
        let image: UIImage
    }
    @Published private var saved: [String: Saved] = [:]
    /// Versions cleared locally while other computers catch up to the removal.
    @Published private var removed: [String: Set<String?>] = [:]

    init(directory: URL? = nil) {
        self.directory = directory
    }

    private static func canonical(_ name: String) -> String {
        name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }

    private static func cacheKey(id: String, version: String) -> String {
        "\(id)|\(version)"
    }

    private static func prefix(for id: String) -> String {
        Data(id.utf8).map { String(format: "%02x", $0) }.joined()
    }

    private func fileURL(id: String, version: String) -> URL? {
        guard let directory else { return nil }
        let safeVersion = version.filter { $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" }
        guard !safeVersion.isEmpty else { return nil }
        return directory.appendingPathComponent("\(Self.prefix(for: id))-\(safeVersion).img")
    }

    private func storeInMemory(id: String, version: String, image: UIImage) {
        let key = Self.cacheKey(id: id, version: version)
        if kept[key] == nil {
            keptOrder.append(key)
            if keptOrder.count > Self.maxEntries {
                let oldest = keptOrder.removeFirst()
                kept.removeValue(forKey: oldest)
            }
        }
        kept[key] = image
        lastByName[id] = image
    }

    private func loadFromDisk(id: String, version: String) -> UIImage? {
        guard let url = fileURL(id: id, version: version),
              let data = try? Data(contentsOf: url),
              let image = UIImage(data: data) else { return nil }
        return image
    }

    private func saveToDisk(id: String, version: String, bytes: Data) {
        guard let directory, let url = fileURL(id: id, version: version) else { return }
        let pref = Self.prefix(for: id) + "-"
        let keepName = url.lastPathComponent
        DispatchQueue.global(qos: .utility).async {
            let fm = FileManager.default
            try? fm.createDirectory(at: directory, withIntermediateDirectories: true)
            try? bytes.write(to: url, options: .atomic)
            // Remove older cached versions of the same agent so disk usage stays bounded.
            if let existing = try? fm.contentsOfDirectory(atPath: directory.path) {
                for file in existing where file.hasPrefix(pref) && file != keepName {
                    try? fm.removeItem(at: directory.appendingPathComponent(file))
                }
            }
        }
    }

    private func removeFromDisk(id: String) {
        guard let directory else { return }
        let pref = Self.prefix(for: id) + "-"
        DispatchQueue.global(qos: .utility).async {
            let fm = FileManager.default
            if let existing = try? fm.contentsOfDirectory(atPath: directory.path) {
                for file in existing where file.hasPrefix(pref) {
                    try? fm.removeItem(at: directory.appendingPathComponent(file))
                }
            }
        }
    }

    func isRemoved(name: String, version: String?) -> Bool {
        let id = Self.canonical(name)
        guard let gone = removed[id] else { return false }
        return gone.contains(version)
    }

    func hasExact(name: String, version: String) -> Bool {
        let id = Self.canonical(name)
        if uploading[id] != nil { return true }
        if isRemoved(name: name, version: version) { return true }
        if let edit = saved[id], edit.version == version { return true }
        let key = Self.cacheKey(id: id, version: version)
        if kept[key] != nil { return true }
        if let disk = loadFromDisk(id: id, version: version) {
            storeInMemory(id: id, version: version, image: disk)
            return true
        }
        return false
    }

    func preview(name: String, version: String?) -> UIImage? {
        let id = Self.canonical(name)
        if let image = uploading[id] { return image }
        if isRemoved(name: name, version: version) { return nil }
        if let edit = saved[id], version == edit.version || edit.previous.contains(version) { return edit.image }
        guard let version else { return nil }
        let key = Self.cacheKey(id: id, version: version)
        if let hit = kept[key] { return hit }
        if let disk = loadFromDisk(id: id, version: version) {
            storeInMemory(id: id, version: version, image: disk)
            return disk
        }
        return nil
    }

    /// Last known image for `name` while a newer version downloads, so redraws never flash back to initials.
    func fallback(name: String) -> UIImage? {
        let id = Self.canonical(name)
        return lastByName[id]
    }

    func begin(name: String, image: UIImage) -> Bool {
        let id = Self.canonical(name)
        guard uploading[id] == nil else { return false }
        removed[id] = nil
        uploading[id] = image
        return true
    }

    func clear(name: String, previous: String?) {
        let id = Self.canonical(name)
        uploading[id] = nil
        var old: Set<String?> = [previous]
        if let last = saved.removeValue(forKey: id) {
            old.formUnion(last.previous)
            old.insert(last.version)
        }
        let prefix = "\(id)|"
        kept = kept.filter { !$0.key.hasPrefix(prefix) }
        keptOrder.removeAll { $0.hasPrefix(prefix) }
        lastByName.removeValue(forKey: id)
        removed[id] = old
        removeFromDisk(id: id)
    }

    func finish(name: String, previous: String?, version: String?, bytes: Data? = nil) {
        let id = Self.canonical(name)
        guard let image = uploading[id] else { return }
        if let version {
            var old: Set<String?> = [previous]
            if let last = saved[id] {
                old.formUnion(last.previous)
                old.insert(last.version)
            }
            saved[id] = Saved(version: version, previous: old, image: image)
            storeInMemory(id: id, version: version, image: image)
            if let bytes {
                saveToDisk(id: id, version: version, bytes: bytes)
            } else if let png = image.pngData() {
                saveToDisk(id: id, version: version, bytes: png)
            }
        }
        uploading[id] = nil
    }

    /// A fresh agents list has caught up, or shows a later edit made on another computer.
    func listed(name: String, version: String?) {
        let id = Self.canonical(name)
        if let gone = removed[id], version == nil || !gone.contains(version) {
            removed[id] = nil
        }
        guard let edit = saved[id], version == edit.version || !edit.previous.contains(version) else { return }
        saved[id] = nil
    }

    func image(name: String, version: String, desk: Desk) async -> UIImage? {
        let id = Self.canonical(name)
        let keyStr = Self.cacheKey(id: id, version: version)
        if let had = kept[keyStr] { return had }
        if let disk = loadFromDisk(id: id, version: version) {
            storeInMemory(id: id, version: version, image: disk)
            return disk
        }
        if let existing = inFlight[keyStr] {
            return await existing.value
        }
        let task = Task<UIImage?, Never> {
            let got = await Task.detached { try? desk.definedAvatar(name: name, version: version) }.value
            guard let got, let image = UIImage(data: got.jpeg) else { return nil }
            storeInMemory(id: id, version: version, image: image)
            if got.version != version {
                storeInMemory(id: id, version: got.version, image: image)
            }
            saveToDisk(id: id, version: version, bytes: got.jpeg)
            // Notify any sibling AgentAvatar views sharing this agent whose `.task` may have been cancelled on redraw.
            objectWillChange.send()
            return image
        }
        inFlight[keyStr] = task
        let result = await task.value
        inFlight[keyStr] = nil
        return result ?? lastByName[id]
    }
}

/// The full card: tapped in the tree.
struct AgentCard: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    private static let rowInset: CGFloat = 20
    let agent: DefinedAgent
    /// The agents that report to it straight, by name.
    let workers: [DefinedAgent]
    /// The live session id when opened from an agent's own chat menu, if any.
    var sessionId: String? = nil
    /// Called after a named agent is renamed so its parent sheet tracks the new name before reloading.
    var onRenamed: ((String) -> Void)? = nil
    let open: (String) -> Void
    let reload: () async -> Void
    @State private var wrong: String?
    @State private var working = false
    @State private var picking: PhotosPickerItem?
    /// Where its new picture comes from is being asked: the camera, his photos or his files.
    @State private var choosing = false
    @State private var fromLibrary = false
    @State private var fromCamera = false
    @State private var fromFiles = false
    @State private var customizing = false
    @State private var detailsOpen = false
    @State private var renaming = false
    @State private var newName = ""

    @ObservedObject private var avatars = AvatarCache.shared

    private var liveSessionId: String? { sessionId ?? agent.agent }
    private var hasPicture: Bool {
        if avatars.isRemoved(name: agent.name, version: agent.avatar) { return false }
        return agent.avatar != nil || avatars.preview(name: agent.name, version: agent.avatar) != nil
    }

    var body: some View {
        List {
            Section {
                // its card, as the agents list and its chat show it; its picture taps to change it
                AgentIDCard(card: agent.agentCard, colour: model.view.rooms.first { $0.name == agent.agentCard.team }?.colour, state: (agent.state.words, agent.state.colour), horizontalInset: Self.rowInset, picking: { choosing = true })
                    .listRowBackground(Color.clear).listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
                // running as it was while a change to its file waits on his Allow: it says so, in the ask colour
                if agent.state == .running, agent.card != nil, let why = agent.why, !why.isEmpty {
                    Label(why, systemImage: "hand.raised").foregroundStyle(DefinedState.asking.colour)
                }
                if agent.state != .running {
                    Label(agent.stateLine, systemImage: agent.state == .asking ? "hand.raised" : agent.state == .paused ? "pause.circle" : "exclamationmark.triangle")
                        .foregroundStyle(agent.state.colour)
                }
                if let card = agent.card {
                    Button("Allow") { change("It was not sent.") { try $0.tap(messageId: card, tapped: .allow) } }.disabled(working)
                    Button("Deny", role: .destructive) { change("It was not sent.") { try $0.tap(messageId: card, tapped: .deny) } }.disabled(working)
                }
            }
            // Primary editing and quick actions first so he never has to scroll past schedule/charter details.
            Section {
                Button { customizing = true } label: { Label("Customize badge", systemImage: "paintpalette") }
                    .disabled(working)
                    .accessibilityIdentifier("customize-badge")
                if liveSessionId != nil {
                    Button { newName = agent.name; renaming = true } label: { Label("Rename", systemImage: "pencil") }.disabled(working)
                }
                if hasPicture {
                    Menu {
                        Button { choosing = true } label: { Label("Change picture", systemImage: "photo") }
                        Button(role: .destructive) { removePicture() } label: { Label("Remove picture", systemImage: "trash") }
                    } label: {
                        Label("Picture", systemImage: "photo")
                    }
                    .disabled(working)
                } else {
                    Button { choosing = true } label: { Label("Add picture", systemImage: "photo") }.disabled(working)
                }
                if let chat = agent.agent, model.member(chat) != nil {
                    Button {
                        model.look(agent: chat)
                        model.showAgentsPage = false
                        model.editAgentAsk = nil
                    } label: {
                        Label("Open its chat", systemImage: "bubble.left")
                    }
                } else if agent.state == .running || agent.state == .paused {
                    Button {
                        model.showAgentsPage = false
                        model.editAgentAsk = nil
                        model.startDefinedAgent(agent)
                    } label: {
                        Label("Start conversation", systemImage: "bubble.left")
                    }
                    .disabled(working)
                }
                if agent.state == .running || agent.state == .paused {
                    let pausing = agent.state == .running
                    Button {
                        change("It did not change.") { try $0.pauseDefined(name: agent.name, paused: pausing) }
                    } label: {
                        Label(pausing ? "Pause" : "Run again", systemImage: pausing ? "pause.circle" : "play.circle")
                    }
                    .disabled(working)
                }
            }
            if let wrong {
                Section { Text(wrong).foregroundStyle(Color.red) }
            }
            if !workers.isEmpty {
                Section("Subagents") {
                    ForEach(workers, id: \.name) { worker in
                        Button { open(worker.name) } label: { AgentIDCard(defined: worker, size: .helper, horizontalInset: Self.rowInset) }
                            .buttonStyle(.plain)
                            .listRowBackground(Color.clear).listRowSeparator(.hidden)
                            .listRowInsets(EdgeInsets(top: 2, leading: 0, bottom: 2, trailing: 0))
                    }
                }
            }
            // Less frequently edited details (schedule, rules, charter file, tool) tucked neatly below.
            Section {
                DisclosureGroup("Details", isExpanded: $detailsOpen) {
                    if let runs = agent.agentCard.runs { LabeledContent("Runs", value: runs) }
                    if let computer = agent.computer ?? agent.computers.first { LabeledContent("Where", value: computer) }
                    if let last = agent.lastRun { LabeledContent("Last run", value: last.line) }
                    if let said = agent.lastRun?.said { Text(said).font(.system(size: 14)).foregroundStyle(Palette.soft) }
                    if let next = agent.nextRun { LabeledContent("Next run", value: Date(timeIntervalSince1970: TimeInterval(next) / 1000).formatted(.relative(presentation: .named))) }
                    if !agent.may.isEmpty || !agent.asks.isEmpty || !agent.never.isEmpty {
                        rules(AgentIDCard.words.may, agent.may.map { ($0, false) })
                        rules(AgentIDCard.words.asks, agent.asks.map { ($0, false) }, colour: Palette.ask)
                        rules(AgentIDCard.words.never, agent.never.map { ($0.says, $0.kept) })
                    }
                    NavigationLink("Its file") { DefinedFileView(name: agent.name) }
                    if let lead = agent.reportsTo { LabeledContent("Reports to", value: lead) }
                    if let tool = [agent.harness, agent.model].compactMap({ $0 }).joined(separator: " · ").nilIfEmpty {
                        LabeledContent("Tool", value: tool)
                    }
                }
            }
        }
        #if os(iOS)
        .contentMargins(.top, 4, for: .scrollContent)
        .listSectionSpacing(12)
        #endif
        .navigationTitle(agent.name)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        // a tap on its picture: customize icon/color or pick a photo
        .confirmationDialog("Change \(agent.name)'s picture", isPresented: $choosing, titleVisibility: .hidden) {
            Button("Choose Icon & Color") { customizing = true }
            #if os(iOS)
            if UIImagePickerController.isSourceTypeAvailable(.camera) { Button("Take Photo") { fromCamera = true } }
            #endif
            Button("Photo Library") { fromLibrary = true }
            Button("Choose File") { fromFiles = true }
            if hasPicture {
                Button("Remove Picture", role: .destructive) { removePicture() }
            }
        }
        .sheet(isPresented: $customizing) {
            BadgeCustomizerSheet(agentName: agent.name) { bytes in
                setAvatarBytes(bytes)
            }
        }
        .photosPicker(isPresented: $fromLibrary, selection: $picking, matching: .images, preferredItemEncoding: .current)
        #if os(iOS)
        // a phone's camera; a Mac has none to take one with here
        .fullScreenCover(isPresented: $fromCamera) {
            CameraPicker { taken in
                fromCamera = false
                if let taken { setPicture { taken } }
            }
            .ignoresSafeArea()
        }
        #endif
        .fileImporter(isPresented: $fromFiles, allowedContentTypes: [.image]) { result in
            guard case .success(let url) = result else { return }
            setPicture {
                let opened = url.startAccessingSecurityScopedResource()
                defer { if opened { url.stopAccessingSecurityScopedResource() } }
                return (try? Data(contentsOf: url)).flatMap(UIImage.init(data:))
            }
        }
        .onChange(of: picking) { _, item in
            guard let item else { return }
            setPicture { (try? await item.loadTransferable(type: Data.self)).flatMap(UIImage.init(data:)) }
        }
        .selectsAllWhenEditing(renaming)
        .alert("Rename agent", isPresented: $renaming) {
            TextField("Name", text: $newName)
                #if os(iOS)
                .textInputAutocapitalization(.never)
                #endif
                .autocorrectionDisabled()
            Button("Rename") {
                renameTo(newName)
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Say this name to talk to it.")
        }
    }

    @ViewBuilder private func rules(_ title: String, _ lines: [(String, Bool)], colour: Color = Palette.soft) -> some View {
        if !lines.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(.system(size: 13, weight: .semibold)).foregroundStyle(colour)
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(line.0).font(.system(size: 15))
                        if line.1 {
                            Image(systemName: "lock.fill").font(.system(size: 11)).foregroundStyle(Palette.soft)
                                .accessibilityLabel(AgentIDCard.words.enforced)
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

    /// Rename the named agent (both its definition in memory and its live session), then refresh this card.
    private func renameTo(_ raw: String) {
        let trimmed = raw.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        guard !trimmed.isEmpty, trimmed != agent.name, !working, let id = liveSessionId, let desk = model.desk else { return }
        working = true
        wrong = nil
        let oldName = agent.name
        model.ask("The agent was not renamed.", { try desk.renameAgent(agent: id, to: trimmed) }) { _, failed in
            working = false
            if let failed {
                wrong = failed
            } else {
                BadgeChoice.migrate(from: oldName, to: trimmed)
                onRenamed?(trimmed)
                model.refresh()
                Task { await reload() }
            }
        }
    }

    /// Remove the agent's picture, returning it to its badge/initials across all computers.
    private func removePicture() {
        guard !working, let desk = model.desk else { return }
        working = true
        wrong = nil
        let name = agent.name
        let previous = agent.avatar
        model.ask("The picture was not removed.", { try desk.setDefinedAvatar(name: name, jpeg: nil) }) { _, failed in
            working = false
            if let failed {
                wrong = failed
            } else {
                AvatarCache.shared.clear(name: name, previous: previous)
                Task { await reload() }
            }
        }
    }

    /// Save pre-rendered PNG/JPEG bytes (e.g. from the icon & color customizer) as the agent's synced avatar.
    private func setAvatarBytes(_ bytes: Data) {
        guard !working, let desk = model.desk, let image = UIImage(data: bytes) else { return }
        working = true
        wrong = nil
        let name = agent.name
        let previous = agent.avatar
        guard AvatarCache.shared.begin(name: name, image: image) else {
            working = false
            return
        }
        model.ask("The badge was not saved.", { try desk.setDefinedAvatar(name: name, jpeg: bytes) }) { version, failed in
            AvatarCache.shared.finish(name: name, previous: previous, version: version ?? nil, bytes: bytes)
            working = false
            if let failed { wrong = failed } else { Task { await reload() } }
        }
    }

    /// The picture he picked, cut square from its middle and made small enough to send, keeping its transparency.
    private func setPicture(_ read: @escaping () async -> UIImage?) {
        guard !working, let desk = model.desk else { return }
        working = true
        wrong = nil
        let name = agent.name
        let previous = agent.avatar
        Task {
            defer { picking = nil }
            guard let picked = await read(), let bytes = Self.square(picked), let image = UIImage(data: bytes) else {
                working = false
                wrong = "That picture could not be read."
                return
            }
            guard AvatarCache.shared.begin(name: name, image: image) else {
                working = false
                return
            }
            model.ask("The picture was not saved.", { try desk.setDefinedAvatar(name: name, jpeg: bytes) }) { version, failed in
                AvatarCache.shared.finish(name: name, previous: previous, version: version ?? nil, bytes: bytes)
                working = false
                if let failed { wrong = failed } else { Task { await reload() } }
            }
        }
    }

    static func square(_ image: UIImage) -> Data? {
        let size = image.size
        guard min(size.width, size.height) > 0 else { return nil }
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        for side: CGFloat in [256, 224, 192, 160, 128] {
            let scale = side / min(size.width, size.height)
            let drawn = CGSize(width: size.width * scale, height: size.height * scale)
            let made = UIGraphicsImageRenderer(size: CGSize(width: side, height: side), format: format).image { _ in
                image.draw(in: CGRect(x: (side - drawn.width) / 2, y: (side - drawn.height) / 2, width: drawn.width, height: drawn.height))
            }
            // Sample the cropped pixels: even an opaque photo can arrive in an RGBA bitmap.
            guard let pixels = made.cgImage else { return nil }
            let width = pixels.width, height = pixels.height
            var rgba = [UInt8](repeating: 0, count: width * height * 4)
            let opaque = rgba.withUnsafeMutableBytes { bytes -> Bool in
                let layout = CGBitmapInfo.byteOrder32Big.rawValue | CGImageAlphaInfo.premultipliedLast.rawValue
                guard let context = CGContext(data: bytes.baseAddress, width: width, height: height, bitsPerComponent: 8,
                                              bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: layout) else { return false }
                context.draw(pixels, in: CGRect(x: 0, y: 0, width: width, height: height))
                return stride(from: 3, to: bytes.count, by: 4).allSatisfy { bytes[$0] == 255 }
            }
            if opaque {
                if let jpeg = made.jpegData(compressionQuality: 0.85), jpeg.count <= 256 * 1024 { return jpeg }
            } else if let png = made.pngData(), png.count <= 256 * 1024 {
                return png
            }
        }
        return nil
    }
}

/// Direct sheet opened from a named agent's "Edit agent" menu item: lands right on that agent's card so he can
/// change its picture, rename it, view its file, pause/run it, or drill into its subagents.
struct EditAgentSheet: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    let name: String
    let sessionId: String?
    let definedId: String?
    @State private var currentName: String
    @State private var page: DefinedAgents?
    @State private var loading = false
    @State private var opened: [String] = []

    init(name: String, sessionId: String?, definedId: String? = nil) {
        self.name = name
        self.sessionId = sessionId
        self.definedId = definedId
        _currentName = State(initialValue: name)
        _page = State(initialValue: RadioModel.shared.cachedDefinedAgents)
    }

    private var current: DefinedAgent? {
        guard let agents = page?.agents else { return nil }
        if let definedId, !definedId.isEmpty, let byId = agents.first(where: { $0.id == definedId }) {
            return byId
        }
        if let sessionId, !sessionId.isEmpty, let bySession = agents.first(where: { $0.agent == sessionId }) {
            return bySession
        }
        return agents.first { $0.name.caseInsensitiveCompare(currentName) == .orderedSame }
    }

    var body: some View {
        NavigationStack(path: $opened) {
            Group {
                if let page, let agent = current {
                    AgentCard(
                        agent: agent,
                        workers: page.agents.filter { $0.reportsTo?.caseInsensitiveCompare(agent.name) == .orderedSame },
                        sessionId: sessionId,
                        onRenamed: { currentName = $0 },
                        open: { opened.append($0) },
                        reload: { await load() }
                    )
                } else if page != nil && !loading {
                    VStack(spacing: 12) {
                        Text("\(currentName) could not be found in your agents.").foregroundStyle(Palette.soft)
                        Button("Try again") { Task { await load() } }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .darkPage()
                } else {
                    ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity).darkPage()
                }
            }
            .navigationDestination(for: String.self) { sub in
                if let page, let agent = page.agents.first(where: { $0.name.caseInsensitiveCompare(sub) == .orderedSame }) {
                    AgentCard(
                        agent: agent,
                        workers: page.agents.filter { $0.reportsTo?.caseInsensitiveCompare(agent.name) == .orderedSame },
                        onRenamed: { renamed in
                            if let idx = opened.lastIndex(of: sub) { opened[idx] = renamed }
                        },
                        open: { opened.append($0) },
                        reload: { await load() }
                    )
                }
            }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .task { await load() }
        }
        .closesOnEscape { dismiss() }
        #if os(macOS)
        .frame(minWidth: 540, minHeight: 520)
        #endif
    }

    private func load() async {
        guard !loading else { return }
        loading = true
        defer { loading = false }
        guard let desk = model.desk else { return }
        // Show locally cached defined agents immediately (0 ms, zero network) before refreshing in the background.
        if page == nil, let cached = await Task.detached(operation: { desk.cachedDefinedAgents() }).value {
            for agent in cached.agents { AvatarCache.shared.listed(name: agent.name, version: agent.avatar) }
            model.cachedDefinedAgents = cached
            page = cached
        }
        let latest = await Task.detached { desk.definedAgents() }.value
        if latest.known || page == nil {
            for agent in latest.agents { AvatarCache.shared.listed(name: agent.name, version: agent.avatar) }
            if latest.known { model.cachedDefinedAgents = latest }
            page = latest
        }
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

#if os(iOS)
/// The camera, for a picture taken now: what it took, or nothing when he cancels. A phone's only.
struct CameraPicker: UIViewControllerRepresentable {
    let done: (UIImage?) -> Void

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = context.coordinator
        return picker
    }
    func updateUIViewController(_ picker: UIImagePickerController, context: Context) {}
    func makeCoordinator() -> Coordinator { Coordinator(done: done) }

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let done: (UIImage?) -> Void
        init(done: @escaping (UIImage?) -> Void) { self.done = done }
        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            done(info[.originalImage] as? UIImage)
        }
        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) { done(nil) }
    }
}
#endif
