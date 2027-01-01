import SwiftUI
#if os(iOS)
import UIKit
#endif

/// Let SwiftUI build each large section in its own body pass. Calling all of the feed's
/// view getters in one pass overflowed the iPhone main stack while building the composer.
private struct FeedSection<Content: View>: View {
    let content: () -> Content
    var body: some View { content() }
}

struct FeedView: View {
    @EnvironmentObject var model: RadioModel
    /// What he typed and has not sent. Also written to the phone as it changes ([`FeedView.keptDraft`]), so the
    /// system closing the app in the background does not lose it.
    @State var draft = ""
    /// What the box held when he closed the list of commands or agents with Escape: the list stays closed until
    /// he types on.
    @State var listsClosedAt: String?
    @State var showSetup = false
    /// Search is open.
    @State var showSearch = false
    /// His poke has just got where it was going: the button says so for a moment.
    @State var pokedNow = false
    /// Raised each time the box sends on macOS: the text field is made anew, empty.
    @State var boxMade = 0
    /// He pressed send while talking, with words typed before: what he said is sent with them once it is made out.
    @State var sendWhenInBox = false
    /// The first run: shown once, until he has been through it.
    @State private var onboarding = !UserDefaults.standard.bool(forKey: "airband.onboarded")
    /// How far his finger has pulled the list of agents open (positive) or closed (negative), while it drags.
    /// Held in an object of its own, as the pull back is, and read only by the view that moves (`DrawerStage`): a
    /// step of the finger moves the list, and draws nothing of the chat under it again.
    @State var drawerPull = DrawerPull()
    var drawerDrag: CGFloat {
        get { drawerPull.drag }
        nonmutating set { drawerPull.drag = newValue }
    }
    /// Where the list of agents was scrolled to, for it to open there again: kept here, as the list goes each time it closes.
    @State var menuPlace = MenuPlace()
    /// How far his finger has pulled this team's or agent's chat to the right, on his way back to everyone's. Held
    /// in an object of its own and read only by the view that moves (`SwipeBackStage`): a step of the finger moves
    /// the chat, and draws nothing else of the screen again.
    @State var back = SwipeBack()
    var backDrag: CGFloat {
        get { back.drag }
        nonmutating set { back.drag = newValue }
    }
    /// SwiftUI drags can be cancelled without an onEnded. Settle them when their gesture
    /// state clears. On iOS the edge pan reports cancellation directly.
    #if !os(iOS)
    @GestureState var edgeSwiping = false
    #endif
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @GestureState var drawerSwiping = false
    /// Just moved to another chat: it is put at its end without a glide.
    @State var arriving = false
    /// How wide the chat is: how far a swipe back has to go.
    @State var chatWidth: CGFloat = 390
    @State var showScan = false
    /// What the agents at work are doing, typed out a letter at a time. Kept here but watched only by the line that
    /// shows it (`WorkingFoot`): each letter redraws that line, not the whole chat and the box he types in.
    @State var ticker = Ticker()
    @State var showQuick = false
    /// The live panel is up: what the agents say and do as it comes in, slid up from the line of who is at work.
    @State var liveOpen = false
    /// How far his finger has pulled the + panel down, on its way to closing it.
    @State var panelPull: CGFloat = 0
    #if DEBUG
    @State private var showProse = false
    #endif
    @State var typingOpen = false
    #if !os(iOS)
    /// Focus the text box once `typingRow` finishes mounting on macOS.
    @State var wantTypingFocus = false
    #endif
    /// Is the end of the chat on screen, and a count that goes up each time he asks to be taken there.
    /// Follow the end until he scrolls away. A keyboard or layout animation can briefly
    /// hide the last row without changing where he wants to read.
    @State var atEnd = true
    @State var bottomInset: CGFloat = 0
    /// Whether the end is on screen and whether he is scrolling. Held in a plain reference box (like `MenuPlace`) so updating them while
    /// scrolling never invalidates `FeedView.body` mid-scroll.
    @State var scroll = ScrollMemory()
    /// The chat has had nothing in it for a moment (or he has no agents): only then does the blank page take its
    /// place. A chat that empties for an instant (a computer reconnecting, a tower updating) keeps its scroll view
    /// and where he is in it; swapped out and back, it began again at its newest lines and jumped.
    @State private var emptyShown = false
    // A single agent always has a row of its own, even before its first message.
    private var noMessages: Bool { model.view.feed.isEmpty && model.view.sending.isEmpty && model.view.takes.isEmpty }
    private var emptyNow: Bool { noAgents || (model.only == nil && noMessages) }
    @State var toEnd = 0
    #if os(iOS)
    /// The way to move the chat's list (ChatList.swift).
    @State var pilot = ChatPilot()
    #endif
    /// The messages on screen now, by id: what is not among them is scrolled away. Watched by the bubble alone, so
    /// the chat is not drawn again each time a line scrolls in or out.
    @State private var onScreen = OnScreen()
    /// How tall the buttons at the bottom are, with all that stands over them: the chat's inset there.
    @State var footHeight: CGFloat = 0
    #if os(iOS)
    @State var typing = false
    /// Direct handle to the persistently mounted iOS `ComposerField` so tapping Type focuses it immediately.
    @State var composer = ComposerController()
    #else
    @FocusState var typing: Bool
    #endif
    /// He has just turned reading aloud on: a line says so for a moment.
    @State var joined = false
    @State var joinedNote = 0
    /// The sheet that starts a new agent, opened from the screen that has none yet.
    /// The hint from the speaker button is up ([`Hints.speaker`]); and it has been shown this run.
    @State var speakerHint = false
    @State var speakerHinted = false
    #if os(iOS)
    /// How wide the window is, measured (not its size class): it changes as the phone turns or unfolds and as Split
    /// View resizes the window, and the chat keeps its place, its draft and its pick through each change.
    @State var windowWidth: CGFloat = 0
    /// A wide window (an unfolded phone held wide, an iPad on its side, a Mac): the teams and agents stay open down
    /// the left, and the chat has the rest. Narrower (a phone, the unfolded phone held tall, an iPad mini upright)
    /// has the phone's layout, the list a drawer.
    var wide: Bool { windowWidth >= Readable.sidebarFrom && model.paired }
    #else
    /// A Mac's window is always wide: the teams and agents stay open down the left, and the chat has the rest.
    var wide: Bool { model.paired }
    #endif
    /// The grid of agents at work, shown on an iPad in place of the chat (a Mac shows it in its window, MacRoot).
    @ObservedObject var grid = GridShown.shared
    #if os(iOS)
    /// An iPad, not a phone: it has the grid, and the button at the top that turns it.
    var pad: Bool { UIDevice.current.userInterfaceIdiom == .pad }
    var padGrid: Bool { pad && grid.on && model.paired }
    #else
    var padGrid: Bool { false }
    #endif

