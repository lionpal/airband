import FluidAudio
import Foundation

/// A recording from the radio, in mono at 16 kHz. The radio has already fetched and checked every
/// file in this folder. The same models hear the successive recordings as the speaker goes on.
public final class NanoTranscriber: Sendable {
    private let pipeline = CoherePipeline()
    private let models: CoherePipeline.LoadedModels

    public init(folder: URL) async throws {
        models = try await CoherePipeline.loadModels(
            encoderDir: folder, decoderDir: folder, vocabDir: folder, model: .transcribe2Nano)
    }

    public func transcribe(_ audio: [Float]) async throws -> String {
        // Let Nano detect the language. Split longer recordings at pauses and keep one window in memory.
        let result = try await pipeline.transcribeLong(
            audio: audio, models: models, language: nil, transcriptMode: .verbatim,
            chunking: .pauseAligned(), skipSilentWindows: true)
        return result.text
    }
}
