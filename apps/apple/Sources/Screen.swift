import Combine
import Foundation
import Observation

// What the screens are drawn from, kept and changed part by part.
//
// The core says what the screens show as one description (`DeskView`). Publishing that whole made every
// screen that reads any of it work itself out again on every change, several times a second with many agents
// at work: the chat was laid out again because an agent in the list changed its status. This keeps the
// description and, when the core gives a newer one, tells only the screens that read a part that differs. A
// screen reads a part as before (`model.view.feed`); reading it is what makes it watch that part.

@dynamicMemberLookup
final class Screen: Observable, @unchecked Sendable {
    /// One part of the description: whether two descriptions differ in it, and telling who reads it.
    struct Part {
        let name: String
        let same: (DeskView, DeskView) -> Bool
        let will: (Screen) -> Void
        let did: (Screen) -> Void
    }

    private var now: DeskView
    private var avatarMap: [String: String]
    private let watched = ObservationRegistrar()
    /// Read with every part, and told only when the description differs in no part listed below: a part the
    /// list misses still reaches the screens (the tests keep the list whole, so this is never the way).
    private var rest: Int { 0 }

    private var count = 0
    /// Each description as it is put, for what is not a screen of SwiftUI's (the car's templates).
    let said: CurrentValueSubject<DeskView, Never>

    init(_ first: DeskView) {
        now = first
        avatarMap = Self.avatars(of: first)
        said = CurrentValueSubject(first)
    }

    /// Agent id -> "id|definedAs|avatar", updated only when an agent's identity or avatar version actually changes.
    /// Chat rows watch this instead of `rooms`/`workers` so frequent `doing` ticks never rebuild the message list.
    var avatars: [String: String] {
        watched.access(self, keyPath: \Screen.avatarMap)
        return avatarMap
    }

    private static func avatars(of view: DeskView) -> [String: String] {
        var map: [String: String] = [:]
        map.reserveCapacity(view.workers.count + 16)
        for room in view.rooms {
            for m in room.members {
                map[m.id] = "\(m.id)|\(m.definedAs ?? "")|\(m.avatar ?? "")"
            }
        }
        for w in view.workers {
            map[w.id] = "\(w.id)|\(w.agentCard.definedAs ?? "")|\(w.agentCard.avatar ?? "")"
        }
        return map
    }

    /// How many times the description changed in any part. A screen that asks the core for more than the
    /// description holds (an agent's newest lines) reads this, and so asks again whenever anything changed.
    var changes: Int {
        watched.access(self, keyPath: \Screen.count)
        return count
    }

    /// One part, watched by the screen that reads it. Changed here (the development pictures do), who reads
    /// that part is told.
    subscript<T>(dynamicMember part: WritableKeyPath<DeskView, T>) -> T {
        get {
            watched.access(self, keyPath: \Screen.[read: part])
            watched.access(self, keyPath: \Screen.rest)
            return now[keyPath: part]
        }
        set {
            watched.withMutation(of: self, keyPath: \Screen.[read: part]) { now[keyPath: part] = newValue }
            said.send(now)
        }
    }

    /// What a part is watched under.
    // Always by the same kind of key path (a writable one): two paths to one field of different kinds are not
    // equal, and who read by one would not be told by the other.
    private subscript<T>(read part: WritableKeyPath<DeskView, T>) -> T { now[keyPath: part] }

    /// The whole description, read without watching any of it.
    var all: DeskView { now }

    /// The core's newer description takes the place of the one kept. Only the screens that read a part that
    /// differs are told; the same description tells none. The names of the parts that differed.
    @discardableResult
    func put(_ next: DeskView) -> [String] {
        let changed = Self.parts.filter { !$0.same(now, next) }
        if changed.isEmpty {
            if now != next {
                watched.withMutation(of: self, keyPath: \Screen.rest) { now = next }
                said.send(next)
            }
            return []
        }
        let nextAvatars = Self.avatars(of: next)
        let avatarsChanged = nextAvatars != avatarMap
        for part in changed { part.will(self) }
        if avatarsChanged { watched.willSet(self, keyPath: \Screen.avatarMap) }
        watched.willSet(self, keyPath: \Screen.count)
        now = next
        if avatarsChanged { avatarMap = nextAvatars }
        count += 1
        watched.didSet(self, keyPath: \Screen.count)
        if avatarsChanged { watched.didSet(self, keyPath: \Screen.avatarMap) }
        for part in changed { part.did(self) }
        said.send(next)
        return changed.map(\.name)
    }

    private static func part<T: Equatable>(_ name: String, _ path: WritableKeyPath<DeskView, T>) -> Part {
        Part(
            name: name,
            same: { $0[keyPath: path] == $1[keyPath: path] },
            will: { $0.watched.willSet($0, keyPath: \Screen.[read: path]) },
            did: { $0.watched.didSet($0, keyPath: \Screen.[read: path]) }
        )
    }

    /// Every part of the description (ScreenTests holds this to the description's own fields).
    static let parts: [Part] = [
        part("mic", \.mic),
        part("calling", \.calling),
        part("banners", \.banners),
        part("latest", \.latest),
        part("paired", \.paired),
        part("demo", \.demo),
        part("online", \.online),
        part("connecting", \.connecting),
        part("noAgents", \.noAgents),
        part("near", \.near),
        part("unreachable", \.unreachable),
        part("feed", \.feed),
        part("rooms", \.rooms),
        part("pinned", \.pinned),
        part("listed", \.listed),
        part("unread", \.unread),
        part("waitingOnYou", \.waitingOnYou),
        part("badge", \.badge),
        part("severalComputers", \.severalComputers),
        part("unreadElsewhere", \.unreadElsewhere),
        part("poked", \.poked),
        part("quick", \.quick),
        part("sending", \.sending),
        part("takes", \.takes),
        part("stations", \.stations),
        part("colours", \.colours),
        part("mainComputer", \.mainComputer),
        part("chooseMain", \.chooseMain),
        part("uploads", \.uploads),
        part("held", \.held),
        part("asking", \.asking),
        part("intents", \.intents),
        part("commands", \.commands),
        part("mentions", \.mentions),
        part("focus", \.focus),
        part("opening", \.opening),
        part("stoppable", \.stoppable),
        part("stopping", \.stopping),
        part("agentMenu", \.agentMenu),
        part("teamMenu", \.teamMenu),
        part("archived", \.archived),
        part("hidden", \.hidden),
        part("links", \.links),
        part("workers", \.workers),
        part("dormant", \.dormant),
        part("behind", \.behind),
        part("poking", \.poking),
        part("agentsOpen", \.agentsOpen),
        part("whole", \.whole),
        part("videos", \.videos),
        part("files", \.files),
        part("working", \.working),
        part("live", \.live),
        part("newAgent", \.newAgent),
        part("tools", \.tools),
        part("cannotReach", \.cannotReach),
        part("update", \.update),
        part("noWayIn", \.noWayIn),
        part("unstarted", \.unstarted),
        part("composer", \.composer),
        part("micReadying", \.micReadying),
        part("micOpens", \.micOpens),
        part("settings", \.settings),
        part("tile", \.tile),
        part("context", \.context),
        part("reach", \.reach),
        part("thread", \.thread),
        part("builder", \.builder),
    ]
}
