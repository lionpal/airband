// The tray of what he attached, above the composer.
import AVFoundation
import PDFKit
import QuickLook
import SwiftUI
#if os(iOS)
import UIKit
#endif

/// What he has attached, above the bar: each with its picture, a ring that fills as it reaches his computer, and
/// a cross to take it off again. An arrow sends them even while the upload is in progress.
struct Tray: View {
    @EnvironmentObject var model: RadioModel
    /// Its own send button: for sending the files with nothing said. Hidden while he is talking or typing, when
    /// the one send button is the microphone's or the text box's and takes the files along.
    var sends = true
    @State private var trimming: TrayItem?
    /// The photo he opened full screen, to draw on.
    @State private var viewing: TrayItem?

    var body: some View {
        HStack(spacing: 10) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 10) {
                    ForEach(model.tray) { item in
                        TrayEntry(item: item, upload: model.view.uploads.first { $0.id == item.attachment })
                            .transition(.scale(scale: 0.6).combined(with: .opacity))
                            // one not downloaded is tried again; one that did not go says why; a video opens to
                            // be watched and trimmed, a photo to be seen full screen and drawn on (drawn on, one
                            // that did not go is given its way again)
                            .onTapGesture {
                                if item.retries { return model.getAgain(item) }
                                if let why = item.why ?? model.view.uploads.first(where: { $0.id == item.attachment })?.why { model.notice = .error(why) }
                                if item.source != nil { trimming = item } else if item.photo != nil { viewing = item }
                            }
                            .accessibilityAddTraits(item.source != nil || item.photo != nil || item.retries ? .isButton : [])
                            .accessibilityHint(item.retries ? "Try again" : item.source != nil ? "Watch and trim" : item.photo != nil ? "Opens it" : "")
                    }
                }
                .padding(.leading, 16).padding(.vertical, 8)
            }
            .scrollClipDisabled()
            .fullScreenCover(item: $viewing) { item in
                if let photo = item.photo {
                    MarkupScreen(path: photo.path, close: { viewing = nil }) { drawn in model.markUp(item, with: drawn) }
                        .environmentObject(model)
                }
            }
            // send them with nothing said: "look at this"
            if sends {
                Button { model.send("") } label: {
                    Image(systemName: "arrow.up").font(.system(size: 19, weight: .bold)).foregroundStyle(Palette.goWords(model.trayReady))
                        .frame(width: 46, height: 46).background(Palette.goFill(model.trayReady), in: Circle())
                }
                .buttonStyle(.plain).disabled(!model.trayReady).padding(.trailing, 16)
                .accessibilityLabel("Send what is attached").tip("Send what is attached").accessibilityHint(model.trayReady ? "" : "Check the attachments before sending")
            }
        }
        .animation(.spring(response: 0.32, dampingFraction: 0.8), value: model.tray)
        .fullScreenCover(item: $trimming) { item in
            if let source = item.source { TrimView(source: source, kept: item.kept) { range in model.trim(item, to: range) } }
        }
    }
}

/// One thing in the tray: a file sent as it is by its chip, anything else by its picture.
private struct TrayEntry: View {
    let item: TrayItem
    let upload: DeskUpload?
    var body: some View {
        if let file = item.file { TrayFile(item: item, file: file, upload: upload) } else { TrayThumb(item: item, upload: upload) }
    }
}

/// How far one thing in the tray has got, over it: a ring that fills as it reaches his computer, a spinner while
/// the phone still makes it ready, a warning when it did not go. Nothing once it is there.
private struct TrayProgress: View {
    let item: TrayItem
    let upload: DeskUpload?
    var side: CGFloat = 30
    private var failed: Bool { item.failed || upload?.state == .failed }