    var body: some View {
        #if DEBUG && os(iOS)
        let _ = DevFrames.body("feedview")
        #endif
        HStack(spacing: 0) {
            if wide {
                AgentsMenu(place: menuPlace, openSetup: { showSetup = true }).environmentObject(model)
                    .frame(width: 320).background(Palette.card.ignoresSafeArea())
                Rectangle().fill(Palette.raised).frame(width: 1).ignoresSafeArea()
            }
            FeedSection { column }.onPreferenceChange(ChatRoom.self) { scroll.room = $0 }
        }
        #if os(iOS)
        // Only track the hardware home-indicator inset (< 100pt), never the keyboard safe area,
        // so keyboard presentation never invalidates FeedView.body mid-animation.
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.bottom } action: { inset in
            if inset < 100, abs(bottomInset - inset) > 0.5 { bottomInset = inset }
        }
        .onGeometryChange(for: CGFloat.self) { g in g.size.width + g.safeAreaInsets.leading + g.safeAreaInsets.trailing } action: { windowWidth = $0 }
        #endif
        // the window grown wide with the drawer open (turned, unfolded): the list is down the left now, so the drawer
        // is closed, and does not come back over the chat when it is narrow again
        .onChange(of: wide) { _, now in if now && model.view.agentsOpen { model.showAgents(false) } }
        .overlay { if !wide && model.paired { drawer } }
        // each named agent's picture, and which session each lead runs in, asked of his computers as soon as his
        // agents are known and again as they change: here, on the screen always shown, and not only when the side
        // menu is open, so the badges in the chat show their pictures from the start
        .task(id: model.view.rooms.flatMap { $0.members.map(\.id) } + model.view.workers.map(\.lead)) {
            guard let desk = model.desk, !model.view.demo, !model.view.rooms.isEmpty else { return }
            _ = await Task.detached { desk.definedAgents() }.value
            model.refresh()
        }
        .overlay { live }
        // the microphone recording: light round the edge of the whole screen
        .overlay { if glow.showsEdge { RecordingGlow(style: .edge) } }
        .animation(.easeInOut(duration: 0.35), value: glow.on)
        .background(Palette.ground.ignoresSafeArea())
        .foregroundStyle(Palette.ink)
        #if os(macOS)
        // back to everyone, from a team or an agent: a chevron in the window's toolbar, and Command-[
        .toolbar {
            ToolbarItem(placement: .navigation) {
                if awayFromAll {
                    Button { goBack() } label: { Image(systemName: "chevron.left") }
                        .keyboardShortcut("[", modifiers: .command)
                        .accessibilityLabel("Back").tip("Back")
                }
            }
        }
        #endif
        .sheet(isPresented: $showSetup) { SetupView().environmentObject(model) }
        .sheet(isPresented: $showSearch) { SearchView().environmentObject(model) }
        // his accounts on one computer, from a line whose failure is the account's
        .sheet(item: $model.accountsAsked) { asked in
            NavigationStack {
                AccountsView(opening: asked.station)
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { model.accountsAsked = nil } } }
            }
            .environmentObject(model)
            #if os(macOS)
            // a Mac's sheet is only as big as what it holds asks: room for the accounts and their buttons
            .frame(minWidth: 540, minHeight: 520)
            #endif
        }
        .fullScreenCover(isPresented: $onboarding) { OnboardingView().environmentObject(model) }
        // several computers and no default one chosen: he is asked once, before anything can be sent. Each is
        // named as the core names it to him.
        // Shown with the computers as they are now, and drawn again when one's name changes while it is up.
        .confirmationDialog("Default computer", isPresented: Binding(get: { model.view.chooseMain && !onboarding && !showScan }, set: { _ in }), titleVisibility: .visible, presenting: model.computers) { computers in
            ForEach(computers, id: \.self) { c in Button { model.setMainComputer(c.id) } label: { Label(c.name, glyph: RadioModel.glyph(c.picture)) } }
        } message: { _ in
            Text(RadioModel.mainComputerNote)
        }
        .fullScreenCover(isPresented: $showScan) { ScanSheet().environmentObject(model) }
        // a device being added that no screen up draws (an invitation pasted on the chat's own screen, a pairing
        // that ended after the first run closed, the new device come to an invitation he left to send): a sheet of
        // its own until it is over
        .joinSheet(free: !onboarding && !showSetup && !showScan)
        .sheet(item: $model.contextAsked) { ask in ContextView(m: ask.m).environmentObject(model).windowButtons() }
        .sheet(item: $model.newAgentAsk) { ask in NewAgentSheet(room: ask.room, helper: ask.helper).joinSheet().environmentObject(model).windowButtons() }
        .sheet(item: $model.orgAsk) { ask in TeamOrgSheet(room: ask.room).environmentObject(model).windowButtons() }
        .sheet(item: $model.editAgentAsk) { ask in EditAgentSheet(name: ask.name, sessionId: ask.sessionId, definedId: ask.definedId).environmentObject(model).windowButtons() }
        .sheet(item: $model.mediaAsked) { ask in AgentMediaSheet(ask: ask).environmentObject(model).windowButtons() }
        .sheet(item: $model.handoffAsk) { ask in HandoffSheet(agent: ask.agent).joinSheet().environmentObject(model).windowButtons() }
        .sheet(item: $model.unstartedAsk) { ask in UnstartedSheet(computer: ask.computer).joinSheet().environmentObject(model).windowButtons() }
        .conversationSheet(model)
        #if os(macOS)
        // the menus' New Agent and Settings, while this window is in front (Mac/MacApp.swift)
        .focusedSceneValue(\.feedActions, FeedActions(newAgent: { model.askNewAgent(in: model.room) }, settings: { showSetup = true }))
        #endif
        .task { await ticker.run { model.view.working } }
        // he has the speaker on, however he turned it on: the hint for it goes, and is due again only once he
        // has gone a long while without it
        .onChange(of: model.calling, initial: true) { _, on in
            if on { Hints.speakerUsed(); speakerHint = false }
        }
        // his first message this run is answered: the moment to say what the speaker does, once
        .onChange(of: model.view.feed.last?.id) { _, _ in
            guard !speakerHinted, !model.calling, !model.listening, model.reading == nil, model.caption == nil, Hints.speakerHintDue,
                  let last = model.view.feed.last, !last.his, model.view.feed.contains(where: { $0.his && $0.at >= Hints.since && $0.at <= last.at }) else { return }
            speakerHinted = true
            Hints.speakerHinted()
            withAnimation(.easeOut(duration: 0.25)) { speakerHint = true }
        }
    }

    /// The live panel over everything, and the chat dimmed behind it: a tap there, or a pull down, closes it.
    @ViewBuilder private var live: some View {
        ZStack {
            if liveOpen {
                Color.black.opacity(0.4).ignoresSafeArea().onTapGesture { showLive(false) }
                    .accessibilityLabel("Close").accessibilityAddTraits(.isButton)
                    .transition(.opacity)
                LivePanel(close: { showLive(false) }).environmentObject(model)
                    .transition(.move(edge: .bottom))
            }
        }
        .animation(.snappy(duration: 0.3), value: liveOpen)
        #if DEBUG
        // development only: `-airband.devTypeOverLive YES` brings the keyboard up a moment after the panel opens,
        // as a reply picked elsewhere does, for the UI test that it closes the panel
        .task(id: liveOpen) {
            guard liveOpen, Dev.flag("devTypeOverLive") else { return }
            try? await Task.sleep(for: .seconds(3))
            typingOpen = true
            typing = true
        }
        #endif
    }

    /// The core keeps the panel's lines only while it is up. Opened, it takes the keyboard's place: the keyboard
    /// goes down (what he typed stays in the box), so all of the panel shows.
    func showLive(_ open: Bool) {
        if open { typing = false }
        model.showLive(open)
        liveOpen = open
    }

    /// The box he types in; in the chat of an agent he put away or hid, the way to bring it back instead.
    @ViewBuilder private var foot: some View {
        if let menu = model.view.agentMenu, menu.hidden {
            HiddenFoot(agent: menu.agent)
        } else if let menu = model.view.agentMenu, menu.archived {
            ArchivedFoot(agent: menu.agent)
        } else {
            FeedSection { bar }
        }
    }

    /// A compact link under the chips while an Agent Builder started from this chat is booting or open.
    @ViewBuilder private func builderBar(_ builder: DeskBuilderLink) -> some View {
        Group {
            if builder.ready, let id = builder.agent {
                Button { model.look(agent: id) } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "wand.and.stars").font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.signal)
                        Text("Open \(builder.name ?? "Agent Builder")").font(.subheadline.weight(.medium)).foregroundStyle(Palette.ink).lineLimit(1)
                        Spacer(minLength: 4)
                        Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.quiet)
                    }
                    .padding(.horizontal, 14).padding(.vertical, 9)
                    .background(Palette.card, in: RoundedRectangle(cornerRadius: 12))
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("open-agent-builder")
            } else {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.mini).tint(Palette.signal)
                    Text("Starting Agent Builder. This can take a minute\u{2026}").font(.subheadline).foregroundStyle(Palette.soft).lineLimit(2)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 14).padding(.vertical, 9)
                .background(Palette.card, in: RoundedRectangle(cornerRadius: 12))
                .accessibilityIdentifier("starting-agent-builder")
            }
        }
        .padding(.horizontal, 14).padding(.top, 6).padding(.bottom, 2)
        .readable()
    }

    /// Status banner for a New agent / New chat launch after the user closes the sheet while it boots.
    private func launchBar(_ launch: RadioModel.PendingLaunch) -> some View {
        HStack(spacing: 8) {
            if let id = launch.ready {
                Button {
                    model.pendingLaunch = nil
                    model.showAgentsPage = false
                    model.look(agent: id)
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "wand.and.stars").font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.signal)
                        Text("Open \(launch.label)").font(.subheadline.weight(.medium)).foregroundStyle(Palette.ink).lineLimit(1)
                        Spacer(minLength: 4)
                        Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.quiet)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            } else {
                ProgressView().controlSize(.mini).tint(Palette.signal)
                Text("Starting \(launch.label). This can take a minute\u{2026}").font(.subheadline).foregroundStyle(Palette.soft).lineLimit(2)
                Spacer(minLength: 4)
            }
            Button { model.pendingLaunch = nil } label: {
                Image(systemName: "xmark").font(.system(size: 11, weight: .semibold)).foregroundStyle(Palette.quiet).padding(4)
            }
            .buttonStyle(.plain).accessibilityLabel("Dismiss")
        }
        .padding(.horizontal, 14).padding(.vertical, 9)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 12))
        .padding(.horizontal, 14).padding(.top, 6).padding(.bottom, 2)
        .readable()
        .accessibilityIdentifier("pending-launch-bar")
    }

    /// What is under the header: pairing, or the teams, the chat and the bar, one under another.
    private var below: some View {
        VStack(spacing: 0) { belowParts }
            .onAppear { emptyShown = emptyNow }
            .task(id: emptyNow) {
                guard emptyNow != emptyShown else { return }
                // something to show: at once; nothing: only once it has stayed that way
                if emptyNow { try? await Task.sleep(for: .seconds(1.5)) }
                guard !Task.isCancelled, emptyNow != emptyShown else { return }
                emptyShown = emptyNow
            }
    }
    @ViewBuilder private var belowParts: some View {
        if !model.loaded {
            VStack {
                Spacer()
                ProgressView().controlSize(.large).tint(Palette.quiet)
                Spacer()
            }
            .frame(maxWidth: .infinity)
        } else if !model.paired {
            unpaired
        } else {
            // above the feed, so what a team is doing can hang down over the top of it
            if !model.view.rooms.isEmpty || model.only != nil || model.room != nil || !model.view.pinned.isEmpty { teams.zIndex(1) }
            if let builder = model.view.builder {
                builderBar(builder)
            }
            if let launch = model.pendingLaunch {
                launchBar(launch)
            }
            // a chat with nothing in it yet; what he is sending is in it at once, so it is no longer blank
            // or no agents at all: the chat of everyone is the way to start one
            if emptyShown && emptyNow {
                VStack(spacing: 0) {
                    blank
                    foot
                }
                .readable()
                .background(GeometryReader { g in Color.clear.preference(key: ChatRoom.self, value: g.size.height) })
            } else {
                // The chat runs on under the buttons: they sit over it, frosted, and it fades towards the bottom
                // edge. They are its inset at the bottom, so its end always comes to rest above them however it
                // was scrolled there, and as they grow or shrink (the + panel, a card, the tray) the chat's room
                // changes with them in the same moment, and in the same animation: the chat glides, never pulled
                // after them a frame late.
                swipeable.safeAreaInset(edge: .bottom, spacing: 0) {
                    VStack(spacing: 0) {
                        // the chat he already has stays readable with the computer out of reach; this says why it is still
                        if model.connecting {
                            HStack(spacing: 7) {
                                ProgressView().controlSize(.small).tint(Palette.quiet)
                                Text(Words.connecting).font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.soft)
                            }
                            .padding(.horizontal, 12).padding(.vertical, 5).frosted(Capsule())
                        } else if case .allAway = model.view.unreachable {
                            // none of his computers can be reached, so nothing can be done: said here, and a tap
                            // tries again at once. With several it says which. Some away is the sign in the header
                            Button { model.reconnect() } label: {
                                HStack(spacing: 6) {
                                    Text(model.cannotReach).foregroundStyle(Palette.ask)
                                    Image(systemName: "arrow.clockwise").font(.system(size: 11, weight: .bold)).foregroundStyle(Palette.soft)
                                }
                                .font(.system(size: 13, weight: .medium)).padding(.horizontal, 12).frame(minHeight: 30).frosted(Capsule())
                            }
                            .buttonStyle(.plain).accessibilityLabel("\(model.cannotReach) Try again.")
                        }
                        foot
                    }
                    .readable()
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: {
                        #if os(iOS)
                        pilot.setFoot($0)
                        #else
                        footHeight = $0
                        #endif
                    }
                    .background(alignment: .bottom) {
                        // the chat shows through, dimmed enough for the buttons to stand out; behind the box he
                        // types in it is all but hidden, so his words are read against nothing else
                        LinearGradient(stops: [.init(color: Palette.ground.opacity(0), location: 0), .init(color: Palette.ground.opacity(typingOpen ? 0.97 : 0.3), location: typingOpen ? 0.12 : 0.4), .init(color: Palette.ground.opacity(typingOpen ? 1 : 0.6), location: 1)], startPoint: .top, endPoint: .bottom)
                            .ignoresSafeArea(edges: .bottom).allowsHitTesting(false)
                    }
                }
                .background(GeometryReader { g in Color.clear.preference(key: ChatRoom.self, value: g.size.height) })
            }
        }
    }

    private var column: some View {
        VStack(spacing: 0) {
            header
            ZStack {
                SwipeBackStage(back: back, chosen: chosen, enabled: !wide && !padGrid && !model.view.agentsOpen) {
                    FeedSection { below }
                }
                    .opacity(padGrid ? 0 : 1)
                    .allowsHitTesting(!padGrid)
                    .accessibilityHidden(padGrid)
                // an iPad's grid of agents at work, in place of the chat (AgentGrid.swift); the chat stays under
                // it, so its place is as he left it when he comes back
                if padGrid {
                    AgentGrid { agent in
                        model.look(agent: agent)
                        grid.on = false
                    }
                }
            }
        }
        // the microphone recording, however it was opened (a card's Respond, say): the bar is the microphone's,
        // so he sees it listening, and not a text box waiting for him to type
        .onChange(of: model.listening) { _, now in
            guard now, typingOpen else { return }
            typing = false
            typingOpen = false
        }
        // the list of agents opens over the chat: the keyboard goes down, so all of the list shows
        .onChange(of: model.view.agentsOpen) { _, open in
            if open { typing = false }
            // opened or closed by anything (its button, the keyboard coming up): what a finger had pulled of it
            // is over, or it would be drawn part way the next time it shows
            drawerDrag = 0
            // while it slides, what his agents are doing waits: the list and the chat under it are not drawn
            // again in the middle of the move
            model.holdWhileDrawerSlides()
        }
        // another chat, chosen however (the swipe back let go, a chip, a notification): nothing of a pull left
        .onChange(of: chosen) { _, _ in resetPull() }
        .onDisappear { resetPull() }
        // and the other way: the keyboard coming up, however it was brought up, closes what lies over the chat
        // (the live panel, the list of agents), so the two are never on screen at once
        .onChange(of: typing) { _, now in
            guard now else { return }
            // nothing his computers changed is drawn while the keyboard comes up
            if !scroll.keyboardVisible { model.holdWhileKeyboardRises() }
            if liveOpen { showLive(false) }
            if model.view.agentsOpen { withAnimation(.snappy(duration: 0.25)) { model.showAgents(false) } }
        }
        #if os(iOS)
        // Update non-observed `scroll.keyboardVisible` only: mutating `@State` mid-keyboard-presentation rebuilt
        // `FeedView.body` and changed `.safeAreaInset` padding while UIKit was attaching the keyboard surface.
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { note in
            let end = (note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect) ?? .zero
            if end.height > 0 {
                scroll.keyboardVisible = true
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardDidShowNotification)) { _ in
            scroll.keyboardVisible = true
            model.keyboardIsUp()
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in
            scroll.keyboardVisible = false
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardDidHideNotification)) { _ in
            scroll.keyboardVisible = false
        }
        #endif
        // a question's keyboard button: open the text box, for that question
        .onChange(of: model.backInBox) { _, words in
            guard let words else { return }
            model.backInBox = nil
            // what was there stays, and the words taken back come after it
            draft = draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? words : draft + "\n" + words
        }
        .onChange(of: model.typeNow) { _, now in
            guard now else { return }
            model.typeNow = false
            openKeyboard()
        }
        #if DEBUG
        // development only: `-airband.devQuick 1` opens the quick messages, for a screenshot
        .onAppear {
            if Dev.flag("devQuick") { showQuick = true }
            // with a pairing link it waits for the pairing, which draws the page again and would close it
            if (Dev.number("devAccounts") > 0) || Dev.text("devPage") != nil {
                DispatchQueue.main.asyncAfter(deadline: .now() + (Dev.text("devLink") != nil ? 10 : 0)) { showSetup = true }
            }
            if Dev.flag("devAgents") { model.showAgents(true) }
            // `-airband.devPickLine YES` picks the newest report a few seconds in, as a tap on it would
            if Dev.flag("devPickLine") { DispatchQueue.main.asyncAfter(deadline: .now() + 6) { model.pick(model.view.feed.last { !$0.his && !($0.needsYou && $0.open) }?.id) } }
            // `-airband.devTeam YES` opens the first team's chat, as a tap on it would
            if Dev.flag("devTeam") { DispatchQueue.main.asyncAfter(deadline: .now() + 9) { if let first = model.view.rooms.first { model.look(room: first.id, agent: Dev.text("devTeam") == "agent" ? first.members.first?.id : nil) } } }
            // `-airband.devProse YES` opens a message with every kind of formatting in it
            if Dev.flag("devProse") { showProse = true }
            // `-airband.devNewAgent YES` opens the card that starts a new agent, for a screenshot
            // `-airband.devNewAgent builder` opens Agent Builder's card (New agent) instead
            if Dev.text("devNewAgent") == "builder" { model.newAgentAsk = NewAgentAsk(room: nil, helper: true) } else if Dev.text("devNewAgent") != nil { model.askNewAgent(in: model.room) }
            // `-airband.devLive YES` slides up the live panel a moment after launch (`devLiveFlood` fills it)
            if Dev.flag("devLive") || Dev.flag("devLiveFlood") { DispatchQueue.main.asyncAfter(deadline: .now() + 3) { showLive(true) } }
        }
        // `-airband.devSlash typed` or `plus`: once an agent is there, look at it and open its commands, by
        // typing "/" and the start of a name, or from the + panel, for a screenshot of each way in
        .task {
            guard let way = Dev.text("devSlash") else { return }
            while model.view.rooms.flatMap(\.members).isEmpty { try? await Task.sleep(for: .milliseconds(300)) }
            model.look(agent: model.view.rooms.flatMap(\.members)[0].id)
            try? await Task.sleep(for: .seconds(2))
            if way == "plus" {
                showQuick = true
                try? await Task.sleep(for: .seconds(Double(Dev.number("devSlashWait"))))
                openCommands()
            } else {
                typingOpen = true
                typing = true
                draft = "/"
                try? await Task.sleep(for: .seconds(Double(Dev.number("devSlashWait"))))
                draft = Dev.text("devSlashTyped") ?? "/"
            }
        }
        // `-airband.devLook <agent id>`: once that agent is there, look at its chat, for a screenshot
        .task {
            guard let agent = Dev.text("devLook") else { return }
            while model.member(agent) == nil { try? await Task.sleep(for: .milliseconds(300)) }
            model.look(agent: agent)
        }
        // and once his computers are reached, so it opens with them known
        .onChange(of: model.online) { _, online in
            if online, Dev.text("devNewAgent") != nil {
                model.newAgentAsk = nil
                DispatchQueue.main.asyncAfter(deadline: .now() + 3) {
                    if Dev.text("devNewAgent") == "builder" { model.newAgentAsk = NewAgentAsk(room: nil, helper: true) } else { model.askNewAgent(in: model.room) }
                }
            }
        }
        .sheet(isPresented: $showProse) { ProseSample() }
        #endif
    }

    // MARK: the feed


    /// He is at the end of the chat and its end is not what is on screen: something grew below it, a scroll
    /// that was to bring it back was skipped, or the chat stands past its end with nothing of it in view. The
    /// chat is brought back to its end once this frame is over, and looked at again a moment later until it
    /// holds. One such watch at a time, a scroll every third of a second at most; it stops when the end is in
    /// view, he scrolls away himself, he looks at another chat, or after a few seconds (the next change starts
    /// it again).
    func keepEnd(_ proxy: ScrollViewProxy) {
        guard !scroll.keeping else { return }
        scroll.keeping = true
        let watch = scroll.watch
        func look(_ tries: Int) {
            // a watch of the chat he has left ends, and leaves the one begun for the chat he came to
            guard watch == scroll.watch else { return }
            guard atEnd, !scroll.endShown || scroll.pastEnd else {
                scroll.keeping = false
                return
            }
            // not while a scroll is under way, his or a glide of this one's
            if !scroll.scrolling {
                if arriving || tries > 0 || scroll.pastEnd {
                    proxy.scrollTo("end", anchor: .bottom)
                } else {
                    withAnimation(.snappy(duration: 0.25)) { proxy.scrollTo("end", anchor: .bottom) }
                }
            }
            guard tries < 20 else {
                scroll.keeping = false
                AppLog.add("chat", "its end did not come back into view (past it: \(scroll.pastEnd))")
                return
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { look(tries + 1) }
        }
        DispatchQueue.main.async { look(0) }
    }

    #if os(iOS)
    /// The chat, as a list of UIKit's (ChatList.swift): it holds its own place, so nothing here brings it back.
    var feed: some View {
        ChatRows(ticker: ticker, chat: chosen, opened: model.chosenWhole, showWhole: model.showWhole, atTop: model.only != nil && noMessages, edge: awayFromAll || (!wide && !model.view.agentsOpen), pilot: pilot,
            openLive: { showLive(true) },
            ended: { following, shown in
                scroll.endShown = shown
                if atEnd != following { atEnd = following }
            },
            byHand: { on in
                scroll.byHand = on
                scroll.scrolling = on
                model.holdForScroll(on)
            },
            seen: { ids in if onScreen.ids != ids { onScreen.ids = ids } })
            .equatable()
            // The chat runs on under the buttons at the bottom, which are its inset there: the list is as tall as
            // the screen below the header and rests its end above them. Only the screen's own edges are given
            // up, never the keyboard's: under the keyboard there is nothing to read.
            .ignoresSafeArea(.container, edges: .bottom)
            // while he reads back, the core keeps the chat's first line its first line: nothing leaves the top
            .onChange(of: atEnd) { _, end in model.readingBack(from: end ? nil : model.view.feed.last?.id) }
            .onChange(of: chosen) { _, _ in
                scroll.byHand = false
                atEnd = true
                model.readingBack(from: nil)
            }
            // He opened a line whole: he reads it from its top, so the chat stays where it is as the line grows
            // (Latest takes him back to the end).
            .onChange(of: model.chosenWhole) { was, now in
                guard now.contains(where: { $0.value && was[$0.key] != true }) else { return }
                pilot.stay()
            }
            .onDisappear { model.holdForScroll(false) }
            // questions and requests for leave still waiting on him, scrolled away: a bubble under the teams says
            // how many, and each tap brings the nearest of them into view
            .overlay(alignment: .top) {
                NeedsYouAway(onScreen: onScreen) { id in pilot.show(id, top: false, animated: true) }
            }
            // The same recognizer owns the edge through release on both sides of the transition.
            .gesture(EdgePan(enabled: awayFromAll || (!wide && !model.view.agentsOpen),
                changed: { distance in
                    if awayFromAll {
                        if !back.finishing { backDrag = min(chatWidth, distance) }
                    } else {
                        drawerDrag = distance
                    }
                },
                ended: { settleEdgeSwipe(flung: $0, cancelled: $1) }))
            // opened from a notification: once the chat has it, that message is brought into view
            .onChange(of: model.view.opening) { _, opening in
                guard let opening, opening.state == .here else { return }
                pilot.show(opening.message, top: false, animated: true)
            }
            // what he says himself takes him to the end, wherever he was
            .onChange(of: model.view.latest?.message) { _, now in
                guard now != nil, model.view.latest?.sending == true else { return }
                pilot.toEnd(animated: true)
            }
            .onChange(of: model.view.takes.count) { was, now in if now > was { pilot.toEnd(animated: true) } }
            .onChange(of: toEnd) { _, _ in pilot.toEnd(animated: true) }
            #if DEBUG
            // development only: `-airband.devBehind 1` scrolls back a little, for a screenshot of the chat under the buttons
            .task {
                guard Dev.flag("devBehind") else { return }
                try? await Task.sleep(for: .seconds(max(4, Dev.number("devBehindAfter"))))
                if let m = model.view.feed.dropLast(5).last { pilot.show(m.id, top: false, animated: false) }
            }
            #endif
    }
    #else
    var feed: some View {
        ScrollViewReader { proxy in
            ScrollView {
                // Every line of the chat is laid out, not only the ones on screen (a plain stack, not a lazy one).
                // A lazy stack guesses the height of the lines it has not drawn, and each guess put right moved
                // what he was reading or left him in empty space past the end when a line came or grew. The
                // chat is a hundred lines at most, and a line is drawn again only when it changed (`.equatable`,
                // and Screen.swift tells this list only when the chat's own part of the screens changed).
                FeedRows(ticker: ticker, chat: chosen, opened: model.chosenWhole, showWhole: model.showWhole, openLive: { showLive(true) }).equatable().scrollTargetLayout().readable()
            }
            // it opens at the latest, every time he comes to it: where he had scrolled back to is not kept. Giving a
            // remembered place back fought with the chat's own hold on its end
            .defaultScrollAnchor(.bottom)
            .defaultScrollAnchor(model.only != nil && noMessages ? .top : .bottom, for: .alignment)
            // When the chat or the room for it changes size (a message comes in, the keyboard or text box opens):
            // at the end, the end stays in view; scrolled back, what he is reading stays where it is
            .defaultScrollAnchor(atEnd ? .bottom : .top, for: .sizeChanges)
            // a different team or agent, or back to everyone: a chat of its own, which opens at its latest
            .id(chosen)
            // and swapped at once: an animated swap draws both chats over each other for a moment
            .transaction(value: chosen) { $0.animation = nil }
            // what he now looks at opens at its end
            .onChange(of: chosen) { _, _ in
                scroll.byHand = false
                atEnd = true
                // The new scroll view already opens at the bottom. Scrolling to the end
                // marker again skips the padding below it and moves the rows on return.
                arriving = true
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { arriving = false }
                // Coming back from a long chat to a shorter one, the place it stood at could be kept, far below the
                // end of this one: a blank screen. Nothing says so when it was past the end before as well, so the
                // chat he came to is looked at for itself, and brought to its end when its end is not in view.
                scroll.watch += 1
                scroll.keeping = false
                keepEnd(proxy)
            }
            // He opened a line whole: he reads it from its top. At the end of the chat, the chat would hold on to
            // its end while the line grew, and throw him past all of it, onto a screen with nothing drawn. So the
            // chat stops holding its end (Latest takes him back), and the line's top is brought into view, now
            // and again once all of it has come from his computer.
            .onChange(of: model.chosenWhole) { was, now in
                guard let opened = now.first(where: { $0.value && was[$0.key] != true })?.key else { return }
                scroll.watch += 1
                scroll.keeping = false
                atEnd = false
                let watch = scroll.watch
                for wait in [0.0, 0.35] {
                    DispatchQueue.main.asyncAfter(deadline: .now() + wait) {
                        guard watch == scroll.watch, !scroll.byHand else { return }
                        proxy.scrollTo(opened, anchor: .top)
                    }
                }
            }
            // whether the end of the chat is on screen: when it is not, a bar offers the way back to it
            .onScrollGeometryChange(for: Bool.self) { ScrollMemory.atEnd($0) } action: { _, end in
                scroll.endShown = end
                // He is at the end and something below grew over it: back to it. Never from in here: this is
                // told in the middle of the chat being laid out, and a scroll made here lays it out again and
                // tells this again, all within one frame (`keepEnd` scrolls once the frame is over).
                if !end, atEnd { keepEnd(proxy) }
            }
            // The chat stands past its own end: lines above were let go, or what was below shrank, and it was
            // left where it was with nothing of the chat on screen. However it got there, it is brought back to
            // its end. Not under his finger: pulled past the end by hand, it springs back by itself.
            .onScrollGeometryChange(for: Bool.self) { ScrollMemory.pastEnd($0) } action: { _, past in
                scroll.pastEnd = past
                if past, !scroll.byHand {
                    atEnd = true
                    keepEnd(proxy)
                }
            }
            #if DEBUG && os(iOS)
            .onScrollGeometryChange(for: CGFloat.self) { g in g.contentSize.height - g.contentOffset.y } action: { _, y in DevFrames.end(y) }
            #endif
            .onScrollPhaseChange { _, phase, context in
                let wasByHand = scroll.byHand
                scroll.scrolling = phase != .idle
                scroll.byHand = phase == .interacting || phase == .decelerating
                if phase == .idle {
                    // The geometry callback may still describe the previous frame.
                    let end = ScrollMemory.atEnd(context.geometry)
                    scroll.endShown = end
                    scroll.pastEnd = ScrollMemory.pastEnd(context.geometry)
                    if wasByHand || end { atEnd = end }
                    // a scroll that ended short of the end he is at, or past it: looked at again now it has stopped
                    if atEnd, !end || scroll.pastEnd { keepEnd(proxy) }
                }
                model.holdForScroll(scroll.byHand)
            }
            .onDisappear { model.holdForScroll(false) }
            .onScrollTargetVisibilityChange(idType: String.self, threshold: 0.3) { ids in
                let now = Set(ids)
                if onScreen.ids != now { onScreen.ids = now }
            }
            // questions and requests for leave still waiting on him, scrolled away: a bubble under the teams says
            // how many, and each tap brings the nearest of them into view
            .overlay(alignment: .top) {
                NeedsYouAway(onScreen: onScreen) { id in
                    atEnd = false
                    withAnimation(.snappy(duration: 0.3)) { proxy.scrollTo(id, anchor: .center) }
                }
            }
            .scrollDismissesKeyboard(.interactively)
            #if os(iOS)
            // The left edge is the swipe's (back from a chat, the drawer from everyone's): a touch that starts there
            // never reaches the line under it. A name at the start of a line is a button, and iOS lets a button go
            // off after the finger has slid a long way, so a short swipe back opened what the name opens.
            .overlay(alignment: .leading) {
                if awayFromAll || (!wide && !model.view.agentsOpen) {
                    Color.clear.frame(width: Drawer.edge).contentShape(Rectangle()).accessibilityHidden(true)
                }
            }
            // The same recognizer owns the edge through release on both sides of the transition.
            .gesture(EdgePan(enabled: awayFromAll || (!wide && !model.view.agentsOpen),
                changed: { distance in
                    if awayFromAll {
                        if !back.finishing { backDrag = min(chatWidth, distance) }
                    } else {
                        drawerDrag = distance
                    }
                },
                ended: { settleEdgeSwipe(flung: $0, cancelled: $1) }))
            #else
            // Going back can follow a scroll and still settle when iOS cancels it.
            .simultaneousGesture(DragGesture(minimumDistance: 20, coordinateSpace: .global).updating($edgeSwiping) { g, on, _ in
                if g.startLocation.x < Drawer.edge && (g.translation.width > abs(g.translation.height) || backDrag > 0) { on = true }
            }.onChanged { g in
                guard g.startLocation.x < Drawer.edge, g.translation.width > abs(g.translation.height) || backDrag > 0 else { return }
                backDrag = max(0, g.translation.width)
            }.onEnded { g in
                settleEdgeSwipe(flung: g.predictedEndTranslation.width - g.translation.width)
            }, isEnabled: awayFromAll)
            .onChange(of: edgeSwiping) { _, on in if !on { settleEdgeSwipe(flung: 0) } }
            #endif
            // opened from a notification: once the chat has it, that message is brought into view
            .onChange(of: model.view.opening) { _, opening in
                guard let opening, opening.state == .here else { return }
                atEnd = false
                withAnimation(.easeOut(duration: 0.25)) { proxy.scrollTo(opening.message, anchor: .center) }
            }
            // what he says himself takes him to the end, wherever he was. At the end already, the chat keeps its end
            // in view itself as the line comes in (`defaultScrollAnchor` for size changes): a scroll of its own as
            // well pulled against that, and the chat bobbed up and down as the line landed
            .onChange(of: model.view.latest?.message) { _, now in
                guard now != nil, model.view.latest?.sending == true, !scroll.endShown else { return }
                withAnimation(.snappy(duration: 0.3)) { proxy.scrollTo("end", anchor: .bottom) }
            }
            .onChange(of: model.view.takes.count) { was, now in
                if now > was, !scroll.endShown { withAnimation(.snappy(duration: 0.3)) { proxy.scrollTo("end", anchor: .bottom) } }
            }
            .onChange(of: toEnd) { _, _ in withAnimation(.snappy(duration: 0.3)) { proxy.scrollTo("end", anchor: .bottom) } }
            // the keyboard opening, or the box he types in growing a line: at the end, the end stays just above it.
            // Whether it is at the end is read as the keyboard comes up, before it covers the end: on first coming
            // into a chat it may not have been marked yet
            #if os(iOS)
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in
                scroll.keyboardVisible = true
                if scroll.endShown { atEnd = true }
            }
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in scroll.keyboardVisible = false }
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardDidHideNotification)) { _ in scroll.keyboardVisible = false }
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardDidShowNotification)) { _ in
                if atEnd {
                    withAnimation(.snappy(duration: 0.25)) { proxy.scrollTo("end", anchor: .bottom) }
                }
            }
            #endif
            #if DEBUG
            // development only: `-airband.devBehind 1` scrolls back a little, for a screenshot of the chat under the buttons
            .task {
                guard Dev.flag("devBehind") else { return }
                try? await Task.sleep(for: .seconds(max(4, Dev.number("devBehindAfter"))))
                if let m = model.view.feed.dropLast(5).last { atEnd = false; proxy.scrollTo(m.id, anchor: .center) }
            }
            #endif
        }
    }
    #endif

}

