import SwiftUI

// Answering: who unplaced words are for, the answers under a question, and everything behind one question.

/// Keeps a button's exact size while swapping its label for a small spinner as its answer sends.
struct SendingSlot<Content: View>: View {
    let sending: Bool
    let tint: Color
    var darkOnLight: Bool = false
    @ViewBuilder let content: () -> Content

    var body: some View {
        ZStack {
            content().opacity(sending ? 0 : 1)
            if sending {
                ProgressView()
                    .controlSize(.small)
                    .tint(tint)
                    #if os(macOS)
                    .environment(\.colorScheme, darkOnLight ? .light : .dark)
                    #endif
            }
        }
    }
}

/// His words could not be placed, or read as for several agents he did not call on together: who are they for?
/// One tap sends them, to one agent or to all it offers; the cross lets them go.
struct AskCard: View {
    @EnvironmentObject var model: RadioModel
    let ask: DeskAsk

    private var pending: AnswerActions.AskAction? { model.answerActions.asking }
    private var busy: Bool { pending != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top) {
                VStack(alignment: .leading, spacing: 3) {
                    Text("Who is this for?").font(.system(size: 16, weight: .semibold))
                    Text("\u{201C}\(ask.text)\u{201D}").font(.system(size: 14)).foregroundStyle(Palette.quiet).lineLimit(2)
                }
                Spacer(minLength: 8)
                let dropping = pending == .drop
                Button { model.choose(nil) } label: {
                    SendingSlot(sending: dropping, tint: Palette.soft) {
                        RoundIcon("xmark", side: 32, glyph: 12, weight: .bold)
                    }
                    .frame(width: 32, height: 32)
                    .background(dropping ? Palette.raised : .clear, in: Circle())
                    .opacity(busy && !dropping ? 0.5 : 1)
                }
                .buttonStyle(.plain).disabled(busy).accessibilityLabel(dropping ? "Dismissing" : "Send it to nobody")
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    // read as for several he did not call on together: all of them is one tap, as is any one
                    if ask.all > 1 {
                        let sendingAll = pending == .all
                        Button { model.chooseAll() } label: {
                            SendingSlot(sending: sendingAll, tint: Palette.ink) {
                                Text("Send to all \(ask.all)").font(.system(size: 15, weight: .semibold)).lineLimit(1)
                            }
                            .padding(.horizontal, 12).frame(minHeight: 44).background(Palette.raised, in: Capsule())
                            .opacity(busy && !sendingAll ? 0.5 : 1)
                        }
                        .buttonStyle(.plain).disabled(busy)
                        .accessibilityLabel(sendingAll ? "Sending to all \(ask.all)" : "Send to all \(ask.all)")
                    }
                    ForEach(ask.choices, id: \.id) { choice in
                        choiceChip(choice)
                    }
                }
            }
            if !ask.recent.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Recent").font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.quiet)
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(ask.recent, id: \.id) { choice in
                                choiceChip(choice)
                            }
                        }
                    }
                }
            }
        }
        .padding(14)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 22))
        .overlay(RoundedRectangle(cornerRadius: 22).strokeBorder(Palette.ask.opacity(0.5), lineWidth: 1))
        .padding(.horizontal, 8)
        .transition(.move(edge: .bottom).combined(with: .opacity))
    }

    private func choiceChip(_ choice: DeskChoice) -> some View {
        let sending = pending == .agent(choice.id)
        return Button { model.choose(choice) } label: {
            SendingSlot(sending: sending, tint: Palette.ink) {
                HStack(spacing: 7) {
                    // its own picture, when it is an agent defined in memory with one: as everywhere else it is drawn
                    Badge(text: choice.badge, colour: choice.colour, size: 20, agent: choice.id)
                    Text(choice.callsign).font(.system(size: 15, weight: .semibold)).lineLimit(1)
                }
            }
            .padding(.horizontal, 12).frame(minHeight: 44).background(Palette.raised, in: Capsule())
            .opacity(busy && !sending ? 0.5 : 1)
        }
        .buttonStyle(.plain).disabled(busy)
        .accessibilityLabel(sending ? "Sending to \(choice.callsign)" : choice.callsign)
    }
}
extension AnswerButton {
    /// Drawn green: Allow on a request for leave (as `Answers.leave` draws it), or the answer the agent itself
    /// recommended (as `Answers.choice` does). The grid's small answers colour themselves by it.
    var green: Bool { tapped == .allow || recommended }
}
/// The answer row under a question, as the core gives it: the agent's choices, then a small one that hands the
/// decision back to the agent.
struct Answers: View {
    @EnvironmentObject var model: RadioModel
    let m: ChatMessage
    var after: () -> Void = {}
    /// Optional overrides when the host (such as `ContextView`) keeps its own reply bar open instead of dismissing
    /// to the feed's bottom bar.
    var onTalk: (() -> Void)? = nil
    var onType: (() -> Void)? = nil

