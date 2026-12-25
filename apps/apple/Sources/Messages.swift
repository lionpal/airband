import SwiftUI

// One message in the chat, each kind drawn its own way: a report, a question, something he said, and
// something of his that has not gone yet.

/// Who said a message, as the small line above it. Tap it to see only that agent.
private struct Speaker: View {
    /// Read for what a tap does and for its spoken name, never watched: the line draws again only as it changes.
    private var model: RadioModel { RadioModel.shared }
    let m: ChatMessage

    var body: some View {
        if m.peer != nil, let reader = m.reader {
            // between agents: each name opens that agent's own chat, as a header does; the arrow, the conversation
            HStack(spacing: 6) {
                end(m.writer)
                Button { model.openThread(m) } label: {
                    Image(systemName: "arrow.right").font(.system(size: 10.4, weight: .semibold)).foregroundStyle(Palette.dim)
                }
                .buttonStyle(.plain).accessibilityLabel("See the whole conversation").tip("See the whole conversation")
                end(reader)
                ForEach(m.marks.indices, id: \.self) { i in
                    Image(systemName: LineMenu.symbol(m.marks[i])).font(.system(size: 11, weight: .semibold)).foregroundStyle(Palette.dim)
                        .accessibilityLabel(markWords(mark: m.marks[i]))
                }
            }
            .lineLimit(1)
        } else {
            speaker
        }
    }

    /// One end of a message between agents: its agent's chat, or the conversation when the agent is not known here.
    private func end(_ who: ChatWho) -> some View {
        Button { if let agent = who.agent, model.member(agent) != nil { model.look(agent: agent) } else { model.openThread(m) } } label: {
            LineHead.Who(who: who, size: 13, weight: .semibold, colour: Palette.quiet, badge: 20)
        }
        .buttonStyle(.plain).accessibilityLabel("\(LineHead.spoken(who, model)). Show only this agent.")
    }

    private var speaker: some View {
        Button { if m.peer != nil { model.openThread(m) } else { model.look(agent: m.agent) } } label: {
            HStack(spacing: 7) {
                LineHead(m: m)
                // what is true of it beside its words, each a small mark: as the agent wrote it, or not read aloud
                ForEach(m.marks.indices, id: \.self) { i in
                    Image(systemName: LineMenu.symbol(m.marks[i])).font(.system(size: 11, weight: .semibold)).foregroundStyle(Palette.dim)
                        .accessibilityLabel(markWords(mark: m.marks[i]))
                }
            }
        }
        .buttonStyle(.plain).accessibilityLabel(m.peer != nil ? "\(LineHead.spoken(m, model)). See the whole conversation." : "\(LineHead.spoken(m, model)). Show only this agent.")
    }
}
/// Something an agent reported: who, one line, and any pictures and links that came with it. Tap it to answer
/// that agent and to see everything it wrote.
struct Report: View, Equatable {
    /// What it does when tapped, never watched: everything it shows comes in below, so a change elsewhere in the
    /// chat does not draw it again (`FeedRows`, `RowLook`).
    private var model: RadioModel { RadioModel.shared }
    let m: ChatMessage
    /// It is the message he is answering.
    let picked: Bool
    /// He opened or folded this one himself: that stands, however it would start, as long as the app runs.
    let chosen: Bool?
    /// He reads everything, not the short forms.
    let showWhole: Bool
    /// All of what it wrote, as far as it has come.
    let full: DeskWhole?
    /// The computers', teams' and pictures' state its head draws from.
    let look: RowLook

    init(m: ChatMessage, picked: Bool, chosen: Bool?, showWhole: Bool, full: DeskWhole?, look: RowLook) {
        (self.m, self.picked, self.chosen, self.showWhole, self.full, self.look) = (m, picked, chosen, showWhole, full, look)
    }
    /// A line drawn from the model as it is now: for the few places outside the chat that show one.
    @MainActor init(m: ChatMessage) {
        let model = RadioModel.shared
        self.init(m: m, picked: model.picked == m.id, chosen: model.chosenWhole[m.id], showWhole: model.showWhole, full: model.view.whole[m.id], look: RowLook(model))
    }