/// The chat on a big screen: no wider than reads well, in the middle of its column. On a phone, all of it.
enum Readable {
    /// The widest the chat's lines, cards and the box he types in go.
    static let width: CGFloat = 680
    /// A window at least this wide keeps the list of agents open down its left (an iPad Air 11 upright, 820, does;
    /// an iPad mini upright, 744 to 756, and the unfolded phone held tall, 669, have the drawer).
    static let sidebarFrom: CGFloat = 800
}

extension View {
    /// At most `Readable.width` wide, centered in the room it has.
    func readable() -> some View { frame(maxWidth: Readable.width).frame(maxWidth: .infinity) }
}

/// The list of his agents as a drawer from the left, on a phone: open by its button or a swipe from the left
/// edge on the view of everyone, closed by a swipe left on it or a tap beside it. It follows the finger, and
/// settles open or closed by how far and how fast it was pulled. Whether it is open is the core's
/// (`view.agentsOpen`).
enum Drawer {
    /// How near the left edge a swipe must start to pull it.
    static let edge: CGFloat = 28
    /// How wide it is, at most, and as a share of the screen.
    static let widest: CGFloat = 360
    static let share: CGFloat = 0.86
    /// Pulled at least this far, or flung at least this far beyond where the finger let go, it settles that way.
    static let far: CGFloat = 0.4
    static let fling: CGFloat = 160
    static func width(_ screen: CGFloat) -> CGFloat { min(widest, screen * share) }
    /// Whether a pull of `moved` points its way, flung `flung` points further, carries it there.
    static func settlesOpen(moved: CGFloat, flung: CGFloat) -> Bool { moved > widest * far || flung > fling }
}

