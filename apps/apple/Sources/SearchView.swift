// Search: the agents named with his words, small, and under them the lines of every computer's chat with his
// words in them, newest first. A tap on an agent goes to it. A line of an agent that is
// still there opens its chat at that line; one of an agent that has gone is read here, with what was said
// around it.
import SwiftUI

struct SearchView: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    @State private var words = ""
    /// What the last finished search found, and the words it was for.
    @State private var found: [DeskFound] = []
    @State private var searched = ""
    @State private var searching = false
    /// A found line being opened: its computer is asked for the lines around it.
    @State private var opening: String?
    /// A found line of an agent that has gone, read here.
    @State private var reading: DeskFound?
    @FocusState private var typing: Bool
    /// What he searched for lately, the last first, a line each: kept on this device.
    @AppStorage("search.recent") private var recent = ""
    private var recents: [String] { recent.split(separator: "\n").map(String.init) }

    /// His words were worth keeping: he sent them, opened a line they found, or they are the search he ended
    /// on (he cleared the box or left with it answered). Never what he passed through while typing. The last
    /// first, each once.
    private func keep(_ words: String) {
        let words = Self.asked(words).replacingOccurrences(of: "\n", with: " ")
        guard !words.isEmpty else { return }
        recent = ([words] + recents.filter { $0.caseInsensitiveCompare(words) != .orderedSame }).prefix(8).joined(separator: "\n")
    }

    /// The search he ended on is kept: the words in the box, once they were answered with something found.
    private func keepEnded() {
        if !picked, !found.isEmpty, searched == Self.asked(words) { keep(searched) }
    }
    /// He picked an agent found by name: its name is what was kept, and the part of it he typed is not.
    @State private var picked = false

    /// The agents whose names have his words in them, with their team's colour: the one whose chat last had
    /// something in it first, once the core has said which that is (`order`), and as the list of agents has
    /// them until then.
    private var named: [(colour: UInt8?, agent: DeskMember)] {
        let asked = Self.asked(words)
        guard !asked.isEmpty else { return [] }
        let all = model.view.listed.flatMap { room in room.members.filter { $0.callsign.localizedCaseInsensitiveContains(asked) }.map { (colour: room.colour, agent: $0) } }
        let place = Dictionary(order.enumerated().map { ($1, $0) }, uniquingKeysWith: { a, _ in a })
        let ranked: [(Int, (colour: UInt8?, agent: DeskMember))] = all.enumerated().map { i, found in (place[found.agent.id] ?? order.count + i, found) }
        return ranked.sorted { $0.0 < $1.0 }.map { $0.1 }
    }
    /// The agents found by name, by id, newest first: asked of the core as he types.
    @State private var order: [String] = []

    /// The agents found by name, in a row he can swipe: each a small chip with its badge and name.
    @ViewBuilder private var namedRow: some View {
        let named = named
        if !named.isEmpty {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(named, id: \.agent.id) { colour, agent in
                        Button {
                            // its whole name, whatever part of it he typed: that is what he was looking for
                            picked = true
                            keep(agent.callsign)
                            model.look(agent: agent.id)
                            dismiss()
                        } label: {
                            HStack(spacing: 6) {
                                Badge(text: agent.badge, colour: colour, size: 20, agent: agent.id)
                                Text(agent.callsign).font(.system(size: 14, weight: .medium)).foregroundStyle(Palette.ink).lineLimit(1)
                            }
                            .padding(.horizontal, 10).frame(height: 36).background(Palette.field, in: Capsule())
                        }
                        .buttonStyle(.plain).accessibilityIdentifier("found-agent-" + agent.id)
                    }
                }
                .padding(.horizontal, 14)
            }
            .padding(.bottom, 8)
        }
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.quiet)
                    TextField("Search agents and messages", text: $words)
                        .focused($typing).submitLabel(.search).autocorrectionDisabled()
                        #if os(iOS)
                        .textInputAutocapitalization(.never)
                        #endif
                        .accessibilityIdentifier("search-words")
                        .onSubmit { keep(words) }
                    if searching { ProgressView().controlSize(.small) }
                    if !words.isEmpty {
                        Button { keepEnded(); words = "" } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(Palette.quiet) }
                            .buttonStyle(.plain).accessibilityLabel("Clear")
                    }
                }
                .padding(.horizontal, 12).frame(height: 44).background(Palette.field, in: RoundedRectangle(cornerRadius: 12))
                .padding(.horizontal, 14).padding(.vertical, 10)
                namedRow
                ScrollView {
                    LazyVStack(spacing: 0) {
                        // under the empty box, what he searched for lately: a tap searches for it again
                        if Self.asked(words).isEmpty, !recents.isEmpty {
                            HStack {
                                Text("Recent").font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.quiet)
                                Spacer()
                                Button("Clear") { recent = "" }.font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.quiet).buttonStyle(.plain)
                            }
                            .padding(.horizontal, 16).padding(.top, 6).padding(.bottom, 4)
                            ForEach(recents, id: \.self) { was in
                                Button { words = was; keep(was) } label: {
                                    HStack(spacing: 10) {
                                        Image(systemName: "clock.arrow.circlepath").font(.system(size: 14)).foregroundStyle(Palette.quiet)
                                        Text(was).font(.system(size: 16)).foregroundStyle(Palette.ink).lineLimit(1)
                                        Spacer()
                                    }
                                    .padding(.horizontal, 16).frame(minHeight: 44).contentShape(Rectangle())
                                }
                                .buttonStyle(.plain).accessibilityIdentifier("recent-" + was)
                            }
                        }
                        ForEach(found, id: \.id) { line in
                            Button { open(line) } label: { FoundRow(line: line, opening: opening == line.id) }
                                .buttonStyle(.plain)
                                .accessibilityIdentifier("found-" + line.id)
                            Divider().overlay(Palette.field).padding(.leading, 52)
                        }
                        if found.isEmpty, named.isEmpty, !searching, !searched.isEmpty, searched == Self.asked(words) {
                            Text("Nothing found").font(.system(size: 15)).foregroundStyle(Palette.quiet).padding(.top, 40)
                        }
                    }
                }
                .scrollDismissesKeyboard(.immediately)
            }
            .background(Palette.ground)
            .navigationTitle("Search")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } } }
            .navigationDestination(item: $reading) { line in FoundLines(line: line, words: searched).environmentObject(model) }
        }
        .onAppear { typing = true }
        .onDisappear { keepEnded() }
        // asked a moment after he stops typing, and only the newest asking is shown: one for words he has since
        // changed is dropped when it answers
        .task(id: words) {
            let asked = Self.asked(words)
            guard !asked.isEmpty else {
                (found, searched, searching) = ([], "", false)
                return
            }
            try? await Task.sleep(for: .milliseconds(250))
            guard !Task.isCancelled, let desk = model.desk else { return }
            let ids = named.map(\.agent.id)
            if ids.count > 1 {
                let newest = await Task.detached(priority: .userInitiated) { desk.newestFirst(agents: ids) }.value
                guard !Task.isCancelled else { return }
                order = newest
            }
            searching = true
            let got = await Task.detached(priority: .userInitiated) { desk.search(words: asked) }.value
            guard !Task.isCancelled else { return }
            (found, searched, searching) = (got, asked, false)
        }
    }

    /// His words as they are asked: without the spaces around them.
    static func asked(_ words: String) -> String { words.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// An agent that is still there: its chat, at that line. One that has gone: the line and what was said
    /// around it, here.
    private func open(_ line: DeskFound) {
        guard opening == nil else { return }
        keep(searched)
        if line.ended {
            reading = line
            return
        }
        guard let desk = model.desk else { return }
        opening = line.id
        Task {
            let opened = await Task.detached(priority: .userInitiated) { desk.openFound(id: line.id, computer: line.computer) }.value
            opening = nil
            if opened { dismiss() } else { reading = line }
        }
    }
}