    nonisolated static func == (a: Report, b: Report) -> Bool {
        a.m == b.m && a.picked == b.picked && a.chosen == b.chosen && a.showWhole == b.showWhole && a.full == b.full && a.look == b.look
    }
    private var wholeText: String { if case .here(let text) = full { text } else { m.text } }
    /// Opened, with all of it still to come from its computer: from the tap on, before the core has said it asked.
    private var fetching: Bool {
        guard whole, m.long || m.marks.contains(.unjudged) else { return false }
        switch full { case .here, .failed: return false; default: return true }
    }
    /// Showing everything it wrote, and not the short form: his own choice for it, else how the core says it
    /// starts, else whether he reads everything.
    /// A request for leave that is over is worth a glance, however long its command, even when he reads
    /// everything: its first lines, and the button beside them for the rest.
    private var whole: Bool { chosen ?? (m.permission || answered ? false : m.starts == .open || showWhole) }
    /// Actually expanded on screen: stays collapsed while the full formatted text is still fetching, so an
    /// unshortened line never flashes as a flattened blob before its Markdown arrives.
    private var expanded: Bool { whole && !fetching }
    /// A question or request for leave he has answered (a request that is over comes back without its mark as one):
    /// a glance is enough, whatever he reads whole.
    private var answered: Bool { m.needsYou && !m.open }
    /// An answered one taller than a glance: cut to three lines, with the button beside them for the rest.
    private var answeredLong: Bool { answered && (m.long || m.text.count > Self.answeredLong || m.text.filter { $0 == "\n" }.count > 2) }
    private static let answeredLong = 160
    /// No model could shorten it, so its line is all it wrote, on one line: a long one, or one laid out in
    /// paragraphs, lists or code (`long`), is cut to a few lines all the same, unless he reads everything, and
    /// the button beside it opens all of it as it was laid out.
    private var unjudged: Bool { m.marks.contains(.unjudged) }
    /// Its summary has had ten seconds: what it wrote is shown without it. Kept by the line's id: the list
    /// draws a new line in a row an older one has left, and that row's "waited" was the older line's, so the
    /// new one was shown as written at once.
    @State private var waitedFor: String?
    private var waited: Bool { waitedFor == m.id }
    /// It has just come and its summary is on its way: a mark holds its place (not for a question, a request
    /// for leave, or a line he opened whole).
    private var awaiting: Bool { unjudged && !waited && !whole && !m.needsYou && !m.permission && (SummaryWait.left(m) ?? 0) > 0 }
    private var unshortened: Bool { m.marks.contains(.unjudged) && (m.long || m.text.count > Self.unshortenedLong) }
    private static let unshortenedLong = 280
    /// Cut to its first five lines: only what no model shortened (a request for leave, or a line the summary
    /// could not judge). A summary is shown whole; the button beside it opens what the agent wrote instead.
    private var cut: Bool { (unshortened || answeredLong || (m.long && (m.permission || m.marks.contains(.unjudged)))) && !expanded }

    var body: some View {
        #if DEBUG && os(iOS)
        let _ = DevFrames.body("report")
        #endif
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 8) {
                Speaker(m: m)
            }
            // a tap picks it as the message he is answering, and nothing else: it does not change size under his
            // finger. Seeing all of what it wrote is the small button beside it.
            HStack(alignment: .bottom, spacing: 6) {
                // a message between agents too: what he says next goes to its writer. Its whole conversation is the
                // arrow between their names
                Button { model.pick(picked ? nil : m.id) } label: {
                    if let call = m.shownCall {
                        // a call it asked leave to make, answered: the call itself, never its input as JSON
                        CallCard(m: m, call: call)
                    } else {
                        // A summary can be much shorter than the opening. Replace them in one
                        // layout pass so the old words cannot fade over the next message.
                        // What it wrote is not shown the moment it comes, to be swapped for its summary a second
                        // later: the line jumped taller and shorter again. For ten seconds a mark of words on
                        // their way holds its place; the summary takes it when it comes. After ten seconds
                        // with none, what it wrote is shown, cut to a few lines, and dissolves into the summary.
                        ZStack(alignment: .topLeading) {
                            if awaiting {
                                SummaryComing().transition(.opacity)
                            } else {
                                Prose(text: expanded ? wholeText : m.text, plain: !expanded)
                                    .lineLimit(cut ? (answeredLong ? 3 : 5) : nil)
                                    .transaction { $0.animation = nil }
                                    .clipped()
                                    .id(unjudged)
                                    .transition(.opacity)
                            }
                        }
                        .animation(.easeInOut(duration: 0.35), value: awaiting)
                        .animation(.easeInOut(duration: 0.35), value: unjudged)
                        .task(id: m.id) {
                            guard unjudged, let left = SummaryWait.left(m), left > 0 else { return }
                            try? await Task.sleep(for: .seconds(left))
                            waitedFor = m.id
                        }
                    }
                }
                .buttonStyle(.plain)
                .accessibilityHint(picked ? "Stop answering this one" : "Answer this agent: what you say or type next goes to it")
                if m.long || unshortened || answeredLong {
                    Button {
                        // `whole` is this row's as it was drawn: the tap opens it when it was closed. A tap while it
                        // loads closes it, back to the line as it was
                        let opening = !whole
                        model.chosenWhole[m.id] = opening
                        if opening { model.loadFull(m) }
                    } label: {
                        // while all of it is on its way, the button says so in its own place
                        ZStack {
                            if fetching {
                                ProgressView().controlSize(.mini).tint(Palette.quiet)
                            } else {
                                // the same mark as a question's way to see more: arrows out to open it whole, in to close it
                                Image(systemName: whole ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right").font(.system(size: 11, weight: .bold)).foregroundStyle(Palette.quiet)
                            }
                        }
                        .frame(width: 30, height: 30).background(Palette.field, in: Circle())
                    }
                    .buttonStyle(.plain).accessibilityLabel(fetching ? "Loading everything it wrote. Tap to stop" : whole ? "Show the short version" : "Show everything it wrote").tip(whole ? "Show the short version" : "Show everything it wrote")
                }
            }
            // when he reads everything by default, the whole of it is fetched as the line comes on screen
            .onAppear { if whole { model.loadFull(m) } }
            .onChange(of: showWhole) { _, _ in if whole { model.loadFull(m) } }
            // all of it could not be had: why, and another try
            if whole, case .failed(let why) = full {
                HStack(spacing: 10) {
                    Text("Couldn\u{2019}t load the full reply. \(why)").font(.system(size: 13)).foregroundStyle(Palette.ask)
                    Button("Try again") { model.loadFull(m) }.font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
                }
            }
            if !m.pictures.isEmpty { PictureStrip(m: m, height: 150).padding(.top, 3) }
            if !m.files.isEmpty { AgentFiles(m: m).padding(.top, 3) }
            if !m.links.isEmpty { LinkRow(m: m).padding(.top, 3) }
            // files that went between agents, and the way to his accounts from a failure that is the account's
            if let t = m.transfer(model) { TransferLine(t: t) }
            AccountLink(m: m)
        }
        .padding(.horizontal, 6)
        // picked: a card drawn round it, reaching past its edges, so nothing in it or around it moves or wraps
        // anew when it is picked or let go
        .background { if picked { RoundedRectangle(cornerRadius: 16).fill(Palette.card).padding(.horizontal, -4).padding(.vertical, -8) } }
        .holdMenu { LineMenu(m: m) }
    }
}
/// What a long press on something an agent said offers: its words to copy and, for one that was not read
/// aloud while he was listening, why.
private struct LineMenu: View {
    private var model: RadioModel { RadioModel.shared }
    let m: ChatMessage

