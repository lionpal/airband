// The listening model this app runs itself, on the Neural Engine: a recording (16 kHz, 16-bit, mono) turned into
// words. The core decides when it runs and what comes of it; this only runs it.
#if canImport(CoreAI)
import CoreAI
#endif
import Foundation
import PhononCoreML

final class NeuralEngineListening: @unchecked Sendable {
    /// The engine's name, as a model's row in the catalogue gives it (`engine`). The row and this name are one contract.
    static let name = "phonon-coreml"

    /// What a model got ready on this phone was got ready for: the build of the system ("23A341") and this
    /// app's own build. Core ML's compiled models are kept for one build of the system, and an update of the
    /// system or of the app can drop them: then the first use compiled them again, minutes with his words
    /// waiting behind it and nothing shown, where getting it ready again shows its progress.
    /// From iOS 27 a model got ready through Core AI says what it was got ready for in an earlier run, for as long
    /// as Core AI still has that work in its cache ([`CoreAIListening.preparedFor`]): an update of the app alone
    /// then leaves it ready.
    static let preparedFor: String = {
        let fresh = systemBuild + " app " + appBuild
        #if canImport(CoreAI)
        if #available(iOS 27, macOS 27, *), let kept = CoreAIListening.preparedFor(systemBuild: systemBuild, appBuild: appBuild) { return kept }
        #endif
        return fresh
    }()

    /// This app's own build ("138").
    static let appBuild: String = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? ""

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

    /// How long a model stays loaded after it last heard him, or nil to keep it for as long as the app runs. The
    /// phone keeps it: iOS takes the memory back from an app in the background itself. A Mac app is never made
    /// to, and a loaded model is most of its memory, so on a Mac it is let go after a quiet while and loaded again
    /// as the microphone next opens ([`warm`]).
    private let keepFor: TimeInterval?

    init(options: Transcriber.Options, keepFor: TimeInterval? = nil, steps: @escaping (_ folder: String, _ done: Int, _ of: Int) -> Void) {
        self.options = options
        self.keepFor = keepFor
        self.steps = steps
    }

