// The phone's half of the radio: make sound, capture sound. Every decision about when to do either, which
// service speaks or listens, and when he has finished talking is in the Rust core; this file only carries them out.
//
// Two jobs, each small:
//   play(rate, pcm, last)   sound the voice he chose on this phone made, arriving in parts, played as it arrives
//   record…                 the microphone as plain PCM, for what he chose on this phone to listen with
// His computer makes no sound and hears none. Apple's own voice and recognition are never used.
//
// Everything that touches the audio session, the engines, the players and the tones runs on one serial queue
// (`audio`), in the order it was asked for: a beep never lands in the middle of the session being set for the
// voice, and nothing here is changed from two threads at once. Two locks are left, each for one thing read across
// threads: what has been queued to play (`playLock`, read by the captions on the main thread) and what the
// microphone caught (`recLock`, filled by the input's own thread and read by the core's).
//
// Microphone settings, as learned on real phones:
// voice processing on the input gives echo cancellation and noise suppression, and is only held while listening,
// because it makes everything played sound quiet.
// The microphone used is the one nearest his mouth for how he is talking. He pressed the button with the app in
// front of him: the phone's own microphone, at its full rate, with any Bluetooth headphones left playing as they
// were (A2DP). Bluetooth's call microphone (HFP) is narrowband, 8 or 16 kHz, and switching AirPods to it takes a
// second or more, which is the start of what he says; nothing is playing while he talks there, so there is no
// echo to cancel and voice processing is left off, which also saves the moment it takes to turn on. Hands free
// (the screen off, a call listening for his reply) the headphones' microphone is used, with voice processing,
// since the phone may be in a pocket and an agent may be speaking. On the car voice screen try the car microphone, then the phone microphone. A phone tap with no voice screen uses the built-in mic.
// Capture starts before the "your turn" tone: the tone sounds once the first sound has been caught, so nothing he
// says from the moment he pressed is lost to the session, the route or the engine getting ready.
//
// On a Mac there is no audio session: the engines go straight to the Mac's own input and output, nothing has to be
// held open for the app to keep running, and nothing else's sound is paused or ducked. Its microphone is chosen
// as the phone's is: pressed in front of him, the Mac's built-in one; hands free, its input as set. The rest is the same: the
// same calls from the core, the same numbering of captures, voice processing only while listening hands free.
import AVFoundation
import os

final class Voice: NSObject, @unchecked Sendable {
    #if os(iOS)
    private let session = AVAudioSession.sharedInstance()
    let micRoute = MicRoute()
    private var micChoice = MicChoice.automatic
    private var pinnedInput: String?

    private func showInput() {
        micRoute.update(car: car, input: isRecording ? session.currentRoute.inputs.first : nil)
    }
    #endif
    private var keepAlive: AVAudioPlayer?
    private var tone: AVAudioPlayer?
    /// His media volume, 0 to 1, as last read while only playing (`set`): the beeps are as loud as it says.
    private var mediaVolume: Float = 1
    /// `pressed`: he opened the microphone himself. Only then is his music paused; listening for his reply after
    /// something was read to him only turns it down.
    private enum Mode { case idle, speaking, listening(handsFree: Bool, pressed: Bool) }
    /// How long the microphone takes to open, from his press to the first sound caught: debug level, never
    /// what he said.
    private let micLog = Logger(subsystem: "dev.airband", category: "mic")
    /// CarPlay uses a voice prompt for narration and activates the microphone only to listen.
    /// Keep the session briefly between prompts, then give the car its music back.
    var inCar: Bool {
        get { car }
        set {
            recLock.lock()
            guard carConnected != newValue else { recLock.unlock(); return }
            micEpoch &+= 1
            carRequest.cancel()
            carConnected = newValue
            carVoiceVisible = false
            AppLog.add("car", "inCar=\(newValue)")
            // Queue cleanup before a new start can observe the new connection.
            #if os(iOS)
            audio.async {
                self.needsFreshInput = true
                if !newValue && self.carInputInUse != nil { self.halt() }
                if !newValue && self.session.preferredInput?.portType == .carAudio {
                    try? self.session.setPreferredInput(nil)
                }
                self.showInput()
                if self.playing { self.playbackFailed("The audio destination changed.") }
                if self.keepAlive != nil && !self.talking && !self.interruption { self.set(.idle) }
            }
            #endif
            recLock.broadcast()
            recLock.unlock()
        }
    }
    // The scene can disconnect during a slow route switch. Looking up the scene must
    // never block the main thread on that switch.
    private var carConnected = false
    private var carVoiceVisible = false
    private var carRequest = CarMicRequest()
    // A stop, interruption or CarPlay transition cancels any pending microphone retry.
    private var micEpoch = 0
    private func cancelMicStart() {
        recLock.lock()
        micEpoch &+= 1
        carRequest.cancel()
        recLock.broadcast()
        recLock.unlock()
    }
    func carVoiceShown(_ shown: Bool) {
        recLock.lock()
        if carVoiceVisible && !shown {
            micEpoch &+= 1
            carRequest.cancel()
        }
        carVoiceVisible = shown
        AppLog.add("car", "voiceVisible=\(shown)")
        recLock.broadcast()
        recLock.unlock()
    }
    private var interruption = false
    private var car: Bool {
        recLock.lock()
        defer { recLock.unlock() }
        return carConnected
    }
    /// The one queue all of the audio runs on. Never the main thread: opening the audio session takes a moment,
    /// and a tap must not wait for it.
    private let audio = DispatchQueue(label: "dev.airband.audio", qos: .userInitiated)

