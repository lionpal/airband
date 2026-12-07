// The banners on the lock screen, and on a car's screen, for agents waiting on him during a call. The tile the
// desk keeps itself (`Desk.useShared`); `refresh` draws it again when the core says.
import ActivityKit
import Foundation
import WidgetKit

extension RadioModel {
    /// While he is on a call, each agent that is waiting on him has a banner: on the lock screen, and on a
    /// car's screen when another app is in front. It comes down when the agent has its answer or the call ends.
    func syncBanners() {
        // who is waiting, and what each says, is the core's to say
        let waiting = view.banners
        // the banners the system still shows that this run of the app did not put up: one left by a run that
        // ended (closed, restarted, updated) is not in `banners`, and stayed up for ever, an agent long gone
        // included. One for an agent still waiting is taken back; any other comes down
        for banner in Activity<NeedsYouAttributes>.activities where banners[banner.attributes.agent]?.id != banner.id {
            if banners[banner.attributes.agent] == nil, waiting.contains(where: { $0.agent == banner.attributes.agent }) {
                banners[banner.attributes.agent] = banner
            } else {
                Task { await banner.end(nil, dismissalPolicy: .immediate) }
            }
        }
        for (id, banner) in banners where !waiting.contains(where: { $0.agent == id }) {
            banners[id] = nil
            Task { await banner.end(nil, dismissalPolicy: .immediate) }
        }
        guard !waiting.isEmpty, ActivityAuthorizationInfo().areActivitiesEnabled else { return }
        // the ones already shown say how many wait now and what each asks now, quietly
        for agent in waiting {
            let state = NeedsYouAttributes.ContentState(waiting: waiting.count, question: agent.line)
            guard let banner = banners[agent.agent], banner.content.state != state else { continue }
            Task { await banner.update(.init(state: state, staleDate: nil)) }
        }
        for agent in waiting where banners[agent.agent] == nil {
            let state = NeedsYouAttributes.ContentState(waiting: waiting.count, question: agent.line)
            guard let banner = try? Activity.request(attributes: NeedsYouAttributes(agent: agent.agent, callsign: agent.callsign, badge: agent.badge), content: .init(state: state, staleDate: nil)) else { continue }
            banners[agent.agent] = banner
            // the alert is what makes it show itself, and not only sit on the lock screen
            Task { await banner.update(.init(state: state, staleDate: nil), alertConfiguration: .init(title: LocalizedStringResource(stringLiteral: Words.needsYou(agent.callsign)), body: LocalizedStringResource(stringLiteral: agent.line), sound: .default)) }
        }
    }
}
