import CarPlay
import SwiftUI
import Combine
import UIKit

/// A connection opens voice once, after both its navigation root and paired radio are ready.
struct CarVoiceLaunch {
    var rootPresented = false
    private var opened = false

    mutating func take(paired: Bool) -> Bool {
        guard rootPresented, paired, !opened else { return false }
        opened = true
        return true
    }
}

/// The most recent voice action waits until the car has confirmed its template is on screen.
struct CarVoicePresentation {
    private(set) var visible = false
    private var pending: (() -> Void)?
    private var retried = false

    /// Allow one more presentation on the same connection. Keep only its latest action.
    mutating func retry() -> Bool {
        guard !visible, !retried else { return false }
        retried = true
        return true
    }

    mutating func request(_ action: (() -> Void)?) -> (() -> Void)? {
        if visible { return action }
        if let action { pending = action }
        return nil
    }

    mutating func finish(_ success: Bool) -> (() -> Void)? {
        visible = success
        retried = false
        defer { pending = nil }
        return success ? pending : nil
    }
}

/// The car's screen, drawn from the core's [`CarView`] and nothing else: what is listed, in what order, what
/// each row says and what a tap does are the core's. This file only turns it into Apple's templates and sends
/// a tap back as the act the core gave.
///
/// Apple's rules for an app whose main way in is the voice shape it: the voice screen comes up first, no more
/// than three screens are up at once (the core's `carFits` says, and every push and every screen put over
/// another asks it first), and only the templates Apple lists for this kind of app are used ([`CarTemplates`]).
/// The microphone is used only while the voice screen is up, and the audio is held only for as long as the
/// conversation is on. Nothing here asks him to pick up his phone, or to type.
///
/// From iOS 27 the voice screen is put over the lists rather than in their place, so he can pick who he talks
/// with while the microphone stays open: a pick goes to the core as it says ([`carUnderVoice`]), and what he
/// is saying goes to the one he picked. Before iOS 27 it takes the whole screen, as it always has.
final class CarPlaySceneDelegate: UIResponder, CPTemplateApplicationSceneDelegate, CPInterfaceControllerDelegate {
    private var car: CPInterfaceController?
    private var tabBar: CPTabBarTemplate?
    /// The agent whose screen is pushed, by id, and that screen.
    private var agentScreen: (id: String, list: CPListTemplate)?
    private var voiceScreen: CPVoiceControlTemplate?
    private var presentation = CarVoicePresentation()
    private var permissionAlert: CPAlertTemplate?
    static func completed(_ success: Bool, _ error: Error?) {
        if !success, let error {
            NSLog("airband: CarPlay template: \(error.localizedDescription)")
            AppLog.add("car", "template error=\((error as NSError).code)")
        }
    }
    /// The voice screen is over the lists (iOS 27 on), not in their place.
    private var overlaid = false
    /// Who the voice screen up now was made for: its words name them, and a state's words cannot change.
    private var voiceFor: String??
    /// The button on the voice screen that names who is speaking (or who is working), and the one with
    /// their badges.
    private var speaker: CPBarButton?
    private var speakerFace: CPBarButton?
    /// The agents whose badges the top of the voice screen shows now, so they are drawn again only when they change.
    private var shownFaces: [String]?
    /// What is up, first to last, as the core counts screens.
    private var stack = CarStack()
    private var launch = CarVoiceLaunch()
    private var agentPage: UInt32 = 0
    private var shown: CarView?
    private var watching: Set<AnyCancellable> = []
    private var model: RadioModel { RadioModel.shared }
    /// The conversation was started from the car: it ends when the car goes.
    private var started = false
    /// The screens a development build was launched to show (`-airband.devCar "agent shop two"`), until they can be.
    private var devShot: String?
    /// And the voice screen over the agent's, once that is up.
    private var devVoice = false

