import SwiftUI

/// How each computer was last reached, and the record to copy when something is wrong. All of it is what this
/// phone saw itself and kept. Nothing here is sent anywhere.
struct ConnectionPage: View {
    @EnvironmentObject var model: RadioModel
    @State private var copied = false
    /// How each computer was last reached, as the core says while this page is open.
    private var reach: [DeskReach] { model.view.reach ?? [] }

    var body: some View {
        Form {
            ForEach(reach, id: \.id) { r in
                Section {
                    line("Through the relay", r.relay)
                    line("On this network", r.near)
                } header: {
                    Label(r.computerName, systemImage: model.icon(of: r.id))
                }
            }
            Section {
                Button(copied ? "Copied" : "Copy the connection record") {
                    UIPasteboard.general.string = model.diagnostics()
                    copied = true
                }
            } footer: {
                Text("Failed requests and sends, with times. None of your messages are in it, and it stays on this phone.")
            }
        }
        .navigationTitle("Connection").navigationBarTitleDisplayMode(.inline)
        .onAppear { model.desk.connectionOpen(open: true); model.refresh() }
        .onDisappear { model.desk.connectionOpen(open: false); model.refresh() }
    }

    private func line(_ title: String, _ last: String?) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title)
            Text(last ?? "No failures on record").font(.footnote).foregroundStyle(.secondary)
        }
    }
}
