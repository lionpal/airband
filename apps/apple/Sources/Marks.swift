import SwiftUI

// The small marks that say who and what at a glance: an agent's badge, its tool and computer, a count of
// what is unread, the dot for what a team is doing.

/// The names of the marks in the app's pictures.
enum Marks {
    /// The width each small mark on an agent's row takes: the same for all, so the rows line up.
    static let slot: CGFloat = 20
    /// A coding tool's mark, by the tool's id.
    static func tool(_ id: String) -> String { "harness-\(id)" }
}

/// Who an agent is, at a glance: two characters on its team's colour.
struct Badge: View {
    let text: String
    let colour: UInt8?
    var size: CGFloat = 22
    /// The agent it stands for, by id: one defined in memory with a picture shows its picture instead, the same
    /// everywhere it is drawn.
    var agent: String? = nil

    var body: some View {
        if let agent, let picture = RadioModel.shared.picture(of: agent) {
            AgentAvatar(name: picture.name, version: picture.version, size: size, badge: (text, colour)).environmentObject(RadioModel.shared)
        } else {
            SquareBadge(text: text, fill: Palette.team(colour), size: size)
        }
    }
}
/// Two small pictures for an agent: the coding tool it is, and the computer it is on when he has several.
struct AgentMarks: View {
    /// The one model, read and not watched: this is drawn again when what it is given changes, not each time
    /// anything anywhere in the app does. A list of many agents has one of these in every row.
    private var model: RadioModel { RadioModel.shared }
    let agent: DeskMember

    var body: some View {
        // each in a slot of its own width, so a laptop and a desktop line up down the list
        HStack(spacing: 2) {
            Group {
                if UIImage(named: Marks.tool(agent.harness)) != nil {
                    Image(Marks.tool(agent.harness)).resizable().scaledToFit().frame(width: 13, height: 13)
                } else {
                    Image(systemName: "terminal").font(.system(size: 11, weight: .medium))
                }
            }
            .frame(width: Marks.slot)
            // the core names its computer only when he has several
            if let station = agent.station {
                model.icon(of: station).image.font(.system(size: 12, weight: .medium)).frame(width: Marks.slot)
            }
        }
        .foregroundStyle(Palette.quiet)
        .accessibilityElement().accessibilityLabel([agent.toolName, agent.station.map(model.computerName) ?? ""].filter { !$0.isEmpty }.joined(separator: ", "))
    }
}
/// The header of a line, one way everywhere: who wrote it, and for a message between agents an arrow and who
/// it was written to. Each agent is its badge, its name, and its computer's picture when he has several. A
/// long name is cut short on its one line; the badges and pictures always show.
struct LineHead: View {
    /// Read, never watched: the line it heads draws again as its look changes (`RowLook`).
    private var model: RadioModel { RadioModel.shared }
    let m: ChatMessage
    var size: CGFloat = 13
    var weight: Font.Weight = .semibold
    var colour: Color = Palette.quiet
    var badge: CGFloat = 20

    var body: some View {
        HStack(spacing: 6) {
            Who(who: m.writer, size: size, weight: weight, colour: colour, badge: badge)
            if let reader = m.reader {
                Image(systemName: "arrow.right").font(.system(size: size * 0.8, weight: .semibold)).foregroundStyle(Palette.dim)
                    .accessibilityHidden(true)
                Who(who: reader, size: size, weight: weight, colour: colour, badge: badge)
            }
        }
        .lineLimit(1)
    }

    /// The header as it is read out: each agent by name, its team, and its computer when one is shown.
    static func spoken(_ m: ChatMessage, _ model: RadioModel) -> String {
        m.reader.map { "\(spoken(m.writer, model)) to \(spoken($0, model))" } ?? spoken(m.writer, model)
    }
    /// One agent as it is read out: "airband 1 in airband on Mac mini".
    static func spoken(_ who: ChatWho, _ model: RadioModel) -> String {
        who.name + (who.team.map { " in \($0)" } ?? "") + (who.computer.map { " on \(model.computerName($0))" } ?? "")
    }

    /// One agent in a header: its badge, its name, its team's name after a dot, smaller and grey, and its
    /// computer's picture. On a short line the team's name is cut first, then the agent's; the badge and the
    /// picture always show.
    struct Who: View {
        /// Read, never watched: the line it heads draws again as its look changes (`RowLook`).
        private var model: RadioModel { RadioModel.shared }
        let who: ChatWho
        let size: CGFloat
        let weight: Font.Weight
        let colour: Color
        let badge: CGFloat