    /// One model, run one thing at a time.
    private final class Slot {
        let lock = NSLock()
        var model: Hearing?
        /// One more each time it is used: a release planned before a later use is not carried out.
        var uses = 0
    }
    /// By the folder each model is in, each with a lock of its own.
    private var slots: [String: Slot] = [:]
    private let lock = NSLock()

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
            defer { releaseLater(slot, folder) }
            let samples: [Float] = pcm.withUnsafeBytes { raw in raw.bindMemory(to: Int16.self).map { Float($0) / 32768 } }
            // what Core ML hands back for the run goes as the run ends: the core's thread has no pool of its own to
            // let go of it, and holds it while he goes on talking
            return try autoreleasepool { Data(try model.words(samples).utf8) }
        } catch {
            let e = error as NSError
            NSLog("airband: the listening model failed: \(e.domain) \(e.code)")
            return nil
        }
    }

    /// Load again, off the caller's thread, each model that was let go after a quiet while: the microphone is
    /// opening, and his first words then wait for no load. Nothing for one that is loaded, or never was.
    func warm() {
        guard keepFor != nil else { return }
        lock.lock()
        let all = slots
        lock.unlock()
        for (folder, slot) in all {
            DispatchQueue.global(qos: .userInitiated).async {
                slot.lock.lock()
                defer { slot.lock.unlock() }
                guard slot.model == nil else { return }
                slot.model = try? self.load(folder)
                self.releaseLater(slot, folder)
            }
        }
    }

    /// Let the model go once it has gone unused for `keepFor`. Under the slot's lock.
    private func releaseLater(_ slot: Slot, _ folder: String) {
        guard let keepFor else { return }
        slot.uses += 1
        let use = slot.uses
        DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + keepFor) {
            slot.lock.lock()
            defer { slot.lock.unlock() }
            guard slot.uses == use, slot.model != nil else { return }
            slot.model = nil
            // what it held is given back to the system now, not when the system next runs short
            malloc_zone_pressure_relief(nil, 0)
            NSLog("airband: the listening model was let go after %d s unused", Int(keepFor))
        }
    }

    private func slot(_ folder: String) -> Slot {
        lock.lock()
        defer { lock.unlock() }
        if let slot = slots[folder] { return slot }
        let slot = Slot()
        slots[folder] = slot
        return slot
    }

    private func load(_ folder: String) throws -> Hearing {
        #if canImport(CoreAI)
        if #available(iOS 27, macOS 27, *), let data = try? Data(contentsOf: URL(fileURLWithPath: folder).appendingPathComponent("manifest.json")),
           let manifest = try? JSONDecoder().decode(Manifest.self, from: data), let asset = CoreAIListening.asset(in: URL(fileURLWithPath: folder), manifest: manifest) {
            return try loadCoreAI(folder, asset: asset)
        }
        CoreAIRecord.forget()
        #endif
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
        return model
    }

    #if canImport(CoreAI)
    /// The model through Core AI ([`CoreAIListening`]), from its form at `asset`. What Core AI made for it the
    /// first time is in its cache: then this is seconds. When it is not, it is made now (minutes, the first time on
    /// this phone and after an update of the system), and kept (`.persistent`: not thrown away when the phone needs
    /// room). Logged: how long each part took, and whether Core AI had kept its work. Never his words.
    @available(iOS 27, macOS 27, *)
    private func loadCoreAI(_ folder: String, asset: URL) throws -> Hearing {
        steps(folder, 0, 1)
        let began = Date()
        let found = CoreAIListening.cached(asset)
        let looked = Date().timeIntervalSince(began)
        let model: AIModel
        if let found {
            model = found
        } else {
            model = try CoreAIListening.wait { try await AIModel.specialize(contentsOf: asset, options: CoreAIListening.options, cachePolicy: .persistent) }
        }
        let specialized = Date().timeIntervalSince(began) - looked
        let transcriber = try CoreAITranscriber(bundle: URL(fileURLWithPath: folder), model: model, singleShotMax: options.singleShotMaxSeconds ?? 15)
        let loaded = Date().timeIntervalSince(began) - looked - specialized
        // the 15 s encoder first, which hears anything; he can talk once it has run
        let first = try transcriber.warm(15)
        let ready = Date().timeIntervalSince(began)
        NSLog("airband: the listening model (Core AI, %@) was ready in %.1f s: cache %@ (looked %.2f s), %@ %.1f s, functions loaded %.1f s, 15 s encoder's first run %.1f s", asset.pathExtension, ready, found == nil ? "miss" : "hit", looked, found == nil ? "specialized" : "loaded", specialized, loaded, first)
        CoreAIRecord.keep(asset: asset, systemBuild: Self.systemBuild, appBuild: Self.appBuild, preparedFor: Self.preparedFor)
        steps(folder, 1, 1)
        // the smaller ones, which only make short recordings quicker, run once while he talks; until each has,
        // the 15 s one hears what it would have
        DispatchQueue.global(qos: .utility).async {
            for s in transcriber.functionSeconds where s != 15 {
                do {
                    NSLog("airband: the listening model's %d s encoder (Core AI) first ran in %.1f s", s, try transcriber.warm(s))
                } catch {
                    let e = error as NSError
                    NSLog("airband: the listening model's %d s encoder (Core AI) failed: %@ %d", s, e.domain, e.code)
                }
            }
        }
        return transcriber
    }
    #endif
}

/// A listening model loaded, whichever way it runs: a recording (16 kHz mono, -1...1) in, its words out.
protocol Hearing: AnyObject {
    func words(_ wave: [Float]) throws -> String
}

extension Transcriber: Hearing {
    func words(_ wave: [Float]) throws -> String { try transcribe(wave).text }
}

#if canImport(CoreAI)
@available(iOS 27, macOS 27, *)
extension CoreAITranscriber: Hearing {
    func words(_ wave: [Float]) throws -> String { try transcribe(wave) }
}
#endif
