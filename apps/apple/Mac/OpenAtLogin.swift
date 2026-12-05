// airband opening by itself when he logs in to his Mac: off until he turns it on in Settings. The system keeps
// the choice (Login Items in System Settings), so what the switch shows is read from it.
import ServiceManagement
import SwiftUI

struct OpenAtLogin: View {
    @State private var on = SMAppService.mainApp.status == .enabled

    var body: some View {
        Toggle("Open at login", isOn: Binding(get: { on }, set: { want in
            if want { try? SMAppService.mainApp.register() } else { try? SMAppService.mainApp.unregister() }
            // as the system has it now: one it refused stays off
            on = SMAppService.mainApp.status == .enabled
        }))
        .onAppear { on = SMAppService.mainApp.status == .enabled }
    }
}