    func templateApplicationScene(_ scene: CPTemplateApplicationScene, didConnect controller: CPInterfaceController) {
        car = controller
        controller.delegate = self
        AppLog.add("car", "didConnect")
        model.voice.inCar = true
        // in the car he is told by voice that his words went, before anything else is read to him
        model.desk.setInCar(car: true)
        agentPage = 0
        let view = carView()
        let tabs = tabs(for: view)
        tabBar = tabs
        shown = view
        stack = CarStack()
        launch = CarVoiceLaunch()
        devShot = Dev.text("devCar")
        controller.setRootTemplate(tabs, animated: false) { [weak self, weak controller] success, _ in
            guard let self, let controller, self.car === controller, success else { return }
            self.launch.rootPresented = true
            self.redraw()
        }
        Timer.publish(every: 60, tolerance: 5, on: .main, in: .common).autoconnect()
            .sink { [weak self] _ in self?.redraw() }.store(in: &watching)
        model.view.said.receive(on: DispatchQueue.main).sink { [weak self] _ in self?.redraw() }.store(in: &watching)
        model.$status.combineLatest(model.view.said.map(\.mic).removeDuplicates()).receive(on: DispatchQueue.main).sink { [weak self] _ in self?.show() }.store(in: &watching)
        model.view.said.map(\.calling).removeDuplicates().dropFirst().receive(on: DispatchQueue.main).sink { [weak self, weak controller] on in
            guard let self, let controller, self.car === controller else { return }
            if !on { self.close() }
            else if self.launch.rootPresented && self.voiceScreen == nil { self.open() }
        }.store(in: &watching)

    }

    func templateApplicationScene(_ scene: CPTemplateApplicationScene, didDisconnectInterfaceController controller: CPInterfaceController) {
        guard car === controller else { return }
        AppLog.add("car", "didDisconnect")
        watching.removeAll()
        if started { model.applyCalling(false) }
        started = false
        presentation = CarVoicePresentation()
        permissionAlert = nil
        model.voice.inCar = false
        model.desk.setInCar(car: false)
        (car, tabBar, agentScreen, voiceScreen, shown, voiceFor) = (nil, nil, nil, nil, nil, nil)
        overlaid = false
        stack = CarStack()
    }

    func templateDidAppear(_ template: CPTemplate, animated: Bool) {
        if template === voiceScreen && presentation.visible { model.voice.carVoiceShown(true) }
    }

    /// He went back from an agent's screen.
    func templateDidDisappear(_ template: CPTemplate, animated: Bool) {
        if template === voiceScreen { model.voice.carVoiceShown(false) }
        // gone from the navigation, not only covered by the voice screen
        guard let open = agentScreen, template === open.list, !(car?.templates.contains { $0 === open.list } ?? false) else { return }
        agentScreen = nil
        stack.gone(.agent)
        // the voice screen over the lists stays up, over the tabs now
        if overlaid && voiceScreen != nil { stack.push(.voice) }
    }

    /// The Talk tile on the car's dashboard, or a banner, was tapped: go straight into the conversation with
    /// the microphone open, for the agent the banner was about if there was one.
    func scene(_ scene: UIScene, openURLContexts contexts: Set<UIOpenURLContext>) {
        guard let url = contexts.first?.url, let route = OpenWith.route(url), model.view.paired else { return }
        if case .answer(let agent?) = route {
            // its question is read out, then the microphone opens for the answer
            converse(agent: agent) { self.model.answer(agent, fromCar: true) }
        } else {
            // the Talk tile, or a banner about no one in particular: everyone, and no message picked
            act(.talk(agent: nil, re: nil, listen: true))
        }
    }

    // MARK: the core's view

    /// The core's view, with the screen of the agent that is open, or of this one.
    private func carView(_ agent: String? = nil) -> CarView {
        model.desk.carPage(agent: agent ?? agentScreen?.id, room: CarTemplates.room, page: agentPage)
    }

    private func turn(to page: UInt32) {
        agentPage = page
        redraw()
    }

    private func tabs(for view: CarView) -> CPTabBarTemplate {
        CarTemplates.tabs(view, act: { [weak self] in self?.act($0) }, turn: { [weak self] in self?.turn(to: $0) })
    }

