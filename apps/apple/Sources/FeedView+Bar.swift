// The bottom of the chat: what he is about to say and to whom, the bar he types and talks in, and quick messages.
import SwiftUI

extension FeedView {
    // MARK: bottom

    /// What the box he types in says while it is empty, as the core says it; while what he said on the way to
    /// the keyboard is being made out, his words as heard so far, until the made-out ones take their place.
    private var placeholder: String {
        model.view.composer.intoBoxWaiting && !model.hearing.isEmpty ? model.hearing : model.view.composer.placeholder
    }
    /// The agent his words go to, by id, as the core says: the one that wrote the message he picked, or the one
    /// he is looking at.
    var aimedAgent: String? { model.view.composer.agent }
    /// One quiet line above the buttons: who he is answering (the core's words), or what the radio is doing.
    private var statusLine: String? {
        if let line = model.view.composer.line { return line }
        switch model.status {
        case .listening: return "listening \u{b7} \(Words.tap.lowercased()) to send"
        case .sending: return "sending"
        case .speaking(_, let callsign): return callsign ?? "airband"
        // the listening model he chose is getting ready: how far it has got
        default: return model.micReadying?.line
        }
    }

    /// How far the bar goes down into the strip under the safe area (`inset` high), for the round buttons or for
    /// the box: never with the keyboard up, and nothing on a screen that has no such strip.
    nonisolated static func sunk(into inset: CGFloat, box: Bool, keyboard: Bool) -> CGFloat {
        keyboard ? 0 : max(0, min(box ? 14 : 28, inset - 6))
    }

