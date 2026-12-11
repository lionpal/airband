// Development only: `-airband.devShot <folder>` lets a script that cannot capture the screen have the app draw its
// own windows into PNG files there, each time it is sent SIGUSR1 (`kill -USR1 <pid>`), with the app's memory as
// the system counts it logged beside them. `-airband.devListen <model folder>` has the listening model hear a
// second of silence a few seconds after launch, so the memory can be read with the model loaded, and after it is
// let go (`-airband.devKeepFor <seconds>` makes that sooner). A release build has none of it.
#if DEBUG
import AppKit

enum DevShot {
    private static var source: DispatchSourceSignal?
    private static var taken = 0

    @MainActor static func listen() {
        if let model = Dev.text("devListen") { hearOnce(model) }
        guard let folder = Dev.text("devShot") else { return }
        signal(SIGUSR1, SIG_IGN)
        let s = DispatchSource.makeSignalSource(signal: SIGUSR1, queue: .main)
        s.setEventHandler { take(into: folder) }
        s.resume()
        source = s
    }

    private static func take(into folder: String) {
        taken += 1
        // the window and any sheet over it, each drawn by itself
        let windows = NSApp.windows.filter { $0.isVisible && $0.frame.width > 200 }
        for (i, window) in windows.enumerated() {
            guard let view = window.contentView?.superview ?? window.contentView, let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { continue }
            view.cacheDisplay(in: view.bounds, to: rep)
            let file = URL(fileURLWithPath: folder).appendingPathComponent("shot-\(taken)-\(i).png")
            try? rep.representation(using: .png, properties: [:])?.write(to: file)
        }
        NSLog("airband dev: shot %d, footprint %.1f MB", taken, footprint())
    }

    @MainActor private static func hearOnce(_ folder: String) {
        let ears = RadioModel.shared.ownListening
        DispatchQueue.global(qos: .userInitiated).asyncAfter(deadline: .now() + 5) {
            NSLog("airband dev: loading the listening model, footprint %.1f MB", footprint())
            let began = Date()
            // a second of silence, or `-airband.devListenWav <file>`: a 16 kHz 16-bit mono recording (in the app's own
            // folders: the sandbox reads nothing else), whose words are logged
            let wav = Dev.text("devListenWav").flatMap { try? Data(contentsOf: URL(fileURLWithPath: $0)) }
            let heard = ears.hear(folder: folder, pcm: wav.map { $0.dropFirst(44) } ?? Data(count: 32000))
            NSLog("airband dev: the listening model heard (%@) in %.1f s, footprint %.1f MB", heard == nil ? "failed" : "ok", Date().timeIntervalSince(began), footprint())
            if wav != nil {
                // and in a file beside the recording: a Mac's log keeps an app's own words private
                let words = heard.flatMap { String(data: $0, encoding: .utf8) } ?? "(failed)"
                let line = String(format: "%.1f s, %.0f MB: %@\n", Date().timeIntervalSince(began), footprint(), words)
                try? line.write(toFile: NSTemporaryDirectory() + "heard.txt", atomically: true, encoding: .utf8)
            }
        }
    }

    /// The app's memory as the system counts it against the app.
    static func footprint() -> Double {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<integer_t>.size)
        let got = withUnsafeMutablePointer(to: &info) { $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) } }
        return got == KERN_SUCCESS ? Double(info.phys_footprint) / 1_048_576 : 0
    }
}
#endif