    /// Draw again what changed: the tabs, and the agent's screen (gone back from, once that agent has gone).
    private func redraw() {
        guard let tabBar else { return }
        let view = carView()
        agentPage = view.agentPage
        guard launch.rootPresented else { return }
        if launch.take(paired: view.paired), devShot == nil {
            if model.calling { open(using: view.voice) } else if let action = view.launch { act(action) }
        }
        if let shot = devShot { dev(shot, view) }
        // who is working, at the top of the voice screen, as it changes
        top(view.voice)
        // he picked someone else under the voice screen: its words name them
        renew(view.voice)
        guard view != shown else { return }
        let before = shown
        shown = view
        if view.tabs.map(\.kind) == before?.tabs.map(\.kind) {
            for (index, pair) in zip(tabBar.templates, view.tabs).enumerated() {
                let (template, tab) = pair
                let paged = tab.kind == .agents && (view.agentPage != before?.agentPage || view.agentPages != before?.agentPages)
                guard tab != before?.tabs[index] || paged, let list = template as? CPListTemplate else { continue }
                CarTemplates.update(list, tab: tab, view: view, act: { [weak self] in self?.act($0) }, turn: { [weak self] in self?.turn(to: $0) })
            }
        } else {
            tabBar.updateTemplates(tabs(for: view).templates)
        }
        guard let open = agentScreen else { return }
        if let agent = view.agent {
            guard agent != before?.agent else { return }
            open.list.updateSections(CarTemplates.sections(agent.sections, act: { [weak self] in self?.act($0) }))
        } else if voiceScreen == nil {
            agentScreen = nil
            stack.gone(.agent)
            car?.popToRootTemplate(animated: true, completion: Self.completed)
        }
    }

    /// For a screenshot: a tab ("teams"), or an agent's screen by what it is called ("agent shop two"), with
    /// the voice screen over it ("voice shop two"). Waits for the agent to be on the list.
    private func dev(_ shot: String, _ view: CarView) {
        let words = shot.split(separator: " ", maxSplits: 1).map(String.init)
        let kinds: [String: CarTabKind] = ["agents": .agents, "teams": .teams, "computers": .computers]
        if let kind = kinds[words[0]], let tabBar, let at = view.tabs.firstIndex(where: { $0.kind == kind }), at < tabBar.templates.count {
            devShot = nil
            tabBar.select(tabBar.templates[at])
            return
        }
        guard words.count == 2 else { return }
        let rows = view.tabs.flatMap { $0.sections.flatMap(\.rows) }
        guard case .open(let agent)? = rows.first(where: { $0.text == words[1] })?.act else { return }
        devShot = nil
        devVoice = words[0] == "voice"
        DispatchQueue.main.async { self.act(.open(agent: agent)) }
    }

    /// Do what a tap stood for, as the core gave it.
    private func act(_ act: CarAct) {
        // under the voice screen, a tap is what the core says it is there
        let act = overlaid && voiceScreen != nil ? carUnderVoice(act: act) : act
        // the screen it puts up, as the core says: one that does not fit, and is not up already, is not shown
        if let screen = carOpens(act: act), !(screen == .voice && voiceScreen != nil), !stack.fits(screen) { return }
        switch act {
        case .open(let agent):
            let view = carView(agent)
            guard let car, let screen = view.agent else { return }
            let list = CarTemplates.agent(screen, act: { [weak self] in self?.act($0) })
            agentScreen = (agent, list)
            shown = view
            stack.push(.agent)
            car.pushTemplate(list, animated: true) { [weak self] pushed, _ in
                guard let self else { return }
                if !pushed {
                    self.agentScreen = nil
                    self.stack.gone(.agent)
                }
                if pushed && self.devVoice {
                    self.devVoice = false
                    self.act(.talk(agent: agent, re: nil, listen: false))
                }
            }
        case .talk(let agent, let re, let listen):
            converse(agent: agent, re: re) {
                if listen && self.model.view.mic == .shut { Task { @MainActor in await self.model.talk(re: re, fromCar: true) } }
            }
        case .read(let agent, let message):
            converse(agent: agent) { self.model.readAloud(message) }
        case .tap(let message, let tapped):
            model.tell("It was not sent.") { try self.model.desk.tap(messageId: message, tapped: tapped) }
        }
    }

    // MARK: the conversation