    var body: some View {
        if m.marks.isEmpty {
            copy
        } else {
            Section(m.marks.map { markWords(mark: $0) }.joined(separator: " ")) { copy }
        }
        DeleteLine(m: m)
    }
    /// The mark a line carries for each thing true of it.
    static func symbol(_ mark: LineMark) -> String {
        switch mark {
        case .unjudged: "text.badge.xmark"
        case .notRead: "speaker.slash.fill"
        }
    }
    private var copy: some View {
        Button { UIPasteboard.general.string = model.whole(m) } label: { Label("Copy", systemImage: "doc.on.doc") }
    }
}
/// Delete a line from his chat on this phone: his computers keep it (`Desk.deleteLine`).
struct DeleteLine: View {
    private var model: RadioModel { RadioModel.shared }
    let m: ChatMessage
    var body: some View {
        Button(role: .destructive) { model.deleteLine(m.id) } label: { Label("Delete", systemImage: "trash") }
    }
}
/// A question. While it is open it has an amber edge and its answers as buttons; once answered the chat draws it
/// as a [`Report`], a line like any other, whose tap picks its agent. Tap the sentence to pick it: what he says or types next is then its answer. The button in
/// the corner opens everything behind the question.
struct Question: View, Equatable {
    private var model: RadioModel { RadioModel.shared }
    let m: ChatMessage
    let picked: Bool
    /// The card of a request to send secret files, while it is open.
    let secret: DeskSecretSend?
    let look: RowLook
    /// A request for leave whose command is taller than `leaveCap` is drawn cut to it until he opens it.
    @State private var tall = false
    @State private var opened = false
    private let leaveCap: CGFloat = 200
    private var capped: Bool { m.permission && m.open && tall && !opened && m.shownCall == nil }
    /// A request for leave, or any long question, already answered is worth a glance, no more: three lines, and
    /// a tap shows it all. Long is told by its height, as for one still open: what he answered may come back
    /// without its mark as a request for leave.
    private var settled: Bool { m.starts == .folded && (m.permission || tall) }

    init(m: ChatMessage, picked: Bool, secret: DeskSecretSend?, look: RowLook) {
        (self.m, self.picked, self.secret, self.look) = (m, picked, secret, look)
    }
    @MainActor init(m: ChatMessage) {
        let model = RadioModel.shared
        self.init(m: m, picked: model.picked == m.id, secret: m.open ? m.secretSend(model) : nil, look: RowLookIndex(model).of(m))
    }

    nonisolated static func == (a: Question, b: Question) -> Bool {
        a.m == b.m && a.picked == b.picked && a.secret == b.secret && a.look == b.look
    }

    /// The words' size: an open question stands out, one answered sits back.
    private var size: CGFloat { m.open ? 18 : 16 }

    /// The question in its styles. Code is set a little smaller than the words around it: a monospaced letter is
    /// wider than a plain one, and at the same size it looks larger.
    private var text: AttributedString {
        var out = Prose.marked(m.text)
        for run in out.runs where run.inlinePresentationIntent?.contains(.code) == true {
            out[run.range].font = .system(size: size - 3, weight: m.open ? .medium : .regular, design: .monospaced)
        }
        return out
    }