    var body: some View {
        if upload?.state == .ready {
            EmptyView()
        } else if item.retries {
            Image(systemName: "arrow.clockwise").font(.system(size: side * 0.66, weight: .bold)).foregroundStyle(Palette.ink)
        } else if failed {
            Image(systemName: "exclamationmark.triangle.fill").font(.system(size: side * 0.66, weight: .semibold)).foregroundStyle(Palette.ask)
        } else if let progress = upload?.part {
            ZStack {
                Circle().stroke(.white.opacity(0.25), lineWidth: 3)
                Circle().trim(from: 0, to: max(0.04, progress)).stroke(.white, style: StrokeStyle(lineWidth: 3, lineCap: .round))
                    .rotationEffect(.degrees(-90)).animation(.linear(duration: 0.25), value: progress)
            }
            .frame(width: side, height: side)
        } else {
            ProgressView().tint(.white)
        }
    }
}

/// The cross on a thing in the tray that takes it off again.
private struct TrayRemove: View {
    @EnvironmentObject var model: RadioModel
    let item: TrayItem
    var body: some View {
        Button { model.detach(item) } label: {
            RoundIcon("xmark", side: 22, glyph: 10, weight: .heavy).foregroundStyle(Palette.ink)
                .overlay(Circle().strokeBorder(Palette.ground, lineWidth: 2))
                .frame(width: 36, height: 36) // a finger's worth to hit
        }
        .buttonStyle(.plain).offset(x: 13, y: -13).accessibilityLabel("Remove").tip("Remove")
    }
}

/// A file sent as it is (a PDF, a zip), in the tray: a document mark, its name cut in the middle so its ending
/// shows, and its size, as tall as a picture beside it.
private struct TrayFile: View {
    let item: TrayItem
    let file: Picked
    let upload: DeskUpload?
    private var ready: Bool { upload?.state == .ready }
    private var failed: Bool { item.failed || upload?.state == .failed }

    var body: some View {
        HStack(spacing: 10) {
            ZStack {
                Image(systemName: "doc.fill").font(.system(size: 22, weight: .semibold)).foregroundStyle(Palette.soft)
                    .opacity(ready ? 1 : 0.35)
                TrayProgress(item: item, upload: upload, side: 24)
            }
            .frame(width: 30)
            FileLabel(file: file, below: item.retries ? "\(Words.tap) to try again" : nil)
        }
        .padding(.leading, 12).padding(.trailing, 18)
        .frame(maxWidth: 220, minHeight: 68, maxHeight: 68)
        .background(Palette.raised, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(.white.opacity(0.08), lineWidth: 1))
        .shadow(color: .black.opacity(0.35), radius: 8, y: 4)
        .overlay(alignment: .topTrailing) { TrayRemove(item: item) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("File, \(file.name), \(file.size)")
        .accessibilityValue(item.retries ? item.why ?? "" : failed ? "did not send" : ready ? "ready" : "sending")
    }
}

/// A file's name, cut in the middle so its ending shows, over its size (or, given one, what to do with it).
struct FileLabel: View {
    let file: Picked
    var below: String?
    var ink: Color = Palette.ink
    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(file.name).font(.system(size: 15, weight: .semibold)).foregroundStyle(ink).lineLimit(1).truncationMode(.middle)
            Text(below ?? file.size).font(.system(size: 13, weight: .medium)).foregroundStyle(ink.opacity(0.6)).lineLimit(1)
        }
    }
}

private struct TrayThumb: View {
    let item: TrayItem
    let upload: DeskUpload?
    private var ready: Bool { upload?.state == .ready }
    private var failed: Bool { item.failed || upload?.state == .failed }

