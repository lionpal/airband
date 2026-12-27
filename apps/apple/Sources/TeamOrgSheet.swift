// Org & comms for one team: who can reach you directly, shared role groups with a designated manager for
// questions/approvals and allowed peer channels, and per-agent overrides.
import SwiftUI

struct TeamOrgSheet: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    let room: DeskRoom

    @State private var loading = true
    @State private var saving = false
    @State private var problem: String?
    @State private var defaultGroup: String?
    @State private var groups: [DeskOrgGroup] = []
    @State private var agents: [DeskOrgAgent] = []
    @State private var known: [DeskOrgCandidate] = []
    @State private var newLeadName = ""
    @State private var newGroupName = ""
    @State private var newOverrideName = ""
    @State private var extraChannel: [String: String] = [:]

    /// Agents who are top-level leads or specialists (no manager, can reach you).
    private var topLevelIndices: [Int] {
        agents.indices.filter { agents[$0].reportsTo == nil && agents[$0].group == nil && agents[$0].canPingUser != false }
    }

    /// Individual agent entries that belong to a group, report to a manager, or have custom channel/ping rules.
    private var overrideIndices: [Int] {
        agents.indices.filter { !(agents[$0].reportsTo == nil && agents[$0].group == nil && agents[$0].canPingUser != false) }
    }

    /// All agent names offered as managers (top-level entries + live agents in this team).
    private var managerChoices: [String] {
        var names: [String] = []
        for idx in topLevelIndices {
            let n = agents[idx].name.trimmingCharacters(in: .whitespacesAndNewlines)
            if !n.isEmpty && !names.contains(where: { $0.caseInsensitiveCompare(n) == .orderedSame }) { names.append(n) }
        }
        for c in known {
            let n = c.name.trimmingCharacters(in: .whitespacesAndNewlines)
            if !n.isEmpty && !names.contains(where: { $0.caseInsensitiveCompare(n) == .orderedSame }) { names.append(n) }
        }
        return names
    }

    /// All agent and group names offered as `can_talk_to` chips.
    private var channelChoices: [String] {
        var names = managerChoices
        for g in groups {
            let n = g.name.trimmingCharacters(in: .whitespacesAndNewlines)
            if !n.isEmpty && !names.contains(where: { $0.caseInsensitiveCompare(n) == .orderedSame }) { names.append(n) }
        }
        for a in agents {
            let n = a.name.trimmingCharacters(in: .whitespacesAndNewlines)
            if !n.isEmpty && !names.contains(where: { $0.caseInsensitiveCompare(n) == .orderedSame }) { names.append(n) }
        }
        return names
    }

    private func agentRole(_ idx: Int) -> Binding<String> {
        Binding(
            get: { idx < agents.count ? agents[idx].role : "" },
            set: { if idx < agents.count { agents[idx].role = $0 } }
        )
    }

    private func groupRole(_ idx: Int) -> Binding<String> {
        Binding(
            get: { idx < groups.count ? groups[idx].role : "" },
            set: { if idx < groups.count { groups[idx].role = $0 } }
        )
    }

    private func groupCanPing(_ idx: Int) -> Binding<Bool> {
        Binding(
            get: { idx < groups.count ? groups[idx].canPingUser : false },
            set: { if idx < groups.count { groups[idx].canPingUser = $0 } }
        )
    }

    private func load() {
        loading = true
        problem = nil
        model.teamOrg(room: room.id) { got, wrong in
            loading = false
            if let wrong { problem = wrong; return }
            guard let got else { return }
            defaultGroup = got.defaultGroup
            groups = got.groups
            agents = got.agents
            known = got.knownAgents
        }
    }

    private func save() {
        saving = true
        problem = nil
        let payload = DeskTeamOrg(
            team: room.name,
            defaultGroup: defaultGroup,
            groups: groups.filter { !$0.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty },
            agents: agents.filter { !$0.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty },
            knownAgents: []
        )
        model.saveTeamOrg(room: room.id, org: payload) { wrong in
            saving = false
            if let wrong { problem = wrong; return }
            dismiss()
        }
    }

    private func addTopLevel(_ raw: String) {
        let name = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        if let idx = agents.firstIndex(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) {
            agents[idx].reportsTo = nil
            agents[idx].group = nil
            agents[idx].canPingUser = true
        } else {
            agents.append(DeskOrgAgent(name: name, role: "", group: nil, reportsTo: nil, canTalkTo: [], canPingUser: true))
        }
        newLeadName = ""
    }

    private func addGroup(_ raw: String) {
        let name = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty, !groups.contains(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) else { return }
        let lead = managerChoices.first
        groups.append(DeskOrgGroup(name: name, role: "", reportsTo: lead, canTalkTo: [], canPingUser: lead == nil))
        newGroupName = ""
    }

    private func addOverride(_ raw: String) {
        let name = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        if !agents.contains(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) {
            let group = groups.first?.name
            let lead = group == nil ? managerChoices.first : nil
            agents.append(DeskOrgAgent(name: name, role: "", group: group, reportsTo: lead, canTalkTo: [], canPingUser: false))
        }
        newOverrideName = ""
    }

    private func toggleChannel(_ name: String, in list: inout [String]) {
        if let at = list.firstIndex(where: { $0.caseInsensitiveCompare(name) == .orderedSame }) {
            list.remove(at: at)
        } else {
            list.append(name)
        }
    }

    var body: some View {
        NavigationStack {
            Group {
                if loading {
                    VStack(spacing: 12) {
                        ProgressView().tint(Palette.quiet)
                        Text("Loading org…").font(.subheadline).foregroundStyle(Palette.quiet)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 22) {
                            if let problem {
                                HStack(spacing: 10) {
                                    Text(problem).font(.subheadline).foregroundStyle(Palette.ask)
                                    Spacer()
                                    Button("Retry") { load() }.font(.subheadline.weight(.semibold)).foregroundStyle(Palette.ink)
                                }
                                .padding(12)
                                .background(Palette.card, in: RoundedRectangle(cornerRadius: 12))
                            }

                            leadsSection
                            groupsSection
                            overridesSection
                        }
                        .padding(16)
                    }
                }
            }
            .darkPage()
            .navigationTitle("Org & comms")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    if saving {
                        ProgressView().controlSize(.small)
                    } else {
                        Button("Save") { save() }.fontWeight(.semibold).disabled(loading)
                    }
                }
            }
        }
        #if os(macOS)
        .frame(minWidth: 520, minHeight: 540)
        #endif
        .onAppear { load() }
    }

    // MARK: Leads & specialists

    private var leadsSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Leads & specialists").font(.headline)
            Text("Direct to you. Can answer worker questions, approve worker tools, and edit this team\u{2019}s org.")
                .font(.footnote).foregroundStyle(Palette.quiet)

            ForEach(topLevelIndices, id: \.self) { idx in
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text(agents[idx].name).font(.subheadline.weight(.semibold))
                        Spacer()
                        Button { agents.remove(at: idx) } label: {
                            Image(systemName: "xmark.circle.fill").foregroundStyle(Palette.quiet)
                        }
                        .buttonStyle(.plain)
                    }
                    TextField("Role (1 line, e.g. coordinates builds and approvals)", text: agentRole(idx))
                        .font(.subheadline)
                        .padding(10)
                        .background(Palette.field, in: RoundedRectangle(cornerRadius: 10))
                }
                .padding(12)
                .background(Palette.card, in: RoundedRectangle(cornerRadius: 14))
            }

            let unpicked = known.filter { c in
                !topLevelIndices.contains(where: { agents[$0].name.caseInsensitiveCompare(c.name) == .orderedSame })
            }
            if !unpicked.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(unpicked, id: \.name) { c in
                            Button { addTopLevel(c.name) } label: {
                                Label(c.name, systemImage: "plus")
                                    .font(.caption.weight(.medium))
                                    .padding(.horizontal, 10).padding(.vertical, 6)
                                    .background(Palette.field, in: Capsule())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }

            HStack(spacing: 8) {
                TextField("Add lead or specialist by name", text: $newLeadName)
                    .font(.subheadline)
                    .padding(10)
                    .background(Palette.field, in: RoundedRectangle(cornerRadius: 10))
                    #if os(iOS)
                    .textInputAutocapitalization(.never)
                    #endif
                    .autocorrectionDisabled()
                Button("Add") { addTopLevel(newLeadName) }
                    .font(.subheadline.weight(.semibold))
                    .padding(.horizontal, 14).padding(.vertical, 9)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 10))
                    .disabled(newLeadName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
    }

    // MARK: Groups

    private var groupsSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Groups").font(.headline)
            Text("Workers in a group send reports, questions, and approvals to their manager, and can only message who you allow.")
                .font(.footnote).foregroundStyle(Palette.quiet)

            ForEach(groups.indices, id: \.self) { idx in
                groupCard(idx)
            }

            HStack(spacing: 8) {
                TextField("New group name (e.g. worlds)", text: $newGroupName)
                    .font(.subheadline)
                    .padding(10)
                    .background(Palette.field, in: RoundedRectangle(cornerRadius: 10))
                    #if os(iOS)
                    .textInputAutocapitalization(.never)
                    #endif
                    .autocorrectionDisabled()
                Button("Add group") { addGroup(newGroupName) }
                    .font(.subheadline.weight(.semibold))
                    .padding(.horizontal, 14).padding(.vertical, 9)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 10))
                    .disabled(newGroupName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
    }

    private func groupCard(_ idx: Int) -> some View {
        let g = groups[idx]
        let isDefault = defaultGroup?.caseInsensitiveCompare(g.name) == .orderedSame
        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(g.name).font(.subheadline.weight(.semibold))
                Spacer()
                Button {
                    if isDefault { defaultGroup = nil }
                    groups.remove(at: idx)
                } label: {
                    Image(systemName: "trash").font(.footnote).foregroundStyle(Palette.quiet)
                }
                .buttonStyle(.plain)
            }

            TextField("Role (1 line)", text: groupRole(idx))
                .font(.subheadline)
                .padding(10)
                .background(Palette.field, in: RoundedRectangle(cornerRadius: 10))

            Toggle("Default for unassigned chats", isOn: Binding(
                get: { isDefault },
                set: { on in defaultGroup = on ? groups[idx].name : (isDefault ? nil : defaultGroup) }
            ))
            .font(.subheadline)

            HStack {
                Text("Manager (questions & approvals)").font(.subheadline).foregroundStyle(Palette.soft)
                Spacer()
                Picker("Manager", selection: Binding(
                    get: { groups[idx].reportsTo ?? "" },
                    set: { chosen in
                        let next = chosen.isEmpty ? nil : chosen
                        let had = groups[idx].reportsTo != nil
                        groups[idx].reportsTo = next
                        if next != nil && !had { groups[idx].canPingUser = false }
                    }
                )) {
                    Text("None (you)").tag("")
                    ForEach(managerChoices, id: \.self) { name in
                        Text(name).tag(name)
                    }
                }
                .labelsHidden()
            }

            Toggle("Can ping you directly", isOn: groupCanPing(idx))
                .font(.subheadline)

            VStack(alignment: .leading, spacing: 6) {
                Text("Can message").font(.caption.weight(.semibold)).foregroundStyle(Palette.quiet)
                let choices = channelChoices.filter { $0.caseInsensitiveCompare(g.name) != .orderedSame }
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        if let lead = g.reportsTo, !lead.isEmpty {
                            Text("\(lead) (manager)")
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, 10).padding(.vertical, 6)
                                .background(Palette.signal.opacity(0.22), in: Capsule())
                                .foregroundStyle(Palette.signal)
                        }
                        ForEach(choices, id: \.self) { name in
                            if g.reportsTo?.caseInsensitiveCompare(name) != .orderedSame {
                                let on = g.canTalkTo.contains(where: { $0.caseInsensitiveCompare(name) == .orderedSame })
                                Button { toggleChannel(name, in: &groups[idx].canTalkTo) } label: {
                                    Text(name)
                                        .font(.caption.weight(on ? .semibold : .medium))
                                        .padding(.horizontal, 10).padding(.vertical, 6)
                                        .background(on ? Palette.ink : Palette.field, in: Capsule())
                                        .foregroundStyle(on ? Palette.ground : Palette.ink)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }
                let extras = g.canTalkTo.filter { t in
                    !choices.contains(where: { $0.caseInsensitiveCompare(t) == .orderedSame })
                        && g.reportsTo?.caseInsensitiveCompare(t) != .orderedSame
                }
                if !extras.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(extras, id: \.self) { name in
                                Button { toggleChannel(name, in: &groups[idx].canTalkTo) } label: {
                                    Label(name, systemImage: "xmark")
                                        .font(.caption.weight(.semibold))
                                        .padding(.horizontal, 10).padding(.vertical, 6)
                                        .background(Palette.ink, in: Capsule())
                                        .foregroundStyle(Palette.ground)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }
                HStack(spacing: 8) {
                    TextField("Add allowed agent or group name", text: Binding(
                        get: { extraChannel[g.name] ?? "" },
                        set: { extraChannel[g.name] = $0 }
                    ))
                    .font(.caption)
                    .padding(8)
                    .background(Palette.field, in: RoundedRectangle(cornerRadius: 8))
                    #if os(iOS)
                    .textInputAutocapitalization(.never)
                    #endif
                    .autocorrectionDisabled()
                    Button("Add") {
                        let typed = (extraChannel[g.name] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                        guard !typed.isEmpty else { return }
                        if !groups[idx].canTalkTo.contains(where: { $0.caseInsensitiveCompare(typed) == .orderedSame }) {
                            groups[idx].canTalkTo.append(typed)
                        }
                        extraChannel[g.name] = ""
                    }
                    .font(.caption.weight(.semibold))
                    .padding(.horizontal, 10).padding(.vertical, 7)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 8))
                }
            }
        }
        .padding(12)
        .background(Palette.card, in: RoundedRectangle(cornerRadius: 14))
    }

    // MARK: Individual overrides

    private var overridesSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Individual rules").font(.headline)
            Text("Place a specific agent into a group or give it its own manager and channels.")
                .font(.footnote).foregroundStyle(Palette.quiet)

            ForEach(overrideIndices, id: \.self) { idx in
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text(agents[idx].name).font(.subheadline.weight(.semibold))
                        Spacer()
                        Button { agents.remove(at: idx) } label: {
                            Image(systemName: "xmark.circle.fill").foregroundStyle(Palette.quiet)
                        }
                        .buttonStyle(.plain)
                    }
                    TextField("Role (1 line)", text: agentRole(idx))
                        .font(.subheadline)
                        .padding(10)
                        .background(Palette.field, in: RoundedRectangle(cornerRadius: 10))
                    if !groups.isEmpty {
                        HStack {
                            Text("Group").font(.subheadline).foregroundStyle(Palette.soft)
                            Spacer()
                            Picker("Group", selection: Binding(
                                get: { agents[idx].group ?? "" },
                                set: { agents[idx].group = $0.isEmpty ? nil : $0 }
                            )) {
                                Text("None").tag("")
                                ForEach(groups, id: \.name) { g in Text(g.name).tag(g.name) }
                            }
                            .labelsHidden()
                        }
                    }
                    HStack {
                        Text("Manager override").font(.subheadline).foregroundStyle(Palette.soft)
                        Spacer()
                        Picker("Manager", selection: Binding(
                            get: { agents[idx].reportsTo ?? "" },
                            set: { agents[idx].reportsTo = $0.isEmpty ? nil : $0 }
                        )) {
                            Text("From group / none").tag("")
                            ForEach(managerChoices, id: \.self) { name in Text(name).tag(name) }
                        }
                        .labelsHidden()
                    }
                    Toggle("Can ping you directly", isOn: Binding(
                        get: { agents[idx].canPingUser ?? false },
                        set: { agents[idx].canPingUser = $0 }
                    ))
                    .font(.subheadline)
                }
                .padding(12)
                .background(Palette.card, in: RoundedRectangle(cornerRadius: 14))
            }

            HStack(spacing: 8) {
                TextField("Add agent rule by name", text: $newOverrideName)
                    .font(.subheadline)
                    .padding(10)
                    .background(Palette.field, in: RoundedRectangle(cornerRadius: 10))
                    #if os(iOS)
                    .textInputAutocapitalization(.never)
                    #endif
                    .autocorrectionDisabled()
                Button("Add") { addOverride(newOverrideName) }
                    .font(.subheadline.weight(.semibold))
                    .padding(.horizontal, 14).padding(.vertical, 9)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 10))
                    .disabled(newOverrideName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
    }
}
