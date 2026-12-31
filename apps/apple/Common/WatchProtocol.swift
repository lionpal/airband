import Foundation
import SwiftUI

/// Shared wire schema between the iPhone companion bridge (`Sources/WatchBridge.swift`) and the watchOS app
/// (`Watch/`), matching `crates/airband-radio/src/desk/watch.rs` (`WatchSnapshot` v1).
enum WatchWire {
    static let snapshotKey = "snapshot"
    static let commandKey = "command"
    static let audioReKey = "re"
    static let audioAgentKey = "agent"
    static let openMessageActivityType = "dev.airband.app.open-message"
    static let activityAgentKey = "agent"
    static let activityMessageKey = "message"
}

enum WatchCardKind: String, Codable, Equatable {
    case permission
    case question
    case stalled
    case update
}

enum WatchDoubleTap: Codable, Equatable {
    case allow
    case confirm
    case option(index: UInt32)
    case yourCall
    case reply
    case poke

    private enum CodingKeys: String, CodingKey {
        case kind, index
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .kind) {
        case "allow": self = .allow
        case "confirm": self = .confirm
        case "option": self = .option(index: try c.decode(UInt32.self, forKey: .index))
        case "your_call": self = .yourCall
        case "poke": self = .poke
        default: self = .reply
        }
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .allow: try c.encode("allow", forKey: .kind)
        case .confirm: try c.encode("confirm", forKey: .kind)
        case .option(let index):
            try c.encode("option", forKey: .kind)
            try c.encode(index, forKey: .index)
        case .yourCall: try c.encode("your_call", forKey: .kind)
        case .reply: try c.encode("reply", forKey: .kind)
        case .poke: try c.encode("poke", forKey: .kind)
        }
    }
}

struct WatchCard: Codable, Equatable, Identifiable {
    let id: String
    let agentId: String
    let callsign: String
    let badge: String
    let colour: UInt8?
    let kind: WatchCardKind
    /// Layer 1: concise above-the-fold preview (action-first for permissions, question-first for questions,
    /// sentence-clipped for updates).
    let preview: String
    /// Layer 2: full cleaned short summary for Digital Crown scrolling and Read Aloud.
    let fullShort: String
    let truncated: Bool
    /// Layer 3: true when the tower has a longer detailed message to open on iPhone via Handoff.
    let hasMoreOnPhone: Bool
    let options: [String]
    let recommended: UInt32?
    let multiple: Bool
    let alwaysLabel: String?
    let doubleTap: WatchDoubleTap
    let at: UInt64

    enum CodingKeys: String, CodingKey {
        case id
        case agentId = "agent_id"
        case callsign, badge, colour, kind, preview
        case fullShort = "full_short"
        case truncated
        case hasMoreOnPhone = "has_more_on_phone"
        case options, recommended, multiple
        case alwaysLabel = "always_label"
        case doubleTap = "double_tap"
        case at
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        agentId = try c.decode(String.self, forKey: .agentId)
        callsign = try c.decode(String.self, forKey: .callsign)
        badge = try c.decode(String.self, forKey: .badge)
        colour = try c.decodeIfPresent(UInt8.self, forKey: .colour)
        kind = try c.decode(WatchCardKind.self, forKey: .kind)
        preview = try c.decode(String.self, forKey: .preview)
        fullShort = try c.decode(String.self, forKey: .fullShort)
        truncated = try c.decodeIfPresent(Bool.self, forKey: .truncated) ?? false
        hasMoreOnPhone = try c.decodeIfPresent(Bool.self, forKey: .hasMoreOnPhone) ?? false
        options = try c.decodeIfPresent([String].self, forKey: .options) ?? []
        recommended = try c.decodeIfPresent(UInt32.self, forKey: .recommended)
        multiple = try c.decodeIfPresent(Bool.self, forKey: .multiple) ?? false
        alwaysLabel = try c.decodeIfPresent(String.self, forKey: .alwaysLabel)
        doubleTap = try c.decode(WatchDoubleTap.self, forKey: .doubleTap)
        at = try c.decodeIfPresent(UInt64.self, forKey: .at) ?? 0
    }
}

struct WatchWhoGuess: Codable, Equatable, Identifiable {
    let id: String
    let callsign: String
    let badge: String
    let colour: UInt8?
}

struct WatchWhoFor: Codable, Equatable {
    let text: String
    let all: Bool
    let guesses: [WatchWhoGuess]
}

struct WatchAgent: Codable, Equatable, Identifiable {
    let id: String
    let callsign: String
    let badge: String
    let colour: UInt8?
    let state: String
    let doing: String?
    let subagents: UInt32
    let reaches: Bool
    let canStop: Bool

    enum CodingKeys: String, CodingKey {
        case id, callsign, badge, colour, state, doing, subagents, reaches
        case canStop = "can_stop"
    }
}

struct WatchSnapshot: Codable, Equatable {
    let v: UInt32
    let online: Bool
    let paired: Bool
    let calling: Bool
    let poking: String
    let stalledCount: UInt32
    let asking: WatchWhoFor?
    let cards: [WatchCard]
    let agents: [WatchAgent]
    let updatedAt: UInt64

    enum CodingKeys: String, CodingKey {
        case v, online, paired, calling, poking
        case stalledCount = "stalled_count"
        case asking, cards, agents
        case updatedAt = "updated_at"
    }

    static let empty = WatchSnapshot(
        v: 1,
        online: false,
        paired: false,
        calling: false,
        poking: "idle",
        stalledCount: 0,
        asking: nil,
        cards: [],
        agents: [],
        updatedAt: 0
    )
}

/// Commands sent from the Watch app to the iPhone companion bridge (`WatchBridge`).
enum WatchCommand: Codable, Equatable {
    case refresh
    case tap(messageId: String, action: String, index: UInt32?)
    case sendText(text: String, re: String?, agent: String?)
    case pokeAgent(agentId: String)
    case pokeAll
    case stopAgent(agentId: String)
    case choose(agentId: String)
    case chooseAll
    case dropAsk
    case readAloud(messageId: String)
    case stopReading
    case setCallMode(on: Bool)
    case openOnPhone(agentId: String, messageId: String?)
}

/// Pure SwiftUI colors shared by iOS and watchOS without requiring UIKit.
enum WatchColours {
    static let ground = Color(red: 0.043, green: 0.043, blue: 0.047)
    static let ink = Color(red: 0.957, green: 0.957, blue: 0.941)
    static let signal = Color(red: 0.24, green: 0.86, blue: 0.59)
    static let ask = Color(red: 0.96, green: 0.77, blue: 0.32)
    static let danger = Color(red: 0.94, green: 0.33, blue: 0.31)
    static let card = Color(red: 0.095, green: 0.106, blue: 0.110)
    static let raised = Color(red: 0.165, green: 0.176, blue: 0.184)
    static let soft = Color(red: 0.76, green: 0.76, blue: 0.75)

    private static let teams: [(Double, Double, Double)] = [
        (0.224, 0.529, 0.898), (0.851, 0.349, 0.149), (0.565, 0.522, 0.914),
        (0.835, 0.318, 0.506), (0.788, 0.522, 0.0), (0.098, 0.620, 0.439),
    ]
    private static let none: (Double, Double, Double) = (0.557, 0.557, 0.576)

    static func team(_ place: UInt8?) -> Color {
        let c = place.map { teams[Int($0) % teams.count] } ?? none
        return Color(red: c.0, green: c.1, blue: c.2)
    }
}
