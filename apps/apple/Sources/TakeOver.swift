import SwiftUI

extension DeskMember {
    /// The line its row shows while a take-over he asked for is under way, or why it failed.
    var takingOverLine: String? {
        switch takingOver {
        case .taking: "Taking over\u{2026}"
        case .failed(let why): why
        case nil: nil
        }
    }
    /// A take-over he asked for is under way: it is not asked for again meanwhile.
    var beingTakenOver: Bool { if case .taking = takingOver { true } else { false } }
}

extension View {
    /// Asks before an agent he started in a terminal is taken over, and takes it over when he says so.
    func takeOverAlert(_ agent: Binding<DeskMember?>) -> some View {
        modifier(TakeOverAlert(agent: agent))
    }
}
extension View {
    /// Asks before what an agent is doing is stopped, naming it and its computer, whichever button asked: the
    /// core holds the question (`view.stopping`).
    func stopAlert() -> some View { modifier(StopAlert()) }
}
struct StopAlert: ViewModifier {
    @EnvironmentObject var model: RadioModel
    /// The question he has just answered, until the core has let it go: it is not put to him twice.
    @State private var answered: DeskStopAsk?
    func body(content: Content) -> some View {
        let asking = model.view.stopping.flatMap { $0 == answered ? nil : $0 }
        content.alert(asking?.title ?? "", isPresented: Binding(get: { asking != nil }, set: { _ in })) {
            Button("Stop", role: .destructive) { answered = asking; model.confirmStop() }
            Button("Cancel", role: .cancel) { answered = asking; model.cancelStop() }
        } message: {
            Text(asking?.line ?? "")
        }
        .onChange(of: model.view.stopping) { _, now in if now == nil { answered = nil } }
    }
}
/// The question put before a take-over, in one place: what it means, and the two answers.
struct TakeOverAlert: ViewModifier {
    @EnvironmentObject var model: RadioModel
    @Binding var agent: DeskMember?
    func body(content: Content) -> some View {
        content.alert("Take over \(agent?.callsign ?? "")?", isPresented: $agent.isSet()) {
            Button("Take over") {
                if let agent { model.takeOver(agent) }
                agent = nil
            }
            Button("Cancel", role: .cancel) { agent = nil }
        } message: {
            Text("Its terminal session ends and airband carries on the same conversation.")
        }
    }
}