    var body: some View {
        VStack(alignment: .leading, spacing: m.open ? 12 : 6) {
            // the name ends before the two buttons in the corner, never under them
            Speaker(m: m).padding(.trailing, m.open ? 84 : 0)
            // a request to send secret files: its card says it all, so its words are not drawn above it
            if secret == nil {
                Button {
                    // a long command opens and closes under his finger; Allow and Deny are buttons of their own below
                    if m.permission && m.open && tall && m.shownCall == nil { withAnimation(.snappy(duration: 0.25)) { opened.toggle() } }
                    else if m.open { model.pick(picked ? nil : m.id) } else { model.contextAsked = ContextAsk(m: m) }
                } label: {
                    Group {
                        if let call = m.shownCall {
                            // a call it asks leave to make: the call itself, never its input as JSON
                            CallCard(m: m, call: call, size: size, weight: m.open ? .semibold : .regular, colour: m.open ? Palette.ink : Palette.soft, saidInset: m.open ? 72 : 0)
                        } else {
                            Text(text)
                        }
                    }
                        .font(.system(size: size, weight: m.open ? .semibold : .regular)).tracking(m.open ? -0.2 : 0)
                        .foregroundStyle(m.open ? Palette.ink : Palette.soft)
                        .lineSpacing(2).multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.trailing, m.open && m.shownCall == nil ? 72 : 0)
                        .lineLimit(settled ? 3 : nil)
                        .fixedSize(horizontal: false, vertical: true)
                        .onGeometryChange(for: Bool.self) { $0.size.height > leaveCap + 40 } action: { long in
                            // once answered it is measured folded, and so looks short: it stays long once seen so
                            if long || m.open { tall = long }
                        }
                        .frame(maxHeight: capped ? leaveCap : nil, alignment: .top)
                        .clipped()
                        // cut: it fades out at the foot, with the way to see the rest, so nothing is hidden unsaid
                        .overlay(alignment: .bottom) {
                            if capped {
                                LinearGradient(colors: [Palette.card.opacity(0), Palette.card], startPoint: .top, endPoint: .bottom).frame(height: 56).allowsHitTesting(false)
                            }
                        }
                        .rewritten(m.text)
                }
                .buttonStyle(.plain)
                .accessibilityHint(m.permission && m.open && tall ? (opened ? "Show less" : "Show the whole command") : m.open ? (picked ? "Stop answering this one" : "Answer this one: what you say or type next goes to it") : "Show what was behind this question")
                .accessibilityAddTraits(picked ? .isSelected : [])
                if m.permission && m.open && tall && m.shownCall == nil {
                    Button { withAnimation(.snappy(duration: 0.25)) { opened.toggle() } } label: {
                        Label(opened ? "Show less" : "Show all", systemImage: opened ? "chevron.up" : "chevron.down")
                            .font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.soft).frame(minHeight: 32)
                    }
                    .buttonStyle(.plain)
                }
            }
            if !m.pictures.isEmpty { PictureStrip(m: m, height: m.open ? 150 : 96) }
            if !m.files.isEmpty { AgentFiles(m: m) }
            if !m.links.isEmpty { LinkRow(m: m) }
            // a request to send secret files: what it would send, to whom and why, above Allow and Deny
            if let secret { SecretSendCard(s: secret) }
            AccountLink(m: m)
            if m.open { Answers(m: m) }
        }
        .padding(.horizontal, 16).padding(.top, 14).padding(.bottom, m.open ? 14 : 12)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 24))
        // waiting on him: an amber edge. Picked: a white one, and what he says next is its answer.
        .overlay(RoundedRectangle(cornerRadius: 24).strokeBorder(picked ? Palette.ink : Palette.ask.opacity(0.45), lineWidth: picked ? 2 : (m.open ? 1 : 0)))
        .overlay(alignment: .topTrailing) {
            if m.open {
                // more about it, and to its right the way to let it go unanswered. Each has its own touch area,
                // with a gap between, so one is not hit for the other
                HStack(spacing: 2) {
                    Button { model.contextAsked = ContextAsk(m: m) } label: {
                        RoundIcon("arrow.up.left.and.arrow.down.right", side: 28, glyph: 12, weight: .bold).foregroundStyle(Palette.soft)
                            .frame(width: 38, height: 44)
                    }
                    .buttonStyle(.plain).accessibilityLabel("More about this question").tip("More about this question")
                    Button { model.dismiss(m) } label: {
                        RoundIcon("xmark", side: 28, glyph: 12, weight: .bold).foregroundStyle(Palette.soft)
                            .frame(width: 38, height: 44)
                    }
                    .buttonStyle(.plain).accessibilityLabel("Ignore this question").tip("Ignore this question")
                }
                .padding(.trailing, 4)
            }
        }
        .holdMenu { LineMenu(m: m) }
        #if DEBUG
        // development only: `-airband.devContext <callsign>` opens that agent's question, for a screenshot,
        // and `-airband.devPick <callsign>` picks it, as a tap on the sentence would
        .onAppear {
            if Dev.text("devContext") == m.from { model.contextAsked = ContextAsk(m: m) }
            if Dev.text("devPick") == m.from, m.open { model.pick(m.id) }
        }
        #endif
    }
}
/// The dots run in their own layer and stay still with Reduce Motion.
private struct Sending: View {
    var body: some View {
        HStack(spacing: 4) {
            Text("sending")
            LayerMotion.dots(colour: Palette.signal, size: 3, gap: 2)
                .frame(width: 13, height: 10)
        }
        .foregroundStyle(Palette.signal)
        .accessibilityElement(children: .ignore).accessibilityLabel("Sending")
    }
}