        var body: some View {
            HStack(spacing: 5) {
                if !who.badge.isEmpty { Badge(text: who.badge, colour: who.colour, size: badge, agent: who.agent).fixedSize() }
                HStack(spacing: 0) {
                    Text(who.name).font(.system(size: size, weight: weight)).foregroundStyle(colour).truncationMode(.tail).layoutPriority(1)
                    // the core leaves out a team not known, and one the agent is named just as
                    if let team = who.team {
                        Text(" \u{b7} \(team)").font(.system(size: size, weight: .regular)).foregroundStyle(Palette.quiet).truncationMode(.tail)
                    }
                }
                // the core names its computer only when he has several
                if let computer = who.computer {
                    model.icon(of: computer).image.font(.system(size: size - 1, weight: .medium)).foregroundStyle(Palette.quiet).fixedSize()
                        .accessibilityLabel(model.computerName(computer))
                }
            }
        }
    }
}
/// An agent he pinned, in the row of teams: its badge the height of the row, with the dot for what it is doing on
/// its corner.
struct PinnedAgent: View {
    let pin: DeskPin

    var body: some View {
        // a little smaller than a chip, and close together: a row of faces, not of buttons
        Badge(text: pin.badge, colour: pin.colour, size: 34, agent: pin.agent)
            .overlay(alignment: .bottomTrailing) {
                StateDot(state: pin.state).id(pin.state).padding(2.5).background(Palette.ground, in: Circle()).offset(x: 3, y: 3)
            }
            .padding(.horizontal, -2)
    }
}
/// The one-tap pin on an agent's row in the list of his agents: pinned, it is at the top of the view of everyone.
struct PinToggle: View {
    /// The one model, read and not watched: this is drawn again when what it is given changes, not each time
    /// anything anywhere in the app does. A list of many agents has one of these in every row.
    private var model: RadioModel { RadioModel.shared }
    let agent: DeskMember

    var body: some View {
        Button { model.pin(agent.id, !agent.pinned) } label: {
            Image(systemName: agent.pinned ? "pin.fill" : "pin").font(.system(size: 12, weight: .medium))
                .foregroundStyle(agent.pinned ? Palette.ink : Palette.dim)
                .frame(width: Marks.slot + 4, height: 44).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(agent.pinned ? "Unpin \(agent.callsign)" : "Pin \(agent.callsign)").tip(agent.pinned ? "Unpin \(agent.callsign)" : "Pin \(agent.callsign)")
    }
}
/// How many things have been said somewhere he is not looking: a small count. Nothing when there are none.
struct Unread: View {
    /// The highest count written out; past it, it is written with a plus.
    private static let mostWritten: UInt32 = 99
    let count: UInt32

    var body: some View {
        if count > 0 {
            Text(count > Self.mostWritten ? "\(Self.mostWritten)+" : "\(count)").font(.system(size: 11, weight: .bold, design: .rounded)).monospacedDigit()
                .foregroundStyle(Palette.ground).padding(.horizontal, 5).frame(minWidth: 18, minHeight: 18)
                .background(Palette.ink, in: Capsule()).accessibilityHidden(true)
        }
    }
}
/// What a team or an agent is doing, as a dot: green and pulsing while working, amber when waiting on him, gray
/// and still when it has stopped without finishing, an empty ring when it has finished and has nothing on. A
/// state his computer did not give is a broken ring: it is not drawn as any of the others.
struct StateDot: View {
    let state: AgentState
    /// Someone here is at work, whatever else the dot says: a team with a question waiting and an agent busy
    /// is amber with the green ring going.
    var working = false

    private var color: Color {
        switch state {
        case .asking: Palette.ask
        case .working: Palette.signal
        case .stalled: Palette.quiet
        case .idle: Palette.dim
        }
    }

