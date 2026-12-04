// The hints: each says one thing, where it helps, and goes for good once he has used what it is about.
import SwiftUI

enum Hints {
    /// Where his words will show, while he talks to nobody in particular and has said nothing yet.
    static let nameAnAgent = "Hint: say an agent\u{2019}s name to talk to it directly"
    /// The task in the example under it, with one of his agents' names.
    static let exampleTask = "check the tests"
    static func example(_ name: String) -> String { "e.g. \u{201C}\(name), \(exampleTask)\u{201D}" }
    /// The same place with no agent to name: what he says starts one.
    static let startOne = "Hint: say what to work on, and where"
    /// The example under it. None until the tower can make a folder or clone a repository from his words
    /// (feat/projects); then `"e.g. \u{201C}clone github.com/you/app and fix the sign-in\u{201D}"`.
    static let startExample: String? = nil
    /// From the speaker button, once, after his first message is answered, while he has not used it lately.
    static let speaker = "Hint: turn on the speaker and airband reads you what matters, hands-free"
    /// The empty chat of everyone, with a computer paired and no agents.
    static let noAgents = "Start an agent and talk to it hands-free."
    static let newAgent = "New agent"

    // MARK: when each is shown

    /// How many turns at the microphone he has spoken in with the hint up: after a few he knows it.
    private static let micTurnsKey = "airband.hint.micTurns"
    private static let micTurnsEnough = 3
    static var micHintDue: Bool { UserDefaults.standard.integer(forKey: micTurnsKey) < micTurnsEnough }
    static func spokeWithMicHint() { UserDefaults.standard.set(UserDefaults.standard.integer(forKey: micTurnsKey) + 1, forKey: micTurnsKey) }

    /// When he last had the speaker on, and when the hint for it was last shown (seconds since 1970; 0 for never).
    private static let speakerUsedKey = "airband.speaker.used"
    private static let speakerHintedKey = "airband.speaker.hinted"
    /// Not used for this long counts as not used.
    private static let speakerForgotten: TimeInterval = 30 * 24 * 3600
    static var speakerHintDue: Bool {
        let d = UserDefaults.standard
        let used = d.double(forKey: speakerUsedKey), hinted = d.double(forKey: speakerHintedKey)
        let lately = used > 0 && Date().timeIntervalSince1970 - used < speakerForgotten
        return !lately && hinted <= used
    }
    static func speakerHinted() { UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: speakerHintedKey) }
    static func speakerUsed() { UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: speakerUsedKey) }
    /// When this run of the app began, in milliseconds since 1970, as messages are timed: his messages since then
    /// are the ones a reply can be to.
    static let since = UInt64(Date().timeIntervalSince1970 * 1000)
}