private struct QueuedMessage: View {
    let m: ChatMessage
    private var model: RadioModel { RadioModel.shared }

    var body: some View {
        let actions = model.queueActions
        HStack(spacing: 5) {
            switch actions.action(m.id) {
            case .sendNow:
                Sending().frame(minHeight: 36).accessibilityIdentifier("sending-now")
            case .takeBack:
                Text("taking back").foregroundStyle(Palette.quiet).frame(minHeight: 36)
            case nil:
                Text("waiting its turn").foregroundStyle(Palette.quiet)
                if m.toAgents.count == 1, model.member(m.toAgents[0])?.agent.canStop == true {
                    Button { model.actOnQueue(m, .sendNow) } label: {
                        Text("\u{b7} send now").foregroundStyle(Palette.soft)
                            .padding(.horizontal, 4).frame(minHeight: 36).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).accessibilityLabel("Stop it and send this now").accessibilityIdentifier("send-now")
                }
                Button { model.actOnQueue(m, .takeBack) } label: {
                    Text("\u{b7} take back").foregroundStyle(Palette.soft)
                        .padding(.horizontal, 4).frame(minHeight: 36).contentShape(Rectangle())
                }
                .buttonStyle(.plain).accessibilityLabel("Waiting its turn. Take it back.").accessibilityIdentifier("take-back")
            }
        }
        .disabled(actions.busy(m.id, agents: m.toAgents))
        .font(.system(size: 12, weight: .semibold))
        .padding(.top, -12).padding(.bottom, -6)
    }
}

/// Something he said: on the right, with who it went to.
struct Mine: View, Equatable {
    /// What it does when tapped, never watched: what it shows comes in below (`FeedRows`).
    private var model: RadioModel { RadioModel.shared }
    let m: ChatMessage
    /// It follows another of his to the same agents: drawn close under it, without saying again whom it is to.
    var follows = false
    /// How it is getting there, when it is the newest he sent: nothing for any other.
    var delivery: DeskLatest? = nil
    /// All of what he said, as far as it has come back.
    var fullText: DeskWhole? = nil
    var look = RowLook()

