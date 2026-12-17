// The car's screens are made only of the templates Apple lets this kind of app use, and never more than three
// are up at once.
import AVFoundation
import CarPlay
import XCTest
@testable import Airband

final class CarPlayTests: XCTestCase {
    func testPlaybackWaitsForTheInitialBufferButNeverHoldsTheEndOfAShortLine() {
        XCTAssertFalse(Voice.readyToPlay(seconds: 0.29, inCar: false, last: false))
        XCTAssertTrue(Voice.readyToPlay(seconds: 0.30, inCar: false, last: false))
        XCTAssertFalse(Voice.readyToPlay(seconds: 0.54, inCar: true, last: false))
        XCTAssertTrue(Voice.readyToPlay(seconds: 0.55, inCar: true, last: false))
        XCTAssertTrue(Voice.readyToPlay(seconds: 0.10, inCar: true, last: true))
        XCTAssertTrue(Voice.readyToPlay(seconds: 0.10, inCar: false, last: true))
    }

    private func row(_ text: String, _ act: CarAct?) -> CarRow { CarRow(text: text, detail: nil, picture: .symbol(name: "mic.fill"), act: act) }
    private var sample: CarView {
        let agents = CarTab(kind: .agents, title: "Agents", symbol: "person.2.fill", needsYou: true, sections: [
            CarSection(header: nil, rows: [row("Talk to everyone", .talk(agent: nil, re: nil, listen: true)), CarRow(text: "shop two", detail: "2 minutes ago", picture: .badge(badge: "S2", colour: 1), act: .open(agent: "a2"))]),
        ])
        let teams = CarTab(kind: .teams, title: "Teams", symbol: "square.grid.2x2.fill", needsYou: true, sections: [
            CarSection(header: "shop", rows: [CarRow(text: "shop two", detail: "2 minutes ago", picture: .badge(badge: "S2", colour: 1), act: .open(agent: "a2"))]),
        ])
        let computers = CarTab(kind: .computers, title: "Computers", symbol: "desktopcomputer", needsYou: false, sections: [
            CarSection(header: nil, rows: [CarRow(text: "studio", detail: "Can\u{2019}t reach", picture: .computer(picture: .studio), act: nil)]),
        ])
        let agent = CarAgent(id: "a2", title: "shop two", sections: [
            CarSection(header: "Answer", rows: [row("Allow", .tap(message: "q", tapped: .allow)), row("Deny", .tap(message: "q", tapped: .deny))]),
            CarSection(header: nil, rows: [row("Reply", .talk(agent: "a2", re: "q", listen: true)), row("Read aloud", .read(agent: "a2", message: "q"))]),
            CarSection(header: "Latest", rows: [row("It wants to push", .read(agent: "a2", message: "q"))]),
        ])
        let states = [CarVoiceKind.ready, .listening, .sending, .speaking, .offline].map { CarVoiceState(kind: $0, titles: ["Waiting"], symbol: "mic.fill", badge: false, buttons: [CarVoiceButton(action: .talk, title: "Talk", symbol: "mic.fill")]) }
        return CarView(agentPage: 0, agentPages: 1, paired: true, launch: .talk(agent: nil, re: nil, listen: false), tabs: [agents, teams, computers], agent: agent, voice: CarVoice(faces: [CarFace(agent: "a2", callsign: "shop two", badge: "S2", colour: 1, working: true)], busy: "shop two working\u{2026}", agent: "a2", with: "shop two", states: states, end: "End", top: "shop two working\u{2026}", topFaces: [], noMic: ["No microphone"]))
    }

    func testRosterRowsStayOnOneLineAndOlderAgentsHaveAPageControl() throws {
        var view = sample
        view.agentPages = 2
        var page: UInt32?
        let tabs = CarTemplates.tabs(view, act: { _ in }, turn: { page = $0 })
        let list = try XCTUnwrap(tabs.templates.first as? CPListTemplate)
        let items = try XCTUnwrap(list.sections.first).items
        let agent = try XCTUnwrap(items[1] as? CPListItem)
        XCTAssertEqual(agent.text, "shop two · 2 minutes ago")
        XCTAssertNil(agent.detailText)
        XCTAssertNil(list.sections.first?.header)
        XCTAssertEqual(list.trailingNavigationBarButtons.last?.title, "More agents")
        if CarTemplates.room.rows > 1 {
            let more = try XCTUnwrap(items.last as? CPListItem)
            XCTAssertEqual(more.text, "More agents")
            more.handler?(more, {})
            XCTAssertEqual(page, 1)
        }
    }

    func testColdStartOpensVoiceOnceWhenBothTheCarAndRadioAreReady() {
        var launch = CarVoiceLaunch()
        XCTAssertFalse(launch.take(paired: true))
        launch.rootPresented = true
        XCTAssertFalse(launch.take(paired: false))
        XCTAssertTrue(launch.take(paired: true))
        XCTAssertFalse(launch.take(paired: true))
        launch = CarVoiceLaunch()
        launch.rootPresented = true
        XCTAssertTrue(launch.take(paired: true))
    }

