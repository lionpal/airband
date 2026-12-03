// The listening model this app runs itself, on the Neural Engine: a recording (16 kHz, 16-bit, mono) turned into
// words. The core decides when it runs and what comes of it; this only runs it.
import Foundation
import PhononCoreML

final class NeuralEngineListening: @unchecked Sendable {
    /// The engine's name, as a model's row in the catalogue gives it (`engine`). The row and this name are one contract.
    static let name = "phonon-coreml"

    /// What a model got ready on this phone was got ready for: the build of the system ("23A341") and this
    /// app's own build. Core ML's compiled models are kept for one build of the system, and an update of the
    /// system or of the app can drop them: then the first use compiled them again, minutes with his words
    /// waiting behind it and nothing shown, where getting it ready again shows its progress.
    static let preparedFor: String = systemBuild + " app " + (Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "")

    /// The build of the system this runs on ("23A341").
    static let systemBuild: String = {
        var size = 0
        sysctlbyname("kern.osversion", nil, &size, nil, 0)
        var build = [CChar](repeating: 0, count: max(size, 1))
        sysctlbyname("kern.osversion", &build, &size, nil, 0)
        return String(cString: build)
    }()

    /// How every model is run: on which of the phone's processors, with which of its encoders.
    private let options: Transcriber.Options

    /// The phone's way: on the Neural Engine, with the encoders the package gives a phone (up to 15 s each; a
    /// longer recording is heard in windows of them). `tools/phonon-live` runs this same file on a Mac with the
    /// phone's encoders stated, on the GPU or the Neural Engine.
    static var onPhone: Transcriber.Options {
        var o = Transcriber.Options()
        o.computeUnits = .cpuAndNeuralEngine
        // One window up to just under 15 s. The package's own rule for a phone takes up to 15.0 s in one, and
        // a recording of 14.98 to 15 s then needs more frames than its 15 s encoder holds: it fails
        // (PhononCoreML error 4, met by tools/phonon-live.sh as his words passed 15 s). A longer recording is
        // cut into windows that keep inside it, by the package's rule for those: 15 s less 400 samples.
        o.singleShotMaxSeconds = 15 - 400.0 / 16000
        return o
    }

    /// Told, as a model is got ready, how many of its encoders are loaded (by the folder it is in): once it is
    /// known how many there are, then as each is done. The app tells the core; a tool on a Mac, nobody.
    private let steps: (String, Int, Int) -> Void

    init(options: Transcriber.Options, steps: @escaping (_ folder: String, _ done: Int, _ of: Int) -> Void) {
        self.options = options
        self.steps = steps
    }

    /// One model, run one thing at a time.
    private final class Slot {
        let lock = NSLock()
        var model: Transcriber?
    }
    /// By the folder each model is in, each with a lock of its own.
    private var slots: [String: Slot] = [:]
    private let lock = NSLock()

    /// The same model on the GPU, for hearing him while it is got ready for the Neural Engine ([`meanwhile`]).
    /// Its lock is its own, never the Neural Engine slot's, which getting it ready holds for minutes.
    private final class Meanwhile {
        let lock = NSLock()
        var model: Transcriber?
        /// The Neural Engine's copy is loaded: this one is not needed again, and is not loaded again.
        var done = false
    }
    /// By the folder each model is in.
    private var meanwhiles: [String: Meanwhile] = [:]

    /// The words in `pcm`, or nothing when the model could not be loaded or run (why is logged, by its code; never
    /// his words or his sound). The first call for a folder loads the model's 15 s encoder ([`load`]): Core ML
    /// prepares it for this phone's Neural Engine the first time after each install or update of the app, minutes
    /// of work, which the core has done when it gets the model ready, and never while he is talking. After that
    /// a load is a moment.
    func hear(folder: String, pcm: Data) -> Data? {
        let slot = self.slot(folder)
        slot.lock.lock()
        defer { slot.lock.unlock() }
        do {
            let model = try slot.model ?? load(folder)
            slot.model = model
            let samples: [Float] = pcm.withUnsafeBytes { raw in raw.bindMemory(to: Int16.self).map { Float($0) / 32768 } }
            return Data(try model.transcribe(samples).text.utf8)
        } catch {
            let e = error as NSError
            NSLog("airband: the listening model failed: \(e.domain) \(e.code)")
            return nil
        }
    }

