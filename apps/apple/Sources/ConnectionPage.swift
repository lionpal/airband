import SwiftUI

/// How each computer can be reached, drawn: his phone, the relay and the computer, with a line for each way between
/// them, green when it works, red and crossed when it failed, grey and dashed when it was not tried or this pairing
/// has no relay. And the record to copy when something is wrong. All of it is what this phone saw itself and kept.
/// Nothing here is sent anywhere.
struct ConnectionPage: View {
    @EnvironmentObject var model: RadioModel
    @State private var copied = false
    /// How each computer can be reached, as the core says while this page is open.
    private var reach: [DeskReach] {
        #if DEBUG
        if let dev = Dev.text("devReach") { return DevReach.shown(dev) }
        #endif
        return model.view.reach ?? []
    }

    var body: some View {
        Form {
            ForEach(reach, id: \.id) { r in
                Section {
                    WaysDiagram(reach: r, computer: model.icon(of: r.id))
                    ForEach(r.failures, id: \.self) { why in
                        Text(why).font(.footnote).foregroundStyle(Palette.soft)
                    }
                } header: {
                    Label(r.computerName, glyph: model.icon(of: r.id))
                }
            }
            Section {
                Button(copied ? "Copied" : "Copy logs") {
                    UIPasteboard.general.string = model.diagnostics()
                    model.putPasteAside()
                    copied = true
                }
            } footer: {
                Text("Recent connection, audio, and CarPlay events (last \(AppLog.limit) lines), with times. None of your messages are in it, and it stays on this \(DeviceKind.here.word).")
            }
        }
        #if os(macOS)
        .formStyle(.grouped)
        #endif
        .navigationTitle("Connection").navigationBarTitleDisplayMode(.inline)
        .onAppear { model.desk.connectionOpen(open: true); model.refresh() }
        .onDisappear { model.desk.connectionOpen(open: false); model.refresh() }
    }
}

extension DeskReach {
    /// Why each way that failed did, a sentence each. Nothing when none failed.
    var failures: [String] {
        [relay, near].compactMap { if case .failed(let why) = $0 { why } else { nil } }
    }
}

/// One computer's two ways, drawn: the phone on the left, the computer on the right with the straight way between
/// them, and the relay above, with the way through it.
private struct WaysDiagram: View {
    let reach: DeskReach
    /// The computer's own mark, as everywhere else it is shown.
    let computer: Glyph

    var body: some View {
        GeometryReader { g in
            let w = g.size.width, phone = CGPoint(x: 26, y: 104), mac = CGPoint(x: w - 26, y: 104), relay = CGPoint(x: w / 2, y: 26)
            ZStack {
                // through the relay: up from the phone, across to the relay, across and down to the computer
                WayLine(points: [CGPoint(x: phone.x, y: phone.y - 26), CGPoint(x: phone.x, y: relay.y), CGPoint(x: relay.x - 26, y: relay.y)],
                        second: [CGPoint(x: relay.x + 26, y: relay.y), CGPoint(x: mac.x, y: relay.y), CGPoint(x: mac.x, y: mac.y - 26)],
                        path: reach.relay, inUse: reach.now == .relay, title: "Through the relay")
                // straight: across from the phone to the computer
                WayLine(points: [CGPoint(x: phone.x + 30, y: phone.y), CGPoint(x: mac.x - 30, y: mac.y)], second: nil,
                        path: reach.near, inUse: reach.now == .near, title: "On this network")
                Node(symbol: .sf("iphone"), lit: true).position(phone)
                Node(symbol: .sf("cloud"), lit: reach.relay != .off).position(relay)
                Node(symbol: computer, lit: true).position(mac)
            }
        }
        .frame(height: 134)
        .padding(.vertical, 6)
    }
}