    /// Look at the agent (or everyone), turn the conversation on, put up the voice screen, then `then`.
    private func converse(agent: String?, re: String? = nil, then: @escaping () -> Void) {
        guard let controller = car else { return }
        Task { @MainActor in
            guard self.car === controller else { return }
            if #available(iOS 27, *) {
                // the lists are under the voice screen: what he is saying goes to whoever he picks, as the core says
                self.model.address(agent: agent, re: re)
            } else if let agent { self.model.look(agent: agent) } else { self.model.look() }
            if !self.model.calling, await self.model.voice.authorize() != nil {
                guard self.car === controller, self.permissionAlert == nil, self.stack.fits(.alert) else { return }
                self.stack.push(.alert)
                let ok = CPAlertAction(title: "OK", style: .cancel) { [weak self] _ in
                    guard let self, self.car === controller else { return }
                    self.permissionAlert = nil
                    self.stack.gone(.alert)
                    controller.dismissTemplate(animated: true, completion: Self.completed)
                }
                let alert = CPAlertTemplate(titleVariants: self.carView().voice.noMic, actions: [ok])
                self.permissionAlert = alert
                controller.presentTemplate(alert, animated: true) { [weak self] success, error in
                    Self.completed(success, error)
                    guard !success, let self, self.permissionAlert === alert else { return }
                    self.permissionAlert = nil
                    self.stack.gone(.alert)
                }
                return
            }
            guard self.car === controller else { return }
            // CarPlay grants recording in conjunction with the visible voice template. Even a
            // dashboard shortcut must wait for presentation before starting any audio.
            self.open {
                guard self.car === controller, self.presentation.visible else { return }
                if !self.model.calling {
                    self.started = true
                    self.model.applyCalling(true)
                }
                then()
            }
        }
    }

    private func presented(_ screen: CPVoiceControlTemplate, _ up: Bool, _ error: Error?) {
        Self.completed(up, error)
        guard voiceScreen === screen else { return }
        model.voice.carVoiceShown(up)
        if !up && presentation.retry() {
            // Disconnection, closing the call or a replacement invalidates this attempt.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
                guard let self, self.voiceScreen === screen else { return }
                self.voiceScreen = nil
                self.stack.gone(.voice)
                self.open()
            }
            return
        }
        let action = presentation.finish(up)
        if up {
            show()
            action?()
        } else {
            (voiceScreen, voiceFor) = (nil, nil)
            stack.gone(.voice)
            model.notice = .warning("CarPlay could not open the voice screen. Try Talk again.")
        }
    }

    /// Run a voice action only after CarPlay has actually presented the template.
    private func open(using voice: CarVoice? = nil, then: (() -> Void)? = nil) {
        if voiceScreen != nil {
            let action = presentation.request(then)
            action?()
            return
        }
        guard let car, stack.fits(.voice) else { return }
        _ = presentation.request(then)
        let screen = made(voice ?? carView().voice)
        voiceScreen = screen
        stack.push(.voice)
        let up: (Bool, Error?) -> Void = { [weak self] success, error in
            self?.presented(screen, success, error)
        }
        // an SDK before iOS 27's (Xcode 26, as CI has) has no overlay: it builds the screen over everything
        #if compiler(>=6.4)
        if #available(iOS 27, *) {
            // over the lists, which stay where they are: he can pick who he talks with while he talks
            overlaid = true
            car.showOverlayTemplate(screen, animated: true, completion: up)
            return
        }
        #endif
        overlaid = false
        car.presentTemplate(screen, animated: true, completion: up)
    }

    /// The voice screen for the conversation as it is now, with its buttons.
    private func made(_ voice: CarVoice) -> CPVoiceControlTemplate {
        voiceFor = .some(voice.agent)
        let screen = CarTemplates.voice(voice, badge: { [weak self] side in voice.agent.flatMap { self?.badge(of: $0, side: side) } }, waiting: CarTemplates.grid(voice.faces, side: 150), press: { [weak self] in self?.press($0) })
        if #available(iOS 26.4, *) {
            screen.leadingNavigationBarButtons = [CPBarButton(title: voice.end) { [weak self] _ in
                guard let self else { return }
                Task { @MainActor in await self.model.setCalling(false) }
            }]
            // A button's words can change while the screen is up, which a state's cannot: this one says who
            // is speaking, or who he is talking with.
            let who = CPBarButton(title: voice.with) { _ in }
            who.isEnabled = false
            // and its badge beside its name, as on the phone
            let face = CPBarButton(image: voice.agent.flatMap { badge(of: $0, side: 28) } ?? UIImage()) { _ in }
            face.isEnabled = false
            screen.trailingNavigationBarButtons = [face, who]
            (speaker, speakerFace) = (who, face)
            shownFaces = nil
        }
        return screen
    }

    /// He picked someone else while the voice screen is over the lists: the same screen, its words for them.
    /// Only what is drawn changes; the microphone and what he is saying are the core's, and carry on.
    private func renew(_ voice: CarVoice) {
        // Keep the visible voice template in place for the duration of a take. Removing
        // it mid-recording can revoke the car microphone while the phone is still capturing.
        guard overlaid, presentation.visible, model.view.mic == .shut, let old = voiceScreen, let car,
              let was = voiceFor, was != voice.agent else { return }
        #if compiler(>=6.4)
        guard #available(iOS 27, *) else { return }
        presentation = CarVoicePresentation()
        model.voice.carVoiceShown(false)
        car.hideOverlayTemplate(animated: false) { [weak self] hidden, error in
            guard let self, self.voiceScreen === old else { return }
            guard hidden else {
                Self.completed(false, error)
                self.presented(old, true, nil)
                return
            }
            let screen = self.made(self.carView().voice)
            self.voiceScreen = screen
            car.showOverlayTemplate(screen, animated: false) { [weak self] up, error in
                self?.presented(screen, up, error)
            }
        }
        #endif
    }

    private func close() {
        started = false
        model.voice.carVoiceShown(false)
        guard voiceScreen != nil else { return }
        voiceScreen = nil
        voiceFor = nil
        presentation = CarVoicePresentation()
        stack.gone(.voice)
        var hidden = false
        #if compiler(>=6.4)
        if overlaid, #available(iOS 27, *) {
            car?.hideOverlayTemplate(animated: true, completion: Self.completed)
            hidden = true
        }
        #endif
        if !hidden { car?.dismissTemplate(animated: true, completion: Self.completed) }
        overlaid = false
        redraw()
    }

    /// A button on the voice screen.
    private func press(_ action: CarVoiceAction) {
        switch action {
        case .talk: Task { @MainActor in await self.model.talk(re: nil, fromCar: true) }
        case .cancel: model.cancelTalk()
        case .quiet:
            if model.reading != nil { model.stopReading() } else { model.voice.hush() }
        }
    }

    /// An agent's badge as a picture, found by its id: its two letters on its team's colour, as the phone shows it.
    private func badge(of agent: String, side: CGFloat) -> UIImage? {
        model.badge(of: agent).map { CarTemplates.badge($0.0, colour: $0.1, side: side) }
    }

    /// The top of the voice screen while nobody is speaking: who is working, with their badges, or the agent
    /// he is talking with.
    private func top(_ voice: CarVoice) {
        guard voiceScreen != nil, let speaker, let speakerFace else { return }
        if case .speaking = model.status { return }
        if speaker.title != voice.top { speaker.title = voice.top }
        let faces = voice.topFaces
        let key = faces.map { "\($0.agent) \($0.badge) \($0.colour.map(String.init) ?? "")" }
        guard key != shownFaces else { return }
        shownFaces = key
        speakerFace.image = faces.isEmpty ? UIImage() : CarTemplates.row(faces, height: 28)
    }

    /// Show the state the conversation is in, as the core says. The screen may drop a change that comes too
    /// soon after another, so what it shows is looked at again a moment later.
    private func show() {
        guard let screen = voiceScreen else { return }
        let wanted = CarTemplates.identifier(carVoiceKind(status: model.status, mic: model.view.mic))
        if case .speaking(let agent, let callsign) = model.status {
            if speaker?.title != (callsign ?? "") || shownFaces != nil {
                // one speaking with no callsign (the desk itself) shows no name: never the last one's
                speaker?.title = callsign ?? ""
                speakerFace?.image = agent.flatMap { badge(of: $0, side: 28) } ?? UIImage()
                shownFaces = nil
            }
        } else if let voice = shown?.voice {
            top(voice)
        }
        guard screen.activeStateIdentifier != wanted else { return }
        screen.activateVoiceControlState(withIdentifier: wanted)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { [weak self] in
            guard let self, self.voiceScreen === screen, screen.activeStateIdentifier != wanted else { return }
            self.show()
        }
    }
}

