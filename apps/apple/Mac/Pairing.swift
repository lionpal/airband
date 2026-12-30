// Pairing on a Mac: there is no camera to point at the code, so where the phone opens its scanner the Mac asks
// for the link `airband pair` prints, pasted. The core takes the link as it takes a scanned one.
import SwiftUI

struct ScanSheet: View {
    @EnvironmentObject var model: RadioModel
    @Environment(\.dismiss) private var dismiss
    var onPaired: (() -> Void)? = nil

    var body: some View {
        VStack(spacing: 18) {
            Words.howToPair(size: 15, colour: Palette.ink)
                .font(.system(size: 16)).multilineTextAlignment(.center).foregroundStyle(Palette.soft)
            Button {
                if model.pairPasted() == nil {
                    dismiss()
                    onPaired?()
                }
            } label: {
                Text(Words.pasteLink).font(.system(size: 16, weight: .semibold)).foregroundStyle(Palette.ground)
                    .padding(.horizontal, 24).frame(minHeight: 44).background(Palette.ink, in: RoundedRectangle(cornerRadius: 12))
            }
            .buttonStyle(.plain)
            .keyboardShortcut("v")
            if let notice = model.notice { NoticeText(notice: notice) }
        }
        .padding(32)
        .frame(width: 440)
        .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        .preferredColorScheme(.dark)
    }
}