    override init() {
        super.init()
        #if os(iOS)
        NotificationCenter.default.addObserver(self, selector: #selector(interrupted(_:)), name: AVAudioSession.interruptionNotification, object: nil)
        NotificationCenter.default.addObserver(self, selector: #selector(routeChanged(_:)), name: AVAudioSession.routeChangeNotification, object: session)
        // from the start, anything of ours that sounds mixes with his music: the system's own way, until
        // something is set, stops other apps' sound the moment we play or record anything
        try? session.setCategory(.playback, mode: .default, options: [.mixWithOthers])
        #endif
        NotificationCenter.default.addObserver(self, selector: #selector(outputChanged(_:)), name: .AVAudioEngineConfigurationChange, object: playEngine)
        NotificationCenter.default.addObserver(self, selector: #selector(reconfigured(_:)), name: .AVAudioEngineConfigurationChange, object: recEngine)
    }

    /// The microphone's engine stopped itself: its input changed under it (headphones came or went, the route
    /// settled after the session was set). While he is talking it is started again at once, with the same tap,
    /// which takes whatever format now arrives; left stopped, every read after it would be silence.
    @objc private func reconfigured(_ note: Notification) {
        guard let engine = note.object as? AVAudioEngine else { return }
        audio.async {
            guard engine === self.recEngine, self.isRecording, !engine.isRunning else { return }
            #if os(iOS)
            guard self.inputStillRouted() else { return }
            #endif
            guard Self.hasHardware(self.recEngine.inputNode.inputFormat(forBus: 0)) else {
                self.halt()
                return
            }
            do { try self.recEngine.start() } catch {
                // left as it was, every read after this is silence and the core waits on a take that never ends,
                // and his next press finds it still recording: it ends here, with what was caught kept
                NSLog("airband: the microphone did not start again after its input changed: \(error.localizedDescription)")
                self.halt()
            }
        }
    }

    /// Ask for the microphone. Returns what is missing, or nil when it is granted. The phone's own speech
    /// recognition is never used, so it is never asked for.
    func authorize() async -> String? {
        if AVAudioApplication.shared.recordPermission == .granted { return nil }
        let mic = await withCheckedContinuation { c in AVAudioApplication.requestRecordPermission { c.resume(returning: $0) } }
        #if os(iOS)
        return mic ? nil : "airband needs the microphone to hear you. Tap to turn it on in Settings."
        #else
        return mic ? nil : "airband needs the microphone to hear you. Click to turn it on in System Settings."
        #endif
    }

    /// On a call: hold the audio session open, quietly, so iOS keeps the app running with the screen off and other
    /// apps' music keeps playing untouched.
    func goOnDuty() {
        audio.async {
            #if os(iOS)
            // An explicit new call can recover even if the system never sent an end event.
            self.interruption = false
            // A short tone in the car confirms the voice screen has the speaker, even if
            // there are no new transmissions to read. Release the route as the tone ends.
            if self.car && !self.talking && !self.playing && self.set(.speaking) { self.beep(740) }
            #endif
            if !self.talking && !self.playing { self.set(.idle) }
            #if os(iOS)
            if self.keepAlive == nil {
                self.keepAlive = try? AVAudioPlayer(data: Voice.wav(frequency: 0, seconds: 2))
                self.keepAlive?.numberOfLoops = -1
                self.keepAlive?.volume = 0
            }
            // in the car nothing is held while he waits, not even silence
            if !self.car { self.keepAlive?.play() }
            #endif
        }
    }

    /// Stop whatever is playing.
    func hush(abandon: Bool = false) {
        audio.async {
            self.narration?.end()
            if abandon { self.narration = nil }
            self.stopPlayback()
            if !self.talking && !self.interruption { self.set(.idle) }
        }
    }

    func goOffDuty() {
        cancelMicStart()
        audio.async {
            self.narration?.end()
            self.narration = nil
            self.stopPlayback()
            self.forget()
            self.keepAlive?.stop()
            self.keepAlive = nil
            #if os(iOS)
            self.giveBack()
            // off duty nothing is tried again: whatever became of it, the next call starts clean
            self.others = .untouched
            #endif
        }
    }

    /// What the audio session was last set for. On the audio queue only.
    private var now: Mode = .idle
    /// Voice processing is on for the microphone. While it is, iOS turns everything else played down, our own
    /// voice too, and keeps the microphone in use: so it is turned off whenever nothing is being captured. On the
    /// audio queue only.
    private var processing = false

    /// Voice processing off, if it was on. On the audio queue.
    private func endProcessing() {
        guard processing else { return }
        try? recEngine.inputNode.setVoiceProcessingEnabled(false)
        processing = false
    }
    #if os(iOS)
    /// What the session has done to his music and not yet undone. On the audio queue only.
    private var others = OthersSound.untouched

    /// The session is active as it was just set: what that does to his music.
    private func noteActive() {
        let options = session.categoryOptions
        others = others.after(mixes: options.contains(.mixWithOthers) || options.contains(.duckOthers), ducks: options.contains(.duckOthers))
    }

    /// Let the audio go, with word to the other apps: music that was paused plays again, music turned down is
    /// loud again. Nothing of ours may be running as it is let go, the silent keep-alive and the engines
    /// included: with any sound running iOS refuses, and the music app is never told. False when it refused.
    @discardableResult private func giveBack() -> Bool {
        keepAlive?.stop()
        tone?.stop()
        if !playing { playEngine.stop() }
        if !isRecording { recEngine.stop() }
        do {
            try session.setActive(false, options: .notifyOthersOnDeactivation)
        } catch {
            NSLog("airband: the audio could not be let go for the music to play again")
            AppLog.add("audio", "not given back (\((error as NSError).code)), his music \(others.rawValue), \(route)")
            return false
        }
        if others != .untouched { AppLog.add("audio", "given back, his music was \(others.rawValue)") }
        others = .untouched
        return true
    }

    /// Letting go was refused, or is due once the car has been quiet a moment: tried until it is done, while
    /// nothing else has been set since (`turn`). On the audio queue.
    private func giveBackLater(_ turn: Int, after wait: TimeInterval?, tries: Int) {
        guard let wait else {
            AppLog.add("audio", "gave up letting the audio go, his music \(others.rawValue)")
            return
        }
        audio.asyncAfter(deadline: .now() + wait) { [weak self] in
            guard let self, self.idleGeneration == turn, case .idle = self.now, !self.isRecording else { return }
            if self.playing || !self.giveBack() {
                self.giveBackLater(turn, after: OthersSound.again(after: tries + 1), tries: tries + 1)
            } else if !self.car {
                // on the phone the session is held again, playing over his music, as idle is
                self.set(.idle)
            }
        }
    }
    #endif
    /// Generation counter used to cancel deferred CarPlay idle deactivation when another turn starts.
    private var idleGeneration = 0

    /// Set the audio session for what is happening now. On the audio queue only.
    @discardableResult private func set(_ mode: Mode) -> Bool {
        dispatchPrecondition(condition: .onQueue(audio))
        now = mode
        idleGeneration &+= 1
        // nothing to capture: voice processing, which turns down what plays, is let go of
        if case .listening = mode {} else if !isRecording { endProcessing() }
        #if os(iOS)
        // how loud he keeps his media, read while it is what the buttons set: recording plays on the call volume,
        // which stays up when he has turned his media down, so the beeps follow this instead
        if session.category == .playback { mediaVolume = session.outputVolume }
        // He has finished talking and his music is still paused: it is given back now, before the session is set
        // for anything else (see OthersSound). Refused, it is tried again below, at idle.
        var listening = false
        if case .listening = mode { listening = true }
        if others.givenBackFirst(listening: listening) { giveBack() }
        do {
            switch mode {
            case .idle where car:
                keepAlive?.stop()
                if others == .paused {
                    giveBackLater(idleGeneration, after: OthersSound.again(after: 1), tries: 1)
                } else {
                    // Delay deactivation briefly so back-to-back spoken items don't tear down and re-handshake
                    // the CarPlay audio channel between sentences; once quiet, hand audio back to the car's music.
                    giveBackLater(idleGeneration, after: 1.2, tries: 0)
                }
                return true
            case .speaking where car:
                // Use `.playback` + `.voicePrompt` for spoken output in CarPlay instead of `.playAndRecord`,
                // so the head unit plays wideband prompts without triggering a slow HFP/call-mode handshake.
                if session.category != .playback || session.mode != .voicePrompt || session.categoryOptions != [.duckOthers] {
                    try session.setCategory(.playback, mode: .voicePrompt, options: [.duckOthers])
                }
                try session.setActive(true)
                noteActive()
                AppLog.add("audio", "set speaking (car) \(route)")
                return true
            case .listening where car:
                let options: AVAudioSession.CategoryOptions = [.allowBluetoothHFP, .defaultToSpeaker]
                if session.category != .playAndRecord || session.mode != .default || session.categoryOptions != options {
                    try session.setCategory(.playAndRecord, mode: .default, options: options)
                }
                try session.setActive(true)
                noteActive()
                AppLog.add("audio", "set listening (car) choice=\(micChoice.rawValue) \(route)")
                return true
            case .idle where others == .paused:
                // iOS would not let the audio go just now, so his music is still paused: tried again, and the
                // session is left as it is until then
                giveBackLater(idleGeneration, after: OthersSound.again(after: 1), tries: 1)
                return true
            case .idle: // mixing, not ducking: music returns to full volume
                try session.setCategory(.playback, mode: .default, options: [.mixWithOthers])
            case .speaking:
                try session.setCategory(.playback, mode: .voicePrompt, options: [.duckOthers])
            // listening for his reply, not opened by him: his music is turned down, not paused
            case .listening(handsFree: true, pressed: false):
                try session.setCategory(.playAndRecord, mode: .voiceChat, options: [.allowBluetoothHFP, .defaultToSpeaker, .duckOthers])
            // the microphone he opened pauses his music, so he is not talking over it; it plays again when he is
            // done (above)
            case .listening(handsFree: true, pressed: true):
                try session.setCategory(.playAndRecord, mode: .voiceChat, options: [.allowBluetoothHFP, .defaultToSpeaker])
            case .listening(handsFree: false, _):
                // Keep music on A2DP unless he explicitly chose the headset microphone.
                let bluetooth: AVAudioSession.CategoryOptions = micChoice == .bluetooth ? .allowBluetoothHFP : .allowBluetoothA2DP
                try session.setCategory(.playAndRecord, mode: .default, options: [bluetooth, .defaultToSpeaker])
            }
            try session.setActive(true)
            noteActive()
        } catch {
            NSLog("airband: audio session \(mode): \(error.localizedDescription)")
            AppLog.add("audio", "set \(mode) error=\((error as NSError).code) \(route)")
            if case .listening = mode { failed("the audio could not be set to record (\((error as NSError).code)), \(route)") }
            return false
        }
        if !car, keepAlive?.isPlaying == false { keepAlive?.play() }
        #endif
        return true
    }

    #if os(iOS)
    private func preferCar() {
        guard let input = session.availableInputs?.first(where: { $0.portType == .carAudio }),
              session.preferredInput?.portType == .builtInMic || !session.currentRoute.inputs.contains(where: { $0.uid == input.uid }) else { return }
        do { try session.setPreferredInput(input) } catch {
            NSLog("airband: the preferred car input was unavailable: \(error.localizedDescription)")
        }
    }

    private func routed(_ mic: CarMicrophone) -> Bool {
        let current = session.currentRoute
        let input: CarMicrophone?
        switch current.inputs.first?.portType {
        case .carAudio: input = .car
        case .builtInMic: input = .phone
        default: input = nil
        }
        return mic.matches(input: input, carOutput: current.outputs.contains { $0.portType == .carAudio })
    }

    // Remember the car's own mic too. Losing it ends the take even when the
    // engine still reports a valid format and says it is running.
    private var carInputInUse: CarMicrophone?
    private var needsFreshInput = false

    // Input ports only become available after the recording session is active.
    private func selectPhoneInput() -> Bool {
        guard micChoice != .automatic else { return true }
        let inputs = session.availableInputs ?? []
        guard let type = micChoice.phonePort(bluetoothOffered: inputs.contains { $0.portType == .bluetoothHFP }) else { return true }
        guard let port = inputs.first(where: { $0.portType == type }) else {
            failed("no \(type.rawValue) microphone available, \(route)")
            return false
        }
        do {
            try session.setPreferredInput(port)
            pinnedInput = port.uid
        } catch {
            failed("could not select \(type.rawValue), \(route)")
            return false
        }
        guard routeReady({ session.currentRoute.inputs.first?.uid == port.uid }) else {
            failed("no \(type.rawValue) microphone, \(route)")
            return false
        }
        return true
    }

    private var inputMatches: Bool {
        if let mic = carInputInUse { return car && routed(mic) }
        if let pinnedInput { return session.currentRoute.inputs.first?.uid == pinnedInput }
        return true
    }

    private func inputStillRouted() -> Bool {
        guard !isRecording || inputMatches else {
            needsFreshInput = true
            halt()
            return false
        }
        return true
    }

    private func releaseInput() {
        if pinnedInput != nil {
            pinnedInput = nil
            needsFreshInput = true
            try? session.setPreferredInput(nil)
        }
        guard let previous = carInputInUse else { return }
        carInputInUse = nil
        guard previous != .car else { return }
        try? session.setPreferredInput(nil)
        if previous == .phone && car && !interruption { preferCar() }
    }

    private func select(_ mic: CarMicrophone) -> Bool {
        switch mic {
        case .car:
            preferCar()
        case .phone, .handset:
            guard let phone = session.availableInputs?.first(where: { $0.portType == .builtInMic }) else {
                failed("no built-in microphone available, \(route)")
                return false
            }
            do {
                try session.setPreferredInput(phone)
            } catch {
                failed("the phone microphone was unavailable (\((error as NSError).code)), \(route)")
                return false
            }
        }
        carInputInUse = mic
        // setPreferredInput requests a change. The old input may still be present.
        guard routeReady({ routed(mic) }) else {
            failed("no \(mic.rawValue) microphone, \(route)")
            return false
        }
        return true
    }

    private var outputs: [String] { session.currentRoute.outputs.map(\.uid) }
    private var playingOn: [String] = []

    @objc private func routeChanged(_ note: Notification) {
        let reason = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt ?? 0
        audio.async {
            AppLog.add("audio", "routeChanged reason=\(reason) car=\(self.car) rec=\(self.isRecording) play=\(self.playing) \(self.route)")
            _ = self.inputStillRouted()
            self.showInput()
            guard self.playing, self.outputs != self.playingOn else { return }
            self.playbackFailed("The audio destination changed.")
        }
    }

    // iOS may never send the matching interruption end. Only an explicit
    // request retries activation. A call that still owns audio can refuse it.
    func prepareForMicTap() {
        audio.async {
            guard self.interruption else { return }
            do {
                try self.session.setActive(true)
                self.interruption = false
            } catch {
                self.failed("audio is still interrupted (\((error as NSError).code))")
            }
        }
    }

    @objc private func interrupted(_ note: Notification) {
        guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt, let type = AVAudioSession.InterruptionType(rawValue: raw) else { return }
        switch type {
        case .began:
            AppLog.add("audio", "interruption began")
            cancelMicStart()
            // a phone call or Siri took the audio: the microphone stops capturing, and what it caught stays for
            // the core to read, so his words up to here are kept; what was playing stops
            audio.async {
                self.interruption = true
                // the system has taken the audio from us, and with it whatever we had done to his music
                self.others = .untouched
                self.needsFreshInput = true
                self.playbackFailed("Audio was interrupted.")
                self.halt()
            }
        case .ended:
            AppLog.add("audio", "interruption ended")
            // when it ends, take our place back
            audio.async {
                self.interruption = false
                if self.keepAlive != nil && !self.talking && !self.playing { self.set(.idle) }
            }
        @unknown default:
            break
        }
    }
    #endif

    @objc private func outputChanged(_ note: Notification) {
        audio.async {
            guard self.playing, !self.playEngine.isRunning else { return }
            self.playbackFailed("The audio output stopped.")
        }
    }

    // MARK: playing what the chosen voice made, as it arrives

    private var narration: Playback?
    /// Lose no part of a sentence silently. The tower can offer it again in full.
    private func playbackFailed(_ why: String) {
        guard let narration, !narration.ended else { return }
        AppLog.add("audio", "playbackFailed: \(why) \(route)")
        narration.end(why)
        stopPlayback()
        playEngine.stop()
        playFormat = nil
        if !talking && !interruption { set(.idle) }
    }

    private let playEngine = AVAudioEngine()
    // Creating these nodes can wait for the system's audio component scan. Do it
    // on the audio queue at first playback, keeping the app's launch independent.
    private lazy var player = AVAudioPlayerNode()
    private lazy var pace = AVAudioUnitTimePitch()
    private var playFormat: AVAudioFormat?
    private var playing = false
    /// Holding initial PCM buffers until enough audio is queued to absorb cellular/CarPlay jitter before playing.
    private var buffering = false
    /// When the audio queued so far will have finished playing, by the clock.
    private var queuedUntil = Date.distantPast
    private let playLock = NSLock()
    #if DEBUG
    /// Development only: `-airband.devKeepSpoken YES` writes each line the voice speaks to spoken.wav in the
    /// app's temporary folder (16-bit mono at the voice's own rate), for a test to listen to.
    private var spoken = Data()
    private func keepSpoken(rate: UInt32, pcm: Data, last: Bool) {
        guard Dev.flag("devKeepSpoken") else { return }
        spoken.append(pcm)
        guard last else { return }
        var wav = Data("RIFF".utf8)
        func le<T: FixedWidthInteger>(_ v: T) -> Data { withUnsafeBytes(of: v.littleEndian) { Data($0) } }
        wav += le(UInt32(36 + spoken.count)) + Data("WAVEfmt ".utf8) + le(UInt32(16)) + le(UInt16(1)) + le(UInt16(1))
        wav += le(rate) + le(rate * 2) + le(UInt16(2)) + le(UInt16(16)) + Data("data".utf8) + le(UInt32(spoken.count)) + spoken
        try? wav.write(to: URL(fileURLWithPath: NSTemporaryDirectory() + "spoken.wav"))
        spoken = Data()
    }
    #endif

    /// Queue a part of a clip. Returns once it is queued, except on the last part, when it returns as the clip
    /// ends. Called from the core's threads.
    func play(rate: UInt32, pcm: Data, last: Bool) -> String? {
        holdWhileHeTalks()
        let (line, tail, timeout) = audio.sync { () -> (Playback, DispatchSemaphore?, TimeInterval) in
            let line = narration ?? Playback()
            narration = line
            #if DEBUG
            keepSpoken(rate: rate, pcm: pcm, last: last)
            #endif
            if !line.ended && !pcm.isEmpty, let why = queue(rate: rate, pcm: pcm, line: line) {
                playbackFailed(why)
            }
            if !line.ended && buffering && Self.readyToPlay(seconds: clipQueued, inCar: car, last: last) {
                flushBuffer()
            }
            if last && line.tail == nil { playbackFailed("The voice produced no audio.") }
            // The clock only bounds a missing callback. It never establishes success.
            return (line, line.tail, max(0, queuedUntil.timeIntervalSinceNow) + 5)
        }
        // Retain a failed part through the end, so later parts cannot start mid-sentence.
        guard last else { return nil }
        let timedOut = tail?.wait(timeout: .now() + timeout) == .timedOut
        return audio.sync {
            guard narration === line else { return line.failure }
            if timedOut { playbackFailed("Playback did not finish.") }
            if playing && !playEngine.isRunning { playbackFailed("The audio output stopped.") }
            #if os(iOS)
            if playing && outputs != playingOn { playbackFailed("The audio destination changed.") }
            #endif
            narration = nil
            if playing {
                stopPlayback()
                if !talking && !interruption { set(.idle) }
            }
            return line.failure
        }
    }

    /// Wait while he has the microphone open, or it is on its way open: at most two minutes, so a line is never
    /// held for ever by a microphone left open. Off the audio queue.
    private func holdWhileHeTalks() {
        let until = Date().addingTimeInterval(120)
        while talking && Date() < until { Thread.sleep(forTimeInterval: 0.1) }
    }

    /// The microphone is open, or on its way open: not what he said waiting to be read (`micBusy`), which a
    /// line need not wait for.
    private var talking: Bool {
        recLock.lock()
        defer { recLock.unlock() }
        return opening || recording
    }

    /// The last part may be an empty marker after a short sentence.
    static func readyToPlay(seconds: Double, inCar: Bool, last: Bool) -> Bool {
        last || seconds >= (inCar ? 0.55 : 0.30)
    }

    /// Start the player and the caption clock together.
    private func flushBuffer() {
        playLock.lock()
        defer { playLock.unlock() }
        guard playing, buffering else { return }
        let now = Date()
        stretches = [(wall: now, clip: 0, rate: 1)]
        queuedUntil = now.addingTimeInterval(clipQueued)
        buffering = false
        AppLog.add("audio", String(format: "play flush buffered=%.2fs car=%@", clipQueued, car ? "true" : "false"))
        player.play()
    }

    /// Queue one nonempty part on the audio queue.
    private func queue(rate: UInt32, pcm: Data, line: Playback) -> String? {
        playLock.lock()
        defer { playLock.unlock() }
        guard !interruption else { return "Audio was interrupted." }
        guard !talking else { return "The microphone is still open." }
        guard rate > 0, pcm.count.isMultiple(of: 2) else { return "Invalid voice audio." }
        if playing {
            guard playEngine.isRunning, playFormat?.sampleRate == Double(rate) else { return "The audio output changed." }
        } else {
            guard let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: Double(rate), channels: 1, interleaved: false) else {
                return "The voice format is unavailable."
            }
            guard set(.speaking) else { return "Audio could not be activated." }
            guard routeReady({
                #if os(iOS)
                guard !session.currentRoute.outputs.isEmpty else { return false }
                #endif
                return Self.hasHardware(playEngine.outputNode.outputFormat(forBus: 0))
            }) else { return car ? "CarPlay audio is unavailable." : "No audio output is available." }
            #if os(iOS)
            playingOn = outputs
            #endif
            if playFormat != format || !playEngine.isRunning {
                playEngine.stop()
                if player.engine == nil {
                    playEngine.attach(player)
                    playEngine.attach(pace)
                }
                playEngine.connect(player, to: pace, format: format)
                playEngine.connect(pace, to: playEngine.mainMixerNode, format: format)
                playFormat = format
                do { try playEngine.start() } catch {
                    NSLog("airband: playback did not start: \(error.localizedDescription)")
                    return "The audio player could not start."
                }
            }
            pace.rate = 1
            playing = true
            buffering = true
            queuedUntil = Date()
            stretches.removeAll()
            clipQueued = 0
        }
        let samples = pcm.count / 2
        // a float format's buffer always has its channels' samples
        if samples > 0, let format = playFormat, let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(samples)), let channels = buffer.floatChannelData {
            buffer.frameLength = AVAudioFrameCount(samples)
            let out = channels[0]
            pcm.withUnsafeBytes { raw in
                let ints = raw.bindMemory(to: Int16.self)
                for i in 0..<samples { out[i] = Float(Int16(littleEndian: ints[i])) / 32768 }
            }
            let chunkSeconds = Double(samples) / Double(rate)
            clipQueued += chunkSeconds
            let done = line.nextBuffer()
            player.scheduleBuffer(buffer, completionCallbackType: .dataPlayedBack) { _ in done.signal() }
            if !buffering {
                // After a gap, resume at normal speed.
                let now = Date()
                if queuedUntil < now.addingTimeInterval(-0.05) {
                    queuedUntil = now
                }
                stretches.append((wall: queuedUntil, clip: clipQueued - chunkSeconds, rate: 1))
                queuedUntil = queuedUntil.addingTimeInterval(chunkSeconds)
            }
        } else { return "The audio buffer could not be made." }
        return nil
    }

    /// Each piece of the clip handed to the speaker: when it starts to sound, where in the clip that is (seconds),
    /// and the pace it is played at.
    private var stretches: [(wall: Date, clip: Double, rate: Double)] = []
    private var clipQueued: Double = 0

    /// How far into the clip the sound coming out of the speaker is, in seconds: from what was actually queued
    /// and when, less the time the sound takes to leave the device. Nothing when no clip is playing.
    func clipPosition(at now: Date = Date()) -> Double? {
        playLock.lock()
        defer { playLock.unlock() }
        guard playing else { return nil }
        if buffering { return 0 }
        #if os(iOS)
        let heard = now.addingTimeInterval(-(session.outputLatency + session.ioBufferDuration))
        #else
        let heard = now.addingTimeInterval(-playEngine.outputNode.presentationLatency)
        #endif
        guard let i = stretches.lastIndex(where: { $0.wall <= heard }) else { return 0 }
        let s = stretches[i]
        let position = s.clip + heard.timeIntervalSince(s.wall) * s.rate
        // never past what has been queued: if the next piece is late, the clock waits with the sound
        let limit = i + 1 < stretches.count ? stretches[i + 1].clip : clipQueued
        return min(position, limit)
    }

    /// On the audio queue.
    private func stopPlayback() {
        playLock.lock()
        if playing {
            player.stop()
            pace.rate = 1
            playing = false
            buffering = false
        }
        playLock.unlock()
    }

    // MARK: a whole clip: a recording of his, a voice's sample

    private var clip: AVAudioPlayer?
    private let clipEnd = PlayerEnd()
    /// Why a clip did not play.
    enum ClipRefused { case micOpen, unreadable }

    /// Play a whole clip through the one holder of the audio session, which sets it for playing and back after.
    /// Not while the microphone is open or on its way: the session is set for it, and playing would take it.
    /// `ended` is told on the main thread when the clip is over or stopped. Nothing when it plays.
    func playClip(_ data: Data, ended: @escaping () -> Void) -> ClipRefused? {
        if micBusy { return .micOpen }
        guard let player = try? AVAudioPlayer(data: data) else { return .unreadable }
        audio.async {
            self.stopClipNow()
            guard !self.talking, self.set(.speaking) else {
                DispatchQueue.main.async(execute: ended)
                return
            }
            // the player says it is over on the main thread: back to the audio queue, in turn
            self.clipEnd.ended = { [weak self] in self?.audio.async { self?.clipOver(player, ended) } }
            self.clip = player
            self.clipTold = ended
            player.delegate = self.clipEnd
            if !player.play() { self.clipOver(player, ended) }
        }
        return nil
    }
    /// What to tell when the clip playing now ends.
    private var clipTold: (() -> Void)?

    /// The clip `player` is over: the audio is given back unless the microphone has it, and he is told. Nothing
    /// when another clip has taken its place since. On the audio queue.
    private func clipOver(_ player: AVAudioPlayer, _ ended: @escaping () -> Void) {
        guard clip === player else { return }
        clip = nil
        clipTold = nil
        if !micBusy { set(.idle) }
        DispatchQueue.main.async(execute: ended)
    }

    /// Stop the clip playing, if one is.
    func stopClip() { audio.async { self.stopClipNow() } }

    /// On the audio queue.
    private func stopClipNow() {
        guard let playing = clip, let told = clipTold else { return }
        playing.stop()
        clipOver(playing, told)
    }

    // MARK: the microphone, as plain audio

    /// On the audio queue. Made again for each capture in the car (`freshEngine`).
    private var recEngine = AVAudioEngine()

    /// A new engine for the microphone. An engine keeps the input it first saw: in the car the route moves from
    /// playback to the car's microphone with each press, and an engine made before that hears nothing from it.
    /// On the audio queue, with nothing captured.
    private func freshEngine() {
        NotificationCenter.default.removeObserver(self, name: .AVAudioEngineConfigurationChange, object: recEngine)
        recEngine.stop()
        endProcessing()
        recEngine = AVAudioEngine()
        #if os(iOS)
        needsFreshInput = false
        #endif
        NotificationCenter.default.addObserver(self, selector: #selector(reconfigured(_:)), name: .AVAudioEngineConfigurationChange, object: recEngine)
    }
    /// The microphone is being captured.
    private var recording = false
    /// He opened it himself, and the core has not come for the audio yet.
    private var held = false
    /// He has just tapped, and the microphone is on its way open.
    private var opening = false
    private var captured = Data()
    /// Which capture is running: one more each time the microphone starts. On the audio queue.
    private var capture = 0
    /// The capture the core took with recordStart, so its recordStop ends that one and never a newer one he
    /// opened since. On the audio queue.
    private var coreHas: Int?
    private let recLock = NSCondition()
    private static let micRate: Double = 16000
    /// Why the microphone last failed to start, and when: said after the core's "could not start", so he can
    /// tell which step failed without a cable to the phone's logs. Under recLock.
    private var lastFailure: (why: String, at: Date)?
    private var startingMic = false

    private func failed(_ why: String) {
        NSLog("airband: the microphone did not start: \(why)")
        AppLog.add("mic", "failed: \(why)")
        recLock.lock(); lastFailure = (why, Date()); recLock.unlock()
    }

    /// Why the microphone failed to start in the last ten seconds, once.
    func whyNotStarted() -> String? {
        recLock.lock()
        defer { recLock.unlock() }
        guard !startingMic else { return nil }
        defer { self.lastFailure = nil }
        guard let lastFailure, Date().timeIntervalSince(lastFailure.at) < 10 else { return nil }
        return lastFailure.why
    }

    /// The audio route, in short: what is heard from, and what could be.
    private var route: String {
        #if os(macOS)
        return "the Mac's input"
        #else
        let r = session.currentRoute
        let names = { (ports: [AVAudioSessionPortDescription]) in ports.map(\.portType.rawValue).joined(separator: "+") }
        return "in \(names(r.inputs).isEmpty ? "none" : names(r.inputs)), out \(names(r.outputs).isEmpty ? "none" : names(r.outputs)), offered \(names(session.availableInputs ?? []))"
        #endif
    }

    /// The microphone is being captured, read under its lock.
    private var isRecording: Bool {
        recLock.lock()
        defer { recLock.unlock() }
        return recording
    }

    /// The core opened the microphone for him (`Desk.talk` said so): start capturing now. The core comes for the
    /// audio at once and writes it to the phone as it reads it, whenever the listening is ready for it; nothing
    /// he says meanwhile is lost. When it has come already, it is capturing: that capture is his, and is left
    /// as it is.
    /// `onScreen`: he pressed the button with the app in front of him, so the phone is in his hand and its own
    /// microphone is used; otherwise he is hands free and his headphones' is.
    func openMic(onScreen: Bool) {
        let pressed = DispatchTime.now()
        recLock.lock()
        if carConnected {
            // The core starts a single capture. Wake it if it arrived before this tap.
            carRequest.opened(onPhone: onScreen, voiceVisible: carVoiceVisible)
            recLock.broadcast()
            recLock.unlock()
            return
        }
        opening = true
        recLock.unlock()
        audio.async {
            self.recLock.lock()
            let capturing = self.recording
            self.recLock.unlock()
            let started = (capturing || self.car || self.interruption) ? false : self.start(handsFree: !onScreen, pressed: pressed, his: true)
            self.recLock.lock(); self.held = started; self.opening = false; self.recLock.unlock()
        }
    }

    /// He has the microphone open, or it is on its way open, or what he said is still waiting to be read.
    var micBusy: Bool {
        recLock.lock()
        defer { recLock.unlock() }
        return opening || recording || held || carRequest.phoneTap
    }

    /// He tapped again: stop capturing. What was captured stays until the core has read it all.
    func closeMic() {
        cancelMicStart()
        audio.async { self.halt() }
    }

    /// The core wants the microphone at `rate`. If he has already opened it, this is that same capture, from
    /// its beginning, whether or not he has closed it again since. False if the microphone cannot be opened.
    func recordStart(rate: UInt32) -> Bool {
        // the microphone is only ever opened at the one rate the core listens at: another is not something this
        // app can give, so it is said, never given in the wrong one
        guard Double(rate) == Voice.micRate else {
            NSLog("airband: the core asked for the microphone at \(rate) Hz, and this app records at \(Voice.micRate)")
            return false
        }
        // A phone can enable Speaker while the car is still presenting its voice screen.
        // Wait off the audio queue. A disconnect must not open a different microphone.
        recLock.lock()
        let connected = carConnected
        let epoch = micEpoch
        let until = Date().addingTimeInterval(2)
        while carConnected && micEpoch == epoch && !carRequest.ready(voiceVisible: carVoiceVisible) {
            if !recLock.wait(until: until) { break }
        }
        let phoneTap = connected && micEpoch == epoch && carRequest.takePhoneTap()
        let ready = !connected || (carConnected && micEpoch == epoch && (phoneTap || carVoiceVisible))
        recLock.unlock()
        // how long the car's voice screen kept the microphone waiting, for the log he can copy
        if connected { AppLog.add("mic", "car voice screen \(ready ? "ready" : "not ready") after \(Int(Date().timeIntervalSince(until) * 1000) + 2000) ms\(phoneTap ? ", pressed on the phone" : "")") }
        guard ready else { failed("the CarPlay voice screen is unavailable"); return false }
        return audio.sync {
            recLock.lock()
            guard !interruption, carConnected == connected, !carConnected || (micEpoch == epoch && (phoneTap || carVoiceVisible)) else { recLock.unlock(); return false }
            let mine = held
            held = false
            recLock.unlock()
            let ok = mine || start(handsFree: !phoneTap, pressed: DispatchTime.now(), his: phoneTap, carTake: connected ? epoch : nil)
            coreHas = ok ? capture : nil
            return ok
        }
    }

    /// Milliseconds since `t`.
    private static func ms(since t: DispatchTime) -> UInt64 { (DispatchTime.now().uptimeNanoseconds - t.uptimeNanoseconds) / 1_000_000 }

    private func canRecordInCar(_ epoch: Int, mic: CarMicrophone = .car) -> Bool {
        recLock.lock()
        defer { recLock.unlock() }
        return carConnected && (mic == .handset || carVoiceVisible) && micEpoch == epoch
    }

    private func start(handsFree: Bool, pressed: DispatchTime, his: Bool, carTake: Int? = nil) -> Bool {
        recLock.lock()
        startingMic = true
        lastFailure = nil
        let epochAtStart = micEpoch
        recLock.unlock()
        let opened: Bool
        #if os(iOS)
        micChoice = MicChoice.saved.available(inCar: carTake != nil)
        #endif
        if let epoch = carTake {
            #if os(iOS)
            if AVAudioApplication.shared.recordPermission != .granted {
                opened = false
            } else if let selected = micChoice.carInput(phoneTap: his) {
                // A phone press while another dashboard app is showing always
                // uses the handset. Only the voice screen can take the car mic.
                opened = MicrophoneStart.onPhone(allowed: {
                    canRecordInCar(epoch, mic: selected) && !interruption
                }, rebuild: {}) {
                    startCapture(handsFree: handsFree, pressed: pressed, his: his, carInput: (selected, epoch))
                }
            } else {
                opened = CarMicrophone.open(allowed: {
                    canRecordInCar(epoch) && !interruption && AVAudioApplication.shared.recordPermission == .granted
                }, phoneOffered: {
                    session.availableInputs?.contains(where: { $0.portType == .builtInMic }) == true
                }, capture: { mic in
                    startCapture(handsFree: handsFree, pressed: pressed, his: his, carInput: (mic, epoch)) == .opened
                })
            }
            #else
            opened = false
            #endif
        } else {
            #if os(iOS)
            opened = MicrophoneStart.onPhone(allowed: {
                recLock.lock()
                defer { recLock.unlock() }
                return micEpoch == epochAtStart && !carConnected && !interruption
            }, rebuild: freshEngine) {
                startCapture(handsFree: handsFree, pressed: pressed, his: his)
            }
            #else
            opened = startCapture(handsFree: handsFree, pressed: pressed, his: his) == .opened
            #endif
        }
        // Only a final failure of this take belongs on a microphone warning.
        recLock.lock()
        startingMic = false
        if opened || (carTake ?? epochAtStart) != micEpoch { lastFailure = nil }
        recLock.unlock()
        #if os(iOS)
        if !opened { releaseInput() }
        showInput()
        #endif
        if !opened { set(.idle) }
        return opened
    }

    static func hasHardware(_ format: AVAudioFormat) -> Bool {
        format.sampleRate.isFinite && format.sampleRate > 0 && format.channelCount > 0
    }

    /// An active session can precede the head unit exposing the new route. Keep the
    /// session active while the switch completes, off the main thread.
    private func routeReady(_ available: () -> Bool) -> Bool {
        let until = DispatchTime.now() + .milliseconds(2000)
        while !available() && car && DispatchTime.now() < until {
            Thread.sleep(forTimeInterval: 0.025)
        }
        return available()
    }

    private enum CaptureError: Error { case noInput, cancelled, routeChanged }

    private func startCapture(handsFree: Bool, pressed: DispatchTime, his: Bool, carInput: (mic: CarMicrophone, epoch: Int)? = nil) -> MicrophoneStart {
        halt()
        narration?.end()
        stopPlayback()
        recLock.lock()
        capture += 1
        let take = capture
        captured.removeAll()
        recLock.unlock()
        guard set(.listening(handsFree: handsFree, pressed: his)) else { return .failed }
        #if os(iOS)
        if let (mic, epoch) = carInput {
            guard canRecordInCar(epoch, mic: mic), select(mic), canRecordInCar(epoch, mic: mic) else { return .failed }
        } else {
            guard !car, selectPhoneInput() else { return .failed }
        }
        if carInput != nil || pinnedInput != nil || needsFreshInput { freshEngine() }
        #endif
        #if os(macOS)
        // a Mac has no audio session to say which microphone: pressed in front of him, its own, as the phone's in
        // his hand; hands free, its input as set (Mac/Input.swift)
        MacInput.choose(recEngine, builtIn: !handsFree)
        #endif
        let input = recEngine.inputNode
        #if os(iOS)
        micLog.debug("session ready \(Voice.ms(since: pressed), privacy: .public) ms after the press, input \(self.session.currentRoute.inputs.first?.portType.rawValue ?? "none", privacy: .public)")
        #endif
        // echo cancellation and noise suppression, hands free: without it a car's cabin and the phone's own
        // speaker get in. Left off with the phone in his hand (see the top of this file); the car does its own
        let processed = handsFree && !car
        if input.isVoiceProcessingEnabled != processed { try? input.setVoiceProcessingEnabled(processed) }
        processing = input.isVoiceProcessingEnabled
        // while it is on, what else plays (our own voice reading the next message among it) is turned down as
        // little as iOS allows, not to a whisper
        if processing, #available(iOS 17.0, macOS 14.0, *) {
            input.voiceProcessingOtherAudioDuckingConfiguration = AVAudioVoiceProcessingOtherAudioDuckingConfiguration(enableAdvancedDucking: false, duckingLevel: .min)
        }
        if carInput == nil && !car && (!Self.hasHardware(input.inputFormat(forBus: 0)) || !Self.hasHardware(input.outputFormat(forBus: 0))) {
            #if os(iOS)
            try? session.setActive(false, options: .notifyOthersOnDeactivation)
            #endif
            recEngine.stop()
            recEngine.reset()
            guard set(.listening(handsFree: handsFree, pressed: his)) else { return .failed }
        }
        guard routeReady({ Self.hasHardware(input.inputFormat(forBus: 0)) && Self.hasHardware(input.outputFormat(forBus: 0)) }),
              let to = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: Voice.micRate, channels: 1, interleaved: true) else {
            let format = input.inputFormat(forBus: 0)
            failed("no input came, \(Int(format.sampleRate)) Hz \(format.channelCount) ch, \(route)")
            return .failed
        }
        recLock.lock(); recording = true; recLock.unlock()
        // Use the tap's actual format: a route change can precede the first buffer.
        var converter: AVAudioConverter?
        var first = true
        let receive: AVAudioNodeTapBlock = { [weak self] buffer, _ in
            guard let self else { return }
            let from = buffer.format
            guard from.sampleRate > 0, from.channelCount > 0 else { return }
            if converter?.inputFormat != from { converter = AVAudioConverter(from: from, to: to) }
            guard let converter else { return }
            let capacity = AVAudioFrameCount(Double(buffer.frameLength) * to.sampleRate / from.sampleRate) + 32
            guard let out = AVAudioPCMBuffer(pcmFormat: to, frameCapacity: capacity) else { return }
            var given = false
            var error: NSError?
            converter.convert(to: out, error: &error) { _, status in
                if given { status.pointee = .noDataNow; return nil }
                given = true
                status.pointee = .haveData
                return buffer
            }
            guard error == nil, out.frameLength > 0, let data = out.int16ChannelData else { return }
            let bytes = Data(bytes: data[0], count: Int(out.frameLength) * 2)
            self.recLock.lock()
            // the core reads this as it comes and keeps it on the phone; how long a take may be is the core's to
            // say, so everything captured is held here until it is read
            if self.recording && self.capture == take {
                self.captured.append(bytes)
                #if os(iOS)
                self.micFrames.received()
                #endif
                self.recLock.signal()
                if first {
                    first = false
                    self.micLog.debug("first sound \(Voice.ms(since: pressed), privacy: .public) ms after the press")
                    self.audio.async { if self.capture == take && self.isRecording { self.beep(880) } }
                }
            }
            self.recLock.unlock()
        }
        var installed = false
        do {
            #if compiler(>=6.4)
            if #available(iOS 27, macOS 27, *) {
                try input.installAudioTap(onBus: 0, bufferSize: 2048, format: nil) { buffer, time in
                    receive(AVAudioPCMBuffer(copying: buffer), time)
                }
            } else {
                input.installTap(onBus: 0, bufferSize: 2048, format: nil, block: receive)
            }
            #else
            input.installTap(onBus: 0, bufferSize: 2048, format: nil, block: receive)
            #endif
            installed = true
            if let carInput, !canRecordInCar(carInput.epoch, mic: carInput.mic) { throw CaptureError.cancelled }
            try recEngine.start()
            #if os(iOS)
            if let (mic, epoch) = carInput {
                // Some head units start the engine before supplying any input, and a wireless one can take
                // a couple of seconds to. Nothing is lost meanwhile: the tap keeps all of it. Report the
                // capture as open only after converted samples are available for the core.
                let until = Date().addingTimeInterval(3)
                recLock.lock()
                while captured.isEmpty && micEpoch == epoch && recLock.wait(until: until) {}
                let heard = !captured.isEmpty
                recLock.unlock()
                guard canRecordInCar(epoch, mic: mic) else { throw CaptureError.cancelled }
                guard heard else { throw CaptureError.noInput }
            }
            guard inputMatches else { throw CaptureError.routeChanged }
            #endif
        } catch {
            switch error {
            case CaptureError.cancelled: break
            case CaptureError.noInput: failed("the \(carInput?.mic.rawValue ?? "selected") microphone sent no audio in 3 s, \(route)")
            case CaptureError.routeChanged: failed("the microphone route changed, \(route)")
            default: failed("the audio engine refused (\((error as NSError).code)), \(route)")
            }
            recLock.lock(); recording = false; recLock.broadcast(); recLock.unlock()
            Self.tearDownCapture(
                stopEngine: { recEngine.stop() },
                removeTap: { if installed { input.removeTap(onBus: 0) } },
                endProcessing: { endProcessing() }
            )
            return MicrophoneStart(error: error)
        }
        #if os(iOS)
        recLock.lock()
        micFrames.received()
        recLock.unlock()
        checkFrames(take)
        #endif
        micLog.debug("microphone running \(Voice.ms(since: pressed), privacy: .public) ms after the press")
        #if os(iOS)
        AppLog.add("mic", "running \(Voice.ms(since: pressed)) ms after the press\(carInput.map { ", \($0.mic.rawValue) microphone" } ?? ""), \(route)")
        #endif
        return .opened
    }