    /// The whole row: a request for leave has two of its own, Allow and Deny; any other question has the answers
    /// it offered, then the one that hands it back.
    private var row: [AnswerButton] { messageAnswerButtons(permission: m.permission, options: m.options, recommended: m.recommended, always: m.always) }
    /// The answers, drawn large.
    private var buttons: [AnswerButton] { row.filter { $0.tapped != .yourCall } }
    /// The one that hands it back, drawn small at the end.
    private var handBack: AnswerButton? { row.first { $0.tapped == .yourCall } }
    /// Three answers, or a long one, do not fit side by side: each then gets a row of its own.
    private var stacked: Bool { buttons.count > 2 || buttons.contains { $0.words.count > 16 } }
    /// The button currently being sent for this question, if any.
    private var pending: AnswerActions.Action? { model.answerActions.action(m.id) }
    private var busy: Bool { pending != nil }

    private func choice(_ i: Int) -> some View {
        let button = buttons[i]
        let text = button.words
        let marked = button.recommended
        let sending = pending == .tapped(button.tapped)
        return Button { if model.tap(m, button.tapped) { after() } } label: {
            // a long answer wraps to two lines inside the button, then shrinks; it never touches the edges
            SendingSlot(sending: sending, tint: marked ? Palette.ground : Palette.ink, darkOnLight: marked) {
                Text(text).font(.system(size: 15, weight: .semibold)).lineLimit(2).minimumScaleFactor(0.8)
                    .multilineTextAlignment(.center).lineSpacing(-1)
            }
            .padding(.horizontal, 12).padding(.vertical, 6)
            .frame(maxWidth: .infinity, minHeight: 46)
            // green only for the answer the agent itself recommended; with no recommendation, none is marked
            .background(marked ? Palette.signal : Palette.raised, in: RoundedRectangle(cornerRadius: 16))
            .foregroundStyle(marked ? Palette.ground : Palette.ink)
            .opacity(busy && !sending ? 0.5 : 1)
        }
        .buttonStyle(.plain).disabled(busy)
        .accessibilityLabel(sending ? "Sending \(text)" : marked ? "\(text), recommended" : text)
    }

    /// The answers he has marked so far, of a question that takes several, by their places.
    @State private var marked: Set<UInt32> = []

