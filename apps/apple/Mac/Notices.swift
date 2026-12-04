// What the phone is told by a notification from his computer, a Mac is told by the core as it runs: nothing wakes
// a Mac app (it has no address to be woken at), and it is running whenever it could show one. So when an agent
// starts waiting on him while the app is not in front, the Mac shows the notification itself, from what the core
// says of each agent. A click opens the app on that agent.
import UserNotifications

extension RadioModel {
    /// After the desk's view changed: a notification for each agent now waiting on him with a question not
    /// shown before. None for what was waiting when the app opened, or while he is looking at the app.
    func noticeNewQuestions() {
        let waiting = agents.filter { !$0.questionId.isEmpty }
        let now = Set(waiting.map(\.questionId))
        defer { MacNotices.told = now }
        guard let told = MacNotices.told, !watching() else { return }
        for agent in waiting where !told.contains(agent.questionId) {
            let content = UNMutableNotificationContent()
            content.title = Words.needsYou(agent.callsign)
            content.body = agent.question
            content.sound = .default
            content.userInfo = [noticeCarryKey(): noticeCarry(carry: .told(room: member(agent.id)?.team.id ?? "", agent: agent.id))]
            UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: agent.questionId, content: content, trigger: nil))
        }
    }
}

enum MacNotices {
    /// The questions waiting when the view last changed, by id: nil until the first view, which tells nothing.
    @MainActor static var told: Set<String>?
}
