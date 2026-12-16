// An agent can send a complete review page, including its pictures and controls.
// Only the page itself goes into WebKit. The file and its neighbours stay outside.
import SwiftUI
import UniformTypeIdentifiers
import WebKit

struct HtmlFile: View {
    let url: URL
    let name: String
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @State private var document: HtmlDocument?
    @State private var failed = false

    var body: some View {
        NavigationStack {
            Group {
                if failed {
                    ContentUnavailableView("This page could not be opened.", systemImage: "doc")
                } else if let document {
                    HtmlBrowser(document: document, open: { openURL($0) }, failed: { failed = true })
                } else {
                    ProgressView("Opening page…")
                }
            }
            .navigationTitle(name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } }
                ToolbarItem(placement: .primaryAction) {
                    ShareLink(item: SharedHtml(url: url, name: name), preview: SharePreview(name))
                }
            }
            .closesOnEscape { dismiss() }
        }
        #if os(macOS)
        .frame(minWidth: 480, idealWidth: 800, minHeight: 360, idealHeight: 600)
        #endif
        .task(id: url) {
            do { document = try await HtmlDocument.read(url) }
            catch { if !Task.isCancelled { failed = true } }
        }
    }
}

/// Share the unchanged bytes with the name from the message, never the cache key.
struct SharedHtml: Transferable {
    let url: URL
    let name: String
    static var transferRepresentation: some TransferRepresentation {
        DataRepresentation(exportedContentType: .html) { item in
            try Data(contentsOf: item.url, options: .mappedIfSafe)
        }
        .suggestedFileName { $0.name }
    }
}

@MainActor
struct HtmlDocument {
    let html: String
    let rules: WKContentRuleList

    // The policy must come before anything supplied by the file. Allow inline
    // controls and embedded assets, without forms, frames, workers or requests.
    private static let header = """
    <!doctype html>
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; base-uri 'none'; form-action 'none'">
    <meta http-equiv="x-dns-prefetch-control" content="off">
    <meta name="referrer" content="no-referrer">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    """

    // Navigation delegates do not see image, stylesheet or script requests.
    // Compile the same rules once. If WebKit refuses them, do not load the file.
    private static let offline = Task {
        try await WKContentRuleListStore.default().compileContentRuleList(
            forIdentifier: "airband-offline-html", encodedContentRuleList: """
            [
              {"trigger":{"url-filter":".*"},"action":{"type":"block"}},
              {"trigger":{"url-filter":"^about:blank"},"action":{"type":"ignore-previous-rules"}},
              {"trigger":{"url-filter":"^data:"},"action":{"type":"ignore-previous-rules"}},
              {"trigger":{"url-filter":"^blob:"},"action":{"type":"ignore-previous-rules"}}
            ]
            """)
    }

    static func read(_ url: URL) async throws -> HtmlDocument {
        guard url.isFileURL else { throw URLError(.badURL) }
        let prefix = header
        let html = try await Task.detached(priority: .userInitiated) {
            prefix + (try String(contentsOf: url, encoding: .utf8))
        }.value
        try Task.checkCancellation()
        guard let rules = try await offline.value else { throw URLError(.cannotLoadFromNetwork) }
        return HtmlDocument(html: html, rules: rules)
    }

    func view(delegate: HtmlDelegate) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.defaultWebpagePreferences.allowsContentJavaScript = true
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        config.mediaTypesRequiringUserActionForPlayback = .all
        let scripts = config.userContentController
        scripts.add(rules)
        // A peer connection can contact a server without loading a web resource.
        scripts.addUserScript(WKUserScript(source: """
            for (const key of ['RTCPeerConnection', 'webkitRTCPeerConnection']) {
                Object.defineProperty(window, key, { value: undefined, configurable: false, writable: false });
            }
            """, injectionTime: .atDocumentStart, forMainFrameOnly: false))
        // WebKit reports a script's link.click() as linkActivated too. Only this
        // isolated listener can ask the app to open a URL, never the page's scripts.
        scripts.add(delegate, contentWorld: .defaultClient, name: "openLink")
        scripts.addUserScript(WKUserScript(source: """
            window.addEventListener('click', event => {
                if (!event.isTrusted || event.defaultPrevented || event.button !== 0) return;
                const link = event.composedPath().find(node => node.localName === 'a' || node.localName === 'area');
                const href = link?.getAttribute('href');
                if (!href || !/^https?:[/][/]/i.test(href)) return;
                event.preventDefault();
                window.webkit.messageHandlers.openLink.postMessage(href);
            }, true);
            """, injectionTime: .atDocumentStart, forMainFrameOnly: true, in: .defaultClient))
        let view = WKWebView(frame: .zero, configuration: config)
        view.allowsLinkPreview = false
        view.navigationDelegate = delegate
        view.uiDelegate = delegate
        view.loadHTMLString(html, baseURL: nil)
        return view
    }
}

@MainActor
final class HtmlDelegate: NSObject, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler {
    let open: (URL) -> Void
    let failed: () -> Void

    init(open: @escaping (URL) -> Void, failed: @escaping () -> Void) {
        self.open = open
        self.failed = failed
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let url = action.request.url else { return .cancel }
        // The initial string and local anchors are the only navigations inside the page.
        if action.targetFrame?.isMainFrame == true,
           url.absoluteString == "about:blank" || url.absoluteString.hasPrefix("about:blank#") { return .allow }
        return .cancel
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, let text = message.body as? String, let url = URL(string: text),
              ["https", "http"].contains(url.scheme?.lowercased() ?? ""), url.host?.isEmpty == false,
              url.user == nil, url.password == nil else { return }
        open(url)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) { failed() }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        if (error as? URLError)?.code != .cancelled { failed() }
    }

    @available(iOS 18.4, *)
    func webView(_ webView: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters, initiatedByFrame frame: WKFrameInfo) async -> [URL]? { nil }

    func webView(_ webView: WKWebView, decideMediaCapturePermissionsFor origin: WKSecurityOrigin, initiatedBy frame: WKFrameInfo, type: WKMediaCaptureType) async -> WKPermissionDecision { .deny }
}

@MainActor
private struct HtmlBrowser {
    let document: HtmlDocument
    let open: (URL) -> Void
    let failed: () -> Void
    func makeCoordinator() -> HtmlDelegate { HtmlDelegate(open: open, failed: failed) }
}

// Loading once in make keeps the selected tab and slider values as the feed changes.
#if os(iOS)
extension HtmlBrowser: UIViewRepresentable {
    func makeUIView(context: Context) -> WKWebView { document.view(delegate: context.coordinator) }
    func updateUIView(_ view: WKWebView, context: Context) {}
}
#else
extension HtmlBrowser: NSViewRepresentable {
    func makeNSView(context: Context) -> WKWebView { document.view(delegate: context.coordinator) }
    func updateNSView(_ view: WKWebView, context: Context) {}
}
#endif
