// The listening model through Core AI, from iOS 27 (and macOS 27): the same model, its encoder in Core AI's own
// form (`.aimodel`, made op for op from the Core ML program by tools/coreai/export_aimodel.py), the rest as the
// Core ML way does it (PhononCoreML's mel, its decoder, its windows). Used only when the model's folder holds that
// form; without it, and before iOS 27, the model runs through Core ML as it always has.
//
// Why: Core ML's work for the Neural Engine is thrown away with every update of the app, minutes each time before
// he can talk. Core AI keeps what it made for a model (its specialization) in a cache of its own that an update of
// the app is not said to clear: only an update of the system, the model's file changing, or the system needing the
// room (which `.persistent` turns off). Whether that holds on his phone is what this is here to find out: each
// load says how long it took and whether Core AI had kept its work.
#if canImport(CoreAI)
import CoreAI
import Foundation
import PhononCoreML

/// What a model got ready through Core AI was got ready under, kept in the app's defaults so that the next run of
/// the app (after an update of it) can ask Core AI whether that work is still there. Plain data: read and cleared
/// on any system.
enum CoreAIRecord {
    struct Kept: Codable {
        /// The build of the system it was done on, and the app's build then.
        var systemBuild: String
        var appBuild: String
        /// What the core's mark of it says: `NeuralEngineListening.preparedFor` as it was then.
        var preparedFor: String
        /// The Core AI forms it was done for.
        var assets: [String]
    }
    private static let key = "airband.coreai.kept"

    static func kept() -> Kept? {
        UserDefaults.standard.data(forKey: key).flatMap { try? JSONDecoder().decode(Kept.self, from: $0) }
    }

    /// Core AI got the model at `asset` ready under `preparedFor`: kept for the next run.
    static func keep(asset: URL, systemBuild: String, appBuild: String, preparedFor: String) {
        var k = kept().flatMap { $0.preparedFor == preparedFor ? $0 : nil } ?? Kept(systemBuild: systemBuild, appBuild: appBuild, preparedFor: preparedFor, assets: [])
        if !k.assets.contains(asset.path) { k.assets.append(asset.path) }
        if let data = try? JSONEncoder().encode(k) { UserDefaults.standard.set(data, forKey: key) }
    }

    /// A model is being got ready by Core ML: the core's mark is then this run's, and nothing Core AI kept speaks
    /// for it.
    static func forget() {
        UserDefaults.standard.removeObject(forKey: key)
    }
}

@available(iOS 27, macOS 27, *)
enum CoreAIListening {
    /// How every model is got ready: for the Neural Engine, as Core ML runs it now. Left to choose, Core AI on a
    /// Mac (M4) picked the GPU: 4 s to get ready, then 96 ms a 15 s window; on the Neural Engine 55 s to get ready
    /// and 25 ms a window. The same as `coreai-build compile --preferred-compute neural-engine` was run with
    /// (tools/coreai/build.sh), so a form compiled ahead of time fits.
    static let options = SpecializationOptions(preferredComputeUnitKind: .neuralEngine)

    /// The Core AI form of the model whose manifest is `manifest` in `folder`, when it has one: compiled ahead of
    /// time for this device's chip (`<name>.<architecture>.aimodelc`, A17 Pro and later), else the portable one
    /// (`<name>.aimodel`), which Core AI compiles on the device the first time.
    static func asset(in folder: URL, manifest: Manifest) -> URL? {
        let name = (manifest.multifunction as NSString).deletingPathExtension
        let compiled = folder.appendingPathComponent("\(name).\(AIModel.deviceArchitectureName).aimodelc")
        if FileManager.default.fileExists(atPath: compiled.path) { return compiled }
        let portable = folder.appendingPathComponent("\(name).aimodel")
        if FileManager.default.fileExists(atPath: portable.path) { return portable }
        return nil
    }

    /// Core AI's work for the model at `url` is in its cache: loading it is then a moment.
    static func cached(_ url: URL) -> AIModel? {
        try? AIModelCache.default.model(for: url, options: options)
    }