/// How far his finger has pulled the list of agents: to the right as it opens, to the left (below zero) as it
/// closes. `moving` changes only as a pull starts and ends.
@Observable final class DrawerPull {
    var drag: CGFloat = 0 {
        didSet { if (drag != 0) != moving { moving = drag != 0 } }
    }
    private(set) var moving = false
}

/// The list of agents and the dark over the chat beside it, as far open as the list is. Only this reads how far
/// the finger has pulled, so a step of the finger draws neither the chat nor the list's rows again.
private struct DrawerStage<Menu: View>: View {
    let pull: DrawerPull
    let open: Bool
    let close: () -> Void
    /// The list, told whether any of it shows.
    @ViewBuilder let menu: (Bool) -> Menu

    var body: some View {
        let drag = pull.drag
        GeometryReader { g in
            let width = Drawer.width(g.size.width)
            // how much of it shows: all of it when open, less the finger's pull closed; or as far as it is pulled
            let shown = open ? max(0, width + min(0, drag)) : min(width, drag)
            ZStack(alignment: .leading) {
                if shown > 0 {
                    Color.black.opacity(0.4 * shown / width).ignoresSafeArea()
                        .onTapGesture(perform: close)
                }
                // The list stays made while it is closed, off the screen's edge, and is not made again each time
                // it opens: with many agents, making every row at the start of the swipe held the swipe up. Closed,
                // it is not drawn again as his computers change (`AgentsMenu.live`), not seen and not touched.
                menu(shown > 0)
                    .frame(width: width).background(Palette.card.ignoresSafeArea())
                    .offset(x: shown - width)
                    .opacity(shown > 0 ? 1 : 0)
                    .accessibilityHidden(shown <= 0)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            // The drawer follows the opening finger. Its rows and backdrop take the next touch.
            .allowsHitTesting(open)
        }
    }
}

#if os(iOS)
/// A rightward pan beginning on the edge owns its touch through release. The chat's
/// speaker, message and context-menu gestures all wait for that pan to fail.
private struct EdgePan: UIGestureRecognizerRepresentable {
    let enabled: Bool
    let changed: (CGFloat) -> Void
    let ended: (CGFloat, Bool) -> Void

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Coordinator { Coordinator() }

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = UIPanGestureRecognizer()
        pan.maximumNumberOfTouches = 1
        pan.delegate = context.coordinator
        pan.isEnabled = enabled
        return pan
    }

