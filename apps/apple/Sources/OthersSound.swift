import Foundation

/// What the app's audio session has done to other apps' sound (his music) and not yet undone. One place keeps
/// it, so whatever the app does next, the music is given back: played again if it was paused, loud again if it
/// was turned down. On the audio queue only (Voice).
enum OthersSound: String, Equatable {
    case untouched
    /// Still playing, quieter, under our voice.
    case turnedDown = "turned down"
    /// Stopped, for him to talk. Only the session that stopped it can tell its app to play again, and only by
    /// being let go as it is: once the session is set to play over other apps instead, that word is never sent.
    case paused

    /// The session went active: `mixes`, it plays over other apps; `ducks`, it turns them down meanwhile.
    func after(mixes: Bool, ducks: Bool) -> OthersSound {
        if !mixes || self == .paused { return .paused }
        return ducks ? .turnedDown : .untouched
    }

    /// Whether the session must be let go before it is set for what comes next. Paused music is given back the
    /// moment he has finished talking, before anything of ours is said: anything else set first would leave it
    /// paused for good.
    func givenBackFirst(listening: Bool) -> Bool { self == .paused && !listening }

    /// How long until letting go is tried again after it was refused `tries` times, or nil to stop trying. iOS
    /// refuses while any sound of ours is still running, which is over in a moment.
    static func again(after tries: Int) -> TimeInterval? {
        tries < 8 ? 0.5 : nil
    }
}