    /// What the core's ready mark should say on this run, when Core AI still has the work an earlier run of the
    /// app had it do: that run's mark, so the model is not got ready again because the app was updated. Nothing
    /// when there is none, the system has been updated since (Core AI always throws its work away then), or Core AI
    /// no longer has it: the model is then got ready again, as after any update. Asked once, at launch.
    static func preparedFor(systemBuild: String, appBuild: String) -> String? {
        guard let k = CoreAIRecord.kept(), !k.assets.isEmpty else { return nil }
        guard k.systemBuild == systemBuild else {
            NSLog("airband: Core AI's work for the listening model was for another build of the system: it is got ready again")
            CoreAIRecord.forget()
            return nil
        }
        let began = Date()
        let hits = k.assets.filter { FileManager.default.fileExists(atPath: $0) && cached(URL(fileURLWithPath: $0)) != nil }.count
        let ms = Int(Date().timeIntervalSince(began) * 1000)
        let update = k.appBuild == appBuild ? "the same app" : "app \(k.appBuild), now \(appBuild)"
        guard hits == k.assets.count else {
            NSLog("airband: Core AI's cache: miss, %d of %d listening models kept (%@; looked in %d ms): got ready again", hits, k.assets.count, update, ms)
            CoreAIRecord.forget()
            return nil
        }
        NSLog("airband: Core AI's cache: hit, %d of %d listening models kept (%@; looked in %d ms)", hits, k.assets.count, update, ms)
        return k.preparedFor
    }

    /// Run `work` to its end on Core AI's async calls, from a thread that may wait (the core's, never the main one).
    static func wait<T>(_ work: @escaping @Sendable () async throws -> T) throws -> T {
        let done = DispatchSemaphore(value: 0)
        nonisolated(unsafe) var result: Result<T, Error>!
        Task.detached(priority: .userInitiated) {
            do { result = .success(try await work()) } catch { result = .failure(error) }
            done.signal()
        }
        done.wait()
        return try result.get()
    }
}

/// One model's encoder in Core AI, with the package's mel, decoder and windows around it: a recording in, its words
/// out, as `Transcriber.transcribe` gives them on the phone (one window up to just under 15 s, longer recordings in
/// windows of the 15 s encoder, a window with a stretch of speech and no words in it heard again in halves).
@available(iOS 27, macOS 27, *)
final class CoreAITranscriber: @unchecked Sendable {
    let manifest: Manifest
    private let functions: [Int: InferenceFunction]
    private let seconds: [Int]
    private let decoder: TDTDecoder
    private let logMel = LogMel()
    private let singleShotMax: Double
    /// What the encoder takes, by its name ("mel", "m1".."m3", "kmask"), as Core AI says its first function does.
    private let inputs: [String]

    /// The model in `bundle`, its encoder from `model` (got ready by Core AI), with encoders up to 15 s, as a phone has.
    init(bundle: URL, model: AIModel, singleShotMax: Double) throws {
        manifest = try JSONDecoder().decode(Manifest.self, from: Data(contentsOf: bundle.appendingPathComponent("manifest.json")))
        let tables = try DecoderTables(url: bundle.appendingPathComponent("decoder.bin"))
        decoder = try TDTDecoder(tables: tables, threads: 4)
        guard decoder.containerSHA256 == manifest.container_sha256 else { throw CoreAITranscriber.fault(3, "decoder.bin was exported from a different container than the manifest") }
        var fns: [Int: InferenceFunction] = [:]
        for s in manifest.functions_s where s <= 15 {
            if let f = try model.loadFunction(named: "\(manifest.program_prefix)\(Int(s))s") { fns[Int(s)] = f }
        }
        guard let first = fns[15] ?? fns.values.first else { throw CoreAITranscriber.fault(5, "no encoder function in the Core AI model") }
        functions = fns
        seconds = fns.keys.sorted()
        inputs = first.descriptor.inputNames
        self.singleShotMax = min(singleShotMax, Double(seconds.last!))
    }

    /// The encoder functions run once already, by their seconds.
    private var warmed: Set<Int> = []
    private let warmLock = NSLock()

    /// The functions this model has, by their seconds, smallest first.
    var functionSeconds: [Int] { seconds }

