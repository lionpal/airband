import Foundation
import NanoListening

extension NeuralEngineListening {
    /// The catalogue names the engine. Each model version has its own folder.
    static let nano = "cohere-nano-coreml"

    var engines: [String: (String, ChoiceJob, Data) -> Data?] {
        [
            Self.name: { folder, job, input in
                job == .ears ? self.hear(folder: folder, pcm: input) : nil
            },
            Self.nano: { folder, job, input in
                guard job == .ears else { return nil }
                return self.hear(folder: folder, pcm: input) { path in
                    try Self.wait { try await NanoTranscriber(folder: URL(fileURLWithPath: path)) }
                }
            }
        ]
    }
}

extension NanoTranscriber: Hearing {
    func words(_ wave: [Float]) throws -> String {
        try NeuralEngineListening.wait { try await self.transcribe(wave) }
    }
}
