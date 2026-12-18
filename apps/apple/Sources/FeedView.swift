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
    /// His poke has just got where it was going: the button says so for a moment.
    @State var pokedNow = false
    /// What he sent from the box, as its button shows it: on its way (a small spinner), there (a tick for a
    /// moment), or not sent (try again). Nothing once the button is the microphone again.
    @State var boxSend: BoxSend?
    /// Raised each time the box sends: the text field is made anew, empty. Emptying what it is bound to
    /// was not always drawn (iOS kept showing what he sent, with the binding already empty: the button
    /// beside it said microphone).
    @State var boxMade = 0
    /// He pressed send while talking, with words typed before: what he said is sent with them once it is made out.
    @State var sendWhenInBox = false
    enum BoxSend: Equatable { case going, there, failed }
    /// The first run: shown once, until he has been through it.
    @State private var onboarding = !UserDefaults.standard.bool(forKey: "airband.onboarded")
    /// How far his finger has pulled the list of agents open (positive) or closed (negative), while it drags.
    @State var drawerDrag: CGFloat = 0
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
    /// His finger is on the swipe back, or on the drawer's swipe closed: false again however the
    /// swipe ends. iOS cancels a swipe without ending it (the chat starts scrolling under the finger as it moves
    /// up or down, the app goes to the background, a sheet comes up), and a cancelled swipe is never told
    /// `onEnded`: the chat was left pulled part way, with everyone's showing dimmed beside it. Each settles as it
    /// goes false (`settleEdgeSwipe`, `settleDrawerSwipe`), fully one way or the other.
    @GestureState var edgeSwiping = false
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
    /// Is the end of the chat on screen, and a count that goes up each time he asks to be taken there.
    /// Follow the end until he scrolls away. A keyboard or layout animation can briefly
    /// hide the last row without changing where he wants to read.
    @State var atEnd = true
    @State var keyboardVisible = false
    @State var bottomInset: CGFloat = 0
    /// Whether the end is on screen, whether he is scrolling, whether he has touched the current chat, and where
    /// he scrolled back to in each chat. Held in a plain reference box (like `MenuPlace`) so updating them while
    /// scrolling never invalidates `FeedView.body` mid-scroll.
    @State private var scroll = ScrollMemory()
    /// The chat has had nothing in it for a moment (or he has no agents): only then does the blank page take its
    /// place. A chat that empties for an instant (a computer reconnecting, a tower updating) keeps its scroll view
    /// and where he is in it; swapped out and back, it began again at its newest lines and jumped.
    @State private var emptyShown = false
    // A single agent always has a row of its own, even before its first message.
    private var noMessages: Bool { model.view.feed.isEmpty && model.view.sending.isEmpty && model.view.takes.isEmpty }
    private var emptyNow: Bool { noAgents || (model.only == nil && noMessages) }
    @State var toEnd = 0
    /// The messages on screen now, by id: what is not among them is scrolled away. Watched by the bubble alone, so
    /// the chat is not drawn again each time a line scrolls in or out.
    @State private var onScreen = OnScreen()
    /// How tall the chat is between the teams and the bottom of what he can see (above the keyboard, when it is up).
    @State var chatRoom: CGFloat = 400
    @FocusState var typing: Bool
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
            FeedSection { column }.onPreferenceChange(ChatRoom.self) { chatRoom = $0 }
        }
        #if os(iOS)
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.bottom } action: { bottomInset = $0 }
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
        .sheet(item: $model.newAgentAsk) { ask in NewAgentSheet(room: ask.room).joinSheet().environmentObject(model).windowButtons() }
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
        if !model.paired {
            unpaired
        } else {
            // above the feed, so what a team is doing can hang down over the top of it
            if model.view.rooms.count > 1 || model.only != nil || model.room != nil { teams.zIndex(1) }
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
                    .background(alignment: .bottom) {
                        LinearGradient(stops: [.init(color: Palette.ground.opacity(0), location: 0), .init(color: Palette.ground.opacity(typingOpen || !model.tray.isEmpty ? 0.97 : 0.5), location: typingOpen || !model.tray.isEmpty ? 0.12 : 0.4), .init(color: Palette.ground.opacity(typingOpen || !model.tray.isEmpty ? 1 : 0.82), location: 1)], startPoint: .top, endPoint: .bottom)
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
                FeedSection { below }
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
        }
        // another chat, chosen however (the swipe back let go, a chip, a notification): nothing of a pull left
        .onChange(of: chosen) { _, _ in backDrag = 0 }
        // and the other way: the keyboard coming up, however it was brought up, closes what lies over the chat
        // (the live panel, the list of agents), so the two are never on screen at once
        .onChange(of: typing) { _, now in
            guard now else { return }
            if liveOpen { showLive(false) }
            if model.view.agentsOpen { withAnimation(.snappy(duration: 0.25)) { model.showAgents(false) } }
        }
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
            showQuick = false
            typingOpen = true
            typing = true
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
            if Dev.text("devNewAgent") != nil { model.askNewAgent(in: model.room) }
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
                DispatchQueue.main.asyncAfter(deadline: .now() + 3) { model.askNewAgent(in: model.room) }
            }
        }
        .sheet(isPresented: $showProse) { ProseSample() }
        #endif
    }

    // MARK: the feed


    var feed: some View {
        ScrollViewReader { proxy in
            ScrollView {
                // Virtualized with LazyVStack below so only visible rows (plus a small buffer) are laid out.
                FeedRows(ticker: ticker, chat: chosen, opened: model.chosenWhole, showWhole: model.showWhole, openLive: { showLive(true) }).equatable().scrollTargetLayout().readable()
            }
            // back in a chat he had scrolled back in: where he was, from the first frame
            // once he has touched it, only told where he is: a remembered place given back after that pulled the chat
            // back to it whenever something on screen changed, a picture loading or a line arriving
            .scrollPosition(id: Binding(get: { scroll.touched == chosen ? nil : scroll.places[chosen] }, set: { id in if scroll.byHand || !atEnd { scroll.places[chosen] = id } }), anchor: .top)
            // it opens at the latest
            .defaultScrollAnchor(.bottom)
            .defaultScrollAnchor(model.only != nil && noMessages ? .top : .bottom, for: .alignment)
            // When the chat or the room for it changes size (a message comes in, the keyboard or text box opens):
            // at the end, the end stays in view; scrolled back, what he is reading stays where it is
            .defaultScrollAnchor(atEnd ? .bottom : .top, for: .sizeChanges)
            // a different team or agent, or back to everyone: a chat of its own, which opens at its latest
            .id(chosen)
            // and swapped at once: an animated swap draws both chats over each other for a moment
            .transaction(value: chosen) { $0.animation = nil }
            // what he now looks at opens where he left it: at its end unless he had scrolled back
            .onChange(of: chosen) { _, now in
                scroll.touched = nil
                scroll.byHand = false
                atEnd = scroll.places[now] == nil
                // another chat: it is at its end at once, never glided down to
                arriving = true
                if atEnd { proxy.scrollTo("end", anchor: .bottom) }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { arriving = false }
            }
            // whether the end of the chat is on screen: when it is not, a bar offers the way back to it
            .onScrollGeometryChange(for: Bool.self) { ScrollMemory.atEnd($0) } action: { _, end in
                scroll.endShown = end
                // he is at the end and something below grew over it: back to it, in a glide
                if !end, atEnd, !scroll.scrolling {
                    if arriving { proxy.scrollTo("end", anchor: .bottom) } else { withAnimation(.snappy(duration: 0.25)) { proxy.scrollTo("end", anchor: .bottom) } }
                }
            }
            #if DEBUG && os(iOS)
            .onScrollGeometryChange(for: CGFloat.self) { g in g.contentSize.height - g.contentOffset.y } action: { _, y in DevFrames.end(y) }
            #endif
            .onScrollPhaseChange { _, phase, context in
                let wasByHand = scroll.byHand
                scroll.scrolling = phase != .idle
                scroll.byHand = phase == .interacting || phase == .decelerating
                if phase == .interacting { scroll.touched = chosen }
                if phase == .idle {
                    // The geometry callback may still describe the previous frame.
                    let end = ScrollMemory.atEnd(context.geometry)
                    scroll.endShown = end
                    if wasByHand || end { atEnd = end }
                    if atEnd { scroll.places[chosen] = nil }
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
            #endif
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
            #if os(iOS)
            .gesture(DrawerOpeningSwipe(enabled: !wide && !awayFromAll && !model.view.agentsOpen,
                changed: { drawerDrag = $0 }, ended: { settleEdgeSwipe(flung: $0) }))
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
                keyboardVisible = true
                if scroll.endShown { atEnd = true }
            }
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardDidHideNotification)) { _ in keyboardVisible = false }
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

#if os(iOS)
/// A rightward pan beginning on the edge owns its touch through release. The chat's
/// speaker, message and context-menu gestures all wait for that pan to fail.
private struct DrawerOpeningSwipe: UIGestureRecognizerRepresentable {
    let enabled: Bool
    let changed: (CGFloat) -> Void
    let ended: (CGFloat) -> Void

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
            ended(pan.velocity(in: window).x * 0.25)
        case .cancelled:
            ended(0)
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
        GeometryReader { g in
            let width = Drawer.width(g.size.width)
            let open = model.view.agentsOpen
            // how much of it shows: all of it when open, less the finger's pull closed; or as far as it is pulled
            let shown = open ? max(0, width + min(0, drawerDrag)) : min(width, drawerDrag)
            ZStack(alignment: .leading) {
                if shown > 0 {
                    Color.black.opacity(0.4 * shown / width).ignoresSafeArea()
                        .onTapGesture { withAnimation(.snappy(duration: 0.25)) { model.showAgents(false) } }
                    AgentsMenu(place: menuPlace, openSetup: { model.showAgents(false); showSetup = true }).environmentObject(model)
                        .frame(width: width).background(Palette.card.ignoresSafeArea())
                        .offset(x: shown - width)
                        // a swipe left on it closes it, under his finger
                        .simultaneousGesture(DragGesture(minimumDistance: 16).updating($drawerSwiping) { d, on, _ in
                            if open && (-d.translation.width > abs(d.translation.height) || drawerDrag < 0) { on = true }
                        }.onChanged { d in
                            guard open, d.translation.width < 0, abs(d.translation.width) > abs(d.translation.height) else { return }
                            drawerDrag = d.translation.width
                        }.onEnded { d in
                            settleDrawerSwipe(flung: d.translation.width - d.predictedEndTranslation.width)
                        })
                        .transition(.move(edge: .leading))
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            // The drawer follows the opening finger. Its rows and backdrop take the next touch.
            .allowsHitTesting(open)
        }
        .animation(.snappy(duration: 0.25), value: model.view.agentsOpen)
        // let go, or cancelled by iOS (which never calls `onEnded`), or the drawer gone from under his finger
        .onChange(of: drawerSwiping) { _, on in if !on { settleDrawerSwipe(flung: 0) } }
    }

    /// The swipe from the left edge is over, let go or cancelled: the chat goes all the way back to everyone's or
    /// springs back into place, and the drawer opens or closes, by how far it was pulled and `flung` beyond.
    /// Whatever it pulled is settled even if what it would pull is no longer there (a team's chat gone back to
    /// everyone's under his finger).
    func settleEdgeSwipe(flung: CGFloat) {
        if backDrag > 0 {
            // far enough, or flung: everyone's chat at once, top bar and all, as the half button does. Sliding
            // the rest of the way first left the top bar and the newest lines to pop in after it
            if awayFromAll && (backDrag > chatWidth * Drawer.far || flung > Drawer.fling) {
                goBack()
            } else {
                withAnimation(.spring(response: 0.3, dampingFraction: 0.85)) { backDrag = 0 }
            }
        }
        if drawerDrag > 0 {
            let open = !awayFromAll && Drawer.settlesOpen(moved: drawerDrag, flung: flung)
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
    /// Back to everyone's chat at once, from the half button or a swipe let go far enough: a hard cut, as he
    /// prefers it.
    func goBack() {
        var now = Transaction()
        now.disablesAnimations = true
        withTransaction(now) {
            // the pull is over: what was kept back comes with everyone's chat, in the same frame
            model.holdForPull(false)
            model.look()
            backDrag = 0
        }
    }

    /// The chat, which a swipe from the left edge pulls to the right on the way back to everyone's: it follows
    /// his finger, and everyone's chat shows behind it, a little to the left and dimmed, coming into place as
    /// it is uncovered.
    var swipeable: some View {
        GeometryReader { g in
            SwipeBackStage(back: back, lines: awayFromAll ? model.view.behind : [], width: g.size.width) { feed }
            .onAppear { chatWidth = g.size.width }
            .onChange(of: g.size.width) { _, w in chatWidth = w }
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

/// How far a team's or an agent's chat is pulled to the right, on his way back to everyone's. An object, so that
/// only the views that read it are drawn again as his finger moves.
@Observable final class SwipeBack {
    var drag: CGFloat = 0 {
        didSet { if (drag > 0) != pulling { pulling = drag > 0 } }
    }
    /// Pulled at all: changes only as a pull starts and ends.
    private(set) var pulling = false
}

/// The chat as a swipe back pulls it: it follows his finger, and the end of everyone's chat shows behind it, a little
/// to the left and dimmed, coming into place as it is uncovered. Only this reads how far it is pulled, so each step
/// moves the two and draws neither again. Everyone's lines are laid out behind it the whole time it is a team's or
/// an agent's chat, not when the pull starts, so the first step has nothing new to lay out.
private struct SwipeBackStage<Chat: View>: View {
    let back: SwipeBack
    let lines: [ChatMessage]
    let width: CGFloat
    @ViewBuilder let chat: Chat

    var body: some View {
        let drag = back.drag
        let shown = width > 0 ? min(1, drag / width) : 0
        ZStack(alignment: .leading) {
            // everyone's chat, laid over room of no size of its own: however many lines it has, it can never make the
            // stage taller than the screen, which would run the chat on under the buttons with no way to scroll to
            // its end
            if !lines.isEmpty {
                Color.clear.overlay(alignment: .bottom) {
                    // its lines only while he pulls the chat aside: drawn unseen they were still read out, a second
                    // copy of every answer button off to the left
                    Behind(lines: drag > 0 ? lines : [])
                        .offset(x: -width * 0.3 * (1 - shown))
                        .overlay(Color.black.opacity(0.35 * (1 - shown)))
                }
                .clipped()
                .opacity(drag > 0 ? 1 : 0)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            }
            chat
                .background(Palette.ground)
                // a shadow down its left edge, over everyone's: a strip of gradient, not a blurred copy of the chat
                .overlay(alignment: .leading) {
                    LinearGradient(colors: [.black.opacity(0), .black.opacity(0.3)], startPoint: .trailing, endPoint: .leading)
                        .frame(width: 14).offset(x: -14).opacity(drag > 0 ? 1 : 0).allowsHitTesting(false)
                }
                .offset(x: drag)
        }
    }
}

/// Non-observed scroll tracking for `FeedView`: updated during scroll frames without re-rendering the view tree.
@MainActor private final class ScrollMemory {
    var endShown = true
    var scrolling = false
    var byHand = false
    nonisolated static func atEnd(_ g: ScrollGeometry) -> Bool {
        g.visibleRect.maxY >= g.contentSize.height + g.contentInsets.bottom - 11
    }
    var touched: String?
    var places: [String: String] = [:]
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
        let shown = feed.indices.filter { seen.contains(feed[$0].id) }
        guard let top = shown.first, let bottom = shown.last else { return [] }
        let waiting = feed.indices.filter { feed[$0].needsYou && feed[$0].open && !seen.contains(feed[$0].id) }
        return (waiting.filter { $0 < top }.sorted(by: >) + waiting.filter { $0 > bottom }.sorted()).map { feed[$0].id }
    }

    var body: some View {
        let away = away
        // its own animation only: nothing of the chat under it is animated by the bubble coming and going
        ZStack {
            if let nearest = away.first {
                NeedsYouBubble(count: away.count) { go(nearest) }.padding(.top, 8).transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.2), value: away.isEmpty)
    }
}

/// "3 need you": what waits on him and is scrolled away, in amber, floating under the teams. A tap goes to the
/// nearest of them.
private struct NeedsYouBubble: View {
    let count: Int
    let go: () -> Void

    var body: some View {
        Button(action: go) {
            HStack(spacing: 6) {
                Image(systemName: "hand.raised.fill").font(.system(size: 11, weight: .bold))
                Text("\(count) need\(count == 1 ? "s" : "") you").font(.system(size: 13, weight: .semibold))
            }
            .foregroundStyle(Palette.ask).padding(.horizontal, 14).frame(height: 30)
            .background(Palette.card.opacity(0.92), in: Capsule())
            .overlay(Capsule().strokeBorder(Palette.ask, lineWidth: 1.5))
            .shadow(color: .black.opacity(0.35), radius: 8, y: 2)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(count) need\(count == 1 ? "s" : "") you. Go to the nearest.")
        .accessibilityIdentifier("needs-you-bubble")
    }
}

/// The end of everyone's chat, drawn still behind a team's or an agent's as he swipes back to it.
private struct Behind: View {
    let lines: [ChatMessage]

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Spacer(minLength: 0)
            ForEach(lines, id: \.id) { m in
                if m.his { Mine(m: m) } else if m.needsYou && m.open { Question(m: m) } else { Report(m: m) }
            }
        }
        .padding(.horizontal, 8).padding(.bottom, 10)
        .readable()
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
        .clipped()
        .background(Palette.ground)
    }
}

/// How tall the chat is, told upward by the chat itself.
struct ChatRoom: PreferenceKey {
    static let defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}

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
        LazyVStack(alignment: .leading, spacing: 14) {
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
                .id(m.id)
                // for the UI tests (apps/apple/UITests), which find the newest message and check it is in view
                .accessibilityIdentifier("message")
                // the message he opened from its notification
                .background(model.view.opening.map { $0.message == m.id && $0.state == .here } == true ? Palette.ink.opacity(0.08) : .clear, in: RoundedRectangle(cornerRadius: 18))
                // his own line comes up from the box he sent it from; anything else fades in, rising a little,
                // where it lands
                .transition(.asymmetric(insertion: m.sending ? .offset(y: 70).combined(with: .opacity) : .opacity.combined(with: .offset(y: 8)), removal: .opacity))
            }
            if let opening = model.view.opening { OpeningLine(opening: opening) }
            // what he sent that has not reached the tower yet
            ForEach(model.view.sending, id: \.id) { o in Unsent(o: o).transition(.opacity) }
            // what he said aloud that was not heard, or not sent
            ForEach(model.view.takes, id: \.id) { t in TakeBanner(take: t).transition(.opacity) }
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
    }
}
