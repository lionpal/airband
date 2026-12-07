// The app's own start, and where the system hands it the address to wake the phone at.
import BackgroundTasks
import UIKit
import UserNotifications

final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        // before the launch ends, so an answer given on a notification while the app was not running is handled
        UNUserNotificationCenter.current().delegate = Push.shared
        Preparing.register()
        return true
    }
    /// The system woke the app because transfers of a model it was moving have ended: they are told to the core,
    /// and the system is told when that is done.
    func application(_ application: UIApplication, handleEventsForBackgroundURLSession identifier: String, completionHandler: @escaping () -> Void) {
        guard identifier == ModelTransfers.identifier else { return completionHandler() }
        ModelTransfers.shared.wokenFor = completionHandler
        _ = RadioModel.shared
        ModelTransfers.shared.open()
        Preparing.whileAway()
    }
    /// A notification arrived and the system gave the app a moment behind the lock screen: every computer is asked
    /// for its chat, so it is current when he opens the app. The system decides whether this runs at all (never
    /// for an app he swiped away, seldom in Low Power Mode), so nothing depends on it: a notification he taps
    /// shows its message from its own words, and the chat is asked for again as the app comes forward. One that
    /// comes only here, never shown (fewer agents wait on him), sets the icon badge from the count it carries
    /// first; the system may hold such a one back, so the badge can come down late.
    func application(_ application: UIApplication, didReceiveRemoteNotification userInfo: [AnyHashable: Any], fetchCompletionHandler completionHandler: @escaping (UIBackgroundFetchResult) -> Void) {
        // in front of him the chat is being followed already, and sets the badge itself
        guard application.applicationState != .active else { return completionHandler(.noData) }
        Opening.heardInBackground(userInfo) { _ in self.catchUp(completionHandler) }
    }
    /// Every computer is asked for its chat, for as long as the system allows a notification's moment.
    private func catchUp(_ completionHandler: @escaping (UIBackgroundFetchResult) -> Void) {
        let model = RadioModel.shared
        // a model not ready (after an update of the app, always) is got ready meanwhile, and later from the system
        Preparing.whileAway()
        DispatchQueue.global(qos: .utility).async {
            // the system allows about thirty seconds; what has not answered by twenty is left for when he opens it
            let caught = model.desk.catchUp(seconds: 20)
            DispatchQueue.main.async { completionHandler(caught ? .newData : .failed) }
        }
    }
    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        RadioModel.shared.pushAddress(deviceToken.map { String(format: "%02x", $0) }.joined())
    }
    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        // no address: the app works as before, without notifications. Nothing to tell him that he can act on.
    }
}