    func testAudioWaitsForTheVisibleVoiceTemplateAndFailedActionsAreDiscarded() {
        var screen = CarVoicePresentation()
        var opened: [String] = []
        XCTAssertNil(screen.request { opened.append("stale") })
        XCTAssertNil(screen.finish(false))
        XCTAssertNil(screen.finish(true))
        XCTAssertTrue(opened.isEmpty)

        screen = CarVoicePresentation()
        XCTAssertNil(screen.request { opened.append("first recipient") })
        XCTAssertNil(screen.request { opened.append("chosen recipient") })
        let afterPresentation = screen.finish(true)
        afterPresentation?()
        XCTAssertEqual(opened, ["chosen recipient"])
        XCTAssertNil(screen.finish(true))
        let whileVisible = screen.request { opened.append("mic tap") }
        whileVisible?()
        XCTAssertEqual(opened, ["chosen recipient", "mic tap"])
    }

    func testCarMicButtonCannotRestartCaptureAfterTheCoreRefusesIt() {
        let voice = Voice()
        voice.inCar = true
        XCTAssertFalse(voice.recordStart(rate: 0))
        // A manual take starts on the core's capture thread. The UI callback for that
        // same press can arrive afterwards and must never start a second engine.
        voice.openMic(onScreen: false)
        XCTAssertFalse(voice.micBusy)
        voice.recordStop()
        voice.openMic(onScreen: false)
        XCTAssertFalse(voice.micBusy)
    }

    private func allowed(_ template: CPTemplate) -> Bool {
        CarTemplates.allowed.contains { type(of: template) == $0 }
    }

    func testEveryScreenIsATemplateAppleAllowsThisKindOfApp() {
        let view = sample
        let tabs = CarTemplates.tabs(view, act: { _ in }, turn: { _ in })
        let agent = CarTemplates.agent(view.agent!, act: { _ in })
        let voice = CarTemplates.voice(view.voice, badge: { _ in nil }, waiting: nil, press: { _ in })
        for template in [tabs, agent, voice] + tabs.templates { XCTAssertTrue(allowed(template), "\(type(of: template))") }
        XCTAssertEqual(tabs.templates.count, 3)
        XCTAssertEqual(voice.voiceControlStates.map(\.identifier), ["ready", "listening", "sending", "speaking", "offline"])
        // Apple's list, and nothing it leaves out for this kind of app
        for refused: CPTemplate.Type in [CPNowPlayingTemplate.self, CPContactTemplate.self, CPMapTemplate.self, CPSearchTemplate.self] {
            XCTAssertFalse(CarTemplates.allowed.contains { $0 == refused }, "\(refused)")
        }
    }

    /// Under the voice screen over the lists (iOS 27), picking an agent talks with it, the microphone as it is,
    /// and opens nothing more; behind the voice screen is the app's ground, with no words.
    func testUnderTheVoiceScreenPickingAnAgentTalksWithIt() throws {
        XCTAssertEqual(carUnderVoice(act: .open(agent: "a2")), .talk(agent: "a2", re: nil, listen: false))
        XCTAssertEqual(carUnderVoice(act: .talk(agent: nil, re: nil, listen: true)), .talk(agent: nil, re: nil, listen: true))
        let voice = CarTemplates.voice(sample.voice, badge: { _ in nil }, waiting: nil, press: { _ in })
        // the backdrop is iOS 27's, built only by an SDK that has it (as in CarTemplates.voice)
        #if compiler(>=6.4)
        if #available(iOS 27, *) {
            // the car keeps it at its own scale: the same picture, the same shape
            for state in voice.voiceControlStates {
                let size = try XCTUnwrap(state.backgroundImage).size
                XCTAssertEqual(size.width / size.height, CarTemplates.backdrop.size.width / CarTemplates.backdrop.size.height, accuracy: 0.01)
            }
        }
        #else
        _ = voice
        #endif
    }

    func testNoTapEverPutsUpMoreThanThreeScreens() {
        let view = sample
        let opens: [(CarStack, CarAct)] = {
            var onTabs: [(CarStack, CarAct)] = view.tabs.flatMap { $0.sections.flatMap(\.rows) }.compactMap(\.act).map { (CarStack(), $0) }
            onTabs += view.launch.map { [(CarStack(), $0)] } ?? []
            var agent = CarStack()
            agent.push(.agent)
            return onTabs + view.agent!.sections.flatMap(\.rows).compactMap(\.act).map { (agent, $0) }
        }()
        for (stack, act) in opens {
            var stack = stack
            if let next = carOpens(act: act) {
                XCTAssertTrue(stack.fits(next), "\(act)")
                stack.push(next)
            }
            XCTAssertLessThanOrEqual(stack.screens.count, 3)
        }
        // what would go past three, or out of order, is refused
        var full = CarStack()
        full.push(.agent)
        full.push(.voice)
        XCTAssertFalse(full.fits(.voice))
        XCTAssertFalse(full.fits(.alert))
        XCTAssertFalse(full.fits(.agent))
        var tabs = CarStack()
        tabs.push(.voice)
        XCTAssertFalse(tabs.fits(.agent))
    }
}

