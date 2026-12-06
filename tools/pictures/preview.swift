// Draws marks side by side, large and at the sizes the app uses, to check the app's own symbols against SF's.
//   swift preview.swift <bundle with Assets.car> <out.png> sf:star asset:face.cat ...
import AppKit

let args = CommandLine.arguments
let bundle = Bundle(path: args[1])!
let marks = args.dropFirst(3).map { a -> (String, Bool) in
    let parts = a.split(separator: ":", maxSplits: 1).map(String.init)
    return (parts[1], parts[0] == "asset")
}
let perRow = 12
let sizes: [(CGFloat, CGFloat)] = [(60, 90), (24, 40), (12, 22)]  // point size, row height
let cell: CGFloat = 96
let block = sizes.reduce(0) { $0 + $1.1 } + 16
let rows = (marks.count + perRow - 1) / perRow
let W = Int(cell) * perRow + 20, H = Int(block) * rows + 20
let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: W, pixelsHigh: H, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
NSColor.white.setFill(); NSRect(x: 0, y: 0, width: W, height: H).fill()
for (i, (name, own)) in marks.enumerated() {
    let col = i % perRow, row = i / perRow
    var top = CGFloat(H) - 10 - CGFloat(row) * block
    for (pt, rowH) in sizes {
        let base = top - rowH + 8
        let cfg = NSImage.SymbolConfiguration(pointSize: pt, weight: .regular)
        let raw = own ? bundle.image(forResource: name) : NSImage(systemSymbolName: name, accessibilityDescription: nil)
        guard let im = raw?.withSymbolConfiguration(cfg) else { print("missing", name); top -= rowH; continue }
        let x = 10 + CGFloat(col) * cell + (cell - im.size.width) / 2
        NSColor(white: 0.85, alpha: 1).setFill(); NSRect(x: 10 + CGFloat(col) * cell, y: base, width: cell - 6, height: 0.5).fill()
        im.draw(in: NSRect(x: x, y: base - im.alignmentRect.origin.y, width: im.size.width, height: im.size.height))
        top -= rowH
    }
}
NSGraphicsContext.restoreGraphicsState()
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: args[2]))
