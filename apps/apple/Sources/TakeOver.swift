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
