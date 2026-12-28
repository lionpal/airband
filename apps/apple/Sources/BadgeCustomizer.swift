import SwiftUI
#if os(iOS)
import UIKit
#endif

/// A Tailwind-inspired background swatch for a named agent's badge.
struct BadgeSwatch: Identifiable, Hashable {
    let id: String
    let name: String
    let red: Double
    let green: Double
    let blue: Double
    /// Use dark ink (`Colours.ground`) on brighter swatches so icons and letters keep strong contrast.
    let darkInk: Bool

    var color: Color { Color(red: red, green: green, blue: blue) }
    var ink: Color { darkInk ? Colours.ground : .white }

    /// 24 Tailwind 400/500/600/700 tones covering vivid primaries, pinks/magentas, cool tones, warm accents, and neutrals.
    static let all: [BadgeSwatch] = [
        // Row 1: pinks, purples, blues (Tailwind 500)
        BadgeSwatch(id: "rose-500", name: "Rose", red: 0.957, green: 0.247, blue: 0.369, darkInk: false),
        BadgeSwatch(id: "pink-500", name: "Pink", red: 0.925, green: 0.282, blue: 0.600, darkInk: false),
        BadgeSwatch(id: "fuchsia-500", name: "Fuchsia", red: 0.851, green: 0.275, blue: 0.937, darkInk: false),
        BadgeSwatch(id: "purple-500", name: "Purple", red: 0.659, green: 0.333, blue: 0.969, darkInk: false),
        BadgeSwatch(id: "violet-500", name: "Violet", red: 0.545, green: 0.361, blue: 0.965, darkInk: false),
        BadgeSwatch(id: "indigo-500", name: "Indigo", red: 0.388, green: 0.400, blue: 0.945, darkInk: false),
        BadgeSwatch(id: "blue-500", name: "Blue", red: 0.231, green: 0.510, blue: 0.965, darkInk: false),
        BadgeSwatch(id: "sky-500", name: "Sky", red: 0.055, green: 0.647, blue: 0.914, darkInk: true),
        // Row 2: cyans, greens, yellows, oranges (Tailwind 500)
        BadgeSwatch(id: "cyan-500", name: "Cyan", red: 0.024, green: 0.714, blue: 0.831, darkInk: true),
        BadgeSwatch(id: "teal-500", name: "Teal", red: 0.078, green: 0.722, blue: 0.651, darkInk: true),
        BadgeSwatch(id: "emerald-500", name: "Emerald", red: 0.063, green: 0.725, blue: 0.506, darkInk: true),
        BadgeSwatch(id: "green-500", name: "Green", red: 0.133, green: 0.773, blue: 0.369, darkInk: true),
        BadgeSwatch(id: "lime-500", name: "Lime", red: 0.518, green: 0.800, blue: 0.086, darkInk: true),
        BadgeSwatch(id: "yellow-500", name: "Yellow", red: 0.918, green: 0.702, blue: 0.031, darkInk: true),
        BadgeSwatch(id: "amber-500", name: "Amber", red: 0.961, green: 0.620, blue: 0.043, darkInk: true),
        BadgeSwatch(id: "orange-500", name: "Orange", red: 0.976, green: 0.451, blue: 0.086, darkInk: true),
        // Row 3: red, vivid 400s, deeper 600/700s, and slates
        BadgeSwatch(id: "red-500", name: "Red", red: 0.937, green: 0.267, blue: 0.267, darkInk: false),
        BadgeSwatch(id: "pink-600", name: "Magenta", red: 0.859, green: 0.153, blue: 0.467, darkInk: false),
        BadgeSwatch(id: "rose-400", name: "Coral", red: 0.984, green: 0.443, blue: 0.522, darkInk: true),
        BadgeSwatch(id: "yellow-400", name: "Gold", red: 0.980, green: 0.800, blue: 0.082, darkInk: true),
        BadgeSwatch(id: "emerald-400", name: "Mint", red: 0.204, green: 0.827, blue: 0.600, darkInk: true),
        BadgeSwatch(id: "indigo-700", name: "Deep Indigo", red: 0.263, green: 0.220, blue: 0.792, darkInk: false),
        BadgeSwatch(id: "slate-500", name: "Slate", red: 0.392, green: 0.455, blue: 0.545, darkInk: false),
        BadgeSwatch(id: "slate-700", name: "Charcoal", red: 0.200, green: 0.255, blue: 0.333, darkInk: false),
    ]

    static func byId(_ id: String) -> BadgeSwatch {
        all.first { $0.id == id } ?? all[1]
    }
}