    #if os(iOS)
    private var micFrames = MicrophoneFrames() // under recLock

    // An engine can keep running without delivering any more buffers. Stop
    // that take so the next tap can start over, keeping the words we got.
    private func checkFrames(_ take: Int, at deadline: DispatchTime = .now() + .seconds(3)) {
        audio.asyncAfter(deadline: deadline) { [weak self] in
            guard let self, self.capture == take, self.isRecording else { return }
            self.recLock.lock()
            let next = self.micFrames.nextCheck()
            self.recLock.unlock()
            if let next {
                self.checkFrames(take, at: next)
            } else {
                self.micLog.error("The microphone stopped delivering audio")
                self.needsFreshInput = true
                self.halt()
            }
        }
    }
    #endif

    /// Stop the recording engine before removing its input tap: clearing the tap while RemoteIO is still
    /// delivering buffers can race `AUIOHelper::NotifyInputAvailable` onto a cleared callback pointer.
    static func tearDownCapture(stopEngine: () -> Void, removeTap: () -> Void, endProcessing: () -> Void) {
        stopEngine()
        removeTap()
        endProcessing()
    }

    /// Stop capturing, keeping what was captured for whoever is reading it.
    private func halt() {
        recLock.lock()
        let was = recording
        recording = false
        recLock.broadcast()
        recLock.unlock()
        guard was else { endProcessing(); return }
        Self.tearDownCapture(
            stopEngine: { recEngine.stop() },
            removeTap: { recEngine.inputNode.removeTap(onBus: 0) },
            endProcessing: { endProcessing() }
        )
        #if os(iOS)
        if !interruption && inputMatches { beep(660) }
        releaseInput()
        showInput()
        #else
        if !interruption { beep(660) }
        #endif
        if !interruption { set(.idle) }
    }

