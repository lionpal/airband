// What his agents say and do as it comes in, on a frosted panel slid up over everything from the line that says
// who is at work. The core keeps its lines (`DeskView.live`, up to 100 for the selected chat) as updates arrive.
import SwiftUI

struct LivePanel: View {
    @EnvironmentObject var model: RadioModel
    let close: () -> Void
    /// How far his finger has pulled the panel down, on its way to closing it.
    @State private var pull: CGFloat = 0
    /// The newest line is on screen: a new one scrolls into view. Scrolled back, it waits under a pill instead.
    @State private var atEnd = true
    @State private var unseen = false
    /// Whether the newest line is on screen this moment, and whether his finger (or a glide) is moving the list
    /// now. Where he is, `atEnd`, is settled only when a scroll comes to rest: a line coming in never decides he
    /// has left the end.
    @State private var endShown = true
    @State private var scrolling = false
    @Environment(\.accessibilityReduceMotion) private var still
    #if DEBUG
    /// Development only: lines made up here, ten a second, kept to the core's bound, for measuring the panel.
    @State private var flood: [LiveItem] = []
    #endif

    /// The lines it shows: the core's.
    private var items: [LiveItem] {
        #if DEBUG
        if Dev.flag("devLiveFlood") { return flood }
        #endif
        return model.view.live
    }

    var body: some View {
        GeometryReader { g in
            VStack(spacing: 0) {
                Spacer(minLength: 0)
                panel.frame(height: g.size.height * 0.62)
            }
        }
    }

    private var panel: some View {
        VStack(spacing: 0) {
            top
            if items.isEmpty {
                Text(model.view.working.isEmpty ? "No recent activity" : "Waiting for a progress update…")
                    .font(.subheadline).foregroundStyle(Palette.soft)
                    .multilineTextAlignment(.center).padding()
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                lines
            }
        }
        #if DEBUG
        .task { if Dev.flag("devLiveFlood") { await fill() } }
        #endif
        .frosted(UnevenRoundedRectangle(topLeadingRadius: 22, topTrailingRadius: 22), strength: 0.35)
        .overlay(UnevenRoundedRectangle(topLeadingRadius: 22, topTrailingRadius: 22).strokeBorder(Palette.raised, lineWidth: 1).padding(.bottom, -2))
        .offset(y: pull)
        .ignoresSafeArea(edges: .bottom)
        // for the UI tests (apps/apple/UITests), which check all of it is on screen
        .accessibilityElement(children: .contain).accessibilityIdentifier("live-panel")
        // on a Mac there is no finger to pull it down: Escape, or the button in its corner
        .closesOnEscape(close)
        #if os(macOS)
        .overlay(alignment: .topTrailing) {
            Button(action: close) {
                Image(systemName: "xmark").font(.system(size: 12, weight: .bold)).foregroundStyle(Palette.soft)
                    .frame(width: 26, height: 26).background(Palette.raised, in: Circle())
            }
            .buttonStyle(.plain).padding(10).accessibilityLabel("Close").tip("Close")
        }
        #endif
    }

    /// The grabber and who is at work: pulled down, the panel goes.
    private var top: some View {
        VStack(spacing: 8) {
            Capsule().fill(Palette.dim).frame(width: 36, height: 5)
            Text(workingWords(callsigns: model.view.working.map(\.callsign), subagents: model.view.working.reduce(0) { $0 + $1.subagents }))
                .font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.soft).lineLimit(1)
        }
        .padding(.top, 8).padding(.bottom, 8)
        .frame(maxWidth: .infinity)
        .contentShape(Rectangle())
        .gesture(DragGesture(minimumDistance: 4).onChanged { pull = max(0, $0.translation.height) }.onEnded { g in
            if g.translation.height > 90 || g.predictedEndTranslation.height > 220 { close() }
            withAnimation(.snappy(duration: 0.25)) { pull = 0 }
        })
        .accessibilityElement(children: .combine)
        .accessibilityAction(named: "Close") { close() }
    }

    private var lines: some View {
        ScrollViewReader { proxy in
            ScrollView {
                // not lazy: at most a hundred lines, and a lazy stack guesses the height of lines it has not laid out,
                // so going to the end stopped short of it once lines wrapped
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(items, id: \.id) { item in
                        LiveRow(item: item) {
                            model.look(agent: item.agent)
                            close()
                        }
                        .transition(.asymmetric(insertion: still ? .identity : .opacity.combined(with: .offset(y: 6)), removal: .identity))
                    }
                    // the room under the last line is part of the end, so going to the end shows all of it
                    Color.clear.frame(height: 30).id("end")
                }
                .padding(.horizontal, 10)
                .animation(still ? nil : .easeOut(duration: 0.2), value: items.last?.id)
            }
            .defaultScrollAnchor(.bottom)
            // at the end, a line coming in keeps the end in view; scrolled back, what he reads stays put
            .defaultScrollAnchor(atEnd ? .bottom : .top, for: .sizeChanges)
            .onScrollGeometryChange(for: Bool.self) { g in
                g.visibleRect.maxY >= g.contentSize.height + g.contentInsets.bottom - 24
            } action: { _, end in
                endShown = end
                if end { unseen = false }
                // at the end, and a line came in under it: back to it, once this frame is over (a scroll made in
                // here, in the middle of the layout, is laid out and told here again within the same frame)
                if !end, atEnd, !scrolling {
                    DispatchQueue.main.async {
                        guard atEnd, !endShown, !scrolling else { return }
                        withAnimation(still ? nil : .snappy(duration: 0.25)) { proxy.scrollTo("end", anchor: .bottom) }
                    }
                }
            }
            .onScrollPhaseChange { _, phase in
                scrolling = phase != .idle
                if phase == .idle { atEnd = endShown }
            }
            .onChange(of: items.last?.id) { _, _ in
                if atEnd {
                    withAnimation(still ? nil : .snappy(duration: 0.25)) { proxy.scrollTo("end", anchor: .bottom) }
                } else {
                    unseen = true
                }
            }
            .overlay(alignment: .bottom) {
                if unseen {
                    Button {
                        unseen = false
                        atEnd = true
                        withAnimation(.snappy(duration: 0.3)) { proxy.scrollTo("end", anchor: .bottom) }
                    } label: {
                        Label("New", systemImage: "arrow.down").font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.ground)
                            .padding(.horizontal, 12).frame(minHeight: 30).background(Palette.signal, in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .padding(.bottom, 40)
                    .transition(.opacity.combined(with: .offset(y: 8)))
                }
            }
            .animation(.snappy(duration: 0.2), value: unseen)
        }
    }
}