    var body: some View {
        Circle().fill(state == .idle ? Color.clear : color).frame(width: 8, height: 8)
            .overlay {
                if state == .idle { Circle().strokeBorder(Palette.dim, lineWidth: 1.5) }
            }
            .overlay {
                // a layer the system animates (LayerMotion): a screen of teams at work is not redrawn for it
                if state == .working || working { LayerMotion.ring(colour: Palette.signal) }
            }
            .accessibilityHidden(true)
    }
}
/// The mark with a house where the plane is: the same three waves, drawn to the measure of the logo.
struct HomeMark: View {
    var body: some View {
        Canvas { ctx, size in
            let k = size.width / 512
            // the logo's waves: arcs about one centre, a quarter turn wide, opening upwards
            let centre = CGPoint(x: 256 * k, y: 350 * k)
            for radius in [132.0, 214.0, 296.0] {
                var arc = Path()
                arc.addArc(center: centre, radius: radius * 0.88 * k, startAngle: .degrees(-135), endAngle: .degrees(-45), clockwise: false)
                ctx.stroke(arc, with: .color(Palette.signal), style: StrokeStyle(lineWidth: 40 * 0.88 * k, lineCap: .round))
            }
            // the house: a roof and a body, where the plane sits
            var house = Path()
            let (cx, top, w, h) = (256 * k, 300 * k, 104 * k, 104 * k)
            house.move(to: CGPoint(x: cx, y: top))
            house.addLine(to: CGPoint(x: cx + w / 2 + 10 * k, y: top + h * 0.46))
            house.addLine(to: CGPoint(x: cx + w / 2 - 9 * k, y: top + h * 0.46))
            house.addLine(to: CGPoint(x: cx + w / 2 - 9 * k, y: top + h))
            house.addLine(to: CGPoint(x: cx - w / 2 + 9 * k, y: top + h))
            house.addLine(to: CGPoint(x: cx - w / 2 + 9 * k, y: top + h * 0.46))
            house.addLine(to: CGPoint(x: cx - w / 2 - 10 * k, y: top + h * 0.46))
            house.closeSubpath()
            ctx.fill(house, with: .color(Palette.ink))
            ctx.stroke(house, with: .color(Palette.ink), style: StrokeStyle(lineWidth: 8 * k, lineJoin: .round))
        }
        .background(Palette.ground)
    }
}

/// How far along an agent's task list is: a small ring, filled by the share of its tasks that are done.
struct TasksDonut: View {
    let tasks: [AgentTask]
    var side: CGFloat = 16

    /// The share done, from nothing to all of it.
    static func share(_ tasks: [AgentTask]) -> Double {
        tasks.isEmpty ? 0 : Double(tasks.filter { $0.status == .done }.count) / Double(tasks.count)
    }

    var body: some View {
        ZStack {
            Circle().stroke(Palette.dim.opacity(0.6), lineWidth: 2.5)
            Circle().trim(from: 0, to: Self.share(tasks)).stroke(Palette.signal, style: StrokeStyle(lineWidth: 2.5, lineCap: .round)).rotationEffect(.degrees(-90))
        }
        .frame(width: side, height: side)
    }
}

/// An agent's task list, opened from its ring: each task with whether it is done, being done, or still to do.
struct TaskList: View {
    let tasks: [AgentTask]

    static func spoken(_ status: TaskStatus) -> String {
        switch status {
        case .done: "done"
        case .active: "in progress"
        case .todo: "to do"
        }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                ForEach(Array(tasks.enumerated()), id: \.offset) { _, task in
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        switch task.status {
                        case .done: Image(systemName: "checkmark.circle.fill").foregroundStyle(Palette.signal)
                        case .active: Image(systemName: "circle.lefthalf.filled").foregroundStyle(Palette.ink)
                        case .todo: Image(systemName: "circle").foregroundStyle(Palette.dim)
                        }
                        Text(task.title).foregroundStyle(task.status == .done ? Palette.quiet : Palette.ink).fixedSize(horizontal: false, vertical: true)
                    }
                    .font(.system(size: 15))
                    .accessibilityElement(children: .combine).accessibilityLabel("\(task.title), \(Self.spoken(task.status))")
                }
            }
            .padding(18)
        }
        .frame(idealWidth: 300, maxHeight: 420)
        .fixedSize(horizontal: false, vertical: true)
    }
}

/// An agent's ring, as a button that opens its list. Nothing when it keeps no list.
struct TasksButton: View {
    let tasks: [AgentTask]
    // development only: `-airband.devTaskList YES` opens the list at once, for a screenshot
    @State private var open = Dev.flag("devTaskList")

    var body: some View {
        if !tasks.isEmpty {
            Button { open = true } label: {
                // a tap target the height of the row, the ring small inside it
                TasksDonut(tasks: tasks).frame(width: Marks.slot + 4, height: 44).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(tasks.filter { $0.status == .done }.count) of \(tasks.count) tasks done")
            .popover(isPresented: $open) { TaskList(tasks: tasks).presentationCompactAdaptation(.popover).darkPopover() }
        }
    }
}