    /// The next tenth of a second or so of the microphone. Once it has been stopped, what is left of what was
    /// captured, and then nothing: that is how the core knows he has finished.
    func recordRead() -> Data {
        recLock.lock()
        defer { recLock.unlock() }
        let deadline = Date().addingTimeInterval(0.5)
        while recording && captured.count < 3200 {
            if !recLock.wait(until: deadline) { break }
        }
        if !captured.isEmpty {
            let out = captured
            captured.removeAll(keepingCapacity: true)
            return out
        }
        // a host must never hand back nothing while still recording: that means "stopped" to the core
        return recording ? Data(count: 320) : Data()
    }

    /// The core has finished with the microphone.
    func recordStop() {
        audio.sync {
            // a turn the core has finished with, after he opened the microphone again: his new capture stays
            let newer = coreHas.map { $0 != capture } ?? false
            coreHas = nil
            if !newer { forget() }
        }
    }

    /// Stop capturing and let go of what was caught. On the audio queue.
    private func forget() {
        halt()
        recLock.lock(); captured.removeAll(); held = false; carRequest.cancel(); recLock.unlock()
    }

    // MARK: tones

    /// Something went wrong and he may not be looking: two short low notes, the second lower.
    func uhOh() {
        audio.async {
            let activate = self.car && !self.talking && !self.playing
            if activate && !self.set(.speaking) { return }
            self.beep(392)
            self.beep(294)
            if activate { self.set(.idle) }
        }
    }

