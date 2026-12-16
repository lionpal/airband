import CoreTransferable
import UniformTypeIdentifiers
import XCTest
import WebKit
@testable import Airband

final class HtmlFileTests: XCTestCase {
    func testNameFromTheMessageChoosesThePreview() throws {
        let cache = URL(fileURLWithPath: "/cache/ff00")
        let page = try XCTUnwrap(AttachmentPage(url: cache, name: "drafts/Review Page.HTML"))
        XCTAssertEqual(page.name, "Review Page.HTML")
        XCTAssertEqual(page.url, cache)
        XCTAssertEqual(page.kind, .html)
        XCTAssertEqual(AttachmentPage(url: cache, name: "index.HtM")?.kind, .html)
        XCTAssertEqual(AttachmentPage(url: cache.appendingPathExtension("md"), name: "")?.kind, .markdown)
        XCTAssertEqual(AttachmentPage(url: cache, name: "Notes.Markdown")?.kind, .markdown)
        XCTAssertNil(AttachmentPage(url: cache.appendingPathExtension("html"), name: "index.html.txt"))
        XCTAssertNil(AttachmentPage(url: cache, name: "Invoice.pdf"))
    }

    func testShareKeepsTheOriginalNameAndContents() async throws {
        guard #available(iOS 18.2, macOS 15.2, *) else { throw XCTSkip("This system cannot inspect the share representation.") }
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let file = dir.appendingPathComponent("aabbcc")
        let bytes = Data("<!doctype html><title>Original</title>".utf8)
        try bytes.write(to: file)
        let share = SharedHtml(url: file, name: "Review Page.html")
        XCTAssertEqual(share.suggestedFilename, "Review Page.html")
        let copy = try await share.export(to: dir, contentType: .html)
        XCTAssertEqual(copy.lastPathComponent, "Review Page.html")
        XCTAssertEqual(try Data(contentsOf: copy), bytes)
    }

    @MainActor
    func testReviewPageHasControlsAndEmbeddedPicturesButCannotOpenLinksByItself() async throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: file) }
        let source = """
        <!doctype html><style>#tab { color: rgb(1, 2, 3) }</style>
        <button id="tab" onclick="this.textContent='Selected'">Show</button>
        <input id="slider" type="range" oninput="document.body.dataset.position=this.value">
        <img id="pic" src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=">
        <svg width="20" height="20"><rect width="10" height="10"/></svg>
        <canvas id="drawing" width="1" height="1"></canvas>
        <a id="link" href="https://example.invalid">Link</a>
        <script>
        document.getElementById('drawing').getContext('2d').fillRect(0, 0, 1, 1);
        document.getElementById('tab').click();
        const slider = document.getElementById('slider');
        slider.value = 32;
        slider.dispatchEvent(new Event('input'));
        document.getElementById('link').click();
        </script>
        """
        try source.write(to: file, atomically: true, encoding: .utf8)
        let document = try await HtmlDocument.read(file)
        let delegate = HtmlDelegate(open: { _ in XCTFail("A scripted click left the preview") },
                                    failed: { XCTFail("The preview failed") })
        let view = document.view(delegate: delegate)
        defer { withExtendedLifetime(delegate) {} }
        view.frame = CGRect(x: 0, y: 0, width: 640, height: 480)
        XCTAssertFalse(view.configuration.websiteDataStore.isPersistent)
        let deadline = Date().addingTimeInterval(20)
        while view.isLoading || view.url == nil {
            guard Date() < deadline else { return XCTFail("WebKit did not load the local page") }
            try await Task.sleep(for: .milliseconds(50))
        }
        let result = try await view.evaluateJavaScript("""
            document.getElementById('tab').textContent === 'Selected' &&
            document.body.dataset.position === '32' &&
            getComputedStyle(document.getElementById('tab')).color === 'rgb(1, 2, 3)' &&
            document.getElementById('pic').naturalWidth === 1 &&
            document.querySelector('rect').getBBox().width === 10 &&
            document.getElementById('drawing').getContext('2d').getImageData(0,0,1,1).data[3] === 255 &&
            !window.webkit?.messageHandlers?.openLink && !window.RTCPeerConnection
            """)
        XCTAssertEqual(result as? Bool, true)
        let sibling = file.appendingPathExtension("txt")
        defer { try? FileManager.default.removeItem(at: sibling) }
        try Data("Local file".utf8).write(to: sibling)
        let denied = try await view.callAsyncJavaScript("""
            return await Promise.all([sibling, remote].map(async url => {
                try { await fetch(url); return false } catch { return true }
            }))
            """, arguments: ["sibling": sibling.absoluteString, "remote": "https://example.invalid/data"], contentWorld: .page)
        XCTAssertEqual(denied as? [Bool], [true, true])
        XCTAssertEqual(view.url?.absoluteString, "about:blank")
        XCTAssertEqual(try String(contentsOf: file, encoding: .utf8), source)
    }
}