    /// One answer of a question that takes several: a tap marks it or takes the mark off. Nothing goes yet. The
    /// answers are the question's options in order, so the nth is the option at place n.
    private func toggle(_ i: Int) -> some View {
        let button = buttons[i]
        let index = UInt32(i)
        let on = marked.contains(index)
        return Button {
            if on { marked.remove(index) } else { marked.insert(index) }
            Haptics.tap()
        } label: {
            HStack(spacing: 10) {
                Image(systemName: on ? "checkmark.circle.fill" : "circle").font(.system(size: 18, weight: .semibold))
                    .foregroundStyle(on ? Palette.signal : Palette.quiet)
                Text(button.words).font(.system(size: 15, weight: .semibold)).lineLimit(2).minimumScaleFactor(0.8)
                    .multilineTextAlignment(.leading).foregroundStyle(Palette.ink)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 14).padding(.vertical, 6)
            .frame(maxWidth: .infinity, minHeight: 46)
            .background(Palette.raised, in: RoundedRectangle(cornerRadius: 16))
            .opacity(busy ? 0.5 : 1)
        }
        .buttonStyle(.plain).disabled(busy)
        .accessibilityLabel(button.recommended ? "\(button.words), recommended" : button.words)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    /// A question that takes several answers: each toggles a mark, and Send sends all he marked at once. His own
    /// words, and handing it back, still answer it.
    private var several: some View {
        let sending = pending == .several
        let active = !marked.isEmpty || sending
        return VStack(spacing: 10) {
            ForEach(buttons.indices, id: \.self) { i in toggle(i) }
            HStack(spacing: 10) {
                Button {
                    if model.pickSeveral(m, marked.sorted()) {
                        after()
                    }
                } label: {
                    SendingSlot(sending: sending, tint: Palette.ground, darkOnLight: true) {
                        Text("Send").font(.system(size: 16, weight: .bold))
                    }
                    .frame(maxWidth: .infinity, minHeight: 46)
                    .background(active ? Palette.signal : Palette.raised, in: RoundedRectangle(cornerRadius: 16))
                    .foregroundStyle(active ? Palette.ground : Palette.quiet)
                    .opacity(busy && !sending ? 0.5 : 1)
                }
                .buttonStyle(.plain).disabled(marked.isEmpty || busy)
                .accessibilityLabel(sending ? "Sending" : "Send")
                if let back = handBack { respond(wide: false); yourCall(back) }
            }
        }
    }

    private func yourCall(_ button: AnswerButton, tapped: (() -> Void)? = nil) -> some View {
        let sending = pending == .tapped(button.tapped) || pending == .takeOver(button.tapped)
        return Button { if let tapped { tapped() } else if model.tap(m, button.tapped) { after() } } label: {
            SendingSlot(sending: sending, tint: Palette.ink) {
                Text(button.stacked ?? button.words).font(.system(size: 13, weight: .heavy, design: .rounded)).tracking(1).lineSpacing(-2)
                    .multilineTextAlignment(.center).foregroundStyle(Palette.ink)
            }
            .frame(width: 46, height: 46)
            .background(Palette.raised, in: RoundedRectangle(cornerRadius: 16))
            .opacity(busy && !sending ? 0.5 : 1)
        }
        .buttonStyle(.plain).disabled(busy).accessibilityLabel(sending ? "Sending \(button.heard)" : button.heard).tip(button.heard)
    }

    /// Answer in his own words. It picks this question and opens the ordinary microphone at the bottom, which is
    /// where he sends from; nothing here changes while he talks. With no choices to tap it is the main button and
    /// says so; beside choices it is a small one. The keyboard beside it opens the text box for the same question.
    private func respond(wide: Bool) -> some View {
        HStack(spacing: 10) {
            Button {
                if let onTalk {
                    onTalk()
                } else {
                    model.pick(m.id)
                    after()
                    Task { await model.talk() }
                }
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "mic.fill").font(.system(size: 15, weight: .semibold))
                    if wide { Text("Respond").font(.system(size: 15, weight: .semibold)) }
                }
                .foregroundStyle(wide ? Palette.ground : Palette.ink)
                .frame(maxWidth: wide ? .infinity : nil, minHeight: 46).frame(width: wide ? nil : 46)
                .background(wide ? Palette.ink : Palette.raised, in: RoundedRectangle(cornerRadius: 16))
            }
            .buttonStyle(.plain).disabled(busy).opacity(busy ? 0.5 : 1).accessibilityLabel("Answer by voice").tip("Answer by voice")
            Button {
                if let onType {
                    onType()
                } else {
                    model.pick(m.id)
                    after()
                    model.typeNow = true
                }
            } label: {
                Image(systemName: "keyboard").font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ink)
                    .frame(width: 46, height: 46).background(Palette.raised, in: RoundedRectangle(cornerRadius: 16))
            }
            .buttonStyle(.plain).disabled(busy).opacity(busy ? 0.5 : 1).accessibilityLabel("Type an answer").tip("Type an answer")
        }
    }

    /// The agent that asked, when the core says an answer from here would not count (`answerApart`).
    private var apart: DeskMember? {
        guard m.answerApart else { return nil }
        return m.agent.flatMap { model.member($0)?.agent }
    }
    /// The answer he tapped while an answer from here would not count: given once its agent is taken over.
    @State private var takingWith: AnswerButton?

    /// In place of the answers: why one from here will not do, and the answers to tap, each of which takes the
    /// agent over first and then gives it. While it is being taken over, that is what it says. Under them, as under
    /// every question, his own words: they go to the agent as any message does, and reach it as one did before
    /// he was asked.
    private func takeOver(_ agent: DeskMember) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(agent.takingOverLine ?? "Answer this on your computer, or take it over and answer here.")
                .font(.system(size: 14)).foregroundStyle(Palette.soft).fixedSize(horizontal: false, vertical: true)
            if !agent.beingTakenOver {
                ForEach(buttons.indices, id: \.self) { i in
                    let button = buttons[i]
                    let sending = pending == .takeOver(button.tapped)
                    Button { takingWith = button } label: {
                        SendingSlot(sending: sending, tint: Palette.ink) {
                            Text(button.words).font(.system(size: 15, weight: .semibold)).lineLimit(2).minimumScaleFactor(0.8)
                                .multilineTextAlignment(.center)
                        }
                        .padding(.horizontal, 12).padding(.vertical, 6)
                        .frame(maxWidth: .infinity, minHeight: 46)
                        .background(Palette.raised, in: RoundedRectangle(cornerRadius: 16)).foregroundStyle(Palette.ink)
                        .opacity(busy && !sending ? 0.5 : 1)
                    }
                    .buttonStyle(.plain).disabled(busy)
                }
            }
            // his own words, wide, with the keyboard and the hand-back as small squares beside them, as under any
            // other question
            HStack(spacing: 10) {
                respond(wide: true)
                if !agent.beingTakenOver, let back = handBack { yourCall(back) { takingWith = back } }
            }
        }
        .alert("Take over \(agent.callsign)?", isPresented: $takingWith.isSet()) {
            Button("Take over and answer") {
                if let button = takingWith, model.takeOverAndAnswer(m, button.tapped) { after() }
                takingWith = nil
            }
            Button("Cancel", role: .cancel) { takingWith = nil }
        } message: {
            Text("Its terminal session ends and airband carries on the same conversation, then gives it your answer.")
        }
    }

    /// A request for leave: Allow large and green, Deny small at the side. Deny is the rare answer, and a wide one
    /// was tapped by mistake; it keeps a full-size place to tap.
    private func leave(allow: AnswerButton, deny: AnswerButton, always: AnswerButton?) -> some View {
        let allowing = pending == .tapped(allow.tapped)
        let denying = pending == .tapped(deny.tapped)
        return VStack(spacing: 8) {
        HStack(spacing: 10) {
            Button { if model.tap(m, allow.tapped) { after() } } label: {
                SendingSlot(sending: allowing, tint: Palette.ground, darkOnLight: true) {
                    Text(allow.words).font(.system(size: 16, weight: .bold))
                }
                .frame(maxWidth: .infinity, minHeight: 50)
                .background(Palette.signal, in: RoundedRectangle(cornerRadius: 16))
                .foregroundStyle(Palette.ground)
                .opacity(busy && !allowing ? 0.5 : 1)
            }
            .buttonStyle(.plain).disabled(busy).accessibilityLabel(allowing ? "Sending \(allow.heard)" : allow.heard)
            Button { if model.tap(m, deny.tapped) { after() } } label: {
                SendingSlot(sending: denying, tint: Palette.soft) {
                    Text(deny.words).font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.soft)
                }
                .padding(.horizontal, 12).frame(minWidth: 50, minHeight: 50)
                .background(Palette.raised, in: RoundedRectangle(cornerRadius: 16))
                .opacity(busy && !denying ? 0.5 : 1)
            }
            .buttonStyle(.plain).disabled(busy).accessibilityLabel(denying ? "Sending \(deny.heard)" : deny.heard)
        }
        // when its tool offers not to ask again: a quiet row under them, saying what it would allow from now on
        if let always {
            let alwaysSending = pending == .tapped(always.tapped)
            Button { if model.tap(m, always.tapped) { after() } } label: {
                SendingSlot(sending: alwaysSending, tint: Palette.ink) {
                    VStack(spacing: 2) {
                        Text(always.words).font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.ink)
                        if let what = m.always?.replacingOccurrences(of: "`", with: ""), !what.isEmpty {
                            Text(what).font(.system(size: 12)).foregroundStyle(Palette.soft).lineLimit(2).multilineTextAlignment(.center)
                        }
                    }
                }
                .padding(.horizontal, 12).padding(.vertical, 6).frame(maxWidth: .infinity, minHeight: 44)
                .background(Palette.raised, in: RoundedRectangle(cornerRadius: 16))
                .opacity(busy && !alwaysSending ? 0.5 : 1)
            }
            .buttonStyle(.plain).disabled(busy).accessibilityLabel(alwaysSending ? "Sending \(always.heard)" : always.heard)
        }
        }
    }

    var body: some View {
        if let agent = apart {
            takeOver(agent)
        } else if m.permission, let allow = row.first(where: { $0.tapped == .allow }), let deny = row.first(where: { $0.tapped == .deny }) {
            leave(allow: allow, deny: deny, always: row.first { $0.tapped == .alwaysAllow })
        } else if m.multiple && !buttons.isEmpty {
            several
        } else if stacked {
            VStack(spacing: 10) {
                ForEach(buttons.indices.dropLast(), id: \.self) { i in choice(i) }
                HStack(spacing: 10) {
                    choice(buttons.count - 1)
                    if let back = handBack { respond(wide: false); yourCall(back) }
                }
            }
        } else {
            HStack(spacing: 10) {
                ForEach(buttons.indices, id: \.self) { i in choice(i) }
                // permission to do something on his computer is a yes or a no: the core never offers it back to the agent
                if let back = handBack { respond(wide: buttons.isEmpty); yourCall(back) }
            }
        }
    }
}
/// A message opened to read whole ([`RadioModel.contextAsked`]).
struct ContextAsk: Identifiable {
    let m: ChatMessage
    var id: String { m.id }
}