/// When a found line was said: the time alone today, the day with it before, the year too in another year.
enum FoundWhen {
    static func said(_ at: UInt64, now: Date = Date(), calendar: Calendar = .current) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(at) / 1000)
        if calendar.isDate(date, inSameDayAs: now) { return date.formatted(date: .omitted, time: .shortened) }
        if calendar.component(.year, from: date) == calendar.component(.year, from: now) {
            return date.formatted(.dateTime.month(.abbreviated).day().hour().minute())
        }
        return date.formatted(.dateTime.year().month(.abbreviated).day().hour().minute())
    }

    /// What comes before his words in a line, cut so the words themselves are within the lines shown.
    static func lead(_ before: String, most: Int = 70) -> String {
        guard before.count > most else { return before }
        let tail = before.suffix(most)
        // from the start of a word
        let from = tail.firstIndex(of: " ").map { tail.index(after: $0) } ?? tail.startIndex
        return "…" + tail[from...]
    }
}

/// One found line: who said it and where, when, and the line with his words marked.
struct FoundRow: View {
    let line: DeskFound
    var opening = false

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            // drawn as that agent is everywhere else in the app now: its badge, its team's colour, its picture.
            // What the line was found with is for one no computer has any more, and for his own words.
            let now = line.agent.flatMap { RadioModel.shared.badge(of: $0) }
            Badge(text: now?.0 ?? (line.badge.isEmpty ? (line.his ? "me" : "··") : line.badge), colour: now?.1 ?? line.colour, size: 28, agent: line.agent)
                .opacity(line.ended ? 0.55 : 1)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(line.who).font(.system(size: 14, weight: .semibold)).lineLimit(1)
                    if line.ended {
                        Text("ended").font(.system(size: 11, weight: .semibold)).foregroundStyle(Palette.quiet)
                            .padding(.horizontal, 6).padding(.vertical, 2).background(Palette.field, in: Capsule())
                    }
                    Spacer(minLength: 4)
                    if opening { ProgressView().controlSize(.mini) }
                    Text(FoundWhen.said(line.at)).font(.system(size: 12)).foregroundStyle(Palette.quiet).lineLimit(1)
                }
                (Text(FoundWhen.lead(line.before)) + Text(line.found).fontWeight(.bold).foregroundColor(Palette.signal) + Text(line.after))
                    .font(.system(size: 15)).foregroundStyle(Palette.ink.opacity(line.ended ? 0.75 : 1)).lineLimit(3).multilineTextAlignment(.leading)
                    // what he said himself sits in a bubble, as it does in the chat; what an agent said is plain
                    .padding(.horizontal, line.his ? 10 : 0).padding(.vertical, line.his ? 6 : 0)
                    .background { if line.his { RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Palette.field) } }
                if !line.computerName.isEmpty {
                    Text(line.computerName).font(.system(size: 12)).foregroundStyle(Palette.quiet).lineLimit(1)
                }
            }
        }
        .padding(.horizontal, 14).padding(.vertical, 10).frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(line.who)\(line.ended ? ", ended" : ""), \(FoundWhen.said(line.at)): \(line.before)\(line.found)\(line.after)")
    }
}