    /// Run function `s` once, on a quiet tone just shorter than it (silence is skipped without running anything):
    /// its first run is when Core AI finishes its work for it, so his first words do not wait for that. How long
    /// it took, in seconds.
    @discardableResult func warm(_ s: Int) throws -> Double {
        let began = Date()
        let tone = (0..<Int((Double(s) - 0.5) * 16000)).map { Float(sin(Double($0) * 0.07)) * 0.01 }
        let (feats, n) = logMel.features(tone, rule: manifest.frames_rule ?? "hf")
        _ = try encode(feats, n: n, exactly: s)
        warmLock.withLock { _ = warmed.insert(s) }
        return Date().timeIntervalSince(began)
    }

    static func fault(_ code: Int, _ what: String) -> NSError {
        NSError(domain: "PhononCoreAI", code: code, userInfo: [NSLocalizedDescriptionKey: what])
    }

    /// The words in `wave` (16 kHz mono, -1...1).
    func transcribe(_ wave: [Float]) throws -> String {
        let n = wave.count
        // one window, or the package's windows of 15 s cut at pauses
        let windows: [(start: Int, end: Int, split: Int?)] = n <= Int(singleShotMax * 16000) ? [(0, n, nil)] : Windower.plan(wave, windowS: 15, bandMinS: 10, overlapS: 2, singleShotMaxS: singleShotMax).map { ($0.start, $0.end, $0.overlapFromPrevious ? $0.splitSample : nil) }
        var words: [Word] = []
        for w in windows {
            let part = wave[w.start..<w.end]
            var toks = try tokens(part)
            if windows.count > 1, let better = try rescueHalves(part, tokens: toks, depth: 0) { toks = better }
            let ws = CoreAITranscriber.words(toks, offset: Double(w.start) / 16000, limit: Double(w.end - w.start) / 16000)
            if let s = w.split { CoreAITranscriber.stitch(kept: &words, incoming: ws, split: Double(s) / 16000) } else { words.append(contentsOf: ws) }
        }
        return words.map { $0.text }.joined(separator: " ")
    }

    /// A token as the decoder gives it, with its time in seconds from the start of what was heard.
    struct Token { let piece: String; let start: Double; let duration: Double }

    /// One window's tokens: nothing for silence.
    private func tokens(_ wave: ArraySlice<Float>) throws -> [Token] {
        if Segmenter.isSilent(wave) { return [] }
        let (feats, n) = logMel.features(Array(wave), rule: manifest.frames_rule ?? "hf")
        let (enc, n3) = try encode(feats, n: n)
        return decoder.timedTokens(decoder.decodeTimed(enc, frames: n3)).map { Token(piece: $0.piece, start: $0.start, duration: $0.duration) }
    }

    /// Features of one window -> the encoder's output ([n3 x 640]) and n3, from the smallest function that holds it.
    /// The inputs are the Core ML program's, made as `Transcriber.hostInputs` makes them.
    func encode(_ feats: [Float], n: Int, exactly: Int? = nil) throws -> ([Float], Int) {
        let sec = Double(n) * 0.01 + 0.02
        // the smallest that holds it of those run once already: a function's first run is Core AI's work for it
        // (seconds to minutes), never his words'
        let warm = warmLock.withLock { warmed }
        guard let fs = exactly ?? seconds.first(where: { Double($0) >= sec && warm.contains($0) }) ?? seconds.first(where: { Double($0) >= sec }), Double(fs) >= sec, let fn = functions[fs] else { throw CoreAITranscriber.fault(4, "window of \(sec) s exceeds the largest encoder function") }
        let T = Transcriber.framesFor(seconds: Double(fs))
        var mel = [Float](repeating: 0, count: 128 * T)
        for f in 0..<128 { for t in 0..<n { mel[f * T + t] = feats[f * n + t] } }
        var lens = [n], Ts = [T]
        for _ in 0..<3 { lens.append((lens.last! - 1) / 2 + 1); Ts.append((Ts.last! - 1) / 2 + 1) }
        var arrays: [String: NDArray] = ["mel": NDArray(scalars: mel, shape: [1, 128, T])]
        for (i, name) in ["m1", "m2", "m3"].enumerated() {
            arrays[name] = NDArray(scalars: (0..<Ts[i + 1]).map { Float($0 < lens[i + 1] ? 1 : 0) }, shape: [1, 1, Ts[i + 1], 1])
        }
        arrays["kmask"] = NDArray(scalars: (0..<Ts[3]).map { Float($0 < lens[3] ? 0 : -1e4) }, shape: [1, 1, 1, Ts[3]])
        let given = arrays.filter { inputs.contains($0.key) }
        let n3 = lens[3]
        let enc = try CoreAIListening.wait { try await CoreAITranscriber.run(fn, given, frames: n3) }
        return (enc, n3)
    }

