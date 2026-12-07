import AVFoundation
import SwiftUI
import VisionKit

/// The camera, looking for the code `airband pair` shows on the computer, or the one another of his airband apps
/// shows to add a device. Hands back what the code says.
struct CodeScanner: UIViewControllerRepresentable {
    let found: (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(found: found) }

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let scanner = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])], qualityLevel: .balanced, recognizesMultipleItems: false, isHighFrameRateTrackingEnabled: false, isHighlightingEnabled: true)
        scanner.delegate = context.coordinator
        try? scanner.startScanning()
        return scanner
    }

    func updateUIViewController(_ scanner: DataScannerViewController, context: Context) {}

    static func dismantleUIViewController(_ scanner: DataScannerViewController, coordinator: Coordinator) { scanner.stopScanning() }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        let found: (String) -> Void
        private var done = false
        init(found: @escaping (String) -> Void) { self.found = found }

        func dataScanner(_ scanner: DataScannerViewController, didAdd added: [RecognizedItem], allItems: [RecognizedItem]) {
            for item in added {
                // only a pairing code or a code to add a device: anything else in view is left alone
                if case .barcode(let code) = item, let text = code.payloadStringValue, isPairingLink(link: text) || isJoinCode(text: text), !done {
                    done = true
                    found(text)
                }
            }
        }
    }
}

/// Full screen: the camera with one line saying what to point it at, and the link to paste in its place. A
/// pairing link pairs and closes. A code to add a device (scanned, or an invitation pasted) turns this into the
/// adding, drawn as the core says it stands, until it is over.
struct ScanSheet: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    @State private var allowed: Bool?
    @State private var wrong: String?

    var body: some View {
        Group {
            if model.joinUp != nil {
                JoinPage { dismiss() }
            } else {
                camera
            }
        }
        // closed from under it (the first run ending): nothing more is added from here
        .onDisappear {
            if model.joinUp != nil {
                model.desk.joinCancel()
                model.refresh()
            }
        }
    }

    private var camera: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            if allowed == true, DataScannerViewController.isSupported, DataScannerViewController.isAvailable {
                CodeScanner { text in
                    // a code to add a device was scanned: the camera's alone may take one shown by the device to add
                    if isJoinCode(text: text) {
                        _ = model.desk.joinScan(code: text)
                        model.refresh()
                    } else {
                        model.pair(with: text)
                        dismiss()
                    }
                }
                .ignoresSafeArea()
            } else if allowed != nil {
                VStack(spacing: 18) {
                    Text(allowed == true ? "airband can\u{2019}t use the camera here. Paste the link instead." : "airband can\u{2019}t use the camera. Allow it in Settings, or paste the link.")
                        .font(.system(size: 17)).foregroundStyle(.white.opacity(0.8)).multilineTextAlignment(.center)
                    if allowed == false {
                        Button("Open Settings") { UIApplication.shared.open(URL(string: UIApplication.openSettingsURLString)!) }
                            .font(.system(size: 17, weight: .semibold)).foregroundStyle(.white)
                    }
                }
                .padding(40)
            }
        }
        .overlay(alignment: .top) {
            HStack {
                Text("Point at the code airband shows")
                    .font(.system(size: 16, weight: .medium)).foregroundStyle(.white)
                    .padding(.horizontal, 14).padding(.vertical, 9).background(.black.opacity(0.55), in: Capsule())
                Spacer()
                Button { dismiss() } label: {
                    Image(systemName: "xmark").font(.system(size: 15, weight: .bold)).foregroundStyle(.white)
                        .frame(width: 40, height: 40).background(.black.opacity(0.55), in: Circle())
                }
                .buttonStyle(.plain).accessibilityLabel("Close")
            }
            .padding(.horizontal, 16).padding(.top, 10)
        }
        .overlay(alignment: .bottom) {
            // a link sent to the phone: a pairing link, or an invitation from another of his devices
            VStack(spacing: 8) {
                if let wrong { Text(wrong).font(.footnote).foregroundStyle(.red).multilineTextAlignment(.center) }
                Button(Words.pasteLink) {
                    wrong = model.pairPasted()
                    if wrong == nil && model.joinUp == nil { dismiss() }
                }
                .font(.system(size: 15, weight: .medium)).foregroundStyle(.white)
                .padding(.horizontal, 16).frame(minHeight: 44).background(.black.opacity(0.55), in: Capsule())
            }
            .padding(.horizontal, 24).padding(.bottom, 16)
        }
        .preferredColorScheme(.dark)
        .task { allowed = await AVCaptureDevice.requestAccess(for: .video) }
    }
}
