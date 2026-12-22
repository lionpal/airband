import SwiftUI

/// A computer's row in Settings: its name, and the picture it is drawn with, which opens a grid to pick another.
struct PicturePicker: View {
    let computer: DeskComputer
    let pick: (ComputerPicture) -> Void
    @State private var open = false

    var body: some View {
        Button { open = true } label: {
            HStack(spacing: 8) {
                Text(computer.name).foregroundStyle(.primary)
                Spacer(minLength: 8)
                RadioModel.glyph(computer.picture).image.font(.system(size: 17)).foregroundStyle(.secondary)
                Image(systemName: "chevron.up.chevron.down").font(.system(size: 11, weight: .semibold)).foregroundStyle(.tertiary)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(computer.name)
        .accessibilityValue(RadioModel.pictures.first { $0.picture == computer.picture }?.name ?? "")
        .popover(isPresented: $open) {
            PictureGrid(chosen: computer.picture) { picture in
                pick(picture)
                open = false
            }
            .presentationCompactAdaptation(.popover).darkPopover()
        }
    }
}

/// Every picture a computer can have, in one grid: computers, then the fun ones, as the core lists them; the one it
/// has ringed.
struct PictureGrid: View {
    let chosen: ComputerPicture
    let pick: (ComputerPicture) -> Void

    private static let cell: CGFloat = 44
    private static let gap: CGFloat = 6
    private static let perRow = 6
    private static let pad: CGFloat = 14
    private let columns = Array(repeating: GridItem(.fixed(cell), spacing: gap), count: perRow)

    var body: some View {
        ScrollView {
            LazyVGrid(columns: columns, alignment: .leading, spacing: Self.gap) {
                ForEach(RadioModel.pictures, id: \.picture) { p in cell(p) }
            }
            .padding(Self.pad)
        }
        .frame(width: Self.cell * CGFloat(Self.perRow) + Self.gap * CGFloat(Self.perRow - 1) + Self.pad * 2)
        .frame(idealHeight: 470)
    }

    private func cell(_ p: PictureChoice) -> some View {
        let picked = p.picture == chosen
        return Button { pick(p.picture) } label: {
            RadioModel.glyph(p.picture).image.font(.system(size: 22))
                .frame(width: Self.cell, height: Self.cell)
                .overlay { if picked { Circle().strokeBorder(.tint, lineWidth: 2) } }
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .help(p.name)
        .accessibilityLabel(p.name)
        .accessibilityAddTraits(picked ? .isSelected : [])
    }
}