    /// Run the encoder and read its first `frames` rows of 640 out as Float, whichever of float16 or float32 it gives.
    private static func run(_ fn: InferenceFunction, _ inputs: [String: NDArray], frames: Int) async throws -> [Float] {
        var outputs = try await fn.run(inputs: inputs)
        guard let value = outputs.remove("enc"), let out = value.ndArray else { throw fault(6, "the encoder gave no output") }
        var enc = [Float](repeating: 0, count: frames * 640)
        switch out.scalarType {
        case .float16:
            out.view(as: Float16.self).withUnsafePointer { p, _, strides in
                for t in 0..<frames { for c in 0..<640 { enc[t * 640 + c] = Float(p[t * strides[1] + c * strides[2]]) } }
            }
        case .float32:
            out.view(as: Float.self).withUnsafePointer { p, _, strides in
                for t in 0..<frames { for c in 0..<640 { enc[t * 640 + c] = p[t * strides[1] + c * strides[2]] } }
            }
        default:
            throw fault(7, "the encoder's output is neither float16 nor float32")
        }
        return enc
    }

    // MARK: words, as PhononCoreML 1.1.2 makes them (its Words.swift and Transcriber's rescue, Apache 2.0, by
    // Fermion Research): internal to the package, so written again here, the same rules

    struct Word { let text: String; let start: Double; let end: Double }

    static func isPunctuation(_ s: String) -> Bool { !s.isEmpty && !s.contains(where: { $0.isLetter || $0.isNumber }) }

    /// A token with a leading space starts a word unless it is only punctuation; ends are kept within `limit`.
    static func words(_ toks: [Token], offset: Double, limit: Double?) -> [Word] {
        var words: [Word] = []
        var cur: [Token] = []
        func flush() {
            guard let first = cur.first, let last = cur.last else { return }
            let text = cur.map { $0.piece }.joined().trimmingCharacters(in: .whitespaces)
            if !text.isEmpty {
                var end = last.start + last.duration
                if let l = limit { end = min(end, l) }
                words.append(Word(text: text, start: ((first.start + offset) * 1000).rounded() / 1000, end: ((max(end, first.start) + offset) * 1000).rounded() / 1000))
            }
            cur.removeAll(keepingCapacity: true)
        }
        for t in toks {
            let stripped = t.piece.trimmingCharacters(in: .whitespaces)
            if t.piece.hasPrefix(" ") && !cur.isEmpty && (stripped.isEmpty || !isPunctuation(stripped)) { flush() }
            cur.append(t)
        }
        flush()
        return words
    }

    /// The words of the next window joined at an overlapped boundary handed over at `split` seconds: a word both
    /// windows heard is kept once.
    static func stitch(kept: inout [Word], incoming: [Word], split: Double, jitter: Double = 0.25) {
        while let last = kept.last, last.start >= split { kept.removeLast() }
        var seam: [Word] = []
        var k = kept.count - 1
        while k >= 0 && kept[k].end > split - jitter - 0.5 { seam.append(kept[k]); k -= 1 }
        for w in incoming where w.start >= split - jitter {
            let dup = seam.contains { a in
                let from = max(a.start, w.start), to = min(a.end, w.end)
                if from >= to + 1e-9 { return false }
                return a.text.lowercased() == w.text.lowercased() || to - from > 0.5 * min(a.end - a.start, w.end - w.start)
            }
            if !dup { kept.append(w) }
        }
    }