extension CarPlayTests {
    func testOnlyTheLastScheduledBufferCompletesTheLine() {
        let line = Playback()
        let first = line.nextBuffer()
        let last = line.nextBuffer()
        first.signal()
        XCTAssertEqual(line.tail?.wait(timeout: .now()), .timedOut)
        last.signal()
        XCTAssertEqual(line.tail?.wait(timeout: .now()), .success)
        XCTAssertNil(line.failure)
    }

    func testInterruptionWakesTheWaiterAndLateCompletionDoesNotChangeTheResult() {
        let line = Playback()
        let old = line.nextBuffer()
        line.end("Interrupted")
        XCTAssertEqual(old.wait(timeout: .now()), .success)
        let next = Playback()
        let new = next.nextBuffer()
        old.signal()
        line.end()
        XCTAssertEqual(line.failure, "Interrupted")
        XCTAssertEqual(new.wait(timeout: .now()), .timedOut)
        next.end()
        XCTAssertEqual(new.wait(timeout: .now()), .success)
        XCTAssertNil(next.failure)
    }

    func testPlaybackKeepsAnEarlierFailureThroughAnEmptyFinalPart() {
        let voice = Voice()
        XCTAssertNil(voice.play(rate: 0, pcm: Data([0, 0]), last: false))
        XCTAssertNotNil(voice.play(rate: 16000, pcm: Data(), last: true))
        XCTAssertNotNil(voice.play(rate: 16000, pcm: Data([0]), last: true))
        XCTAssertNotNil(voice.play(rate: 16000, pcm: Data(), last: true))
    }

    func testOneRetryKeepsOnlyTheLatestVoiceAction() {
        var screen = CarVoicePresentation()
        var taps = [Int]()
        XCTAssertNil(screen.request { taps.append(1) })
        XCTAssertTrue(screen.retry())
        XCTAssertNil(screen.request { taps.append(2) })
        XCTAssertFalse(screen.retry())
        let action = screen.finish(true)
        action?()
        XCTAssertEqual(taps, [2])
        XCTAssertFalse(screen.retry())
    }

    func testAWarningLeavesTheAudioRouteOutOfSpeech() {
        let warning = Notice(text: "No microphone.", level: .warning, detail: " (route details)")
        XCTAssertTrue(warning.spoken.contains("No microphone."))
        XCTAssertFalse(warning.spoken.contains("route details"))
    }
}

extension CarPlayTests {
    func testMicTapAfterDisconnectRecoversWithoutAnInterruptionEnd() {
        let voice = Voice()
        let quiet = Data(repeating: 0, count: 3200)
        voice.inCar = true
        voice.openMic(onScreen: true)
        XCTAssertTrue(voice.micBusy)
        NotificationCenter.default.post(name: AVAudioSession.interruptionNotification, object: nil,
                                        userInfo: [AVAudioSessionInterruptionTypeKey: AVAudioSession.InterruptionType.began.rawValue])
        voice.inCar = false
        XCTAssertFalse(voice.micBusy)
        XCTAssertNotNil(voice.play(rate: 16000, pcm: quiet, last: true))
        voice.prepareForMicTap()
        XCTAssertNil(voice.play(rate: 16000, pcm: quiet, last: true))
        XCTAssertFalse(voice.micBusy)
    }

    func testPlaybackRecoversForTheNextLineAfterInterruption() {
        let voice = Voice()
        let quiet = Data(repeating: 0, count: 3200)
        // Same empty final flush as a streamed voice. No permissions or audible samples needed.
        XCTAssertNil(voice.play(rate: 16000, pcm: quiet, last: false))
        let name = AVAudioSession.interruptionNotification
        NotificationCenter.default.post(name: name, object: nil, userInfo: [AVAudioSessionInterruptionTypeKey: AVAudioSession.InterruptionType.began.rawValue])
        XCTAssertNotNil(voice.play(rate: 16000, pcm: Data(), last: true))
        NotificationCenter.default.post(name: name, object: nil, userInfo: [AVAudioSessionInterruptionTypeKey: AVAudioSession.InterruptionType.ended.rawValue])
        XCTAssertNil(voice.play(rate: 16000, pcm: quiet, last: false))
        XCTAssertNil(voice.play(rate: 16000, pcm: Data(), last: true))
    }
}