    var body: some View {
        ZStack {
            if let thumb = item.thumb {
                Image(uiImage: thumb).resizable().scaledToFill()
            } else {
                Palette.raised
            }
            // dimmed until it has arrived, with the ring over it
            if !ready {
                Color.black.opacity(0.45)
                TrayProgress(item: item, upload: upload)
            }
            if item.video, ready {
                Image(systemName: "play.fill").font(.system(size: 16, weight: .bold)).foregroundStyle(.white).shadow(color: .black.opacity(0.5), radius: 3)
            }
        }
        .frame(width: 68, height: 68).clipShape(RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(.white.opacity(0.08), lineWidth: 1))
        .shadow(color: .black.opacity(0.35), radius: 8, y: 4)
        .overlay(alignment: .topTrailing) { TrayRemove(item: item) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(item.video ? "Video" : "Photo")
        .accessibilityIdentifier("tray picture")
        .accessibilityValue(item.retries ? item.why ?? "" : failed ? "did not send" : ready ? "ready" : "sending")
    }
}

/// The files with no picture that went with one of his messages, each a chip by its name and size, as the tray
/// showed it, with a ring while it is still on its way to his computer.
struct SentFiles: View {
    let files: [ChatFile]
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(files.enumerated()), id: \.offset) { _, file in
                let picked = Picked(name: file.name, bytes: file.bytes)
                HStack(spacing: 10) {
                    ZStack {
                        Image(systemName: "doc.fill").font(.system(size: 20, weight: .semibold)).foregroundStyle(Palette.soft)
                            .opacity(file.sent == nil ? 1 : 0.35)
                        if let sent = file.sent {
                            Circle().trim(from: 0, to: max(0.04, sent)).stroke(Palette.ink, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                                .frame(width: 22, height: 22).rotationEffect(.degrees(-90)).animation(.linear(duration: 0.25), value: sent)
                        }
                    }
                    .frame(width: 26)
                    FileLabel(file: picked)
                }
                .padding(.leading, 12).padding(.trailing, 16).frame(maxWidth: 260, minHeight: 56, alignment: .leading)
                .background(Palette.raised, in: RoundedRectangle(cornerRadius: 14))
                .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(.white.opacity(0.08), lineWidth: 1))
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("File, \(picked.name), \(picked.size)")
                .accessibilityIdentifier("file")
            }
        }
    }
}

/// The files an agent sent him that have no picture (a PDF, a zip, a log), each a chip by its name and size. A tap
/// fetches it from his computer, with a ring while it comes, and opens it on the phone; once fetched it opens at
/// once.
struct AgentFiles: View {
    @EnvironmentObject var model: RadioModel
    let m: ChatMessage
    /// The file he tapped, while it is fetched: opened once the core has it on the phone.
    @State private var opening: String?
    @State private var shown: URL?
    @State private var page: AttachmentPage?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(m.files.enumerated()), id: \.offset) { _, file in
                let picked = Picked(name: file.name, bytes: file.bytes)
                let fetching = file.id.flatMap { model.view.files[$0] }
                // a PDF shows its first page above its chip, as a picture does; a tap opens it whole
                if Self.previews(file), case .here(let path) = fetching {
                    Button { open(file) } label: { PDFFirstPage(path: path) }
                        .buttonStyle(.plain)
                        .accessibilityLabel("PDF, \(picked.name), first page")
                        .accessibilityHint("Opens it")
                }
                Button { open(file) } label: {
                    HStack(spacing: 10) {
                        ZStack {
                            Image(systemName: "doc.fill").font(.system(size: 20, weight: .semibold)).foregroundStyle(Palette.soft)
                            if case .loading(let got) = fetching {
                                Circle().trim(from: 0, to: max(0.04, got)).stroke(Palette.ink, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                                    .frame(width: 22, height: 22).rotationEffect(.degrees(-90)).animation(.linear(duration: 0.25), value: got)
                            }
                        }
                        .frame(width: 26)
                        VStack(alignment: .leading, spacing: 2) {
                            FileLabel(file: picked)
                            if case .failed(let why) = fetching {
                                Text(why).font(.system(size: 13)).foregroundStyle(Palette.ask).lineLimit(2)
                            }
                        }
                    }
                    .padding(.leading, 12).padding(.trailing, 16).frame(maxWidth: 260, minHeight: 56, alignment: .leading)
                    .background(Palette.raised, in: RoundedRectangle(cornerRadius: 14))
                    .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(.white.opacity(0.08), lineWidth: 1))
                }
                .buttonStyle(.plain)
                .disabled(file.id == nil)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("File, \(picked.name), \(picked.size)")
                .accessibilityHint("Opens it")
                .accessibilityIdentifier("file")
            }
        }
        // a PDF small enough is fetched as the message shows, for its first page
        .onAppear {
            for file in m.files where Self.previews(file) {
                if let id = file.id, model.view.files[id] == nil { model.openFile(m, file) }
            }
        }
        .onChange(of: model.view.files) { _, now in
            guard let id = opening, case .here(let path) = now[id] else { return }
            opening = nil
            show(URL(fileURLWithPath: path), name: m.files.first { $0.id == id }?.name ?? "")
        }
        .quickLookPreview($shown)
        .sheet(item: $page) { page in
            switch page.kind {
            case .markdown: MarkdownFile(url: page.url, name: page.name)
            case .html: HtmlFile(url: page.url, name: page.name)
            }
        }
    }

    /// A PDF from his computer that is fetched for its first page without his tap: one of 20 MB at most.
    static func previews(_ file: ChatFile) -> Bool {
        file.id != nil && file.name.lowercased().hasSuffix(".pdf") && file.bytes <= 20_000_000
    }

    private func show(_ url: URL, name: String) {
        if let preview = AttachmentPage(url: url, name: name) { page = preview } else { shown = url }
    }

    private func open(_ file: ChatFile) {
        guard let id = file.id else { return }
        if case .here(let path) = model.view.files[id] {
            show(URL(fileURLWithPath: path), name: file.name)
            return
        }
        opening = id
        model.openFile(m, file)
    }
}