enum BadgeCategory: String, CaseIterable, Identifiable {
    case all = "All"
    case leadership = "Leads"
    case engineering = "Code"
    case media = "Media"
    case design = "Design"
    case quality = "QA"
    case writing = "Docs"
    case ops = "Ops"
    case worlds = "Worlds"
    case devices = "Devices"

    var id: String { rawValue }
}

struct BadgeIcon: Identifiable, Hashable {
    let symbol: String
    let category: BadgeCategory
    let keywords: String
    var id: String { symbol }

    func matches(_ query: String) -> Bool {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty { return true }
        let tokens = trimmed.split(whereSeparator: \.isWhitespace)
        return tokens.allSatisfy { token in
            category.rawValue.localizedCaseInsensitiveContains(token)
                || keywords.localizedCaseInsensitiveContains(token)
                || symbol.localizedCaseInsensitiveContains(token)
        }
    }

    static func filtered(category: BadgeCategory, query: String) -> [BadgeIcon] {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        return all.filter { icon in
            (category == .all || icon.category == category) && icon.matches(trimmed)
        }
    }

    /// Curated SF Symbols (~175) organized for agent-swarm roles and domains. Every symbol ships in iOS 18 / macOS 15.
    static let all: [BadgeIcon] = [
        // Leadership, management, coordination
        BadgeIcon(symbol: "crown.fill", category: .leadership, keywords: "lead manager boss coordinator director king queen"),
        BadgeIcon(symbol: "star.fill", category: .leadership, keywords: "lead featured favorite priority star"),
        BadgeIcon(symbol: "flag.fill", category: .leadership, keywords: "milestone goal lead flag checkpoint"),
        BadgeIcon(symbol: "flag.checkered", category: .leadership, keywords: "finish release launch race goal"),
        BadgeIcon(symbol: "person.3.fill", category: .leadership, keywords: "team swarm group squad crew manager"),
        BadgeIcon(symbol: "person.2.fill", category: .leadership, keywords: "pair collab teammates duo"),
        BadgeIcon(symbol: "person.crop.circle.fill", category: .leadership, keywords: "agent person profile avatar"),
        BadgeIcon(symbol: "person.badge.shield.checkmark.fill", category: .leadership, keywords: "admin owner approver gatekeeper"),
        BadgeIcon(symbol: "megaphone.fill", category: .leadership, keywords: "announce broadcast coordinator comms pr"),
        BadgeIcon(symbol: "bell.fill", category: .leadership, keywords: "alert notify reminder watcher"),
        BadgeIcon(symbol: "bolt.fill", category: .leadership, keywords: "fast trigger action automation power"),
        BadgeIcon(symbol: "flame.fill", category: .leadership, keywords: "hot urgent priority fire trend"),
        BadgeIcon(symbol: "target", category: .leadership, keywords: "goal focus strategy okr target"),
        BadgeIcon(symbol: "scope", category: .leadership, keywords: "focus precision aim track"),
        BadgeIcon(symbol: "map.fill", category: .leadership, keywords: "roadmap strategy plan navigation"),
        BadgeIcon(symbol: "signpost.right.fill", category: .leadership, keywords: "direction routing guide triage"),
        BadgeIcon(symbol: "checklist", category: .leadership, keywords: "tasks planner todo checklist pm"),
        BadgeIcon(symbol: "list.bullet.clipboard.fill", category: .leadership, keywords: "plan spec backlog audit clipboard"),
        BadgeIcon(symbol: "calendar", category: .leadership, keywords: "schedule cron daily planner"),
        BadgeIcon(symbol: "clock.fill", category: .leadership, keywords: "timer schedule cron time"),
        BadgeIcon(symbol: "stopwatch.fill", category: .leadership, keywords: "sprint perf benchmark timer"),

        // Engineering, code, infra
        BadgeIcon(symbol: "terminal.fill", category: .engineering, keywords: "code coder cli shell terminal dev"),
        BadgeIcon(symbol: "chevron.left.forwardslash.chevron.right", category: .engineering, keywords: "code coder developer engineer programming"),
        BadgeIcon(symbol: "curlybraces", category: .engineering, keywords: "json code api backend engineer"),
        BadgeIcon(symbol: "cpu.fill", category: .engineering, keywords: "ai model compute gpu engine core"),
        BadgeIcon(symbol: "memorychip.fill", category: .engineering, keywords: "hardware memory chip performance"),
        BadgeIcon(symbol: "server.rack", category: .engineering, keywords: "backend server infra devops deploy"),
        BadgeIcon(symbol: "externaldrive.fill", category: .engineering, keywords: "database storage disk backup"),
        BadgeIcon(symbol: "cylinder.fill", category: .engineering, keywords: "database sql data store"),
        BadgeIcon(symbol: "network", category: .engineering, keywords: "network mesh sync peer distributed"),
        BadgeIcon(symbol: "globe", category: .engineering, keywords: "web site internet deploy frontend"),
        BadgeIcon(symbol: "antenna.radiowaves.left.and.right", category: .engineering, keywords: "radio signal relay broadcast tower"),
        BadgeIcon(symbol: "wrench.and.screwdriver.fill", category: .engineering, keywords: "build fix tools maintenance engineer"),
        BadgeIcon(symbol: "wrench.fill", category: .engineering, keywords: "repair fix debug mechanic"),
        BadgeIcon(symbol: "hammer.fill", category: .engineering, keywords: "build compile builder construct"),
        BadgeIcon(symbol: "gearshape.fill", category: .engineering, keywords: "settings config automation engine"),
        BadgeIcon(symbol: "gearshape.2.fill", category: .engineering, keywords: "pipeline workflow system ops"),
        BadgeIcon(symbol: "slider.horizontal.3", category: .engineering, keywords: "tuning config parameters controls"),
        BadgeIcon(symbol: "cube.fill", category: .engineering, keywords: "package module container 3d build"),
        BadgeIcon(symbol: "shippingbox.fill", category: .engineering, keywords: "release ship deploy package"),
        BadgeIcon(symbol: "square.stack.3d.up.fill", category: .engineering, keywords: "stack layers architecture fullstack"),
        BadgeIcon(symbol: "point.3.connected.trianglepath.dotted", category: .engineering, keywords: "graph workflow nodes swarm mesh"),
        BadgeIcon(symbol: "arrow.triangle.branch", category: .engineering, keywords: "git branch merge repo code"),
        BadgeIcon(symbol: "link", category: .engineering, keywords: "api integration webhook connect"),
        BadgeIcon(symbol: "qrcode", category: .engineering, keywords: "pair scan code qr"),
        BadgeIcon(symbol: "wifi", category: .engineering, keywords: "connect online wireless sync"),

        // Video, audio, reels, media
        BadgeIcon(symbol: "video.fill", category: .media, keywords: "movie video reels camera film clip"),
        BadgeIcon(symbol: "film.fill", category: .media, keywords: "movie reels cinema editor film"),
        BadgeIcon(symbol: "movieclapper.fill", category: .media, keywords: "reels director cinema scene cut movie"),
        BadgeIcon(symbol: "camera.fill", category: .media, keywords: "photo camera capture shot render"),
        BadgeIcon(symbol: "camera.aperture", category: .media, keywords: "lens photo render lighting camera"),
        BadgeIcon(symbol: "photo.fill", category: .media, keywords: "image picture asset gallery"),
        BadgeIcon(symbol: "photo.stack.fill", category: .media, keywords: "gallery frames batch images storyboard"),
        BadgeIcon(symbol: "play.fill", category: .media, keywords: "video play stream run media"),
        BadgeIcon(symbol: "play.rectangle.fill", category: .media, keywords: "youtube video player reels stream"),
        BadgeIcon(symbol: "tv.fill", category: .media, keywords: "screen broadcast show video"),
        BadgeIcon(symbol: "sparkles.tv.fill", category: .media, keywords: "cinema showcase demo trailer reels"),
        BadgeIcon(symbol: "mic.fill", category: .media, keywords: "voice audio podcast speech mic"),
        BadgeIcon(symbol: "waveform", category: .media, keywords: "audio sound sfx foley asmr voice"),
        BadgeIcon(symbol: "music.note", category: .media, keywords: "music soundtrack score audio"),
        BadgeIcon(symbol: "music.mic", category: .media, keywords: "vocal studio stage audio"),
        BadgeIcon(symbol: "headphones", category: .media, keywords: "audio listen mix sound"),
        BadgeIcon(symbol: "speaker.wave.3.fill", category: .media, keywords: "sound sfx speaker audio"),
        BadgeIcon(symbol: "radio.fill", category: .media, keywords: "radio airband channel comms"),
        BadgeIcon(symbol: "record.circle", category: .media, keywords: "record capture screen video"),
        BadgeIcon(symbol: "theatermasks.fill", category: .media, keywords: "story drama character actor cinema"),
        BadgeIcon(symbol: "popcorn.fill", category: .media, keywords: "movie cinema reels entertainment"),

        // Design, art, 3D, creative
        BadgeIcon(symbol: "paintbrush.fill", category: .design, keywords: "design designer art artist paint"),
        BadgeIcon(symbol: "paintbrush.pointed.fill", category: .design, keywords: "illustration art fine detail brush"),
        BadgeIcon(symbol: "paintpalette.fill", category: .design, keywords: "color palette theme brand art"),
        BadgeIcon(symbol: "pencil.and.outline", category: .design, keywords: "sketch draw draft design ux"),
        BadgeIcon(symbol: "scribble.variable", category: .design, keywords: "draw sketch creative doodle"),
        BadgeIcon(symbol: "wand.and.stars", category: .design, keywords: "magic generate creative polish"),
        BadgeIcon(symbol: "sparkles", category: .design, keywords: "polish magic ai shine quality"),
        BadgeIcon(symbol: "eyedropper.halffull", category: .design, keywords: "color lookdev shading texture"),
        BadgeIcon(symbol: "ruler.fill", category: .design, keywords: "layout geometry scale measure"),
        BadgeIcon(symbol: "compass.drawing", category: .design, keywords: "architect drafting geometry precision"),
        BadgeIcon(symbol: "cube.transparent.fill", category: .design, keywords: "3d mesh wireframe model godot blender"),
        BadgeIcon(symbol: "view.3d", category: .design, keywords: "3d scene camera viewport spatial"),
        BadgeIcon(symbol: "rotate.3d", category: .design, keywords: "3d rig animation turnaround model"),
        BadgeIcon(symbol: "camera.filters", category: .design, keywords: "lookdev color grading lighting shader"),
        BadgeIcon(symbol: "sun.max.fill", category: .design, keywords: "lighting daylight sun sky lookdev"),
        BadgeIcon(symbol: "moon.stars.fill", category: .design, keywords: "night atmosphere sky lighting"),
        BadgeIcon(symbol: "cloud.sun.fill", category: .design, keywords: "weather sky environment atmosphere"),
        BadgeIcon(symbol: "rainbow", category: .design, keywords: "color vivid art creative"),
        BadgeIcon(symbol: "leaf.fill", category: .design, keywords: "foliage nature environment botanical"),
        BadgeIcon(symbol: "tree.fill", category: .design, keywords: "forest foliage terrain environment"),
        BadgeIcon(symbol: "mountain.2.fill", category: .design, keywords: "landscape terrain world environment"),
        BadgeIcon(symbol: "drop.fill", category: .design, keywords: "water river ocean shader liquid"),

        // Quality, QA, testing, security
        BadgeIcon(symbol: "checkmark.seal.fill", category: .quality, keywords: "qa quality verified approve pass"),
        BadgeIcon(symbol: "checkmark.shield.fill", category: .quality, keywords: "quality gate security guard audit"),
        BadgeIcon(symbol: "shield.fill", category: .quality, keywords: "security protect guard defense"),
        BadgeIcon(symbol: "lock.fill", category: .quality, keywords: "security auth privacy secrets"),
        BadgeIcon(symbol: "key.fill", category: .quality, keywords: "auth credentials access key"),
        BadgeIcon(symbol: "ladybug.fill", category: .quality, keywords: "bug debug qa test issue"),
        BadgeIcon(symbol: "ant.fill", category: .quality, keywords: "bug hunt debug qa"),
        BadgeIcon(symbol: "magnifyingglass", category: .quality, keywords: "inspect review search audit qa"),
        BadgeIcon(symbol: "eyeglasses", category: .quality, keywords: "review reviewer critic inspector"),
        BadgeIcon(symbol: "eye.fill", category: .quality, keywords: "visual vision monitor watch qa"),
        BadgeIcon(symbol: "binoculars.fill", category: .quality, keywords: "scout watchdog monitor observe"),
        BadgeIcon(symbol: "gauge.with.needle.fill", category: .quality, keywords: "performance fps benchmark speed"),
        BadgeIcon(symbol: "speedometer", category: .quality, keywords: "perf speed telemetry latency"),
        BadgeIcon(symbol: "stethoscope", category: .quality, keywords: "diagnostics health check doctor"),
        BadgeIcon(symbol: "cross.case.fill", category: .quality, keywords: "recovery triage fix incident"),
        BadgeIcon(symbol: "exclamationmark.triangle.fill", category: .quality, keywords: "alert warning watchdog incident"),

        // Writing, docs, research, science
        BadgeIcon(symbol: "doc.text.fill", category: .writing, keywords: "docs writer copywriting spec report"),
        BadgeIcon(symbol: "book.fill", category: .writing, keywords: "story narrative lore book writer"),
        BadgeIcon(symbol: "books.vertical.fill", category: .writing, keywords: "library knowledge wiki docs research"),
        BadgeIcon(symbol: "newspaper.fill", category: .writing, keywords: "digest news brief summary"),
        BadgeIcon(symbol: "text.book.closed.fill", category: .writing, keywords: "manual guide handbook script"),
        BadgeIcon(symbol: "note.text", category: .writing, keywords: "notes memo log summary"),
        BadgeIcon(symbol: "pencil", category: .writing, keywords: "edit writer copy draft"),
        BadgeIcon(symbol: "highlighter", category: .writing, keywords: "annotate review editor highlight"),
        BadgeIcon(symbol: "quote.opening", category: .writing, keywords: "dialogue script copy quote"),
        BadgeIcon(symbol: "character.book.closed.fill", category: .writing, keywords: "language translation chinese localization"),
        BadgeIcon(symbol: "graduationcap.fill", category: .writing, keywords: "learning education tutor teacher curriculum"),
        BadgeIcon(symbol: "lightbulb.fill", category: .writing, keywords: "ideation ideas brainstorm concept pitch creative lightbulb"),
        BadgeIcon(symbol: "brain.head.profile", category: .writing, keywords: "research thinker planner memory ai"),
        BadgeIcon(symbol: "atom", category: .writing, keywords: "science physics research lab"),
        BadgeIcon(symbol: "flask.fill", category: .writing, keywords: "experiment lab prototype test"),
        BadgeIcon(symbol: "testtube.2", category: .writing, keywords: "ab test experiment eval"),
        BadgeIcon(symbol: "scroll.fill", category: .writing, keywords: "history lore script archive"),

        // Business, ops, marketing, comms
        BadgeIcon(symbol: "chart.bar.fill", category: .ops, keywords: "analytics metrics data growth"),
        BadgeIcon(symbol: "chart.line.uptrend.xyaxis", category: .ops, keywords: "growth marketing revenue trends"),
        BadgeIcon(symbol: "chart.pie.fill", category: .ops, keywords: "report stats breakdown finance"),
        BadgeIcon(symbol: "dollarsign.circle.fill", category: .ops, keywords: "finance billing budget pricing"),
        BadgeIcon(symbol: "creditcard.fill", category: .ops, keywords: "payments billing checkout"),
        BadgeIcon(symbol: "cart.fill", category: .ops, keywords: "shop commerce store sales"),
        BadgeIcon(symbol: "bag.fill", category: .ops, keywords: "storefront retail product"),
        BadgeIcon(symbol: "storefront.fill", category: .ops, keywords: "store appstore shop launch"),
        BadgeIcon(symbol: "briefcase.fill", category: .ops, keywords: "business ops executive work"),
        BadgeIcon(symbol: "building.2.fill", category: .ops, keywords: "company org enterprise office"),
        BadgeIcon(symbol: "envelope.fill", category: .ops, keywords: "email mail outreach newsletter"),
        BadgeIcon(symbol: "paperplane.fill", category: .ops, keywords: "send dispatch launch outreach"),
        BadgeIcon(symbol: "bubble.left.and.bubble.right.fill", category: .ops, keywords: "chat support community comms"),
        BadgeIcon(symbol: "phone.fill", category: .ops, keywords: "call voice support phone"),
        BadgeIcon(symbol: "tray.full.fill", category: .ops, keywords: "inbox queue triage ops"),
        BadgeIcon(symbol: "folder.fill", category: .ops, keywords: "files project workspace archive"),
        BadgeIcon(symbol: "archivebox.fill", category: .ops, keywords: "archive storage catalog"),
        BadgeIcon(symbol: "tag.fill", category: .ops, keywords: "label pricing release version"),
        BadgeIcon(symbol: "pin.fill", category: .ops, keywords: "pinned important anchor"),
        BadgeIcon(symbol: "bookmark.fill", category: .ops, keywords: "saved reference bookmark"),

        // Games, worlds, creatures, fun
        BadgeIcon(symbol: "gamecontroller.fill", category: .worlds, keywords: "game gameplay player controller arcade"),
        BadgeIcon(symbol: "dice.fill", category: .worlds, keywords: "game procedural random tabletop"),
        BadgeIcon(symbol: "puzzlepiece.fill", category: .worlds, keywords: "puzzle quest mechanic plugin"),
        BadgeIcon(symbol: "trophy.fill", category: .worlds, keywords: "winner achievement quest reward"),
        BadgeIcon(symbol: "medal.fill", category: .worlds, keywords: "award badge top rank"),
        BadgeIcon(symbol: "rosette", category: .worlds, keywords: "award ribbon featured"),
        BadgeIcon(symbol: "airplane", category: .worlds, keywords: "flight travel launch jet"),
        BadgeIcon(symbol: "car.fill", category: .worlds, keywords: "vehicle drive ride car"),
        BadgeIcon(symbol: "bicycle", category: .worlds, keywords: "bike cycling ride fitness"),
        BadgeIcon(symbol: "sailboat.fill", category: .worlds, keywords: "ship voyage ocean sea"),
        BadgeIcon(symbol: "house.fill", category: .worlds, keywords: "home village building town"),
        BadgeIcon(symbol: "tent.fill", category: .worlds, keywords: "camp adventure outdoors"),
        BadgeIcon(symbol: "pawprint.fill", category: .worlds, keywords: "pet animal fauna companion"),
        BadgeIcon(symbol: "hare.fill", category: .worlds, keywords: "rabbit fast bunny animal"),
        BadgeIcon(symbol: "tortoise.fill", category: .worlds, keywords: "turtle steady slow animal"),
        BadgeIcon(symbol: "bird.fill", category: .worlds, keywords: "bird sky swift fauna"),
        BadgeIcon(symbol: "fish.fill", category: .worlds, keywords: "fish fishing river ocean"),
        BadgeIcon(symbol: "lizard.fill", category: .worlds, keywords: "dragon reptile creature"),
        BadgeIcon(symbol: "cat.fill", category: .worlds, keywords: "cat kitty animal mascot"),
        BadgeIcon(symbol: "dog.fill", category: .worlds, keywords: "dog puppy companion mascot"),
        BadgeIcon(symbol: "heart.fill", category: .worlds, keywords: "love favorite health care"),
        BadgeIcon(symbol: "cup.and.saucer.fill", category: .worlds, keywords: "coffee cafe lounge break"),
        BadgeIcon(symbol: "party.popper.fill", category: .worlds, keywords: "celebrate launch fun event"),
        BadgeIcon(symbol: "gift.fill", category: .worlds, keywords: "reward bonus surprise"),

        // Devices & platforms
        BadgeIcon(symbol: "iphone", category: .devices, keywords: "ios iphone mobile phone"),
        BadgeIcon(symbol: "ipad", category: .devices, keywords: "ipad tablet ios"),
        BadgeIcon(symbol: "laptopcomputer", category: .devices, keywords: "mac macbook laptop dev"),
        BadgeIcon(symbol: "desktopcomputer", category: .devices, keywords: "pc windows desktop workstation"),
        BadgeIcon(symbol: "display", category: .devices, keywords: "monitor screen desktop ui"),
        BadgeIcon(symbol: "applewatch", category: .devices, keywords: "watch wearable"),
        BadgeIcon(symbol: "visionpro", category: .devices, keywords: "xr spatial vr vision"),
        BadgeIcon(symbol: "keyboard.fill", category: .devices, keywords: "typing input keyboard"),
        BadgeIcon(symbol: "printer.fill", category: .devices, keywords: "print export pdf"),
        BadgeIcon(symbol: "battery.100percent.bolt", category: .devices, keywords: "power battery energy"),
        BadgeIcon(symbol: "powerplug.fill", category: .devices, keywords: "plugin integration power"),
        BadgeIcon(symbol: "cloud.fill", category: .devices, keywords: "cloud r2 sync deploy"),
        BadgeIcon(symbol: "icloud.fill", category: .devices, keywords: "apple cloud sync"),
        BadgeIcon(symbol: "snowflake", category: .devices, keywords: "winter snow cold ice"),
    ]
}

