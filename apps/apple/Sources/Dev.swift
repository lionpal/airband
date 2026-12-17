import Foundation

/// The switches a development build is launched with (`-airband.devPage chat`, for a screenshot or a script that
/// cannot tap). The one place they are read: a release build has none, and every one reads as unset.
enum Dev {
    #if DEBUG
    static func flag(_ name: String) -> Bool { UserDefaults.standard.bool(forKey: "airband." + name) }
    static func text(_ name: String) -> String? { UserDefaults.standard.string(forKey: "airband." + name) }
    static func number(_ name: String) -> Int { UserDefaults.standard.integer(forKey: "airband." + name) }
    static func list(_ name: String) -> [String]? { UserDefaults.standard.stringArray(forKey: "airband." + name) }
    /// His lines keep their parts apart for a UI test to find (`-airband.devPicture`), where VoiceOver reads each
    /// as one.
    static let apart = text("devPicture") != nil
    #else
    static func flag(_ name: String) -> Bool { false }
    static func text(_ name: String) -> String? { nil }
    static func number(_ name: String) -> Int { 0 }
    static func list(_ name: String) -> [String]? { nil }
    static let apart = false
    #endif
}

/// Development only: `-airband.devTimings YES` logs each step of opening the app, and the newest message each time
/// a newer one is drawn, by id, for tools/e2e-reopen.py to time. Nothing he or an agent said is logged.
enum Timings {
    static let on = Dev.flag("devTimings")
    static func mark(_ step: String) {
        if on { NSLog("airband dev: timing \(step)") }
    }
    /// When this process was started, in milliseconds since 1970, as the system keeps it: logged once, as
    /// `exec <ms>`, so a script can tell the time the system takes to start the app from the time it runs.
    static func markStart() {
        guard on else { return }
        var info = kinfo_proc()
        var size = MemoryLayout<kinfo_proc>.stride
        var name: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()]
        guard sysctl(&name, 4, &info, &size, nil, 0) == 0 else { return }
        let began = info.kp_proc.p_starttime
        mark("exec \(Int64(began.tv_sec) * 1000 + Int64(began.tv_usec) / 1000)")
    }
}

/// Small in-memory ring buffer of recent app, audio, and CarPlay events (no message text or secrets),
/// included when copying logs from Settings or Connection.
enum AppLog {
    static let limit = 100
    private static let lock = NSLock()
    private static var entries: [String] = []
    private static let formatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(secondsFromGMT: 0)
        f.dateFormat = "HH:mm:ss.SSS'Z'"
        return f
    }()

    static func add(_ category: String, _ message: String) {
        let now = Date()
        lock.lock()
        let line = "\(formatter.string(from: now)) [\(category)] \(message)"
        entries.append(line)
        if entries.count > limit {
            entries.removeFirst(entries.count - limit)
        }
        lock.unlock()
    }

    static func recent() -> [String] {
        lock.lock()
        defer { lock.unlock() }
        return entries
    }
}