    func updateUIGestureRecognizer(_ pan: UIPanGestureRecognizer, context: Context) {
        if pan.isEnabled != enabled { pan.isEnabled = enabled }
    }

    func handleUIGestureRecognizerAction(_ pan: UIPanGestureRecognizer, context: Context) {
        let window = pan.view?.window
        switch pan.state {
        case .began, .changed:
            changed(max(0, pan.translation(in: window).x))
        case .ended:
            changed(max(0, pan.translation(in: window).x))
            // Project the release speed a quarter second ahead for a short flick.
            ended(pan.velocity(in: window).x * 0.25, false)
        case .cancelled:
            ended(0, true)
        default: break
        }
    }

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            touch.location(in: touch.window).x < Drawer.edge
        }

        func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
            guard let pan = recognizer as? UIPanGestureRecognizer else { return false }
            let velocity = pan.velocity(in: pan.view?.window)
            return velocity.x > abs(velocity.y)
        }

        func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
            guard let view = recognizer.view else { return false }
            return other.view?.isDescendant(of: view) == true
        }
    }
}
#endif

extension FeedView {
    /// The list of agents, over the chat, from the left, as far open as it is.
    var drawer: some View {
        DrawerStage(pull: drawerPull, open: model.view.agentsOpen, close: { withAnimation(.snappy(duration: 0.25)) { model.showAgents(false) } }) { live in
            AgentsMenu(place: menuPlace, openSetup: { model.showAgents(false); showSetup = true }, live: live).environmentObject(model)
                // a swipe left on it closes it, under his finger. Measured on the screen: the list itself moves
                // with the finger, and a swipe measured on the list would chase its own move
                .simultaneousGesture(DragGesture(minimumDistance: 16, coordinateSpace: .global).updating($drawerSwiping) { d, on, _ in
                    if model.view.agentsOpen && (-d.translation.width > abs(d.translation.height) || drawerDrag < 0) { on = true }
                }.onChanged { d in
                    guard model.view.agentsOpen, d.translation.width < 0, abs(d.translation.width) > abs(d.translation.height) else { return }
                    drawerDrag = d.translation.width
                }.onEnded { d in
                    settleDrawerSwipe(flung: d.translation.width - d.predictedEndTranslation.width)
                })
        }
        .animation(.snappy(duration: 0.25), value: model.view.agentsOpen)
        // let go, or cancelled by iOS (which never calls `onEnded`), or the drawer gone from under his finger
        .onChange(of: drawerSwiping) { _, on in if !on { settleDrawerSwipe(flung: 0) } }
        .onChange(of: drawerPull.moving) { _, on in model.holdForDrawer(on) }
    }