/// What is up on the car, first to last, as the core counts screens: nothing goes up that the core's
/// `carFits` refuses.
struct CarStack {
    private(set) var screens: [CarScreen] = [.tabs]
    func fits(_ next: CarScreen) -> Bool { carFits(screens: screens + [next]) }
    mutating func push(_ next: CarScreen) { screens.append(next) }
    /// That screen has gone, and whatever was over it.
    mutating func gone(_ screen: CarScreen) {
        if screen != .tabs, let at = screens.lastIndex(of: screen) { screens.removeSubrange(at...) }
    }
}

/// The core's car view as Apple's templates. Only the templates Apple lists for an app whose main way in is
/// the voice are made here.
enum CarTemplates {
    /// What Apple's CarPlay Developer Guide lists for this kind of app (driving task and voice-based
    /// conversational): action sheet, alert, grid, list, tab bar, voice control (iOS 26.4 on), information and
    /// point of interest. Any other throws when it is shown.
    static let allowed: [CPTemplate.Type] = [CPActionSheetTemplate.self, CPAlertTemplate.self, CPGridTemplate.self, CPListTemplate.self, CPTabBarTemplate.self, CPVoiceControlTemplate.self, CPInformationTemplate.self, CPPointOfInterestTemplate.self]

    /// How much this car can show.
    static var room: CarRoom {
        CarRoom(rows: UInt32(clamping: CPListTemplate.maximumItemCount), sections: UInt32(clamping: CPListTemplate.maximumSectionCount), tabs: UInt32(clamping: CPTabBarTemplate.maximumTabCount))
    }