    nonisolated static func == (a: Mine, b: Mine) -> Bool {
        a.m == b.m && a.follows == b.follows && a.delivery == b.delivery && a.fullText == b.fullText && a.look == b.look
    }
    private var wholeText: String { if case .here(let text) = fullText { text } else { m.text } }
    /// A long one shows its first lines; a tap opens it whole, in place, and another closes it.
    @State private var whole = false
    /// Avoids a second hidden Text layout pass and dual onGeometryChange per sent bubble while scrolling.
    private var cut: Bool { m.text.count > 200 || m.text.filter { $0 == "\n" }.count >= 5 }
    private var long: Bool { m.long || cut }
    var body: some View {
        #if DEBUG && os(iOS)
        let _ = DevFrames.body("mine")
        #endif
        VStack(alignment: .trailing, spacing: 3) {
            if follows {
                EmptyView()
            } else if m.to.isEmpty && m.sending {
                // on its way, with his computer to say whom it is for: the room the line takes once it does
                Color.clear.frame(height: 26)
            } else if !m.to.isEmpty {
                // who it went to, with that agent's badge when it went to one. A tap shows only that agent, so
                // what he says next goes to it
                Button { if m.toAgents.count == 1 { model.look(agent: m.toAgents[0]) } } label: {
                    HStack(spacing: 5) {
                        Text("to").font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.quiet)
                        // to one agent the core knows: drawn as every header draws an agent
                        if let reader = m.reader {
                            LineHead.Who(who: reader, size: 12, weight: .semibold, colour: Palette.quiet, badge: 16)
                        } else {
                            if !m.badge.isEmpty { Badge(text: m.badge, colour: m.colour, size: 16, agent: m.toAgents.count == 1 ? m.toAgents[0] : nil) }
                            Text(m.to.joined(separator: ", ")).font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.quiet)
                        }
                    }
                    .lineLimit(1)
                    .frame(minHeight: 26).contentShape(Rectangle())
                }
                .buttonStyle(.plain).accessibilityLabel("To \(m.reader.map { LineHead.spoken($0, model) } ?? m.to.joined(separator: ", ")). Show only this agent.")
            }
            if m.queued { QueuedMessage(m: m) }
            if m.heldThere {
                // the agent's tool holds it on his computer until he lets it in there
                Text("waiting on your computer").font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.quiet)
                    .frame(minHeight: 28)
            }
            // One upright picture (a screenshot) stands to the left of his words, so it costs no height of its
            // own. Anything else he attached sits over his words, its left edge on theirs.
            let beside = m.pictures.count == 1 && m.pictures[0].height > m.pictures[0].width
            let many = m.pictures.count > 3
            HStack(alignment: .top, spacing: 8) {
            if beside { PictureStrip(m: m, height: 104, still: true).accessibilityIdentifier("picture") }
            VStack(alignment: many ? .trailing : .leading, spacing: 6) {
            if !m.pictures.isEmpty, !beside { PictureStrip(m: m, height: 120, still: !many).accessibilityIdentifier("picture") }
            if !m.files.isEmpty { SentFiles(files: m.files) }
            let preparing = m.sending && m.text.isEmpty && m.pictures.isEmpty && m.files.isEmpty
            // pictures or files sent with no words have no bubble under them: an empty one was a small blank
            // shape there. What he could hold the bubble for is then under the pictures or files themselves.
            if !preparing && m.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Color.clear.frame(height: 0).accessibilityHidden(true)
            } else {
            VStack(alignment: .trailing, spacing: 4) {
                Text(preparing ? "Preparing attachment…" : (whole ? wholeText : m.text))
                    .font(.system(size: 16, weight: .medium)).foregroundStyle(Palette.ground)
                    .lineLimit(long && !whole ? 5 : nil).transaction { $0.animation = nil }
                if long {
                    Image(systemName: whole ? "chevron.up" : "chevron.down").font(.system(size: 11, weight: .bold)).foregroundStyle(Palette.ground.opacity(0.45))
                }
            }
            .padding(.horizontal, 14).padding(.vertical, 9)
            // One that waits is paler by its own colour. Fading the bubble as a whole had it drawn apart from the
            // chat at each step of a scroll, a point off its words.
            .background(Palette.ink.opacity(m.queued || m.heldThere ? 0.6 : 1), in: UnevenRoundedRectangle(topLeadingRadius: 18, bottomLeadingRadius: 18, bottomTrailingRadius: 6, topTrailingRadius: 18))
            .contentShape(Rectangle())
            .accessibilityIdentifier("words")
            // hold it: copy it, or send the same words to someone else
            .holdMenu {
                Button { UIPasteboard.general.string = model.whole(m) } label: { Label("Copy", systemImage: "doc.on.doc") }
                ResendMenu(m: m)
                DeleteLine(m: m)
            }
            .onTapGesture {
                guard long else { return }
                // what the chat carries of a very long one is its opening: the rest is fetched when he opens it
                if !whole && m.long { model.loadFull(m) }
                whole.toggle()
            }
            }
            }
            .holdMenu {
                if m.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    ResendMenu(m: m)
                    DeleteLine(m: m)
                }
            }
            }
            // Each pending message keeps its own indicator. Only the latest shows a read receipt.
            if m.sending || delivery != nil {
                HStack(spacing: 4) {
                    if m.sending {
                        Sending().font(.system(size: 11, weight: .medium))
                    } else if let delivery {
                        Image(systemName: delivery.readAt != nil ? "checkmark.circle.fill" : "checkmark").font(.system(size: 10, weight: .bold))
                        Text(delivery.readAt.map { "read " + Date(ms: $0).formatted(date: .omitted, time: .shortened) } ?? "delivered")
                            .font(.system(size: 11, weight: .medium))
                    }
                }
                .frame(height: 14)
                .foregroundStyle(delivery?.readAt != nil ? Palette.signal.opacity(0.85) : Palette.dim)
                .accessibilityLabel(m.sending ? "Sending" : delivery?.readAt != nil ? "Read" : "Delivered, not read yet")
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing).padding(.leading, 50)
        .accessibilityElement(children: Dev.apart ? .contain : .combine).accessibilityLabel("You, to \(m.to.joined(separator: ", ")): \(m.text)")
        .accessibilityAddTraits(long ? .isButton : [])
    }
}
/// Send the same words to someone else: the agents as they are now, the only part of his line that watches them.
private struct ResendMenu: View {
    @EnvironmentObject var model: RadioModel
    let m: ChatMessage
    var body: some View {
        Menu {
            ForEach(model.agents, id: \.id) { agent in
                Button(agent.callsign) { model.resend(m, to: agent) }
            }
        } label: { Label("Send to someone else", systemImage: "arrowshape.turn.up.right") }
    }
}

/// What a line's head draws from that is not in its message: scoped to that message's room and agents so an
/// unrelated agent changing does not invalidate every row in the chat.
struct RowLook: Hashable {
    var computers: [String] = []
    var colour: UInt8?
    var pictures: [String] = []
    init() {}
    @MainActor init(_ model: RadioModel) {
        let index = RowLookIndex(model)
        computers = index.computers
        pictures = index.pictures.values.sorted()
    }
    init(computers: [String], colour: UInt8?, pictures: [String]) {
        (self.computers, self.colour, self.pictures) = (computers, colour, pictures)
    }
}

/// Built once per `FeedRows` pass to produce per-row [`RowLook`] slices in O(1) dictionary lookups.
struct RowLookIndex {
    let computers: [String]
    let colours: [String: UInt8]
    let pictures: [String: String]
    @MainActor init(_ model: RadioModel) {
        computers = model.view.stations.map { "\($0.id)|\($0.name)|\($0.picture)" }
        colours = model.view.colours
        var map: [String: String] = [:]
        map.reserveCapacity(model.view.workers.count + 16)
        for room in model.view.rooms {
            for m in room.members {
                map[m.id] = "\(m.id)|\(m.definedAs ?? "")|\(m.avatar ?? "")"
            }
        }
        for w in model.view.workers {
            map[w.id] = "\(w.id)|\(w.agentCard.definedAs ?? "")|\(w.agentCard.avatar ?? "")"
        }
        pictures = map
    }
    func of(_ m: ChatMessage) -> RowLook {
        var pics: [String] = []
        if let a = m.agent, let v = pictures[a] { pics.append(v) }
        for a in m.toAgents { if let v = pictures[a] { pics.append(v) } }
        if let a = m.writer.agent, let v = pictures[a] { pics.append(v) }
        if let a = m.reader?.agent, let v = pictures[a] { pics.append(v) }
        return RowLook(computers: computers, colour: colours[m.room], pictures: pics)
    }
}

