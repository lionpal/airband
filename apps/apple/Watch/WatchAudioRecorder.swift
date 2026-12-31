import AVFoundation
import Foundation
import WatchKit

/// Lightweight Walkie-Talkie microphone capture on Apple Watch: captures input via `AVAudioEngine`, resamples
/// to 16 kHz mono 16-bit signed PCM (matching `airband-radio`'s `Takes` format), drives a live level meter,
/// and optionally auto-stops after speech followed by silence.
@MainActor
final class WatchAudioRecorder: ObservableObject {
    @Published var isRecording = false
    @Published var level: CGFloat = 0
    @Published var elapsed: TimeInterval = 0
    @Published var errorMessage: String?

    var onAutoStop: ((Data) -> Void)?

    private var engine: AVAudioEngine?
    private let bufferLock = NSLock()
    private var pcm = Data()
    private var startedAt: Date?
    private var spokeAt: Date?
    private var lastSpeechAt: Date?
    private var timer: Timer?
    private let maxSeconds: TimeInterval = 45

    func start() {
        stopInternal(discard: true)
        errorMessage = nil
        let session = AVAudioSession.sharedInstance()
        session.requestRecordPermission { [weak self] allowed in
            Task { @MainActor in
                guard let self else { return }
                guard allowed else {
                    self.errorMessage = "Allow microphone access in Watch Settings."
                    return
                }
                self.beginEngine()
            }
        }
    }

    private func beginEngine() {
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playAndRecord, mode: .measurement, options: [.allowBluetoothHFP])
            try session.setActive(true)

            let engine = AVAudioEngine()
            let input = engine.inputNode
            let hwFormat = input.outputFormat(forBus: 0)
            guard let targetFormat = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16_000, channels: 1, interleaved: true),
                  let converter = AVAudioConverter(from: hwFormat, to: targetFormat) else {
                errorMessage = "Microphone format unavailable."
                return
            }

            bufferLock.lock()
            pcm.removeAll(keepingCapacity: true)
            bufferLock.unlock()

            input.installTap(onBus: 0, bufferSize: 1024, format: hwFormat) { [weak self] buffer, _ in
                guard let self else { return }
                let ratio = targetFormat.sampleRate / hwFormat.sampleRate
                let outFrames = max(1, AVAudioFrameCount(Double(buffer.frameLength) * ratio) + 16)
                guard let converted = AVAudioPCMBuffer(pcmFormat: targetFormat, frameCapacity: outFrames) else { return }
                var consumed = false
                var err: NSError?
                converter.convert(to: converted, error: &err) { _, outStatus in
                    if consumed {
                        outStatus.pointee = .noDataNow
                        return nil
                    }
                    consumed = true
                    outStatus.pointee = .haveData
                    return buffer
                }
                guard err == nil, converted.frameLength > 0, let channel = converted.int16ChannelData else { return }
                let count = Int(converted.frameLength)
                let ptr = channel[0]
                let chunk = Data(bytes: ptr, count: count * MemoryLayout<Int16>.size)

                // Compute normalized RMS for visual waveform and simple speech/silence tracking.
                var sumSquares: Double = 0
                for i in 0..<count {
                    let s = Double(ptr[i]) / 32768.0
                    sumSquares += s * s
                }
                let rms = sqrt(sumSquares / Double(max(count, 1)))
                let norm = min(1.0, max(0.0, CGFloat(rms * 5.0)))

                self.bufferLock.lock()
                self.pcm.append(chunk)
                self.bufferLock.unlock()

                Task { @MainActor in
                    self.level = norm
                    let now = Date()
                    if rms > 0.025 {
                        if self.spokeAt == nil { self.spokeAt = now }
                        self.lastSpeechAt = now
                    }
                }
            }

            engine.prepare()
            try engine.start()
            self.engine = engine
            startedAt = Date()
            spokeAt = nil
            lastSpeechAt = nil
            elapsed = 0
            isRecording = true
            WKInterfaceDevice.current().play(.start)

            timer = Timer.scheduledTimer(withTimeInterval: 0.15, repeats: true) { [weak self] _ in
                Task { @MainActor in self?.tick() }
            }
        } catch {
            errorMessage = "Couldn\u{2019}t open microphone."
            stopInternal(discard: true)
        }
    }

    private func tick() {
        guard isRecording, let startedAt else { return }
        let now = Date()
        elapsed = now.timeIntervalSince(startedAt)
        if elapsed >= maxSeconds {
            if let data = finish() { onAutoStop?(data) }
            return
        }
        // Auto-stop ~1.6s after speech ends once the user has spoken for at least 0.4s.
        if let spokeAt, let lastSpeechAt,
           lastSpeechAt.timeIntervalSince(spokeAt) >= 0.4,
           now.timeIntervalSince(lastSpeechAt) >= 1.6 {
            if let data = finish() { onAutoStop?(data) }
        }
    }

    /// Stop recording and return the captured 16 kHz mono 16-bit PCM bytes (nil if empty).
    func finish() -> Data? {
        let data = stopInternal(discard: false)
        return data.isEmpty ? nil : data
    }

    func cancel() {
        _ = stopInternal(discard: true)
        WKInterfaceDevice.current().play(.click)
    }

    @discardableResult
    private func stopInternal(discard: Bool) -> Data {
        timer?.invalidate()
        timer = nil
        if let engine {
            engine.inputNode.removeTap(onBus: 0)
            engine.stop()
            self.engine = nil
        }
        isRecording = false
        level = 0
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        bufferLock.lock()
        let out = discard ? Data() : pcm
        pcm.removeAll(keepingCapacity: false)
        bufferLock.unlock()
        return out
    }
}
