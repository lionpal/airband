import Foundation
import NanoListening
import Testing

@Test func missingModelFailsWithoutDownloading() async throws {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    await #expect(throws: (any Error).self) { try await NanoTranscriber(folder: folder) }
    #expect(!FileManager.default.fileExists(atPath: folder.path))
}
