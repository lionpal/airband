// A short version cut inside a span of code still reads as code: the span is closed, and no backtick is shown.
import XCTest
@testable import Airband

final class ProseTests: XCTestCase {
    private func code(_ text: String) -> String {
        let out = Prose.marked(text)
        return out.runs.filter { $0.inlinePresentationIntent?.contains(.code) == true }.map { String(out[$0.range].characters) }.joined()
    }

    func testASpanCutBeforeItsClosingMarkIsStillCode() {
        let cut = "Wants to run `cd D:/ff-target && rm -rf \"$d\"; rm -rf\u{2026}"
        XCTAssertEqual(code(cut), "cd D:/ff-target && rm -rf \"$d\"; rm -rf\u{2026}")
        XCTAssertFalse(String(Prose.marked(cut).characters).contains("`"))
    }

    func testWholeSpansAreAsBefore() {
        XCTAssertEqual(code("Ran `make` and `make test`."), "makemake test")
        XCTAssertEqual(String(Prose.marked("No code here.").characters), "No code here.")
    }
}
