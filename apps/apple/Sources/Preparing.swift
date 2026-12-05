// Getting a model chosen for this phone ready (Core ML compiling it for this phone, minutes the first time, and
// again after a system update) goes on when the app is away. The core decides what needs it and does it
// (`Desk.prepareModels`); this only asks the system for the time to do it in.
import BackgroundTasks
import UIKit

enum Preparing {
    static let identifier = "dev.airband.prepare-models"

    /// Said once, before the app finishes launching, as the system requires.
    static func register() {
        // on main, where the model is made, if this is the first the app hears of it; the work goes on apart
        BGTaskScheduler.shared.register(forTaskWithIdentifier: identifier, using: .main) { task in
            let desk = MainActor.assumeIsolated { RadioModel.shared.desk! }
            // the system is told once: when the work ends, or when its time is up, whichever is first
            var told = false
            let end = { (success: Bool) in
                guard !told else { return }
                told = true
                task.setTaskCompleted(success: success)
            }
            // the system wants its time back: the task ends unfinished, and is asked for again
            task.expirationHandler = {
                DispatchQueue.main.async {
                    schedule()
                    end(false)
                }
            }
            Thread {
                desk.prepareModels()
                let done = !desk.modelsUnprepared()
                DispatchQueue.main.async {
                    // not ready yet (it failed, or another was chosen meanwhile): asked for again
                    if !done { schedule() }
                    end(done)
                }
            }.start()
        }
    }

    /// The app is going away, or the system woke it behind the lock screen (a notification, a model's transfers
    /// ending), with a model not ready: a little time now to go on with it, and time later from the system,
    /// while the phone is idle, for the rest. After an update of the app that is every model on the Neural Engine
    /// (`NeuralEngineListening.preparedFor`), and a wake before he opens it may have it ready by the time he does;
    /// from iOS 27, not one Core AI still has ready in its cache (`CoreAIListening`).
    /// An app woken in the background is never told it went there, so each wake asks for itself.
    @MainActor static func whileAway() {
        guard RadioModel.shared.desk.modelsUnprepared() else { return }
        schedule()
        var task = UIBackgroundTaskIdentifier.invalid
        task = UIApplication.shared.beginBackgroundTask(withName: "prepare-models") {
            UIApplication.shared.endBackgroundTask(task)
        }
        let desk = RadioModel.shared.desk!
        Thread {
            desk.prepareModels()
            DispatchQueue.main.async { UIApplication.shared.endBackgroundTask(task) }
        }.start()
    }

    private static func schedule() {
        let request = BGProcessingTaskRequest(identifier: identifier)
        request.requiresNetworkConnectivity = false
        request.requiresExternalPower = false
        try? BGTaskScheduler.shared.submit(request)
    }
}