/// Something he sent that is on its way or was not delivered. Once it has been trying for a while it says how
/// the last try went, each way it was tried. One not delivered says why, in the core's line, and stays: to try
/// again, copy or delete, and to take over the agent it did not reach when the core says that can be done.

struct Unsent: View {
    @EnvironmentObject var model: RadioModel
    let o: DeskOutgoing
    @State private var taking = false
    /// Cut to five lines like a sent one, from the start: a tap opens it, another closes it.
    @State private var whole = false

    var body: some View {
        VStack(alignment: .trailing, spacing: 5) {
            // what he sent with it, as the phone has it
            if !o.pictures.isEmpty {
                let row = HStack(spacing: 6) {
                    ForEach(o.pictures, id: \.id) { p in UnsentPicture(path: p.onPhone) }
                }
                Group {
                    if o.pictures.count > 3 { ScrollView(.horizontal, showsIndicators: false) { row } } else { row }
                }
                .opacity(o.notDelivered == nil ? 1 : 0.6)
                .accessibilityElement(children: .ignore).accessibilityLabel(o.pictures.count == 1 ? "Picture" : "\(o.pictures.count) pictures")
            }
            if !o.files.isEmpty { SentFiles(files: o.files) }
            Text(o.shown).font(.system(size: 16, weight: .medium)).foregroundStyle(Palette.ground)
                .lineLimit(whole ? nil : 5).transaction { $0.animation = nil }
                .padding(.horizontal, 14).padding(.vertical, 9)
                .contentShape(Rectangle()).onTapGesture { whole.toggle() }
                .background(Palette.ink.opacity(o.notDelivered == nil ? 0.45 : 0.3), in: RoundedRectangle(cornerRadius: 18))
                // pressed and held, it can be copied, while it is still being tried as well as once it was not delivered
                .holdMenu { Button { UIPasteboard.general.string = o.text } label: { Label("Copy", systemImage: "doc.on.doc") } }
            if let line = o.notDelivered {
                Text(line).font(.system(size: 13)).foregroundStyle(Palette.ask).multilineTextAlignment(.trailing)
                HStack(spacing: 18) {
                    if o.recording { PlayTake(id: o.id) }
                    Button("Delete") { model.discardUnsent(o) }.foregroundStyle(Palette.quiet)
                    Button("Copy") { UIPasteboard.general.string = o.text }.foregroundStyle(Palette.quiet)
                    if o.pick {
                        Button("Pick agent") { model.pickFor(o) }.foregroundStyle(Palette.ink)
                    } else {
                        Button("Try again") { model.sendAgain(o) }.foregroundStyle(Palette.ink)
                    }
                }
                .font(.system(size: 14, weight: .semibold)).buttonStyle(.plain)
                if let agent = o.takeOver.flatMap({ model.member($0)?.agent }) {
                    Button("Take over and send") { taking = true }
                        .font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.ink).buttonStyle(.plain)
                        .alert("Take over \(agent.callsign)?", isPresented: $taking) {
                            Button("Take over and send") { model.takeOverAndSend(o) }
                            Button("Cancel", role: .cancel) {}
                        } message: {
                            Text("Its terminal session ends and airband carries on the same conversation, then sends this.")
                        }
                }
            } else if o.stage == .left {
                Text("Waiting for your computer.").font(.system(size: 13)).foregroundStyle(Palette.quiet).multilineTextAlignment(.trailing)
            } else if let trying = o.trying {
                Text([o.tryingSince.map { "Trying since \(Date(timeIntervalSince1970: Double($0) / 1000).formatted(date: .omitted, time: .shortened))." } ?? "Trying.", trying].joined(separator: " ")).font(.system(size: 13)).foregroundStyle(Palette.quiet).multilineTextAlignment(.trailing)
                // one that has been tried for a while can be given up on: it stops being tried and leaves the chat
                Button("Delete") { model.discardUnsent(o) }
                    .font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.quiet).buttonStyle(.plain)
                    .accessibilityLabel("Stop sending it and delete it")
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(o.notDelivered == nil ? "Sending: \(o.shown)" : "Not delivered: \(o.shown)")
    }
}


/// A picture he sent with something not delivered: small, from the phone's own copy.
private struct UnsentPicture: View {
    let path: String?
    @State private var image: UIImage?

    var body: some View {
        ZStack {
            if let image { Image(uiImage: image).resizable().aspectRatio(contentMode: .fill) } else { Palette.raised }
        }
        .frame(width: 64, height: 64).clipShape(RoundedRectangle(cornerRadius: 12))
        .task(id: path) {
            guard let path else { return }
            image = await Task.detached(priority: .userInitiated) { PictureLoader.image(path, side: 192) }.value
        }
    }
}