    static func tabs(_ view: CarView, act: @escaping (CarAct) -> Void, turn: @escaping (UInt32) -> Void) -> CPTabBarTemplate {
        CPTabBarTemplate(templates: view.tabs.map { tab in
            let list = CPListTemplate(title: tab.title, sections: [])
            list.tabTitle = tab.title
            list.tabImage = UIImage(systemName: tab.symbol)
            update(list, tab: tab, view: view, act: act, turn: turn)
            return list
        })
    }

    static func update(_ list: CPListTemplate, tab: CarTab, view: CarView, act: @escaping (CarAct) -> Void, turn: @escaping (UInt32) -> Void) {
        var more: CPListItem?
        var buttons: [CPBarButton] = []
        if tab.kind == .agents && view.agentPages > 1 {
            let page = view.agentPage
            let next = page + 1 < view.agentPages ? page + 1 : 0
            let title = next == 0 ? "First agents" : "More agents"
            if room.rows > 1 {
                more = CPListItem(text: title, detailText: nil)
                more?.handler = { _, done in done(); turn(next) }
            }
            if page > 0 { buttons.append(CPBarButton(title: "Previous") { _ in turn(page - 1) }) }
            buttons.append(CPBarButton(title: title) { _ in turn(next) })
        }
        list.trailingNavigationBarButtons = buttons
        list.showsTabBadge = tab.needsYou
        list.updateSections(sections(tab.sections, more: more, act: act))
    }

    static func agent(_ agent: CarAgent, act: @escaping (CarAct) -> Void) -> CPListTemplate {
        CPListTemplate(title: agent.title, sections: sections(agent.sections, act: act))
    }

    static func sections(_ sections: [CarSection], more: CPListItem? = nil, act: @escaping (CarAct) -> Void) -> [CPListSection] {
        sections.enumerated().map { index, section in
            var items = section.rows.map { row -> CPListItem in
                let item: CPListItem
                if case .open? = row.act {
                    let text = [row.text, row.detail].compactMap { $0 }.joined(separator: " · ")
                    item = CPListItem(text: text, detailText: nil, image: row.picture.flatMap(picture))
                } else {
                    item = CPListItem(text: row.text, detailText: row.detail, image: row.picture.flatMap(picture))
                }
                if let tap = row.act {
                    item.handler = { _, done in
                        act(tap)
                        done()
                    }
                }
                return item
            }
            if index == sections.count - 1, let more { items.append(more) }
            return CPListSection(items: items, header: section.header, sectionIndexTitle: nil)
        }
    }

    static func picture(_ picture: CarPicture) -> UIImage? {
        switch picture {
        case .badge(let text, let colour): badge(text, colour: colour, side: 28)
        case .computer(let shape): RadioModel.glyph(shape).uiImage
        case .symbol(let name): UIImage(systemName: name)
        }
    }

    static func badge(_ text: String, colour: UInt8?, side: CGFloat) -> UIImage {
        badgePicture(text, fill: UIColor(Palette.team(colour)), side: side).withRenderingMode(.alwaysOriginal)
    }

    /// The most badges side by side at the top of the voice screen.
    static let rowMost = 3

