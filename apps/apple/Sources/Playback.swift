import Foundation

/// One narration, from the first PCM to the (possibly empty) final part. Only the
/// audio queue changes it. The render callback signals its own buffer and nothing else.
final class Playback {
    private(set) var tail: DispatchSemaphore?
    private(set) var ended = false
    private(set) var failure: String?

    func nextBuffer() -> DispatchSemaphore {
        let done = DispatchSemaphore(value: 0)
        tail = done
        return done
    }

    /// Keep the first outcome even if stopping the player fires its callbacks.
    func end(_ why: String? = nil) {
        guard !ended else { return }
        ended = true
        failure = why
        tail?.signal()
    }
}