    /// The swipe from the left edge is over, let go or cancelled: the chat goes all the way back to everyone's or
    /// springs back into place, and the drawer opens or closes, by how far it was pulled and `flung` beyond.
    /// Whatever it pulled is settled even if what it would pull is no longer there (a team's chat gone back to
    /// everyone's under his finger).
    func settleEdgeSwipe(flung: CGFloat, cancelled: Bool = false) {
        // The page is still on its way back from the swipe before: that swipe settles the chat. What this one
        // pulled of the drawer is put back all the same: left pulled, it kept every change on his computers
        // waiting behind it (`holdForDrawer`).
        guard !back.finishing else {
            if drawerDrag != 0 { withAnimation(.snappy(duration: 0.25)) { drawerDrag = 0 } }
            return
        }
        if backDrag > 0 {
            if awayFromAll && SwipeBack.commits(distance: backDrag, width: chatWidth, flung: flung, cancelled: cancelled) {
                goBack()
            } else {
                withAnimation(reduceMotion ? nil : .smooth(duration: 0.22)) { backDrag = 0 }
            }
        }
        if drawerDrag > 0 {
            let open = !cancelled && !awayFromAll && Drawer.settlesOpen(moved: drawerDrag, flung: flung)
            withAnimation(.snappy(duration: 0.25)) {
                drawerDrag = 0
                if open { model.showAgents(true) }
            }
        }
    }

    /// The swipe closed on the open drawer is over, let go or cancelled: it closes, or opens fully again.
    func settleDrawerSwipe(flung: CGFloat) {
        guard drawerDrag < 0 else { return }
        let close = Drawer.settlesOpen(moved: -drawerDrag, flung: flung)
        withAnimation(.snappy(duration: 0.25)) {
            drawerDrag = 0
            if close { model.showAgents(false) }
        }
    }
}

extension FeedView {
    private func resetPull() {
        back.reset()
        model.holdForPull(false)
    }

    /// Keep the current chat and recipient until the page has finished moving. A different
    /// selection (for instance from a notification) invalidates the completion.
    func goBack() {
        guard !back.finishing else { return }
        let from = chosen
        let ticket = UUID()
        var arrived = false
        #if os(iOS)
        let remaining = max(0, 1 - backDrag / max(1, chatWidth))
        let motion: Animation? = reduceMotion || wide ? nil : .easeOut(duration: 0.15 + 0.12 * remaining)
        #else
        let motion: Animation? = nil
        #endif
        let arrive = {
            guard !arrived, back.returnID == ticket else { return }
            arrived = true
            var now = Transaction()
            now.disablesAnimations = true
            withTransaction(now) {
                // A notification may have redirected the desk while updates were held: the pull is over at once.
                guard chosen == from else { return resetPull() }
                // The chat stays closed up and unseen until the core's new Home view arrives (`then` resets
                // the pull in the same frame `chosen` changes, so it never snaps back to the old agent page).
                model.holdForPull(false)
                model.look(room: nil, agent: nil) {
                    if back.returnID == ticket { resetPull() }
                }
            }
            // Safety valve if the core never answers at all.
            DispatchQueue.main.asyncAfter(deadline: .now() + 5.0) { if back.returnID == ticket { resetPull() } }
        }
        withAnimation(motion, completionCriteria: .removed) {
            back.beginReturn(ticket, width: chatWidth)
        } completion: {
            arrive()
        }
        // The move's end is not always told (the app left in the middle of it, nothing on screen to move): the
        // chat was left closed up and unseen, with every change on his computers kept back behind it. Half a
        // second on it has arrived, told or not.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { arrive() }
    }

    var swipeable: some View {
        GeometryReader { g in
            feed
            .onAppear { chatWidth = g.size.width }
            .onChange(of: g.size.width) { _, w in resetPull(); chatWidth = w }
            // what changes on his computers waits while he pulls, so nothing but the pull is drawn under his finger
            .onChange(of: back.pulling) { _, on in model.holdForPull(on) }
            #if DEBUG && os(iOS)
            // development only: `-airband.devSendTray YES` (with `-airband.devTray YES`) sends a line with the photo
            // in the tray, the keyboard down, and logs how smoothly it drew
            .task(id: team?.id) {
                guard team != nil, Dev.flag("devSendTray") else { return }
                try? await Task.sleep(for: .seconds(8))
                // as he sends from talking: no keyboard, the line put in the box as what he said would be
                draft = "Just a test picture"
                try? await Task.sleep(for: .seconds(2))
                DevFrames.start()
                let began = CACurrentMediaTime()
                sendFromBox()
                DevFrames.log.notice("sendFromBox took \(Int((CACurrentMediaTime() - began) * 1000)) ms")
                // not on this task, which the chat changing under it may end
                DispatchQueue.main.asyncAfter(deadline: .now() + 2.5) { DevFrames.stop("send with a picture") }
            }
            // development only: `-airband.devSwipe YES` pulls the chat back across the screen as a finger does,
            // once a second for three tries, then lets go, and logs how smoothly it drew (DevFrames)
            .task(id: team?.id) {
                guard team != nil, Dev.flag("devSwipe") else { return }
                try? await Task.sleep(for: .seconds(8))
                // `-airband.devSwipeBusy YES`: the model says it changed every 100 ms all along, as it does while
                // agents are at work, so the swipe is measured with the chat being told to draw again under it
                let busy = Dev.flag("devSwipeBusy") ? Task { @MainActor in
                    while !Task.isCancelled { model.devChanged(); try? await Task.sleep(for: .milliseconds(100)) }
                } : nil
                defer { busy?.cancel() }
                for _ in 0..<3 {
                    DevFrames.start()
                    for i in 1...45 {
                        backDrag = g.size.width * 0.5 * CGFloat(i) / 45
                        try? await Task.sleep(for: .milliseconds(16))
                    }
                    DevFrames.stop("swipe drag")
                    withAnimation(.spring(response: 0.3, dampingFraction: 0.85)) { backDrag = 0 }
                    try? await Task.sleep(for: .seconds(1))
                }
                DevFrames.start()
                for i in 1...30 {
                    backDrag = g.size.width * 0.7 * CGFloat(i) / 30
                    try? await Task.sleep(for: .milliseconds(16))
                }
                settleEdgeSwipe(flung: 1000)
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { DevFrames.stop("swipe drag and back to everyone") }
            }
            #endif
            #if DEBUG
            // development only: `-airband.devInterruptSwipe YES` opens Settings over the chat half a second into a
            // swipe back, which iOS answers by cancelling the swipe under his finger, for the UI test that it settles
            .onChange(of: back.pulling) { _, pulling in
                guard pulling, Dev.flag("devInterruptSwipe") else { return }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { if backDrag > 0 { showSetup = true } }
            }
            #endif
        }
    }
}