enum BadgeMode: String, Codable, CaseIterable {
    case icon
    case letters
}

/// Locally remembered customizer selection for an agent so reopening the picker starts from the last choice.
struct BadgeChoice: Codable, Equatable {
    var colorId: String
    var mode: BadgeMode
    var symbol: String
    var letters: String

    static func clampLetters(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return String(trimmed.prefix(2)).uppercased()
    }

    private static func key(for name: String) -> String {
        "airband.badge-choice." + name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }

    static func load(for name: String, defaultInitials: String) -> BadgeChoice {
        if let data = UserDefaults.standard.data(forKey: key(for: name)),
           let saved = try? JSONDecoder().decode(BadgeChoice.self, from: data) {
            return saved
        }
        return BadgeChoice(
            colorId: BadgeSwatch.all[1].id,
            mode: .icon,
            symbol: BadgeIcon.all[0].symbol,
            letters: clampLetters(defaultInitials)
        )
    }

    func save(for name: String) {
        if let data = try? JSONEncoder().encode(self) {
            UserDefaults.standard.set(data, forKey: Self.key(for: name))
        }
    }

    /// Move the remembered customizer choice when a named agent is renamed.
    static func migrate(from oldName: String, to newName: String) {
        let oldKey = key(for: oldName), newKey = key(for: newName)
        guard oldKey != newKey, let data = UserDefaults.standard.data(forKey: oldKey) else { return }
        UserDefaults.standard.set(data, forKey: newKey)
        UserDefaults.standard.removeObject(forKey: oldKey)
    }
}