/// One line: the agent's badge, its name, what it said or is doing, and when.
private struct LiveRow: View {
    let item: LiveItem
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            HStack(alignment: .firstTextBaseline, spacing: 9) {
                Badge(text: item.badge, colour: item.colour, size: 22, agent: item.agent).alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + 5 }
                // wrapped, up to eight lines: enough to read what it is doing, never a wall
                (Text(item.callsign).fontWeight(.semibold).foregroundColor(Palette.soft) + Text("  ") + Text(item.text).foregroundColor(colour))
                    .font(.system(size: 14)).lineLimit(8).truncationMode(.tail).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 4)
                Text(Self.time(item.at)).font(.system(size: 11).monospacedDigit()).foregroundStyle(Palette.dim)
            }
            .padding(.horizontal, 6).padding(.vertical, 7)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
    }

    private var colour: Color {
        switch item.kind {
        case .doing: Palette.quiet
        case .note: Palette.soft.opacity(0.75)
        case .said: Palette.ink
        case .needsYou: Palette.ask
        }
    }

    private static let clock: DateFormatter = {
        let f = DateFormatter()
        f.timeStyle = .short
        f.dateStyle = .none
        return f
    }()

    static func time(_ ms: UInt64) -> String { clock.string(from: Date(ms: ms)) }
}

#if DEBUG
extension LivePanel {
    /// Development only: `-airband.devLiveFlood YES` adds a made-up line every tenth of a second while the panel is
    /// up, the oldest going past 100 as the core's do, and logs the frames drawn and the app's memory each second.
    private func fill() async {
        let meter = FrameMeter()
        defer { meter.stop() }
        var n: UInt64 = 0
        let who = [("shop one", "S1", UInt8(1)), ("site two", "S2", UInt8(3)), ("docs", "DO", UInt8(5))]
        while !Task.isCancelled {
            try? await Task.sleep(for: .milliseconds(100))
            let (callsign, badge, colour) = who[Int(n % 3)]
            let kind: LiveKind = n % 4 == 0 ? .doing : (n % 7 == 0 ? .note : .said)
            flood.append(LiveItem(id: String(n), agent: callsign, callsign: callsign, badge: badge, colour: colour, kind: kind, text: "Line \(n): checked the build and moved on to the next step of the work", at: UInt64(Date().timeIntervalSince1970 * 1000)))
            if flood.count > 100 { flood.removeFirst(flood.count - 100) }
            n += 1
        }
    }
}

/// Development only: counts the frames the screen draws and logs them, with the app's memory, once a second.
@MainActor private final class FrameMeter: NSObject {
    private var link: CADisplayLink?
    private var frames = 0
    private var since = CACurrentMediaTime()

    override init() {
        super.init()
        #if os(iOS)
        link = CADisplayLink(target: self, selector: #selector(tick))
        #else
        link = NSScreen.main?.displayLink(target: self, selector: #selector(tick))
        #endif
        link?.add(to: .main, forMode: .common)
    }

    func stop() { link?.invalidate(); link = nil }

    @objc private func tick() {
        frames += 1
        let now = CACurrentMediaTime()
        guard now - since >= 1 else { return }
        NSLog("airband dev: live fps %.0f footprint %.1f MB", Double(frames) / (now - since), Self.footprint())
        frames = 0
        since = now
    }

    /// The app's memory as the system counts it against the app.
    static func footprint() -> Double {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<integer_t>.size)
        let got = withUnsafeMutablePointer(to: &info) { $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) } }
        return got == KERN_SUCCESS ? Double(info.phys_footprint) / 1_048_576 : 0
    }
}
#endif