    /// 50 ms blocks above the gate (the larger of 0.004 and 0.18 of the window's loudest).
    static func speechBlocks(_ a: ArraySlice<Float>) -> [Bool] {
        let block = 800, nb = a.count / block
        guard nb > 0 else { return [] }
        let base = a.startIndex
        let rms = (0..<nb).map { b -> Float in
            var s: Float = 0
            for i in 0..<block { let v = a[base + b * block + i]; s += v * v }
            return (s / Float(block)).squareRoot()
        }
        let gate = max(0.004, 0.18 * (rms.max() ?? 0))
        return rms.map { $0 > gate }
    }

    /// The longest run of blocks no word covers, by how much speech is in it: (start s, end s, speech s).
    static func worstGap(_ speech: [Bool], words: [Word]) -> (Double, Double, Double)? {
        var covered = [Bool](repeating: false, count: speech.count)
        for w in words { let a = max(0, Int(w.start / 0.05)), b = min(speech.count, Int(w.end / 0.05) + 1); if a < b { for k in a..<b { covered[k] = true } } }
        var best: (Int, Int, Int)?
        var i = 0
        while i < speech.count {
            if covered[i] { i += 1; continue }
            var j = i, sp = 0
            while j < speech.count && !covered[j] { if speech[j] { sp += 1 }; j += 1 }
            if best == nil || sp > best!.2 { best = (i, j, sp) }
            i = j
        }
        guard let g = best else { return nil }
        return (Double(g.0) * 0.05, Double(g.1) * 0.05, Double(g.2) * 0.05)
    }

    /// 1.5 s of speech with no word, or fewer than 2.4 words a second of speech: the window is heard again.
    private func rescueGap(_ wave: ArraySlice<Float>, tokens: [Token]) -> (gap: (Double, Double, Double), words: Int)? {
        let secs = Double(wave.count) / 16000
        guard secs >= 3.0 else { return nil }
        let speech = CoreAITranscriber.speechBlocks(wave)
        let speechS = Double(speech.filter { $0 }.count) * 0.05
        guard speechS >= 2.0 else { return nil }
        let words = CoreAITranscriber.words(tokens, offset: 0, limit: secs)
        guard let gap = CoreAITranscriber.worstGap(speech, words: words) else { return nil }
        guard gap.2 >= 1.5 || Double(words.count) / speechS < 2.4 else { return nil }
        return (gap, words.count)
    }

    /// Cut inside the gap at its quietest block and hear both halves again (and theirs once more); kept when that
    /// gives more words.
    private func rescueHalves(_ wave: ArraySlice<Float>, tokens: [Token], depth: Int) throws -> [Token]? {
        let secs = Double(wave.count) / 16000
        guard secs >= 3.0, depth < 2, let (gap, nWords) = rescueGap(wave, tokens: tokens) else { return nil }
        var cut = (gap.0 + gap.1) / 2
        if gap.1 - gap.0 > 0.4 {
            var quietest = Float.greatestFiniteMagnitude
            let base = wave.startIndex
            var b = Int(gap.0 / 0.05) + 1
            while Double(b + 1) * 0.05 <= gap.1 {
                var s: Float = 0
                for i in 0..<800 { let v = wave[base + b * 800 + i]; s += v * v }
                if s < quietest { quietest = s; cut = Double(b) * 0.05 + 0.025 }
                b += 1
            }
        }
        cut = min(max(cut, 1.0), secs - 1.0)
        let m = wave.startIndex + Int(cut * 16000)
        var out: [Token] = []
        for (a, b) in [(wave.startIndex, m), (m, wave.endIndex)] {
            let part = wave[a..<b]
            var toks = try self.tokens(part)
            if let deeper = try rescueHalves(part, tokens: toks, depth: depth + 1) { toks = deeper }
            let off = Double(a - wave.startIndex) / 16000
            out.append(contentsOf: toks.map { Token(piece: $0.piece, start: $0.start + off, duration: $0.duration) })
        }
        return CoreAITranscriber.words(out, offset: 0, limit: secs).count > nWords ? out : nil
    }
}
#endif