/// Everything behind one question: what he and the agent said just before, exactly what the agent wrote, and the
/// same answers, or his own words.
/// Whether he is talking is the app's one state, not this page's: opened while the microphone is open it shows
/// him talking, and closing it leaves the microphone as it is, for the chat's own buttons to carry on with.
struct ContextView: View {
    private enum Reply { case none, talking, typing }

    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    let m: ChatMessage
    @State private var reply: Reply = .none
    @State private var draft = ""
    @State private var sendingVoice = false
    /// He began talking on this page, so what he says answers this message. Begun elsewhere, it goes where it
    /// was going.
    @State private var begunHere = false
    @FocusState private var focused: Bool

    /// Away with the page. Asked of the model too, which is what shows it.
    private func close() {
        model.contextAsked = nil
        dismiss()
    }

    /// The last few things between him and this agent before the question, as the core says while this is open.
    private var before: [ChatMessage] { model.view.context ?? [] }

    var body: some View {
        page
            #if os(iOS)
            // away with the thumb: a swipe in from either edge
            .swipeInToClose { close() }
            #else
            // on a Mac, Escape
            .closesOnEscape {
                if reply == .none { close() } else { cancelReply() }
            }
            #endif
    }

    private var page: some View {
        VStack(spacing: 0) {
            HStack {
                LineHead(m: m, size: 20, weight: .bold, colour: Palette.ink, badge: 28)
                    .accessibilityElement(children: .ignore).accessibilityLabel(LineHead.spoken(m, model))
                Spacer()
                Button { close() } label: {
                    RoundIcon("xmark", side: 34, glyph: 14, weight: .bold)
                }
                .buttonStyle(.plain).accessibilityLabel("Close").tip("Close")
            }
            .padding(.horizontal, 20).padding(.top, 20).padding(.bottom, 14)
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 16) {
                        ForEach(before, id: \.id) { b in
                            VStack(alignment: .leading, spacing: 4) {
                                Text(b.from).font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.quiet)
                                // the same size as the question under them, which follows his phone's text size
                                Prose(text: b.text, size: 17, colour: Palette.soft)
                            }
                        }
                        if !m.pictures.isEmpty { PictureStrip(m: m, height: 200) }
                        if !m.files.isEmpty { AgentFiles(m: m) }
                        if !m.links.isEmpty { LinkRow(m: m) }
                        Prose(text: model.whole(m), size: 17, colour: Palette.ink).textSelection(.enabled)
                            .padding(16).background(Palette.card, in: RoundedRectangle(cornerRadius: 22)).id("question")
                    }
                    .padding(.horizontal, 16).padding(.bottom, 12)
                }
                // at the question, and again as what came before it arrives above it
                .onAppear { proxy.scrollTo("question", anchor: .top) }
                .onChange(of: before.map(\.id)) { _, _ in proxy.scrollTo("question", anchor: .top) }
            }
            VStack(spacing: 10) {
                switch reply {
                case .none:
                    // tapping a choice answers and closes; talking or typing stays right here so the card remains
                    // readable and scrollable until the reply is actually sent
                    Answers(m: m, after: { close() }, onTalk: beginTalking, onType: beginTyping)
                case .talking:
                    talkingBar
                case .typing:
                    typingBar
                }
            }
            .padding(.horizontal, 16).padding(.top, 10).padding(.bottom, 12)
            .background(alignment: .bottom) {
                if reply == .talking, model.listening {
                    RecordingWash().ignoresSafeArea(edges: .bottom).allowsHitTesting(false).transition(.opacity)
                }
            }
        }
        .darkPage()
        .onAppear {
            model.loadFull(m); model.openContext(m.id)
            // already talking as he opened it: this page shows it too
            if model.listening { reply = .talking }
        }
        .onDisappear {
            // the microphone stays as it is: what he is saying is not lost by closing a page
            if reply == .typing { cancelReply() }
            model.openContext(nil)
        }
        .onChange(of: model.listening) { was, now in
            if was, !now, reply == .talking, !sendingVoice { resetReply() }
            // opened from anywhere (the car, a shortcut): shown here
            if !was, now, reply != .talking { withAnimation(.snappy(duration: 0.2)) { reply = .talking } }
        }
        .onChange(of: model.view.composer.intoBox) { _, words in
            guard reply == .typing, let words else { return }
            let gap = draft.isEmpty || draft.last?.isWhitespace == true ? "" : " "
            draft += gap + words.text
            model.inBox(words)
            focused = true
        }
        // the page swiped away with words in its box: they are not lost
        .onDisappear { giveBack() }
    }

    private var talkingBar: some View {
        VStack(spacing: 10) {
            if model.hearing.isEmpty {
                let waiting = model.view.composer.intoBoxWaiting
                let label = waiting ? "transcribing\u{2026}" : model.listening ? "listening \u{b7} \(Words.tap.lowercased()) \u{2191} to send" : "starting microphone\u{2026}"
                Text(label).font(.system(size: 14, weight: .medium)).foregroundStyle(Palette.soft)
                    .padding(.horizontal, 12).padding(.vertical, 4).frosted(Capsule())
            } else {
                Text("\u{201C}\(model.hearing)\u{201D}").font(.system(size: 16, weight: .medium)).foregroundStyle(Palette.ink)
                    .lineLimit(2).truncationMode(.head).multilineTextAlignment(.center)
                    .padding(.horizontal, 14).padding(.vertical, 6).frame(maxWidth: .infinity)
                    .frosted(RoundedRectangle(cornerRadius: 16), strength: 0.8)
                    .onTapGesture { switchToTyping() }
                    .accessibilityLabel("What you said. \(Words.tap) to edit.").accessibilityAddTraits(.isButton)
            }
            HStack {
                Button(action: cancelReply) {
                    RoundIcon("xmark", side: 54, glyph: 18, weight: .bold)
                }
                .buttonStyle(.plain).accessibilityLabel("Cancel").tip("Cancel")
                Spacer(minLength: 0)
                Button(action: finishTalking) {
                    ZStack {
                        Circle().fill(Palette.signal.opacity(model.listening ? 0.25 : 0)).frame(width: 82, height: 82)
                        Circle().fill(model.listening ? Palette.signal : Palette.raised).frame(width: 68, height: 68)
                        Image(systemName: model.listening ? "arrow.up" : "mic.fill")
                            .font(.system(size: 26, weight: .bold))
                            .foregroundStyle(model.listening ? Palette.ground : Palette.soft)
                    }
                }
                .buttonStyle(.plain).disabled(!model.listening)
                .accessibilityIdentifier("context-send-voice")
                .accessibilityLabel("Send what you said").tip("Send what you said")
                Spacer(minLength: 0)
                Button(action: switchToTyping) {
                    Image(systemName: "keyboard").font(.system(size: 19, weight: .semibold)).foregroundStyle(Palette.ink)
                        .frame(width: 54, height: 54).frosted(Circle())
                }
                .buttonStyle(.plain).accessibilityLabel("Type instead").tip("Type instead")
            }
            .padding(.horizontal, 12)
        }
        .task {
            // Closing the sheet or switching to text cancels a pending permission request's start.
            guard reply == .talking, !model.listening else { return }
            // by what the core answered, not by the screen, which hears that the microphone opened a moment later
            let tap = await model.talk(re: m.id)
            if !Task.isCancelled, tap != .opened, !model.listening, reply == .talking { resetReply() }
        }
    }

    private var typingBar: some View {
        let empty = draft.isBlank
        return HStack(spacing: 10) {
            Button(action: cancelReply) {
                RoundIcon("xmark", side: 48, glyph: 16, weight: .bold)
            }
            .buttonStyle(.plain).accessibilityLabel("Cancel reply").tip("Cancel reply")
            let prompt = model.view.composer.intoBoxWaiting && !model.hearing.isEmpty ? model.hearing : "Reply to this question"
            TextField("", text: $draft, prompt: Text(prompt).foregroundColor(Palette.quiet), axis: .vertical)
                .lineLimit(1...4).focused($focused).font(.system(size: 17))
                #if os(macOS)
                .onKeyPress(.return, phases: .down) { press in
                    guard press.modifiers.isDisjoint(with: [.option, .shift]) else { return .ignored }
                    guard !draft.isBlank else { return .handled }
                    sendTyped()
                    return .handled
                }
                #endif
                .padding(.horizontal, 14).padding(.vertical, 12).frame(minHeight: 48)
                .frosted(RoundedRectangle(cornerRadius: 24), strength: 0.8)
            Button {
                if empty { beginTalking() } else { sendTyped() }
            } label: {
                Image(systemName: empty ? "mic.fill" : "arrow.up").font(.system(size: 20, weight: .bold))
                    .frame(width: 48, height: 48)
                    .background(empty ? Palette.raised : Palette.ink, in: Circle())
                    .foregroundStyle(empty ? Palette.ink : Palette.ground)
            }
            .buttonStyle(.plain)
            .disabled(model.view.composer.intoBoxWaiting)
            .accessibilityIdentifier(empty ? "" : "Send")
            .accessibilityLabel(empty ? "Answer by voice" : "Send")
            .tip(empty ? "Answer by voice" : "Send")
            #if os(macOS)
            .keyboardShortcut(.return, modifiers: .command)
            #endif
        }
    }

    private func beginTalking() {
        focused = false
        model.pick(m.id)
        sendingVoice = false
        begunHere = true
        withAnimation(.snappy(duration: 0.2)) { reply = .talking }
    }

    private func finishTalking() {
        guard model.listening, !sendingVoice else { return }
        sendingVoice = true
        Task {
            guard model.listening else {
                sendingVoice = false
                resetReply()
                return
            }
            await model.talk(re: begunHere ? m.id : nil)
            close()
        }
    }

    /// What he had typed in the box under this page comes into the box here, in front of anything typed here
    /// already, and the one under it is emptied: he goes on with the same words, answering this.
    private func takeBox() {
        let typed = UserDefaults.standard.string(forKey: FeedView.keptDraft) ?? ""
        if !typed.isBlank { draft = draft.isBlank ? typed : typed + "\n" + draft }
        model.boxTaken += 1
    }
    /// What he typed here and did not send goes back to the box under this page.
    private func giveBack() {
        guard !draft.isBlank else { return }
        model.backInBox = draft
        draft = ""
    }

    private func beginTyping() {
        takeBox()
        model.pick(m.id)
        withAnimation(.snappy(duration: 0.2)) { reply = .typing }
        DispatchQueue.main.async { focused = true }
    }

    private func switchToTyping() {
        takeBox()
        withAnimation(.snappy(duration: 0.2)) { reply = .typing }
        if model.listening { model.recordToKeyboard() }
        DispatchQueue.main.async { focused = true }
    }

    private func sendTyped() {
        guard !model.view.composer.intoBoxWaiting else { return }
        guard !draft.isBlank else {
            cancelReply()
            return
        }
        Haptics.tap()
        let text = draft
        draft = ""
        focused = false
        reply = .none
        model.pick(m.id)
        model.send(text) { back in
            model.backInBox = back
            model.typeNow = true
        }
        close()
    }

    private func cancelReply() {
        if (reply == .talking || model.view.composer.intoBoxWaiting) && model.talkCancellable {
            model.cancelTalk()
        }
        resetReply()
    }

    private func resetReply() {
        focused = false
        giveBack()
        begunHere = false
        if model.picked == m.id { model.pick(nil) }
        withAnimation(.snappy(duration: 0.2)) { reply = .none }
    }
}