    var bar: some View {
        VStack(spacing: 10) {
            if let id = model.only, let menu = model.view.agentMenu, menu.agent == id,
               menu.items.contains(.stop),
               (model.member(id)?.agent.state ?? model.view.workers.first(where: { $0.id == id })?.state) == .stalled {
                Button { model.stopAgent(id) } label: {
                    Label("Stop", systemImage: "stop.fill")
                        .font(.system(size: 15, weight: .semibold)).padding(.horizontal, 14)
                        .frame(minHeight: 44).frosted(Capsule())
                }
                .buttonStyle(.plain).accessibilityIdentifier("stop-stalled-turn")
            }
            if let notice = model.notice {
                Button {
                    if notice.action == .openMicrophoneSettings { SystemSettings.open(.microphone) }
                    model.notice = nil
                } label: { NoticeText(notice: notice).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 12).padding(.vertical, 7).frosted(RoundedRectangle(cornerRadius: 12)) }
                    .buttonStyle(.plain).padding(.horizontal, 8)
                    .accessibilityIdentifier("notice")
            }
            if let ask = model.view.asking { AskCard(ask: ask) }
            if let shut = model.view.noWayIn { NoWayIn(shut: shut) }
            ForEach(model.view.unstarted.filter(\.card), id: \.computer) { UnstartedCard(shown: $0) }
            let traySends = !model.listening && (!typingOpen || (draft.isBlank && model.view.composer.pasted == nil))
            if !model.tray.isEmpty { Tray(sends: traySends) }
            // what he pasted, to go with what he says next; the tray's arrow sends both when both are there
            if let pasted = model.view.composer.pasted { PastedChip(pasted: pasted, sends: !model.listening && !typingOpen && model.tray.isEmpty) }
            // over the buttons it rests right on them: the stack's spacing and the room above the round buttons
            // in their row are taken back
            if showQuick { quickGrid.padding(.bottom, typingOpen ? 0 : -Self.panelOverRow) }
            // the commands and skills of the agent his words go to, while the box holds "/" and the start of a name
            // several agents' at once: each command once per team, with the pile of its agents, and which runs it
            if listsShown, model.view.commands != nil, model.view.changes >= 0, let rows = model.desk.commandRows() {
                CommandPileList(rows: rows, title: model.view.commands?.title ?? "", most: scroll.room - 96) { text in
                    draft = text
                    typing = true
                }
            } else if listsShown, let list = model.view.commands {
                // as tall as the chat's room above the box allows, less the box itself and a little of the chat
                CommandList(list: list, most: scroll.room - 96) { picked in
                    // one of another agent's: his words go to that agent now
                    if let a = picked.agent, a.id != aimedAgent { model.look(room: a.room, agent: a.id) }
                    draft = picked.insert
                    typing = true
                }
            }
            // the agents he can send to, while the word he types starts with "@": a pick puts its tag in the box,
            // and he stays where he is; the tag sends his words to it
            if listsShown, let list = model.view.mentions {
                MentionList(list: list, most: scroll.room - 96) { picked in
                    draft = picked.insert
                    typing = true
                }
            }
            if typingOpen {
                // who his words go to, as the core says, in the bubble that shows while he talks: just above the
                // box, so above the keyboard; a tap lets go of a message he picked
                if let to = model.view.composer.sendTo {
                    HStack(spacing: 5) {
                        Text("to")
                        if let badge = to.badge {
                            Badge(text: badge, colour: to.colour, size: 16, agent: aimedAgent)
                        } else {
                            RoundedRectangle(cornerRadius: 3).fill(Palette.team(to.colour)).frame(width: 10, height: 10)
                        }
                        Text(to.name).lineLimit(1)
                        if let undo = to.undo { Text("\u{b7} \(undo)").lineLimit(1).fixedSize() }
                    }
                    .font(.system(size: 14, weight: .medium)).foregroundStyle(Palette.soft)
                    .frame(height: 18).padding(.horizontal, 12).padding(.vertical, 4).frosted(Capsule())
                    .onTapGesture { if to.undo != nil { model.pick(nil) } }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(["to \(to.name)", to.undo].compactMap { $0 }.joined(separator: ", "))
                    .accessibilityAddTraits(to.undo != nil ? .isButton : [])
                    .accessibilityIdentifier("send-to")
                }
                typingRow
                    // the keyboard is up: a way to put it down, floating over the foot of the chat at its far
                    // right, above the button that sends. Not over a list that is open above the box
                    .overlay(alignment: .topTrailing) {
                        if model.view.commands == nil, model.view.mentions == nil, !showQuick {
                            HStack(spacing: 8) {
                                // back to talking: what he typed stays in the box, and what he says goes after it.
                                // Only with the keyboard up and words in the box: with none, the send button is
                                // the microphone already
                                if typing && !draft.isBlank {
                                    Button(action: backToTalking) {
                                        RoundIcon("mic.fill", side: 44, glyph: 17, weight: .semibold)
                                    }
                                    .buttonStyle(.plain).transition(.opacity)
                                    .accessibilityLabel("Talk, and add it to what you typed").accessibilityIdentifier("back-to-talking")
                                }
                                // a Mac has no keyboard on screen to put down
                                #if os(iOS)
                                // when photos/files are attached with nothing typed, the tray's own send button
                                // sits here instead of the dismiss-keyboard button (tap mic to switch to talking)
                                if typing && (model.tray.isEmpty || !draft.isBlank || model.view.composer.pasted != nil) {
                                    Button { typing = false } label: {
                                        RoundIcon("keyboard.chevron.compact.down", side: 44, glyph: 17, weight: .semibold)
                                    }
                                    .buttonStyle(.plain)
                                    .transition(.opacity).accessibilityLabel("Hide the keyboard").accessibilityIdentifier("hide-keyboard")
                                }
                                #endif
                            }
                            .padding(.trailing, 13).offset(y: -(44 + (model.view.composer.sendTo != nil ? 44 : 10)))
                        }
                    }
                    // words in the box, with the keyboard up: a way to clear them, floating at the far left, above
                    // the plus. Never while he talks
                    .overlay(alignment: .topLeading) {
                        if model.view.commands == nil, model.view.mentions == nil, !showQuick, typing, !draft.isBlank {
                            Button { Haptics.tap(); draft = "" } label: {
                                RoundIcon("xmark", side: 44, glyph: 15, weight: .bold)
                            }
                            .buttonStyle(.plain).transition(.opacity)
                            .accessibilityLabel("Clear what you typed").accessibilityIdentifier("clear-box")
                            .padding(.leading, 13).offset(y: -(44 + (model.view.composer.sendTo != nil ? 44 : 10)))
                        }
                    }
                    .animation(.easeOut(duration: 0.15), value: typing)
                    .animation(.easeOut(duration: 0.15), value: draft.isBlank)
            } else {
                // while the panel is open it rests on the buttons: the line above them waits until it closes
                if !showQuick { talkingStatus }
                // he typed before he went back to talking: it is kept, and what he says goes after it
                if !draft.isBlank && !showQuick {
                    Text(model.listening ? "Tap \u{2191} to send this with what you typed" : "What you typed is kept")
                        .font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.soft)
                        .padding(.horizontal, 12).padding(.vertical, 4).frosted(Capsule())
                        .onTapGesture { if !model.listening { toKeyboard() } }
                        .accessibilityIdentifier("typed-kept")
                }
                // what the speaker does, once: a line of its own above the buttons, so it covers none of them
                if speakerHint && !model.listening && !showQuick {
                    speakerPop.transition(.opacity.combined(with: .scale(scale: 0.95, anchor: .bottom)))
                }
                buttonRow
            }
        }
        // On a phone with no button under its screen the bar goes down into the strip the screen ends in, and the
        // chat has the room: the round buttons all but to the foot, the box a little higher so its words stay
        // clear of the line he swipes home by. Not with the keyboard up, when the screen ends at the keyboard.
        .padding(.top, 6).padding(.bottom, 6 - Self.sunk(into: bottomInset, box: typingOpen, keyboard: keyboardVisible))
        // The way back to the newest line rests on the bar, over the chat, and takes no room of its own: the
        // buttons stay where they are whether or not it shows.
        .overlay(alignment: .top) {
            // a line of no height along the bar's top, and the button standing on it
            Color.clear.frame(height: 0).overlay(alignment: .bottom) {
                if !atEnd, !keyboardVisible, !model.view.feed.isEmpty {
                    Button { toEnd += 1 } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "arrow.down").font(.system(size: 10, weight: .bold))
                            Text("latest").font(.system(size: 12, weight: .semibold))
                        }
                        .foregroundStyle(Palette.soft).padding(.horizontal, 14).frame(height: 24).frosted(Capsule(), strength: 0.8)
                        .padding(.horizontal, 24).frame(height: 36).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).transition(.opacity).accessibilityLabel("Go to the latest message")
                }
            }
        }
        // the microphone recording: the colours rise behind the buttons, from the foot of the screen
        .background(alignment: .bottom) { if glow.showsWash { RecordingWash().ignoresSafeArea(edges: .bottom).allowsHitTesting(false).transition(.opacity) } }
        .animation(.easeOut(duration: 0.15), value: atEnd)
        // (not while a question is open whole over the chat: the box there is the one he types in then)
        .onChange(of: model.picked) { _, id in if id != nil && typingOpen && model.contextAsked == nil { typing = true } }
        .onChange(of: model.boxTaken) { _, _ in
            typing = false
            draft = ""
        }
        // the core reads the box: what it holds, and who it is for, decide the list above it
        .onChange(of: draft) { _, text in
            model.typing(text, for: aimedAgent)
            UserDefaults.standard.set(text, forKey: Self.keptDraft)
        }
        .onChange(of: aimedAgent) { _, agent in model.typing(draft, for: agent) }
        // what he said before he moved to the keyboard, made out: after what he has typed since, and then the
        // core lets go of its recording
        .onChange(of: model.view.composer.intoBox) { _, words in
            // while a question detail sheet is open, it owns its own reply box
            guard model.view.context == nil else { return }
            takeIntoBox(words)
        }
        // he pressed send while talking and nothing he said was made out: what he typed goes on its own
        .onChange(of: model.view.composer.intoBoxWaiting) { _, waiting in
            if !waiting, sendWhenInBox, model.view.composer.intoBox == nil {
                sendWhenInBox = false
                sendTypedAndSaid()
            }
        }
        // his words go to an agent as the chat opens: its list is asked for then, so it is here when he types "/"
        .onAppear {
            // what he had typed when the app was last closed, back in the box
            if draft.isEmpty, !model.view.demo, let kept = UserDefaults.standard.string(forKey: Self.keptDraft), !kept.isEmpty { draft = kept }
            model.typing(draft, for: aimedAgent)
            takeIntoBox(model.view.composer.intoBox)
        }
    }

    /// Open the text box and focus it. On iOS, `ComposerField` focuses directly when mounted in its window
    /// and we pause background feed redraws before mutating composer state so the keyboard never stalls.
    func openKeyboard() {
        showQuick = false
        if !keyboardVisible { model.holdWhileKeyboardRises() }
        #if os(iOS)
        typingOpen = true
        typing = true
        #else
        if typingOpen {
            DispatchQueue.main.async {
                guard typingOpen else { return }
                typing = true
            }
        } else {
            wantTypingFocus = true
            typingOpen = true
        }
        #endif
    }

    /// His words from the microphone, into the box he types in, with the keyboard up.
    private func takeIntoBox(_ words: DeskIntoBox?) {
        guard let words else { return }
        let gap = draft.isEmpty || draft.last?.isWhitespace == true ? "" : " "
        draft += gap + words.text
        model.inBox(words)
        // he pressed send: all of it goes, what he typed and then what he said
        if sendWhenInBox {
            sendWhenInBox = false
            sendTypedAndSaid()
            return
        }
        openKeyboard()
    }

    /// The keyboard: while he talks, what he said so far goes into the box to carry on by hand.
    private func toKeyboard() {
        if model.listening { model.recordToKeyboard() }
        openKeyboard()
    }

    /// Send pressed while he talked, with words typed before: the box, with what he said after it, is sent, and
    /// he stays where he was, talking. Words nothing could take yet open the box again, to send another way.
    private func sendTypedAndSaid() {
        Haptics.tap()
        let sent = draft
        draft = ""
        #if !os(iOS)
        boxMade += 1
        #endif
        model.send(sent) { back in
            // put back in front of anything he has typed since
            draft = draft.isBlank ? back : back + " " + draft
            openKeyboard()
        }
    }

    /// Where what he typed and has not sent is kept on the phone.
    static let keptDraft = "kept-draft"

    /// From the box back to talking: the keyboard goes down and the microphone opens. What he typed stays in the
    /// box (`draft` is not touched), and what he says is added after it when he comes back to it.
    private func backToTalking() {
        guard !waitingForEars else { model.explainMicWait(); return }
        typing = false
        withAnimation(.snappy(duration: 0.2)) { typingOpen = false }
        Task { await model.talk() }
    }

    /// Open the list of commands as if he had typed "/": the keyboard, and "/" in the box with the cursor after it.
    func openCommands() {
        withAnimation(.snappy(duration: 0.2)) { showQuick = false }
        draft = "/"
        openKeyboard()
    }

    /// The box he types in, with the way to attach and the way back to talking.
    /// The listening model he chose is getting ready, no backup can hear him, and the microphone is shut: it
    /// stays shut until it is ready. The core says so.
    private var waitingForEars: Bool { !model.micOpens && !model.listening }

    /// The lists of commands and agents show while he types, unless he closed them with Escape for what the box
    /// holds now.
    private var listsShown: Bool { typingOpen && listsClosedAt != draft }
    /// A list of commands or agents is open over the box.
    private var listOpen: Bool { listsShown && (model.view.commands != nil || model.view.mentions != nil) }

    /// The send button, or Return on a Mac: send what he typed, try again what did not go, or with nothing typed
    /// go back to talking.
    func sendFromBox() {
        let empty = draft.isBlank && model.view.composer.pasted == nil
        let shows = empty ? boxSend : nil
        if shows == .failed, let last = model.view.sending.last {
            boxSend = .going
            model.sendAgain(last)
        } else if empty {
            typing = false
            typingOpen = false
        } else {
            Haptics.tap()
            // a new field, empty, with the keyboard kept up; words nothing could take yet come back to it, in front
            // of anything he has typed since
            let sent = draft
            draft = ""
            #if !os(iOS)
            boxMade += 1
            DispatchQueue.main.async { typing = true }
            #endif
            boxSend = .going
            model.send(sent) { back in
                draft = draft.isBlank ? back : back + " " + draft
                boxSend = nil
            }
        }
    }

    private var typingRow: some View {
        HStack(spacing: 10) {
            // attach, or a quick message, without leaving the keyboard
            Button { withAnimation(.snappy(duration: 0.2)) { showQuick.toggle() } } label: {
                Image(systemName: "plus").font(.system(size: 20, weight: .semibold)).rotationEffect(.degrees(showQuick ? 45 : 0))
                    .foregroundStyle(showQuick ? Palette.ground : Palette.ink)
                    // round, as tall as the box and the send button beside it
                    .frame(width: 54, height: 54).background(showQuick ? Palette.ink : Palette.field, in: Circle())
            }
            .buttonStyle(.plain).accessibilityLabel("Attach").tip("Attach")
            #if os(iOS)
            ComposerField(text: $draft, placeholder: placeholder, focused: $typing)
                .frame(maxWidth: .infinity)
                .frosted(RoundedRectangle(cornerRadius: 27), strength: 0.8)
            #else
            TextField("", text: $draft, prompt: Text(placeholder).foregroundColor(Palette.quiet), axis: .vertical)
                .lineLimit(1...4).focused($typing).font(.system(size: 17)).id(boxMade)
                // on a Mac, Return sends as in any chat; with Option or Shift it is a new line, as the field makes it
                // Escape closes the list of commands or agents open over the box; he keeps what he typed
                .onKeyPress(.escape) {
                    guard listOpen else { return .ignored }
                    listsClosedAt = draft
                    return .handled
                }
                .onKeyPress(.return, phases: .down) { press in
                    guard press.modifiers.isDisjoint(with: [.option, .shift]) else { return .ignored }
                    // with a list open, Return is the list's: it does not send the "/" or "@" he is picking with
                    guard !listOpen else { return .ignored }
                    guard !draft.isBlank || model.view.composer.pasted != nil else { return .handled }
                    sendFromBox()
                    return .handled
                }
                // room above and below, so lines never touch the box's edge; one line is as tall as the buttons
                .padding(.horizontal, 14).padding(.vertical, 14).frame(minHeight: 54)
                .frosted(RoundedRectangle(cornerRadius: 27), strength: 0.8)
            #endif
            // what he pasted is something to send with nothing typed
            let empty = draft.isBlank && model.view.composer.pasted == nil
            // what he just sent shows on the button until it has gone; anything typed meanwhile is sent as usual
            let shows = empty ? boxSend : nil
            // who it goes to, when the core says that is settled, for VoiceOver: the bubble above the box shows it
            let sendLabel = model.view.composer.sendTo.map { "Send to \($0.name)" } ?? "Send"
            Button { sendFromBox() } label: {
                ZStack {
                    switch shows {
                    case .going: ProgressView().tint(Palette.ground)
                    case .there: Image(systemName: "checkmark").font(.system(size: 20, weight: .bold)).transition(.scale.combined(with: .opacity))
                    case .failed: Image(systemName: "arrow.clockwise").font(.system(size: 20, weight: .bold))
                    case nil: Image(systemName: empty ? "mic.fill" : "arrow.up").font(.system(size: 22, weight: .bold))
                    }
                }
                .frame(width: 54, height: 54).background(empty && shows == nil ? Palette.raised : Palette.ink, in: Circle())
                .foregroundStyle(empty && shows == nil ? Palette.ink : Palette.ground)
                // the microphone, while the listening model gets ready: how far, as around the big one. Only while it
                // is the microphone: never around the send button or a tick
                .overlay {
                    if empty && shows == nil, let readying = model.micReadying {
                        MicRing(readying: readying, width: 3).frame(width: 62, height: 62).allowsHitTesting(false)
                    }
                }
                .animation(.snappy(duration: 0.2), value: shows)
            }
            .buttonStyle(PressedStyle()).accessibilityLabel(shows == .going ? "Sending" : shows == .failed ? "Not sent. Try again." : empty ? "Back to talking" : sendLabel)
            // found as "Send" whoever it goes to; what VoiceOver says names them
            .accessibilityIdentifier(shows == .going || shows == .failed || empty ? "" : "Send").tip(shows == .going ? "Sending" : shows == .failed ? "Not sent. Try again." : empty ? "Back to talking" : sendLabel)
            #if os(macOS)
            // on a Mac, Command-Return sends what he typed
            .keyboardShortcut(.return, modifiers: .command)
            #endif
            // its computer has it: a tick for a moment, then the microphone; turned away: try again
            .onChange(of: model.view.latest) { _, now in
                guard boxSend == .going, let now, !now.sending else { return }
                boxSend = .there
            }
            // one waiting its turn (or held on his computer) has got there as far as he is concerned: the core
            // leaves it out of `latest`, so without this the button spun until the agent took it
            // (by the message too, so a second sent to the same busy agent ends its own wait)
            .onChange(of: model.view.feed.last(where: \.his).map { "\($0.id) \($0.queued || $0.heldThere)" }) { _, _ in
                guard boxSend == .going, let mine = model.view.feed.last(where: \.his), mine.queued || mine.heldThere else { return }
                boxSend = .there
            }
            // the tick goes after a moment, tied to this view's own state: a timer from a closure could miss it,
            // and the tick stayed
            .task(id: boxSend) {
                guard boxSend == .there else { return }
                try? await Task.sleep(for: .milliseconds(800))
                if !Task.isCancelled, boxSend == .there { boxSend = nil }
            }
            // anything typed takes the tick's place at once
            .onChange(of: draft) { _, now in if !now.isBlank, boxSend == .there { boxSend = nil } }
            .onChange(of: model.view.sending.map(\.id)) { was, now in
                if boxSend == .going, now.count > was.count { boxSend = .failed }
            }
        }
        .padding(.horizontal, 8)
        #if !os(iOS)
        .onAppear {
            guard wantTypingFocus else { return }
            wantTypingFocus = false
            DispatchQueue.main.async {
                guard typingOpen else { return }
                typing = true
            }
        }
        #endif
    }

    /// What lies between the panel and the round buttons under it, taken back so it rests on them: the bar's
    /// spacing, and the room above the buttons' circles in their row (112 tall, the circles 88).
    private static let panelOverRow: CGFloat = 10 + (112 - 88) / 2

    /// How often the words the voice is saying are lit again, in seconds.
    private static let captionEvery = 0.06
    /// How much of a long message stays in view behind the word being said, and how much is shown in all, in
    /// characters.
    private static let captionBehind = 70
    private static let captionShown = 140

    /// Above the buttons while he is not typing: what the voice is saying, what he is saying, or where his words go.
    @ViewBuilder private var talkingStatus: some View {
        if let caption = model.caption, model.hearing.isEmpty, !model.micOpen {
            // what the voice is saying, the words lighting up as it says them
            TimelineView(.periodic(from: .now, by: Self.captionEvery)) { _ in
                let said = min(model.captionReached(), caption.text.count)
                // a long message is followed along: the words just said, and the ones coming
                let from = max(0, said - Self.captionBehind)
                let shown = String(caption.text.dropFirst(from).prefix(Self.captionShown))
                (Text(shown.prefix(said - from)).foregroundColor(Palette.ink) + Text(shown.dropFirst(said - from)).foregroundColor(Palette.quiet))
                    .font(.system(size: 15, weight: .medium)).lineLimit(2).multilineTextAlignment(.center)
                    .frame(minHeight: 18).padding(.horizontal, 14).padding(.vertical, 4)
                    .frosted(RoundedRectangle(cornerRadius: 16), strength: 0.8).padding(.horizontal, 8).frame(maxWidth: .infinity)
            }
            .accessibilityHidden(true)
        } else if model.hearing.isEmpty, model.micOpen, !model.micOpens, let readying = model.micReadying {
            // talking before the listening model is ready, with nothing to hear him meanwhile: what he says is
            // kept, and heard once it is. With a backup, the backup hears him
            Text(readying.talking).font(.system(size: 14, weight: .medium)).foregroundStyle(Palette.soft)
                .lineLimit(2).multilineTextAlignment(.center)
                .padding(.horizontal, 14).padding(.vertical, 5)
                .frosted(RoundedRectangle(cornerRadius: 16), strength: 0.8).padding(.horizontal, 8).frame(maxWidth: .infinity)
        } else if model.hearing.isEmpty {
            // talking to nobody in particular, before his first words: how to reach one agent, or start one
            if micOpenForHint, let hint = model.view.composer.hint, Hints.micHintDue { micHint(hint) }
            HStack(spacing: 6) {
                // whoever it will go to, with its badge, when that is settled
                if model.view.composer.showsTo, let agent = aimedAgent, let badge = model.badge(of: agent) {
                    Badge(text: badge.0, colour: badge.1, size: 16, agent: agent)
                }
                Text(statusLine ?? " ").font(.system(size: 14, weight: .medium)).foregroundStyle(statusLine == nil ? Palette.quiet : Palette.soft)
            }
                .frame(height: 18).padding(.horizontal, 12).padding(.vertical, 4)
                .frosted(Capsule(), shown: statusLine != nil).accessibilityHidden(statusLine == nil)
                // a tap lets go of the message he picked: what he says next is placed afresh
                .onTapGesture { if !model.micOpen { model.pick(nil) } }
        } else {
            // his own words, as he says them: the end of a long sentence stays in view
            if let aim = model.view.composer.to {
                HStack(spacing: 5) {
                    Text("to")
                    if let agent = aimedAgent, let badge = model.badge(of: agent) { Badge(text: badge.0, colour: badge.1, size: 16, agent: agent) }
                    Text(aim)
                }
                .font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.soft)
                .padding(.horizontal, 10).padding(.vertical, 3).frosted(Capsule())
            }
            let closing = model.view.mic == .closing
            Text("\u{201C}\(model.hearing)\u{201D}").font(.system(size: 17, weight: .medium)).foregroundStyle(Palette.ink)
                .lineLimit(2).truncationMode(.head).multilineTextAlignment(.center)
                .frame(minHeight: 18).padding(.horizontal, 14).padding(.vertical, 4)
                .frosted(RoundedRectangle(cornerRadius: 16), strength: 0.8).padding(.horizontal, 8).frame(maxWidth: .infinity)
                .animation(.easeOut(duration: 0.12), value: model.hearing)
                // while finalizing after tapping send, or while audio is still catching up to the listening service:
                // show status quietly underneath so the transcript never looks frozen
                .overlay(alignment: .bottom) {
                    if closing {
                        HStack(spacing: 5) {
                            ProgressView().controlSize(.mini).tint(Palette.signal)
                            Text("Sending\u{2026}").font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.signal)
                        }
                        .fixedSize().offset(y: 20).transition(.opacity).allowsHitTesting(false)
                    } else if model.behind != nil {
                        Text("Catching up\u{2026}").font(.system(size: 12, weight: .medium)).foregroundStyle(Palette.quiet)
                            .fixedSize().offset(y: 20).transition(.opacity).allowsHitTesting(false)
                    }
                }
                .animation(.easeOut(duration: 0.2), value: closing || model.behind != nil)
                // a tap on his words closes the microphone and puts them in the box, to finish by hand
                .onTapGesture { toKeyboard() }
                .accessibilityLabel("What you said. \(Words.tap) to edit.").accessibilityAddTraits(.isButton)
        }
    }

    /// The microphone is open, as far as the hint is concerned. `-airband.devMicHint YES` draws it as if it were,
    /// for a UI test, which cannot talk.
    private var micOpenForHint: Bool {
        #if DEBUG
        if Dev.flag("devMicHint") { return true }
        #endif
        return model.micOpen
    }

    /// Where his words will show, quieter than they will be: name an agent, with one of his as the example; or,
    /// with none to name, say what to work on.
    private func micHint(_ hint: DeskMicHint) -> some View {
        let example = hint.example.map(Hints.example) ?? Hints.startExample
        return VStack(spacing: 3) {
            Text(hint.example == nil ? Hints.startOne : Hints.nameAnAgent)
            if let example { Text(example) }
        }
        .font(.system(size: 15).italic()).foregroundStyle(Palette.ink.opacity(0.45))
        .multilineTextAlignment(.center).padding(.horizontal, 24).frame(maxWidth: .infinity)
        .transition(.opacity)
        .accessibilityElement(children: .combine).accessibilityIdentifier("mic-hint")
        // his first words take its place: he has used it once more
        .onDisappear { if !model.hearing.isEmpty { Hints.spokeWithMicHint() } }
    }

    /// From the speaker button, once: what it does. A tap on it, or on the button, puts it away.
    private var speakerPop: some View {
        Button { withAnimation(.easeOut(duration: 0.2)) { speakerHint = false } } label: {
            Text(Hints.speaker).font(.system(size: 14, weight: .medium)).foregroundStyle(Palette.ink)
                .multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 14).padding(.vertical, 10)
                .frosted(RoundedRectangle(cornerRadius: 14), strength: 0.95)
        }
        .buttonStyle(.plain).frame(maxWidth: 320)
        .accessibilityIdentifier("speaker-hint")
    }

    /// The buttons: attach or quick messages, reading aloud, talking, typing.
    private var buttonRow: some View {
        HStack {
            // +: attach a photo or a video, or send one of the things he says all the time
            // while he is talking, and until his words are on their way, it is the way out: a cross that closes
            // the microphone and sends nothing
            Button {
                if model.talkCancellable { model.cancelTalk() } else { withAnimation(.snappy(duration: 0.2)) { showQuick.toggle() } }
            } label: { PlusButtonLabel(open: showQuick || model.talkCancellable) }
                .buttonStyle(.plain).accessibilityLabel(model.talkCancellable ? "Cancel" : "Attach").tip(model.talkCancellable ? "Cancel" : "Attach").accessibilityAddTraits(showQuick ? .isSelected : [])
                // something copied and not yet pasted: a small paste button over its corner
                .overlay(alignment: .topTrailing) {
                    if model.view.composer.paste, !model.listening, !model.talkCancellable {
                        PasteOffer().offset(x: 27, y: -27).transition(.scale(scale: 0.5).combined(with: .opacity))
                    }
                }
                .animation(.snappy(duration: 0.2), value: model.view.composer.paste)
            Spacer(minLength: 0)
            // Join the channel: what arrives is read aloud, hands free. As large as the microphone beside
            // it, since talking and listening are the two things this is for. Green while it is on. While he
            // talks its place is the way to add a photo or a video to what he is saying
            if model.listening {
                AttachButton().frame(width: 96, height: 112)
            } else {
                Button {
                    let on = !model.calling
                    Task {
                        await model.setCalling(on)
                        guard model.calling == on else { return }
                        joinedNote += 1
                        withAnimation(.easeOut(duration: 0.2)) { joined = on }
                    }
                } label: {
                    ZStack {
                        if model.calling { Circle().fill(Palette.signal).frame(width: 88, height: 88) } else { Circle().fill(.clear).frame(width: 88, height: 88).frosted(Circle()) }
                        Image(systemName: model.calling ? "speaker.wave.2.fill" : "speaker.slash.fill").font(.system(size: 30, weight: .semibold))
                            .foregroundStyle(model.calling ? Palette.ground : Palette.ink)
                    }
                    .frame(width: 96, height: 112)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(model.calling ? "Stop reading aloud" : labelWords(label: .readAloud)).tip(model.calling ? "Stop reading aloud" : labelWords(label: .readAloud))
                .accessibilityAddTraits(model.calling ? .isSelected : [])
            }
            Spacer(minLength: 0)
            Button {
                withAnimation(.snappy(duration: 0.3)) { showQuick = false }
                // what he typed waits in the box: what he said goes after it, and all of it is sent once his
                // words are made out
                if model.listening && !draft.isBlank { sendWhenInBox = true; model.recordToKeyboard() } else { Task { await model.talk() } }
            } label: {
                ZStack {
                    if let readying = model.micReadying {
                        // the listening model he chose is getting ready: how far, around the microphone
                        MicRing(readying: readying).frame(width: 102, height: 102)
                    } else {
                        Circle().fill(Palette.signal.opacity(model.listening ? 0.25 : 0)).frame(width: 104, height: 104)
                    }
                    // not ready yet: the microphone does not open, and looks it
                    let waiting = waitingForEars
                    let closing = model.view.mic == .closing
                    Circle().fill(model.listening ? Palette.signal : (waiting || closing) ? Palette.raised : Palette.ink).frame(width: 88, height: 88)
                    // open, it is the send button; closing, show a spinner while transcription finalizes
                    if closing {
                        ProgressView().controlSize(.regular).tint(Palette.ink)
                    } else {
                        Image(systemName: model.listening ? "arrow.up" : "mic.fill").font(.system(size: 34, weight: .semibold)).foregroundStyle(waiting ? Palette.soft : Palette.ground)
                    }
                }
                .frame(width: 96, height: 112)
            }
            // not ready yet: it shows how far, and opens nothing
            .buttonStyle(.plain).accessibilityIdentifier("mic").accessibilityLabel(model.view.mic == .closing ? "Sending" : model.listening ? (draft.isBlank ? "Send what you said" : "Send it with what you typed") : model.micReadying.map { "\(labelWords(label: .talk)). \($0.line)" } ?? labelWords(label: .talk)).tip(model.view.mic == .closing ? "Sending" : model.listening ? "Send what you said" : model.micReadying.map { "\(labelWords(label: .talk)). \($0.line)" } ?? labelWords(label: .talk))
            // while it is getting ready the core says again each time it has got further: nothing is asked here
            Spacer(minLength: 0)
            // the keyboard; while he talks, what he said so far goes into the box to carry on typing
            Button { toKeyboard() } label: {
                Image(systemName: "keyboard").font(.system(size: 20, weight: .semibold))
                    .frame(width: 56, height: 56).frosted(Circle())
            }
            .buttonStyle(.plain).accessibilityIdentifier("type").accessibilityLabel("Type").tip("Type")
        }
        .padding(.horizontal, 18)
        // said once when he joins, then gone: what the green button now does
        .overlay(alignment: .top) {
            if joined {
                Text("New messages will be read aloud").font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.soft)
                    .padding(.horizontal, 14).frame(height: 28).frosted(Capsule(), strength: 0.9)
                    .offset(y: -30).transition(.opacity)
                    .task(id: joinedNote) {
                        try? await Task.sleep(nanoseconds: 3_000_000_000)
                        withAnimation(.easeOut(duration: 0.4)) { joined = false }
                    }
            }
        }
    }

    /// What the + opens above the buttons: recent pictures, the way to attach, and the commands. A swipe down on it closes it; it follows his finger down until he lets go.
    private var quickGrid: some View {
        VStack(spacing: 8) {
            RecentStrip { withAnimation(.snappy(duration: 0.2)) { showQuick = false } }.equatable()
            AttachTiles { withAnimation(.snappy(duration: 0.2)) { showQuick = false } }
            // the quick messages ("Ship it", "Status?") are left out for now: he asked
            // what is in the box would be lost to a "/": the way in is there while the box is empty or names one
            if draft.isBlank || draft.hasPrefix("/") {
                CommandsTile(title: model.view.composer.commandsTitle) { openCommands() }
            }
        }
        .padding(10)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 26))
        .padding(.horizontal, 8)
        .offset(y: panelPull)
        // pulled down, it fades as it goes, rather than sliding over the buttons
        .opacity(1 - min(0.85, panelPull / 160))
        .scaleEffect(1 - min(0.06, panelPull / 2000), anchor: .bottom)
        .simultaneousGesture(DragGesture(minimumDistance: 12).onChanged { g in
            panelPull = max(0, g.translation.height)
        }.onEnded { g in
            let away = g.translation.height > 60 || g.predictedEndTranslation.height > 140
            withAnimation(.snappy(duration: 0.22)) {
                if away { showQuick = false }
                panelPull = 0
            }
        })
        .transition(.scale(scale: 0.92, anchor: .bottomLeading).combined(with: .opacity))
    }
}