/// Full-bleed square artwork rendered for both live previews and the 256×256 PNG synced to all computers.
struct BadgeArtwork: View {
    let swatch: BadgeSwatch
    let mode: BadgeMode
    let symbol: String
    let letters: String
    let side: CGFloat

    var body: some View {
        ZStack {
            swatch.color
            switch mode {
            case .icon:
                Image(systemName: symbol)
                    .font(.system(size: side * 0.5, weight: .semibold))
                    .foregroundStyle(swatch.ink)
            case .letters:
                Text(BadgeChoice.clampLetters(letters))
                    .font(.system(size: side * 0.5, weight: .bold, design: .rounded))
                    .foregroundStyle(swatch.ink)
                    .minimumScaleFactor(0.65)
                    .lineLimit(1)
                    .padding(.horizontal, side * 0.08)
            }
        }
        .frame(width: side, height: side)
    }
}

enum BadgeRenderer {
    /// Render the chosen swatch + icon or 1–2 letters into a crisp 256×256 PNG (or JPEG fallback) under 256 KB.
    @MainActor static func render(_ choice: BadgeChoice) -> Data? {
        let swatch = BadgeSwatch.byId(choice.colorId)
        let view = BadgeArtwork(swatch: swatch, mode: choice.mode, symbol: choice.symbol, letters: choice.letters, side: 256)
        let renderer = ImageRenderer(content: view)
        renderer.scale = 1
        renderer.proposedSize = ProposedViewSize(width: 256, height: 256)
        guard let cg = renderer.cgImage else { return nil }
        let image = UIImage(cgImage: cg)
        if let png = image.pngData(), png.count <= 256 * 1024 { return png }
        return image.jpegData(compressionQuality: 0.9)
    }
}