    /// The words in `pcm` heard on the GPU, while the model in `folder` is still being got ready for the Neural
    /// Engine (minutes after every update of the app, as Core ML throws its work for the Neural Engine away):
    /// nothing waits for that here. Nothing once the Neural Engine's copy is loaded, or when this could not load
    /// or run it (why is logged, by its code; never his words or his sound). The GPU's copy is loaded on first
    /// use, 15 s encoder only, and let go once the Neural Engine's is loaded, so the two are not kept together.
    func meanwhile(folder: String, pcm: Data) -> Data? {
        let meanwhile = self.meanwhile(folder)
        meanwhile.lock.lock()
        defer { meanwhile.lock.unlock() }
        if meanwhile.done { return nil }
        do {
            let model: Transcriber
            if let loaded = meanwhile.model {
                model = loaded
            } else {
                var options = self.options
                options.computeUnits = .cpuAndGPU
                options.functions = [15]
                options.eagerFunctions = [15]
                options.backgroundLoad = false
                let began = Date()
                model = try Transcriber(bundle: URL(fileURLWithPath: folder), options: options)
                meanwhile.model = model
                NSLog("airband: the listening model was loaded on the GPU in \(Int(Date().timeIntervalSince(began) * 1000)) ms")
            }
            let samples: [Float] = pcm.withUnsafeBytes { raw in raw.bindMemory(to: Int16.self).map { Float($0) / 32768 } }
            let began = Date()
            let words = try model.transcribe(samples).text
            // how long it took for how much sound, never what was heard
            NSLog("airband: the listening model heard \(pcm.count / 32000) s on the GPU in \(Int(Date().timeIntervalSince(began) * 1000)) ms")
            return Data(words.utf8)
        } catch {
            let e = error as NSError
            NSLog("airband: the listening model failed on the GPU: \(e.domain) \(e.code)")
            return nil
        }
    }

    private func meanwhile(_ folder: String) -> Meanwhile {
        lock.lock()
        defer { lock.unlock() }
        if let meanwhile = meanwhiles[folder] { return meanwhile }
        let meanwhile = Meanwhile()
        meanwhiles[folder] = meanwhile
        return meanwhile
    }

    /// The Neural Engine's copy of the model in `folder` is loaded: the GPU's is let go, once what it is hearing
    /// now is heard.
    private func letGoOfMeanwhile(_ folder: String) {
        let meanwhile = self.meanwhile(folder)
        meanwhile.lock.lock()
        meanwhile.done = true
        meanwhile.model = nil
        meanwhile.lock.unlock()
    }

    private func slot(_ folder: String) -> Slot {
        lock.lock()
        defer { lock.unlock() }
        if let slot = slots[folder] { return slot }
        let slot = Slot()
        slots[folder] = slot
        return slot
    }

    private func load(_ folder: String) throws -> Transcriber {
        // The 15 s encoder first, alone: it hears a recording of any length (up to 15 s in one go, longer ones in
        // windows of it), so he can talk once it is loaded. The smaller ones, which only make short recordings
        // quicker, are loaded after it on a queue of the package's own while he talks; until each is, the 15 s one
        // hears what it would have (the words are the same). Core ML's work for the Neural Engine is thrown away
        // with every update of the app, and each encoder is minutes of it, so this is the wait he has after an
        // update: one encoder's, not three. That one step is all the core is told of.
        var options = self.options
        options.eagerFunctions = [15]
        options.backgroundLoad = true
        steps(folder, 0, 1)
        let began = Date()
        let model = try Transcriber(bundle: URL(fileURLWithPath: folder), options: options)
        // An encoder's first run also takes a second or two more than any after it (tools/phonon-live.sh measured
        // 1.1 to 1.8 s on a Mac's Neural Engine): run once here, on a quiet tone just shorter than it, so his
        // first words do not pay it (silence is skipped without running anything)
        let tone = (0..<Int((15 - 0.5) * 16000)).map { Float(sin(Double($0) * 0.07)) * 0.01 }
        _ = try model.transcribe(tone)
        // how long it took, never what was heard: a second or so means the system had kept its work
        NSLog("airband: the listening model's 15 s encoder was ready in \(Int(Date().timeIntervalSince(began))) s")
        steps(folder, 1, 1)
        letGoOfMeanwhile(folder)
        return model
    }
}