extension DeskFound: Identifiable {}

/// A found line of an agent that has gone, with what was said around it, to read: there is no chat to open.
struct FoundLines: View {
    @EnvironmentObject var model: RadioModel
    let line: DeskFound
    let words: String
    @State private var lines: [DeskFoundLine]?

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    Text(line.ended ? "This agent has ended\(line.computerName.isEmpty ? "" : " on \(line.computerName)"). This is what was said around that message." : "What was said around that message.")
                        .font(.system(size: 13)).foregroundStyle(Palette.quiet)
                    if let lines {
                        if lines.isEmpty {
                            // its computer could not give the lines around it: the line itself, as it was found
                            said(who: line.who, at: line.at, text: line.before + line.found + line.after, found: true).id(line.id)
                        }
                        ForEach(lines, id: \.id) { l in said(who: l.who, at: l.at, text: l.text, found: l.found).id(l.id) }
                    } else {
                        ProgressView().frame(maxWidth: .infinity).padding(.top, 30)
                    }
                }
                .padding(14)
            }
            .background(Palette.ground)
            .navigationTitle(line.who)
            .task {
                guard lines == nil, let desk = model.desk else { return }
                let (id, computer) = (line.id, line.computer)
                let got = await Task.detached(priority: .userInitiated) { desk.foundLines(id: id, computer: computer) }.value
                lines = got
                // once they are laid out, the line he found is brought into view
                try? await Task.sleep(for: .milliseconds(80))
                proxy.scrollTo(line.id, anchor: .center)
            }
        }
    }

    private func said(who: String, at: UInt64, text: String, found: Bool) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack {
                Text(who).font(.system(size: 13, weight: .semibold))
                Spacer()
                Text(FoundWhen.said(at)).font(.system(size: 12)).foregroundStyle(Palette.quiet)
            }
            Text(text).font(.system(size: 15)).textSelection(.enabled)
        }
        .padding(10).frame(maxWidth: .infinity, alignment: .leading)
        .background(found ? Palette.field : Color.clear, in: RoundedRectangle(cornerRadius: 12))
        .overlay { if found { RoundedRectangle(cornerRadius: 12).stroke(Palette.signal.opacity(0.6), lineWidth: 1) } }
    }
}