/// The cache may know a file only by its hash. Use the name on the message for the
/// title and file type, falling back to the cached extension when the name has none.
struct AttachmentPage: Identifiable {
    enum Kind { case markdown, html }
    let url: URL
    let name: String
    let kind: Kind
    var id: URL { url }

    init?(url: URL, name: String) {
        self.url = url
        let leaf = (name.replacingOccurrences(of: "\\", with: "/") as NSString).lastPathComponent
        self.name = leaf.isEmpty || [".", "..", "/"].contains(leaf) ? url.lastPathComponent : leaf
        let ext = (self.name as NSString).pathExtension
        switch (ext.isEmpty ? url.pathExtension : ext).lowercased() {
        case "md", "markdown", "mdown": kind = .markdown
        case "html", "htm": kind = .html
        default: return nil
        }
    }
}

/// A Markdown file, drawn as the chat draws an agent's words, with its name above and a way to share it.
struct MarkdownFile: View {
    let url: URL
    let name: String
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView {
                Prose(text: (try? String(contentsOf: url, encoding: .utf8)) ?? "This file could not be read.", size: 16, colour: Palette.ink)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(18)
                    .textSelection(.enabled)
            }
            .background(Palette.ground.ignoresSafeArea())
            .navigationTitle(name.isEmpty ? url.lastPathComponent : name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } }
                ToolbarItem(placement: .primaryAction) { ShareLink(item: url) }
            }
            .closesOnEscape { dismiss() }
        }
        .preferredColorScheme(.dark)
    }
}

/// The first page of a PDF on the phone, drawn once, at the width a picture in the chat has.
struct PDFFirstPage: View {
    let path: String
    @State private var page: UIImage?

    var body: some View {
        Group {
            if let page {
                Image(uiImage: page).resizable().scaledToFit()
            } else {
                Color.white.opacity(0.06)
            }
        }
        .frame(width: 220, height: page.map { 220 * $0.size.height / max($0.size.width, 1) } ?? 285)
        .clipShape(RoundedRectangle(cornerRadius: 14))
        .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(.white.opacity(0.08), lineWidth: 1))
        .task(id: path) {
            let path = path
            page = await Task.detached {
                guard let doc = PDFDocument(url: URL(fileURLWithPath: path)), let first = doc.page(at: 0) else { return nil as UIImage? }
                let box = first.bounds(for: .mediaBox)
                let width: CGFloat = 660
                return first.thumbnail(of: CGSize(width: width, height: width * box.height / max(box.width, 1)), for: .mediaBox)
            }.value
        }
    }
}