/// Non-observed scroll tracking for `FeedView`: updated during scroll frames without re-rendering the view tree.
@MainActor final class ScrollMemory {
    var endShown = true
    var scrolling = false
    var byHand = false
    /// Whether the software keyboard is currently shown, kept non-observed so keyboard notifications never
    /// invalidate `FeedView.body` mid-presentation.
    var keyboardVisible = false
    /// How tall the chat is between the teams and the bottom of what he can see (above the keyboard, when it is up).
    var room: CGFloat = 400
    /// The chat stands past its end, as the scroll view last said.
    var pastEnd = false
    /// Which chat's watch of its end is the one under way: counted up each time he looks at another chat.
    var watch = 0
    /// The chat is being brought back to its end and watched until it holds (`FeedView.keepEnd`).
    var keeping = false
    nonisolated static func atEnd(_ g: ScrollGeometry) -> Bool {
        g.visibleRect.maxY >= g.contentSize.height + g.contentInsets.bottom - 11
    }
    /// How far past its end a chat may stand before it is brought back: more than a pull by hand springs back from.
    nonisolated static let pastBy: CGFloat = 120
    /// What is on screen ends well below the end of the chat: part or all of the screen shows nothing of it. A
    /// chat shorter than the screen is not past its end by being short.
    nonisolated static func pastEnd(_ g: ScrollGeometry) -> Bool {
        g.contentOffset.y > -g.contentInsets.top + 1 && g.visibleRect.maxY > g.contentSize.height + g.contentInsets.bottom + pastBy
    }
}

/// Which messages are on screen, by id, as the chat last said.
final class OnScreen: ObservableObject {
    @Published var ids: Set<String> = []
}

/// The bubble when anything that waits on him is scrolled away, and nothing otherwise.
private struct NeedsYouAway: View {
    @EnvironmentObject var model: RadioModel
    @ObservedObject var onScreen: OnScreen
    let go: (String) -> Void

    /// What waits on him (a question, a request for leave) and is not on screen: the nearest first, those above
    /// what he is looking at before those below it. Nothing until the chat has said what is on screen.
    private var away: [String] {
        let feed = model.view.feed, seen = onScreen.ids
        guard !seen.isEmpty else { return [] }
        // this runs each time a line scrolls on or off screen: nothing waiting is the usual case, and is known
        // from one pass, before anything is looked up
        let waiting = feed.indices.filter { feed[$0].needsYou && feed[$0].open }
        guard !waiting.isEmpty else { return [] }
        guard let top = feed.indices.first(where: { seen.contains(feed[$0].id) }), let bottom = feed.indices.last(where: { seen.contains(feed[$0].id) }) else { return [] }
        let hidden = waiting.filter { !seen.contains(feed[$0].id) }
        return (hidden.filter { $0 < top }.sorted(by: >) + hidden.filter { $0 > bottom }.sorted()).map { feed[$0].id }
    }

    var body: some View {
        let away = away
        // its own animation only: nothing of the chat under it is animated by the bubble coming and going
        ZStack {
            if let nearest = away.first {
                NeedsYouBubble(count: away.count, go: { go(nearest) }, ignoreAll: { asking = true }).padding(.top, 8).transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.2), value: away.isEmpty)
        // Every question in this chat let go at once, after he says so: the number on the icon counts each for
        // as long as it waits, and with many of them (every agent stopped by one usage limit) one by one is long.
        // A request for leave is not among them: its agent waits on a yes or a no.
        .confirmationDialog("Ignore all \(asked) questions?", isPresented: $asking, titleVisibility: .visible) {
            Button("Ignore all \(asked)", role: .destructive) { questions.forEach { model.dismiss($0) } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("They stay in the chat, and stop counting as waiting on you.")
        }
    }

    @State private var asking = false
    /// How many the question names: counted only while it is asked, not each time the chat scrolls.
    private var asked: Int { asking ? questions.count : 0 }
    /// The questions still waiting on him in this chat, on screen or not.
    private var questions: [ChatMessage] { model.view.feed.filter { $0.needsYou && $0.open && !$0.permission } }
}

/// "3 need you": what waits on him and is scrolled away, in amber, floating under the teams. A tap goes to the
/// nearest of them.
private struct NeedsYouBubble: View {
    let count: Int
    let go: () -> Void
    /// He asks to let them all go.
    let ignoreAll: () -> Void