/// The things he says all the time, as the computers serve them, two to a row: one tap sends one. The last
/// spans the row when it would stand alone.
struct QuickMessages: View {
    let quick: [QuickMessage]
    let send: (QuickMessage) -> Void

    var body: some View {
        Grid(horizontalSpacing: 6, verticalSpacing: 6) {
            ForEach(Array(stride(from: 0, to: quick.count, by: 2)), id: \.self) { i in
                GridRow {
                    tile(quick[i]).gridCellColumns(i + 1 < quick.count ? 1 : 2)
                    if i + 1 < quick.count { tile(quick[i + 1]) }
                }
            }
        }
    }

    private func tile(_ q: QuickMessage) -> some View {
        Button { send(q) } label: {
            Text(q.label).font(.system(size: 15, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.8)
                .foregroundStyle(Palette.ink).padding(.horizontal, 10)
                .frame(maxWidth: .infinity, minHeight: 46)
                .background(Palette.raised, in: RoundedRectangle(cornerRadius: 15))
        }
        .buttonStyle(.plain)
    }
}

/// Around the microphone while the listening model he chose is getting ready, from the core's facts only: what
/// is done, filled; the step under way that has nothing to measure it by (a wait, or Core ML compiling one
/// encoder), shown over its span as under way, never as filling. Gone once it is ready.
struct MicRing: View {
    let readying: Readying
    /// How thick the ring is: thinner around the small microphone beside the box he types in.
    var width: CGFloat = 5
    @State private var pulse = false

    var body: some View {
        ZStack {
            Circle().stroke(Palette.raised, lineWidth: width)
            if readying.stepEnds > readying.done {
                Circle().trim(from: readying.done, to: readying.stepEnds)
                    .stroke(Palette.signal.opacity(pulse ? 0.5 : 0.15), style: StrokeStyle(lineWidth: width))
                    .animation(.easeInOut(duration: 1).repeatForever(autoreverses: true), value: pulse)
            }
            Circle().trim(from: 0, to: readying.done).stroke(Palette.signal, style: StrokeStyle(lineWidth: width, lineCap: .round))
        }
        .rotationEffect(.degrees(-90))
        .onAppear { pulse = true }
        .accessibilityHidden(true)
    }
}
