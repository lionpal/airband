// Shared media & files gallery for a single agent: every image, video, and file exchanged in that agent's chat,
// newest first. Tapping any image or video opens the standard full-screen PictureViewer (zoom, video playback,
// Save/Share, Draw/Markup, and Send again).
import SwiftUI

/// Which agent's shared media sheet is open.
struct MediaAsk: Identifiable, Equatable {
    let agent: String
    let title: String
    var id: String { agent }
}

private struct MediaEntry: Identifiable {
    let id: String
    let message: ChatMessage
    let picture: ChatPicture
}

private struct FileEntry: Identifiable {
    let id: String
    let message: ChatMessage
    let file: ChatFile
}

struct AgentMediaSheet: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject var model: RadioModel
    let ask: MediaAsk

    private enum Tab: String, CaseIterable {
        case media = "Photos & Videos"
        case files = "Files"
    }

    @State private var tab: Tab = .media
    @State private var messages: [ChatMessage] = []
    @State private var loading = true
    @State private var viewing: MediaEntry?

    private var mediaItems: [MediaEntry] {
        var items: [MediaEntry] = []
        for m in messages {
            for p in m.pictures.reversed() {
                items.append(MediaEntry(id: "\(m.id)#\(p.id)", message: m, picture: p))
            }
        }
        return items
    }

    private var fileItems: [FileEntry] {
        var items: [FileEntry] = []
        for m in messages {
            for (i, f) in m.files.enumerated() {
                items.append(FileEntry(id: "\(m.id)#file#\(f.id ?? "\(i)")", message: m, file: f))
            }
        }
        return items
    }

    private let columns = [
        GridItem(.flexible(), spacing: 3),
        GridItem(.flexible(), spacing: 3),
        GridItem(.flexible(), spacing: 3),
    ]

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                if !fileItems.isEmpty || !mediaItems.isEmpty {
                    Picker("", selection: $tab) {
                        Text("Media (\(mediaItems.count))").tag(Tab.media)
                        Text("Files (\(fileItems.count))").tag(Tab.files)
                    }
                    .pickerStyle(.segmented)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                }

                if loading && messages.isEmpty {
                    Spacer()
                    ProgressView().controlSize(.regular).tint(Palette.quiet)
                    Spacer()
                } else if tab == .media {
                    if mediaItems.isEmpty {
                        emptyState(symbol: "photo.on.rectangle.angled", title: "No photos or videos yet")
                    } else {
                        ScrollView {
                            LazyVGrid(columns: columns, spacing: 3) {
                                ForEach(mediaItems) { item in
                                    Button { viewing = item } label: {
                                        Color.clear
                                            .aspectRatio(1, contentMode: .fit)
                                            .overlay {
                                                PictureImage(m: item.message, p: item.picture, side: 420, fill: true)
                                            }
                                            .clipped()
                                            .overlay(alignment: .bottomTrailing) {
                                                if let seconds = item.picture.seconds {
                                                    Text(Duration.seconds(seconds).formatted(.time(pattern: .minuteSecond)))
                                                        .font(.system(size: 11, weight: .semibold))
                                                        .foregroundStyle(.white)
                                                        .padding(.horizontal, 5)
                                                        .padding(.vertical, 2)
                                                        .background(.black.opacity(0.55), in: Capsule())
                                                        .padding(5)
                                                }
                                            }
                                            .overlay {
                                                if item.picture.video != nil {
                                                    Image(systemName: "play.fill")
                                                        .font(.system(size: 14, weight: .bold))
                                                        .foregroundStyle(.white)
                                                        .frame(width: 32, height: 32)
                                                        .background(.black.opacity(0.45), in: Circle())
                                                }
                                            }
                                    }
                                    .buttonStyle(.plain)
                                    .accessibilityLabel(item.picture.video == nil ? "Picture" : "Video")
                                }
                            }
                            .padding(.horizontal, 3)
                            .padding(.bottom, 16)
                        }
                    }
                } else {
                    if fileItems.isEmpty {
                        emptyState(symbol: "doc", title: "No files yet")
                    } else {
                        ScrollView {
                            LazyVStack(alignment: .leading, spacing: 10) {
                                ForEach(fileItems) { item in
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(Date(ms: item.message.at).formatted(date: .abbreviated, time: .shortened))
                                            .font(.system(size: 12, weight: .medium))
                                            .foregroundStyle(Palette.dim)
                                        if item.file.id != nil {
                                            AgentFiles(m: singleFileMessage(item.message, file: item.file))
                                        } else {
                                            SentFiles(files: [item.file])
                                        }
                                    }
                                    .padding(.horizontal, 16)
                                }
                            }
                            .padding(.vertical, 12)
                        }
                    }
                }
            }
            .background(Palette.ground.ignoresSafeArea())
            .navigationTitle(ask.title)
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
        #if os(macOS)
        .frame(minWidth: 520, minHeight: 540)
        #endif
        .fullScreenCover(item: $viewing) { item in
            PictureViewer(m: item.message, start: item.picture.id)
                .environmentObject(model)
        }
        // When the user draws on a photo or taps Mic/Type from the viewer, close the gallery sheet so they
        // land straight back in the chat with the picture in the tray.
        .onChange(of: model.typeNow) { _, on in if on { dismiss() } }
        .onChange(of: model.listening) { _, on in if on { dismiss() } }
        .onChange(of: model.tray.count) { old, now in if now > old { dismiss() } }
        .task(id: ask.agent) {
            loading = true
            // Seed immediately from what is already in the feed, then replace with the full tower history.
            let local = model.view.feed
                .filter { (!$0.pictures.isEmpty || !$0.files.isEmpty) && ($0.agent == ask.agent || ($0.his && $0.toAgents.contains(ask.agent))) }
                .sorted { $0.at > $1.at }
            if !local.isEmpty { messages = local }
            let desk = model.desk!
            let agent = ask.agent
            let fetched = await Task.detached(priority: .userInitiated) {
                desk.agentMedia(agentId: agent)
            }.value
            messages = fetched
            loading = false
            if mediaItems.isEmpty && !fileItems.isEmpty {
                tab = .files
            }
        }
    }

    private func singleFileMessage(_ m: ChatMessage, file: ChatFile) -> ChatMessage {
        var copy = m
        copy.files = [file]
        return copy
    }

    private func emptyState(symbol: String, title: String) -> some View {
        VStack(spacing: 10) {
            Spacer()
            Image(systemName: symbol)
                .font(.system(size: 28, weight: .medium))
                .foregroundStyle(Palette.dim)
            Text(title)
                .font(.system(size: 16, weight: .semibold))
                .foregroundStyle(Palette.quiet)
            Spacer()
        }
        .frame(maxWidth: .infinity)
    }
}