    var body: some View {
        HStack(spacing: 0) {
            Button(action: go) {
                HStack(spacing: 6) {
                    Image(systemName: "hand.raised.fill").font(.system(size: 11, weight: .bold))
                    Text("\(count) need\(count == 1 ? "s" : "") you").font(.system(size: 13, weight: .semibold))
                }
                .padding(.leading, 14).padding(.trailing, 8).frame(height: 30).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(count) need\(count == 1 ? "s" : "") you. Go to the nearest.")
            .accessibilityIdentifier("needs-you-bubble")
            Rectangle().fill(Palette.ask.opacity(0.4)).frame(width: 1, height: 16)
            Button(action: ignoreAll) {
                Image(systemName: "xmark").font(.system(size: 11, weight: .bold))
                    .padding(.leading, 9).padding(.trailing, 13).frame(height: 30).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Ignore all").tip("Ignore all")
            .accessibilityIdentifier("needs-you-ignore-all")
        }
        .foregroundStyle(Palette.ask)
        .background(Palette.card.opacity(0.92), in: Capsule())
        .overlay(Capsule().strokeBorder(Palette.ask, lineWidth: 1.5))
        .shadow(color: .black.opacity(0.35), radius: 8, y: 2)
    }
}

/// How tall the chat is, told upward by the chat itself.
struct ChatRoom: PreferenceKey {
    static let defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}

#if os(iOS)
/// Everything in the chat, top to bottom, as the rows of its list (ChatList.swift): the same lines `FeedRows`
/// draws in a stack on a Mac. Each row says what it is drawn from, and the list draws again only the rows where
/// that changed.
private struct ChatRows: View, Equatable {
    nonisolated static func == (a: ChatRows, b: ChatRows) -> Bool {
        a.ticker === b.ticker && a.chat == b.chat && a.opened == b.opened && a.showWhole == b.showWhole && a.atTop == b.atTop && a.edge == b.edge && a.pilot === b.pilot
    }
    @EnvironmentObject var model: RadioModel
    let ticker: Ticker
    let chat: String
    let opened: [String: Bool]
    let showWhole: Bool
    let atTop: Bool
    let edge: Bool
    let pilot: ChatPilot
    let openLive: () -> Void
    let ended: (Bool, Bool) -> Void
    let byHand: (Bool) -> Void
    let seen: (Set<String>) -> Void

    /// How close in time two of his messages are for the second to go under the first, in milliseconds.
    private static let together: UInt64 = 10 * 60 * 1000

    var body: some View {
        ChatList(chat: chat, items: items, atTop: atTop, foot: 0, edge: edge, pilot: pilot, ended: ended, byHand: byHand, seen: seen)
    }

    /// A row: its view at the chat's width, with the room above it, and the model its lines read.
    private func row<V: View>(_ id: String, _ from: [AnyHashable], above: CGFloat, below: CGFloat = 0, @ViewBuilder _ view: () -> V) -> ChatItem {
        ChatItem(id: id, from: from + [AnyHashable(above)], view: AnyView(
            view().frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, above).padding(.bottom, below).padding(.horizontal, 8)
                .readable()
                .environmentObject(model)))
    }

    private var items: [ChatItem] {
        let feed = model.view.feed
        var following = Set<String>()
        for (before, m) in zip(feed, feed.dropFirst()) where before.his && m.his && !m.to.isEmpty && m.to == before.to && m.at >= before.at && m.at - before.at < Self.together {
            following.insert(m.id)
        }
        let lookIndex = RowLookIndex(model)
        let latest = model.view.latest
        let pickedId = model.picked
        let whole = model.view.whole
        let opening = model.view.opening
        var rows: [ChatItem] = []
        rows.reserveCapacity(feed.count + 4)
        // the room above a row: as between the lines of a stack, less above the very first
        func above() -> CGFloat { rows.isEmpty ? 6 : 14 }
        // an agent's chat opens on its card: scoped in its own cell so unrelated agent ticks never rebuild all rows
        if let only = model.only {
            rows.append(row("card", [AnyHashable(only)], above: above(), below: 4) {
                ChatHeaderCard(agentId: only)
            })
        }
        for m in feed {
            let look = lookIndex.of(m)
            // the message he opened from its notification
            let lit = opening.map { $0.message == m.id && $0.state == .here } == true
            let follows = following.contains(m.id)
            let item: ChatItem
            if m.his {
                let delivery = latest?.message == m.id ? latest : nil
                let full = whole[m.id]
                item = row("m:" + m.id, [AnyHashable(m), AnyHashable(follows), AnyHashable(delivery), AnyHashable(full), AnyHashable(look), AnyHashable(lit)], above: above() - (follows ? 9 : 0)) {
                    Mine(m: m, follows: follows, delivery: delivery, fullText: full, look: look).equatable().lined(lit)
                }
            // a question once answered is a line like any other: no card, and a tap picks its agent
            } else if m.needsYou && m.open {
                let secret = m.secretSend(model)
                item = row("m:" + m.id, [AnyHashable(m), AnyHashable(pickedId == m.id), AnyHashable(secret), AnyHashable(look), AnyHashable(lit), AnyHashable("question")], above: above()) {
                    Question(m: m, picked: pickedId == m.id, secret: secret, look: look).equatable().lined(lit)
                }
            } else {
                let full = whole[m.id]
                item = row("m:" + m.id, [AnyHashable(m), AnyHashable(pickedId == m.id), AnyHashable(opened[m.id]), AnyHashable(showWhole), AnyHashable(full), AnyHashable(look), AnyHashable(lit)], above: above()) {
                    Report(m: m, picked: pickedId == m.id, chosen: opened[m.id], showWhole: showWhole, full: full, look: look).equatable().lined(lit)
                }
            }
            rows.append(item)
        }
        if let opening { rows.append(row("opening", [AnyHashable(opening)], above: above()) { OpeningLine(opening: opening) }) }
        // what he sent that has not reached the tower yet
        for o in model.view.sending { rows.append(row("s:" + o.id, [AnyHashable(o)], above: above()) { Unsent(o: o) }) }
        // what he said aloud that was not heard, or not sent
        for t in model.view.takes { rows.append(row("t:" + t.id, [AnyHashable(t)], above: above()) { TakeBanner(take: t) }) }
        // who is at work, scoped in its own cell so frequent `working` updates never rebuild the 100 message rows
        let (ticker, openLive) = (ticker, openLive)
        rows.append(row("working", [], above: above(), below: 25) {
            WorkingRow(ticker: ticker, openLive: openLive)
        })
        return rows
    }
}

/// Top card in an agent's own chat: watches only the focused agent's card inside its own cell.
private struct ChatHeaderCard: View {
    @EnvironmentObject var model: RadioModel
    let agentId: String
    var body: some View {
        if let shown = model.card(of: agentId), !shown.card.name.isEmpty {
            AgentIDCard(card: shown.card, colour: shown.colour, state: AgentIDCard.state(shown.state))
        }
    }
}

/// Footer row showing who is at work: watches `model.view.working` inside its own cell so working ticks
/// never trigger a full `ChatRows.items` rebuild.
private struct WorkingRow: View {
    @EnvironmentObject var model: RadioModel
    let ticker: Ticker
    let openLive: () -> Void
    var body: some View {
        let working = model.view.working
        ZStack(alignment: .topLeading) {
            if !working.isEmpty {
                WorkingFoot(workers: working, ticker: ticker)
                    .contentShape(Rectangle()).onTapGesture(perform: openLive)
                    .accessibilityAddTraits(.isButton).accessibilityAction { openLive() }
                    .accessibilityIdentifier("working")
            }
        }
        .frame(height: WorkingFoot.height, alignment: .topLeading)
    }
}

private extension View {
    /// A line of the chat: found by the UI tests as a message, and lit when it is the one he opened from its
    /// notification.
    func lined(_ lit: Bool) -> some View {
        accessibilityIdentifier("message")
            .background(lit ? Palette.ink.opacity(0.08) : .clear, in: RoundedRectangle(cornerRadius: 18))
    }
}
#endif

/// Everything in the chat, top to bottom. A view of its own, with nothing of the box he types in: a letter typed
/// there does not lay out the chat again. Equal while it has the same ticker (its closure always does the same),
/// so the chat around it moving or being drawn again (a swipe back, the bar changing) does not go through every
/// line; what the chat holds changing still does, through the model.
private struct FeedRows: View, Equatable {
    nonisolated static func == (a: FeedRows, b: FeedRows) -> Bool {
        a.ticker === b.ticker && a.chat == b.chat && a.opened == b.opened && a.showWhole == b.showWhole
    }
    @EnvironmentObject var model: RadioModel
    let ticker: Ticker
    let chat: String
    /// The lines he opened or closed himself, and whether he reads every line whole: passed in, as a change to
    /// them comes from his tap and not from his computers, so nothing else would draw the lines again.
    let opened: [String: Bool]
    let showWhole: Bool
    /// A tap on the line of who is at work slides up the live panel.
    let openLive: () -> Void
    @Environment(\.accessibilityReduceMotion) private var still

    /// His messages that follow another of his to the same agents within a few minutes: drawn close under it.
    private var following: Set<String> {
        let feed = model.view.feed
        var ids = Set<String>()
        for (before, m) in zip(feed, feed.dropFirst()) where before.his && m.his && !m.to.isEmpty && m.to == before.to && m.at >= before.at && m.at - before.at < Self.together {
            ids.insert(m.id)
        }
        return ids
    }
    /// How close in time two of his messages are for the second to go under the first, in milliseconds.
    private static let together: UInt64 = 10 * 60 * 1000

    var body: some View {
        #if DEBUG && os(iOS)
        let _ = DevFrames.body("rows")
        #endif
        let following = following
        // indexed once per pass and scoped per row so an unrelated agent changing does not invalidate every row
        let lookIndex = RowLookIndex(model)
        let latest = model.view.latest
        let pickedId = model.picked
        VStack(alignment: .leading, spacing: 14) {
            // an agent's chat opens on its card: who it is, what it does, how it is doing
            if let only = model.only, let shown = model.card(of: only), !shown.card.name.isEmpty {
                AgentIDCard(card: shown.card, colour: shown.colour, state: AgentIDCard.state(shown.state)).padding(.bottom, 4)
            }
            ForEach(model.view.feed, id: \.id) { m in
                let rowLook = lookIndex.of(m)
                Group {
                    if m.his {
                        Mine(m: m, follows: following.contains(m.id), delivery: latest?.message == m.id ? latest : nil, fullText: model.view.whole[m.id], look: rowLook)
                            .equatable().padding(.top, following.contains(m.id) ? -9 : 0)
                    // a question once answered is a line like any other: no card, and a tap picks its agent
                    } else if m.needsYou && m.open {
                        Question(m: m, picked: pickedId == m.id, secret: m.secretSend(model), look: rowLook).equatable()
                    } else {
                        Report(m: m, picked: pickedId == m.id, chosen: opened[m.id], showWhole: showWhole, full: model.view.whole[m.id], look: rowLook).equatable()
                    }
                }
                // A line is moved in one piece. As a new one arrives the lines before it glide to make room, and
                // words are never animated (`rewritten`, `Mine`): without this each line's words jumped to their
                // new place at once while its name, its bubble and its highlight glided there after them.
                .geometryGroup()
                .id(m.id)
                // for the UI tests (apps/apple/UITests), which find the newest message and check it is in view
                .accessibilityIdentifier("message")
                // the message he opened from its notification
                .background(model.view.opening.map { $0.message == m.id && $0.state == .here } == true ? Palette.ink.opacity(0.08) : .clear, in: RoundedRectangle(cornerRadius: 18))
                // his own line comes up from the box he sent it from; anything else fades in, rising a little,
                // where it lands
                .transition(.asymmetric(insertion: m.sending ? .offset(y: 70).combined(with: .opacity) : .opacity.combined(with: .offset(y: 8)), removal: .opacity))
            }
            if let opening = model.view.opening { OpeningLine(opening: opening).geometryGroup() }
            // what he sent that has not reached the tower yet
            ForEach(model.view.sending, id: \.id) { o in Unsent(o: o).geometryGroup().transition(.opacity) }
            // what he said aloud that was not heard, or not sent
            ForEach(model.view.takes, id: \.id) { t in TakeBanner(take: t).geometryGroup().transition(.opacity) }
            // who is at work, where a chat shows who is typing. Its room is kept when nobody is, so the chat
            // above it never moves as agents start and stop
            working
            Color.clear.frame(height: 1).id("end")
        }
        .padding(.horizontal, 8).padding(.top, 6).padding(.bottom, 10)
        // what comes and goes moves into place rather than popping
        // a line that arrives: quick, and easing out; none of it with Reduce Motion on
        .animation(still ? nil : .easeOut(duration: 0.18), value: model.view.feed.map(\.id))
        .animation(.snappy(duration: 0.3), value: model.view.sending.map(\.id))
        .animation(.snappy(duration: 0.3), value: model.view.takes.map(\.id))
        .animation(.snappy(duration: 0.3), value: model.view.working.map(\.id))
    }

    /// Who is at work, where a chat shows who is typing; a tap slides up the live panel. Its room is kept when
    /// nobody is, so the chat above it never moves as agents start and stop.
    private var working: some View {
        ZStack(alignment: .topLeading) {
            if !model.view.working.isEmpty {
                WorkingFoot(workers: model.view.working, ticker: ticker)
                    .contentShape(Rectangle()).onTapGesture(perform: openLive)
                    .accessibilityAddTraits(.isButton).accessibilityAction { openLive() }
                    .accessibilityIdentifier("working")
                    .transition(.opacity)
            }
        }
        .frame(height: WorkingFoot.height, alignment: .topLeading)
        .geometryGroup()
    }
}
