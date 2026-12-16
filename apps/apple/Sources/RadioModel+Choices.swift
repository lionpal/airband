// What he chooses on this phone: the catalogue of services and models, each job's choices, and hearing a voice
// before choosing it.
import AVFoundation
import Foundation
import SwiftUI
#if os(iOS)
import UIKit
#endif

extension RadioModel {
    /// A screen that chooses things (Settings, the first run) opened or closed. While one is open the core says
    /// what they show (`view.settings`), asks for a newer catalogue when it is due, and says when anything being
    /// fetched or got ready has moved on.
    func settingsShown(_ open: Bool) {
        desk.settingsOpen(open: open)
        refresh()
    }

    /// What Settings and the first run show, as the core last said: nothing while none of them is open.
    var settings: DeskSettings? { view.settings }

    /// Each job he chooses something for, in the order the first run asks about them, with its choices.
    var jobs: [DeskJob] { view.settings?.jobs ?? [] }

    /// What he can choose for a job, and how each choice stands.
    func choices(_ job: ChoiceJob) -> [Choice] { jobs.first { $0.job == job }?.choices ?? [] }

    /// Choose something for a job. `key` is a key he has just typed; `later` only notes a model, to be fetched
    /// by `finishChoices`. The core tries a service, or fetches a model, before it takes it. Calls back with
    /// what is wrong, or nil.
    func choose(_ job: ChoiceJob, _ id: String, key: String? = nil, settings: [String: String] = [:], later: Bool = false, done: @escaping (String?) -> Void = { _ in }) {
        work(done) { try self.desk.chooseFor(job: job, id: id, key: key, settings: settings, later: later) }
    }

    /// Hear him with this one while the listening model he chose gets ready; nil stops using a backup.
    func chooseBackup(_ job: ChoiceJob, _ id: String?, done: @escaping (String?) -> Void = { _ in }) {
        work(done) { try self.desk.chooseBackup(job: job, id: id) }
    }

    /// Speak in this one of the chosen voice's voices.
    func chooseVoice(_ name: String, done: @escaping (String?) -> Void = { _ in }) {
        work(done) { try self.desk.chooseVoice(name: name) }
    }

    /// The end of the first run: fetch the models he chose that are not on this phone yet.
    func finishChoices(done: @escaping (String?) -> Void) {
        work(done) { try self.desk.finishChoices() }
    }

    /// Play a short clip of a voice. It is fetched from where the model is kept, so it works before the model
    /// is on the phone. A second tap on the same one stops it.
    func preview(_ choice: VoiceChoice) {
        if previewing == choice.name {
            voice.stopClip()
            return
        }
        previewing = choice.name
        // fetched by the core, the one way to the network
        ask("The sample could not be fetched.", { try self.desk.voicePreview(preview: choice.preview) }) { data, wrong in
            guard self.previewing == choice.name else { return }
            guard let data else {
                self.previewing = nil
                self.notice = .error(wrong ?? Words.sampleUnplayable)
                return
            }
            // through `Voice`, which holds the audio session; the row stops showing it as playing when it is over
            switch self.voice.playClip(data, ended: { [weak self] in if self?.previewing == choice.name { self?.previewing = nil } }) {
            case nil: break
            case .micOpen:
                self.previewing = nil
                self.notice = .warning("Close the microphone to hear the sample.")
            case .unreadable:
                self.previewing = nil
                self.notice = .error(Words.sampleUnplayable)
            }
        }
    }

    /// Say a sentence in the chosen voice, so he hears what he picked.
    func sampleVoice(done: @escaping (String?) -> Void) {
        ask("The voice did not speak.", {
            let sample = try self.desk.ownVoiceSample()
            return self.voice.play(rate: sample.rate, pcm: sample.pcm, last: true)
        }) { playback, wrong in done(wrong ?? playback ?? nil) }
    }
}
