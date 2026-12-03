// The message sheet for writing to the person who makes airband comes from MessageUI, which the app loads only
// when a row that opens it is shown: linked with the app it cost every launch most of its start.
import MachO
import XCTest
@testable import Airband

final class TextsTests: XCTestCase {
    /// What the app's own code (the image this test's `Texts` is in) links, by each library's path.
    private func linked() throws -> [String] {
        var info = Dl_info()
        let symbol = unsafeBitCast(Texts.self as Any.Type, to: UnsafeRawPointer.self)
        XCTAssertNotEqual(dladdr(symbol, &info), 0)
        let header = try XCTUnwrap(UnsafeRawPointer(info.dli_fbase)).assumingMemoryBound(to: mach_header_64.self)
        var names: [String] = []
        var at = UnsafeRawPointer(header).advanced(by: MemoryLayout<mach_header_64>.size)
        for _ in 0..<header.pointee.ncmds {
            let command = at.assumingMemoryBound(to: load_command.self).pointee
            if [UInt32(LC_LOAD_DYLIB), UInt32(LC_LOAD_WEAK_DYLIB), UInt32(LC_REEXPORT_DYLIB), UInt32(LC_LAZY_LOAD_DYLIB)].contains(command.cmd) {
                let dylib = at.assumingMemoryBound(to: dylib_command.self).pointee
                names.append(String(cString: at.advanced(by: Int(dylib.dylib.name.offset)).assumingMemoryBound(to: CChar.self)))
            }
            at = at.advanced(by: Int(command.cmdsize))
        }
        return names
    }

    func testTheAppDoesNotLinkMessageUI() throws {
        let names = try linked()
        XCTAssertTrue(names.contains { $0.contains("/SwiftUI.framework/") }, "\(names)")
        XCTAssertFalse(names.contains { $0.contains("/MessageUI.framework/") }, "linked, it is loaded at every launch: \(names)")
    }

    func testTheSheetIsThereWhenAskedForAndItsDelegateAnswersIt() throws {
        let sheet = try XCTUnwrap(Texts.sheet, "MessageUI loads on demand")
        XCTAssertEqual(NSStringFromClass(sheet), "MFMessageComposeViewController")
        XCTAssertTrue(TextsDone.instancesRespond(to: NSSelectorFromString("messageComposeViewController:didFinishWithResult:")))
        // the simulator cannot send texts; the question is answered either way
        _ = Texts.canSend
        var closed = false
        TextsDone { closed = true }.finished(UIViewController(), result: 0)
        XCTAssertTrue(closed)
    }
}