/// Fast, zero-lag color + icon/letters customizer for a named agent.
/// Saves as a 256×256 PNG through the agent's synced avatar so it persists across handoffs, resets, and devices.
struct BadgeCustomizerSheet: View {
    @Environment(\.dismiss) private var dismiss
    let agentName: String
    let onSave: (Data) -> Void

    @State private var choice: BadgeChoice
    @State private var category: BadgeCategory = .all
    @State private var query = ""
    @State private var saving = false

    init(agentName: String, onSave: @escaping (Data) -> Void) {
        self.agentName = agentName
        self.onSave = onSave
        _choice = State(initialValue: BadgeChoice.load(for: agentName, defaultInitials: AgentAvatar.initials(agentName)))
    }

    private var swatch: BadgeSwatch { BadgeSwatch.byId(choice.colorId) }

    private var filteredIcons: [BadgeIcon] {
        BadgeIcon.filtered(category: category, query: query)
    }

    private var canSave: Bool {
        guard !saving else { return false }
        return choice.mode == .icon || !BadgeChoice.clampLetters(choice.letters).isEmpty
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 14) {
                previewHeader
                colorGrid
                if choice.mode == .icon {
                    iconPicker
                } else {
                    lettersEditor
                }
            }
            .padding(.horizontal, 16)
            .padding(.top, 10)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .background(Palette.ground.ignoresSafeArea())
            .navigationTitle("Customize badge")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") { save() }
                        .fontWeight(.semibold)
                        .disabled(!canSave)
                        .accessibilityIdentifier("save-badge")
                }
            }
        }
        #if os(macOS)
        .frame(minWidth: 460, minHeight: 560)
        #endif
    }

    private var previewHeader: some View {
        VStack(spacing: 12) {
            HStack(spacing: 14) {
                BadgeArtwork(swatch: swatch, mode: choice.mode, symbol: choice.symbol, letters: choice.letters, side: 64)
                    .clipShape(RoundedRectangle(cornerRadius: 64 * 0.3, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 64 * 0.3, style: .continuous).strokeBorder(.white.opacity(0.14), lineWidth: 1))
                VStack(alignment: .leading, spacing: 6) {
                    Text(agentName)
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                    // Mini inline chat preview so he sees legibility at real badge size (22pt).
                    HStack(spacing: 6) {
                        BadgeArtwork(swatch: swatch, mode: choice.mode, symbol: choice.symbol, letters: choice.letters, side: 22)
                            .clipShape(RoundedRectangle(cornerRadius: 22 * 0.3, style: .continuous))
                        Text(agentName)
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(Palette.soft)
                            .lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(12)
            .background(Palette.card, in: RoundedRectangle(cornerRadius: 18))

            Picker("Style", selection: $choice.mode) {
                Text("Icon").tag(BadgeMode.icon)
                Text("Letters").tag(BadgeMode.letters)
            }
            .pickerStyle(.segmented)
        }
    }

    private var colorGrid: some View {
        let cols = Array(repeating: GridItem(.flexible(), spacing: 8), count: 8)
        return LazyVGrid(columns: cols, spacing: 8) {
            ForEach(BadgeSwatch.all) { item in
                let selected = item.id == choice.colorId
                Button { choice.colorId = item.id } label: {
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(item.color)
                        .frame(height: 32)
                        .overlay {
                            if selected {
                                RoundedRectangle(cornerRadius: 10, style: .continuous)
                                    .strokeBorder(.white, lineWidth: 2.5)
                            }
                        }
                }
                .buttonStyle(.plain)
                .accessibilityLabel(item.name)
                .accessibilityAddTraits(selected ? .isSelected : [])
            }
        }
    }

    private var iconPicker: some View {
        VStack(spacing: 10) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(Palette.quiet).font(.system(size: 14))
                TextField("Search icons or roles", text: $query)
                    .font(.system(size: 15))
                    .foregroundStyle(Palette.ink)
                    #if os(iOS)
                    .textInputAutocapitalization(.never)
                    #endif
                    .autocorrectionDisabled()
                if !query.isEmpty {
                    Button { query = "" } label: {
                        Image(systemName: "xmark.circle.fill").foregroundStyle(Palette.quiet)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            .background(Palette.card, in: RoundedRectangle(cornerRadius: 12))

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(BadgeCategory.allCases) { cat in
                        let on = category == cat
                        Button {
                            category = cat
                        } label: {
                            Text(cat.rawValue)
                                .font(.system(size: 13, weight: .semibold))
                                .foregroundStyle(on ? Palette.ground : Palette.soft)
                                .padding(.horizontal, 12)
                                .frame(minHeight: 34)
                                .background(on ? Palette.ink : Palette.card, in: Capsule())
                                .contentShape(Capsule())
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("badge-category-\(cat.rawValue.lowercased())")
                        .accessibilityAddTraits(on ? .isSelected : [])
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 2)
            }
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, -16)

            let icons = filteredIcons
            if icons.isEmpty {
                VStack(spacing: 8) {
                    Text("No matching icons")
                        .font(.subheadline)
                        .foregroundStyle(Palette.quiet)
                    if category != .all {
                        Button("Search all categories") { category = .all }
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(Palette.signal)
                            .buttonStyle(.plain)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollViewReader { proxy in
                    ScrollView {
                        Color.clear.frame(height: 0).id("badge-icons-top")
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 48, maximum: 58), spacing: 8)], spacing: 8) {
                            ForEach(icons) { icon in
                                IconCell(symbol: icon.symbol, selected: choice.symbol == icon.symbol, accent: swatch.color, accentInk: swatch.ink) {
                                    choice.symbol = icon.symbol
                                }
                                .equatable()
                            }
                        }
                        .padding(.bottom, 16)
                    }
                    .scrollDismissesKeyboard(.interactively)
                    .onChange(of: category) { _, _ in proxy.scrollTo("badge-icons-top", anchor: .top) }
                    .onChange(of: query) { _, _ in proxy.scrollTo("badge-icons-top", anchor: .top) }
                }
            }
        }
    }

    private var lettersEditor: some View {
        VStack(spacing: 10) {
            TextField("AB", text: Binding(
                get: { choice.letters },
                set: { choice.letters = BadgeChoice.clampLetters($0) }
            ))
            .font(.system(size: 34, weight: .bold, design: .rounded))
            .multilineTextAlignment(.center)
            .foregroundStyle(Palette.ink)
            #if os(iOS)
            .textInputAutocapitalization(.characters)
            #endif
            .autocorrectionDisabled()
            .frame(width: 140, height: 64)
            .background(Palette.card, in: RoundedRectangle(cornerRadius: 16))
            .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Palette.raised, lineWidth: 1))
            .accessibilityIdentifier("badge-letters")

            Text("Up to 2 letters or characters")
                .font(.footnote)
                .foregroundStyle(Palette.quiet)
            Spacer(minLength: 0)
        }
        .padding(.top, 12)
    }

    private func save() {
        saving = true
        let current = choice
        guard let bytes = BadgeRenderer.render(current) else {
            saving = false
            return
        }
        current.save(for: agentName)
        onSave(bytes)
        dismiss()
    }
}

/// Lightweight equatable grid cell so scrolling 175+ icons stays locked at 120fps.
private struct IconCell: View, Equatable {
    nonisolated static func == (a: IconCell, b: IconCell) -> Bool {
        a.symbol == b.symbol && a.selected == b.selected && (!a.selected || a.accent == b.accent)
    }
    let symbol: String
    let selected: Bool
    let accent: Color
    let accentInk: Color
    let tap: () -> Void

    var body: some View {
        Button(action: tap) {
            Image(systemName: symbol)
                .font(.system(size: 20, weight: .semibold))
                .foregroundStyle(selected ? accentInk : Palette.ink)
                .frame(maxWidth: .infinity)
                .frame(height: 48)
                .background(selected ? accent : Palette.card, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(symbol)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