    /// Agents' badges side by side, as the top of the voice screen shows those working.
    static func row(_ faces: [CarFace], height: CGFloat) -> UIImage {
        let shown = Array(faces.prefix(rowMost))
        let gap = (height * 0.15).rounded()
        let width = CGFloat(shown.count) * height + CGFloat(max(0, shown.count - 1)) * gap
        return UIGraphicsImageRenderer(size: CGSize(width: max(width, 1), height: height)).image { _ in
            for (at, face) in shown.enumerated() {
                badge(face.badge, colour: face.colour, side: height).draw(at: CGPoint(x: CGFloat(at) * (height + gap), y: 0))
            }
        }.withRenderingMode(.alwaysOriginal)
    }

    /// The agents he is talking with as a grid of their badges on their teams' colours, those not working
    /// dimmed: the voice screen's picture while it waits. Nothing when there are none.
    static func grid(_ faces: [CarFace], side: CGFloat) -> UIImage? {
        guard !faces.isEmpty else { return nil }
        let across = faces.count == 1 ? 1 : faces.count <= 4 ? 2 : 3
        let down = (faces.count + across - 1) / across
        let cell = side / CGFloat(max(across, down))
        let tile = (cell * (faces.count == 1 ? 0.8 : 0.86)).rounded()
        let left = (side - CGFloat(across) * cell) / 2, top = (side - CGFloat(down) * cell) / 2
        return UIGraphicsImageRenderer(size: CGSize(width: side, height: side)).image { _ in
            for (at, face) in faces.enumerated() {
                let x = left + CGFloat(at % across) * cell + (cell - tile) / 2
                let y = top + CGFloat(at / across) * cell + (cell - tile) / 2
                badge(face.badge, colour: face.colour, side: tile).draw(at: CGPoint(x: x, y: y), blendMode: .normal, alpha: face.working ? 1 : 0.4)
            }
        }.withRenderingMode(.alwaysOriginal)
    }

    /// The voice screen, each state with the core's words, mark and buttons. The talk button is the same
    /// toggle as the big button on the phone: the first press opens the microphone and the second sends.
    /// `waiting`: the picture while it waits (the agents' badges), in place of its mark.
    static func voice(_ voice: CarVoice, badge: @escaping (CGFloat) -> UIImage?, waiting: UIImage?, press: @escaping (CarVoiceAction) -> Void) -> CPVoiceControlTemplate {
        CPVoiceControlTemplate(voiceControlStates: voice.states.map { state in
            let picture = (state.badge ? badge(120) : nil) ?? (state.kind == .ready ? waiting : nil) ?? UIImage(systemName: state.symbol, withConfiguration: UIImage.SymbolConfiguration(pointSize: 72, weight: .semibold))
            var made = CPVoiceControlState(identifier: identifier(state.kind), titleVariants: state.titles, image: picture, repeats: false)
            #if compiler(>=6.4)
            if #available(iOS 27, *) {
                made = CPVoiceControlState(identifier: identifier(state.kind), titleVariants: state.titles, image: picture, backgroundImage: backdrop, repeats: false)
            }
            #endif
            if #available(iOS 26.4, *) {
                made.actionButtons = state.buttons.prefix(CPVoiceControlState.maximumActionButtonCount).map { button in
                    let b = CPButton(image: UIImage(systemName: button.symbol) ?? UIImage()) { _ in press(button.action) }
                    b.title = button.title
                    return b
                }
            }
            return made
        })
    }

    /// Behind the voice screen (iOS 27 on): the app's dark ground with the green of its mark glowing up from
    /// the foot, as the phone's screen is. No words. Drawn once.
    static let backdrop: UIImage = {
        let size = CGSize(width: 1280, height: 720)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        return UIGraphicsImageRenderer(size: size, format: format).image { context in
            UIColor(Colours.ground).setFill()
            context.fill(CGRect(origin: .zero, size: size))
            let glow = UIColor(Palette.signal)
            let colours = [glow.withAlphaComponent(0.16).cgColor, glow.withAlphaComponent(0).cgColor] as CFArray
            guard let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(), colors: colours, locations: [0, 1]) else { return }
            let foot = CGPoint(x: size.width / 2, y: size.height * 1.1)
            context.cgContext.drawRadialGradient(gradient, startCenter: foot, startRadius: 0, endCenter: foot, endRadius: size.height * 0.9, options: [])
        }.withRenderingMode(.alwaysOriginal)
    }()

    /// The identifier the voice screen knows a state by.
    static func identifier(_ kind: CarVoiceKind) -> String {
        switch kind {
        case .ready: "ready"
        case .listening: "listening"
        case .sending: "sending"
        case .speaking: "speaking"
        case .offline: "offline"
        }
    }
}