/// Something he said aloud that was not heard, or was heard and not sent: where his message would be, one line
/// from the core, and what he can do with it. The recording is kept until it goes or he lets it go.
struct TakeBanner: View {
    @EnvironmentObject var model: RadioModel
    let take: DeskTake

    var body: some View {
        VStack(alignment: .trailing, spacing: 5) {
            Text(take.line).font(.system(size: 13)).foregroundStyle(Palette.ask).multilineTextAlignment(.trailing)
            HStack(spacing: 18) {
                PlayTake(id: take.id)
                // he can always let one go, even while it is being heard again
                Button("Discard") { model.discardTake(take.id) }.foregroundStyle(Palette.quiet)
                if TakeActions(take).canAct {
                    Button("Try again") { model.takeAgain(take.id) }.foregroundStyle(Palette.ink)
                }
            }
            .font(.system(size: 14, weight: .semibold)).buttonStyle(.plain)
        }
        .padding(.horizontal, 14).padding(.vertical, 9)
        .background(Palette.ink.opacity(0.08), in: RoundedRectangle(cornerRadius: 18))
        .frame(maxWidth: .infinity, alignment: .trailing)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(take.line)
    }
}

/// What a banner offers: while it is being heard again it can be played or let go, not tried again.
struct TakeActions {
    let canAct: Bool
    init(_ take: DeskTake) { canAct = !take.busy }
}

/// Play the recording of something he said; tapped again, stop.
struct PlayTake: View {
    @EnvironmentObject var model: RadioModel
    let id: String

    var body: some View {
        let playing = model.playingTake == id
        Button { model.playTake(id) } label: {
            Image(systemName: playing ? "stop.fill" : "play.fill").font(.system(size: 13, weight: .bold))
        }
        .foregroundStyle(Palette.ink)
        .accessibilityLabel(playing ? "Stop" : "Play").tip(playing ? "Stop" : "Play")
    }
}

/// Opened from a notification, while the message is not in front of him: the chat is catching up to it, or it is
/// not there and why. A tap lets it go.
struct OpeningLine: View {
    @EnvironmentObject var model: RadioModel
    let opening: DeskOpening

    var body: some View {
        switch opening.state {
        case .here: EmptyView()
        case .catchingUp:
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("Catching up").font(.system(size: 13)).foregroundStyle(Palette.quiet)
            }
            .frame(maxWidth: .infinity)
        case .gone(_, let said):
            Button { model.closeOpening() } label: {
                Text(said).font(.system(size: 13)).foregroundStyle(Palette.quiet)
            }
            .buttonStyle(.plain)
            .frame(maxWidth: .infinity)
        }
    }
}

/// How long a line that came without its summary waits for it before what it wrote is shown: ten seconds from
/// when this device first drew it. A line that was already old when first seen does not wait.
@MainActor enum SummaryWait {
    // ten, not five: his computer gathers lines for a second to summarize together, the model takes a few
    // more, and the answer has yet to reach the phone
    static let most: TimeInterval = 10
    private static var seen: [String: Date] = [:]
    /// The seconds it still waits; nothing for a line that does not wait.
    static func left(_ m: ChatMessage) -> TimeInterval? {
        let now = Date()
        if seen[m.id] == nil {
            if seen.count > 2000 { seen.removeAll() }
            // written long before it was seen here (the app was away): no wait. A minute, not seconds: its time
            // is its computer's, whose clock is not this phone's, and a line can take a while to get here
            let age = now.timeIntervalSince1970 - Double(m.at) / 1000
            seen[m.id] = age < 60 ? now : .distantPast
        }
        let left = most - now.timeIntervalSince(seen[m.id] ?? .distantPast)
        return left > 0 ? left : nil
    }
}

/// Words on their way: three soft bars where the line's summary will be, a light passing over them. Still with
/// Reduce Motion on.
struct SummaryComing: View {
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var lit = false
    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            ForEach([0.92, 0.78, 0.5], id: \.self) { share in
                Capsule().fill(Palette.field).frame(height: 9).frame(maxWidth: .infinity, alignment: .leading)
                    .scaleEffect(x: share, anchor: .leading)
            }
        }
        .frame(maxWidth: 300, alignment: .leading).padding(.vertical, 4)
        .opacity(lit ? 1 : 0.45)
        .onAppear { if !still { withAnimation(.easeInOut(duration: 0.8).repeatForever(autoreverses: true)) { lit = true } } }
        .accessibilityLabel("Its summary is coming")
    }
}

extension View {
    /// The menu a line shows when held. On the phone the keyboard is put down a moment into the hold, before
    /// the menu is up: the menu puts it down anyway, and when that happened under the open menu the chat
    /// dropped with it and the menu moved from under his finger.
    func holdMenu<Items: View>(@ViewBuilder _ items: () -> Items) -> some View {
        #if os(iOS)
        contextMenu(menuItems: items)
            .simultaneousGesture(LongPressGesture(minimumDuration: 0.12, maximumDistance: 10).onEnded { _ in
                UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
            })
        #else
        contextMenu(menuItems: items)
        #endif
    }
}
