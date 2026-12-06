import SwiftUI

/// A call an agent asks leave to make, drawn as the call itself and never as its input in JSON: what the line
/// says (what it wants, and the question or how it ended), then the call in a panel of its own.
/// - A message to another agent: its writer, an arrow and the agent it is written to, then the words.
/// - Files sent to him: each by its name, then the caption.
/// - Another of airband's own tools: its sentence, and the words it carries.
/// - Any other tool: its title over its arguments, folded past a few with the way to see them all.
/// Every word on it is the core's (`ChatCall`); open or answered, the same card.
struct CallCard: View {
    let m: ChatMessage
    let call: ChatCall
    /// The size of what the line says: an open question stands out, one answered sits back.
    var size: CGFloat = 16
    var weight: Font.Weight = .regular
    var colour: Color = Palette.soft
    /// Room kept at the right of what the line says, for the buttons in an open card's corner.
    var saidInset: CGFloat = 0
    @State private var allRows = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(Prose.inline(call.said, size: size)).font(.system(size: size, weight: weight)).foregroundStyle(colour)
                .lineSpacing(2).multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
                .fixedSize(horizontal: false, vertical: true).padding(.trailing, saidInset)
            panel
        }
    }

    @ViewBuilder private var panel: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let reader = call.reader {
                HStack(spacing: 6) {
                    LineHead.Who(who: m.writer, size: 13, weight: .semibold, colour: Palette.quiet, badge: 18)
                    Image(systemName: "arrow.right").font(.system(size: 10.4, weight: .semibold)).foregroundStyle(Palette.dim)
                        .accessibilityLabel("to")
                    LineHead.Who(who: reader, size: 13, weight: .semibold, colour: Palette.quiet, badge: 18)
                }
                .lineLimit(1)
            } else if !call.files.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(call.files.indices, id: \.self) { i in
                        Label { Text(call.files[i]).lineLimit(1).truncationMode(.middle) } icon: { Image(systemName: "doc.fill") }
                            .font(.system(size: 14, weight: .medium)).foregroundStyle(Palette.soft)
                            .padding(.horizontal, 10).frame(minHeight: 34, alignment: .leading)
                            .background(Palette.field, in: RoundedRectangle(cornerRadius: 10))
                    }
                }
            } else if let sentence = call.sentence {
                Text(Prose.inline(sentence, size: 15)).font(.system(size: 15, weight: .medium)).foregroundStyle(Palette.ink)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                Text(call.title).font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.quiet).lineLimit(1)
            }
            if let text = call.text, !text.isEmpty {
                Text(Prose.inline(text, size: 15)).font(.system(size: 15)).foregroundStyle(Palette.ink)
                    .lineSpacing(2).multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
            }
            if !call.rows.isEmpty { rows }
        }
        .padding(12).frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.raised.opacity(0.6), in: RoundedRectangle(cornerRadius: 14))
    }

    /// A tool's arguments, each its key over its value, past `folded` a tap away.
    @ViewBuilder private var rows: some View {
        let shown = allRows ? call.rows.count : min(call.rows.count, Int(call.folded))
        VStack(alignment: .leading, spacing: 6) {
            ForEach(0..<shown, id: \.self) { i in
                let row = call.rows[i]
                VStack(alignment: .leading, spacing: 1) {
                    Text(row.key).font(.system(size: 12, weight: .semibold)).foregroundStyle(Palette.quiet)
                    Text(row.cut ? row.value + "\u{2026}" : row.value).font(.system(size: 14)).foregroundStyle(Palette.ink)
                        .lineLimit(row.cut ? 1 : 3).truncationMode(.tail)
                }
                .accessibilityElement(children: .combine)
            }
            if call.rows.count > Int(call.folded) {
                Button { withAnimation(.snappy(duration: 0.25)) { allRows.toggle() } } label: {
                    Label(allRows ? "Show less" : "Show all", systemImage: allRows ? "chevron.up" : "chevron.down")
                        .font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.soft).frame(minHeight: 32)
                }
                .buttonStyle(.plain)
            }
        }
    }
}

extension ChatMessage {
    /// The call this line asks leave to make, when it is one. In development `-airband.devCall agent|files|start|tool`
    /// draws the demo's request for leave as that kind of call, for a screenshot.
    var shownCall: ChatCall? {
        #if DEBUG
        if call == nil, permission || text.hasPrefix("Wants to run"), let kind = Dev.text("devCall") {
            let samples: [String: (String?, String, String)] = [
                "agent": ("airband", "send_to_agent", #"{"to":"shop 2","text":"Run the **checkout** tests on `main` and tell me what fails."}"#),
                "files": ("airband", "send_to_user", #"{"files":["/tmp/shots/checkout.png","/tmp/shots/cart.png"],"caption":"The new checkout, before and after."}"#),
                "start": ("airband", "start_agent", #"{"team":"shop","computer":"studio","text":"Look at the failing **checkout** test."}"#),
                "tool": ("linear", "create_issue", #"{"team":"SHOP","title":"Checkout button does nothing on Safari","priority":2,"labels":["bug","web"],"description":"Tapping Pay on Safari 19 shows no error and no network request. Seen on two phones.","assignee":"me"}"#),
            ]
            if let (server, tool, input) = samples[kind], var made = callCard(server: server, tool: tool, input: input) {
                if !open { made.said = made.said.replacingOccurrences(of: " Allow?", with: " Allowed on your phone.") }
                return made
            }
        }
        #endif
        return call
    }
}