    /// On the audio queue.
    private func beep(_ frequency: Double) {
        // his media turned all the way down: no beep at all
        guard mediaVolume > 0.01 else { return }
        tone = try? AVAudioPlayer(data: Voice.wav(frequency: frequency, seconds: 0.12))
        tone?.volume = 0.5 * mediaVolume
        tone?.play()
        Thread.sleep(forTimeInterval: 0.18)
    }

    /// A mono 16-bit WAV of a sine tone (frequency 0: silence), built in memory.
    static func wav(frequency: Double, seconds: Double) -> Data {
        let rate = 22050
        let count = Int(Double(rate) * seconds)
        var samples = Data(capacity: count * 2)
        for i in 0..<count {
            // fade the ends so the tone does not click
            let edge = min(1, Double(min(i, count - i)) / (Double(rate) * 0.01))
            let v = frequency == 0 ? 0 : sin(2 * .pi * frequency * Double(i) / Double(rate)) * 0.6 * edge
            withUnsafeBytes(of: Int16(v * Double(Int16.max)).littleEndian) { samples.append(contentsOf: $0) }
        }
        var d = Data()
        func put32(_ v: Int) { withUnsafeBytes(of: UInt32(v).littleEndian) { d.append(contentsOf: $0) } }
        func put16(_ v: Int) { withUnsafeBytes(of: UInt16(v).littleEndian) { d.append(contentsOf: $0) } }
        d.append(contentsOf: Array("RIFF".utf8)); put32(36 + samples.count); d.append(contentsOf: Array("WAVEfmt ".utf8))
        put32(16); put16(1); put16(1); put32(rate); put32(rate * 2); put16(2); put16(16)
        d.append(contentsOf: Array("data".utf8)); put32(samples.count)
        d.append(samples)
        return d
    }
}