/// A place a way starts, passes or ends at: the phone, the relay or the computer, as a symbol on a raised tile.
private struct Node: View {
    let symbol: Glyph
    /// Off when this pairing does not use it: the relay, paired without one.
    let lit: Bool
    var body: some View {
        symbol.image
            .font(.system(size: 22, weight: .regular))
            .foregroundStyle(lit ? Palette.ink : Palette.dim)
            .frame(width: 52, height: 52)
            .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(lit ? Palette.raised : Palette.field))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(lit ? Color.clear : Palette.dim, style: StrokeStyle(lineWidth: 1, dash: [3, 3])))
            .accessibilityHidden(true)
    }
}

/// One way between the phone and the computer, as its state colours it. `second`: the way's part after the relay.
private struct WayLine: View {
    let points: [CGPoint]
    let second: [CGPoint]?
    let path: DeskPath
    /// The last request that worked went this way.
    let inUse: Bool
    /// What the way is called, for VoiceOver.
    let title: String
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var phase: CGFloat = 0

    private static let failedRed = Color(red: 0.96, green: 0.38, blue: 0.36)

    private var colour: Color {
        switch path {
        case .working: Palette.signal
        case .failed: Self.failedRed
        case .trying, .untried, .off: Palette.dim
        }
    }
    /// Grey ways are dashed: not tried, being tried, or not there.
    private var dashed: Bool {
        switch path {
        case .working, .failed: false
        case .trying, .untried, .off: true
        }
    }
    private var moving: Bool {
        guard !still else { return false }
        if case .trying = path { return true }
        return inUse
    }
    private var state: String {
        switch path {
        case .working: inUse ? "working, in use" : "working"
        case .failed(let why): "not working. " + why
        case .trying: "trying"
        case .untried: "not tried yet"
        case .off: "off"
        }
    }

    private func line(_ p: [CGPoint]) -> Path {
        Path { $0.addLines(p) }
    }
    /// Where a failed way is crossed out: halfway along its last run before the relay, or along the whole of it.
    private var cross: CGPoint {
        let (a, b) = (points[points.count - 2], points[points.count - 1])
        return CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2)
    }

    var body: some View {
        let parts = [points] + (second.map { [$0] } ?? [])
        ZStack {
            ForEach(parts.indices, id: \.self) { i in
                line(parts[i]).stroke(colour.opacity(path == .working && !inUse ? 0.55 : 1),
                                      style: StrokeStyle(lineWidth: inUse ? 3 : 2, lineCap: .round, lineJoin: .round, dash: dashed ? [5, 6] : [], dashPhase: dashed ? phase : 0))
                // what is in use: a brighter run along it, going towards the computer
                if inUse, path == .working, !still {
                    line(parts[i]).stroke(Color.white.opacity(0.55), style: StrokeStyle(lineWidth: 1.5, lineCap: .round, dash: [2, 14], dashPhase: phase))
                }
            }
            if case .failed = path {
                Image(systemName: "xmark")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(Palette.ground)
                    .frame(width: 20, height: 20)
                    .background(Circle().fill(Self.failedRed))
                    .position(cross)
            }
        }
        .contentShape(parts.reduce(Path()) { p, part in var p = p; p.addPath(line(part).strokedPath(StrokeStyle(lineWidth: 24))); return p })
        .accessibilityElement()
        .accessibilityLabel("\(title): \(state)")
        .onAppear {
            guard moving else { return }
            withAnimation(.linear(duration: 1.2).repeatForever(autoreverses: false)) { phase = -32 }
        }
    }
}

#if DEBUG
/// Development only: `-airband.devReach all` (or `working`, `nearFailed`, `noRelay`) shows the connection page with
/// made-up computers in those states, for a screenshot. A release build has none.
enum DevReach {
    static func shown(_ which: String) -> [DeskReach] {
        let all = [
            ("working", DeskReach(id: "dev-working", computerName: "Studio", relay: .working, near: .working, now: .near)),
            ("nearFailed", DeskReach(id: "dev-near-failed", computerName: "Laptop", relay: .working, near: .failed(why: "Your computer did not answer in time."), now: .relay)),
            ("noRelay", DeskReach(id: "dev-no-relay", computerName: "Mini", relay: .off, near: .working, now: .near)),
        ]
        return all.filter { which == "all" || $0.0 == which }.map(\.1)
    }
}
#endif
