//! The notifications a device shows of the chat it is following itself, with no push to wake it (a Mac app, which
//! runs while it could show one): the same notification the phone opens from a push, made from the chat as this
//! device has it. What was shown stays, as the phone's do: the history of what his agents said is kept, and only
//! he puts a notification away.
use super::*;

/// What the host has been given, by tag, while it is news: the words each was shown in. Nothing before it first
/// asked. A line that stops being news is let go of here, and its notification left where it is.
pub(crate) type Noticed = Option<HashMap<String, String>>;

#[uniffi::export]
impl Desk {
    /// The user marked one notification read, without opening or changing the chat on screen.
    pub fn read_notice(&self, station: String, message: String) {
        let (radio, line, saved) = {
            let mut state = self.shared.state.lock().unwrap();
            let Some(computer) = state.owner(&message) else { return };
            if computer.id().as_str() != station { return; }
            let radio = computer.radio.clone();
            let all = state.merged();
            let Some(line) = all.iter().find(|m| m.id == message) else { return };
            let saved = state.read.unread(line).then(|| {
                state.read.marks.upto.insert(line.agent.clone().unwrap_or_default(), line.at);
                state.read.keep()
            });
            (radio, line.clone(), saved)
        };
        radio.seen(std::slice::from_ref(&line));
        if let Some(problem) = saved.and_then(|s| s.write(self.shared.chooser.kind())) {
            self.shared.host.note(problem, NoteLevel::Error);
        }
        self.shared.host.changed();
    }

    /// What a host that follows the chat itself is to show as notifications now: each agent's line that is news
    /// and new since it last asked, as the phone would open it from its push. One that is
    /// [`OpenedNotice::replacing`] is the same line in newer words: shown in place of the one under its tag, and not
    /// at all once he has put that one away. Nothing is ever taken down. `in_front`: the chat is in front of him, so nothing
    /// is shown (what is news now is taken as shown). The first time it asks, what is news already is taken as
    /// shown too: it was there before the host could have said so. A line older than a notification is worth
    /// ([`airband_core::radio::NOTICE_STALE_MS`]) is never shown.
    pub fn notices(&self, in_front: bool) -> Vec<OpenedNotice> {
        self.notices_at(in_front, airband_core::clock::now_ms())
    }
}

impl Desk {
    pub(super) fn notices_at(&self, in_front: bool, now: u64) -> Vec<OpenedNotice> {
        // each with when it was said
        let news: Vec<(OpenedNotice, u64)> = {
            let state = self.shared.state.lock().unwrap();
            let all = state.merged();
            all.iter().filter(|m| worth(&state, m)).filter_map(|m| Some((opened(&state, m)?, m.at))).collect()
        };
        let mut noticed = self.shared.noticed.lock().unwrap();
        let first = noticed.is_none();
        let kept = noticed.get_or_insert_with(HashMap::new);
        let now_news: HashSet<&str> = news.iter().map(|(n, _)| n.tag.as_str()).collect();
        // what stopped being news is forgotten here; what was shown for it stays shown
        kept.retain(|t, _| now_news.contains(t.as_str()));
        let mut show = Vec::new();
        for (mut n, at) in news {
            match kept.insert(n.tag.clone(), n.body.clone()) {
                // shown already in these words
                Some(was) if was == n.body => continue,
                // shown already, and its words are newer now (its summary): in its place, quietly
                Some(_) => {
                    n.replacing = true;
                    n.level = NoticeLevel::Passive;
                }
                None => {}
            }
            if first || in_front || now.saturating_sub(at) >= airband_core::radio::NOTICE_STALE_MS {
                continue;
            }
            show.push(n);
        }
        show
    }
}

/// Is this line worth a notification here: an agent's, still news, and of an agent he neither put away nor hid.
fn worth(state: &State, m: &ChatMessage) -> bool {
    let Some(agent) = m.agent.as_deref() else { return false };
    m.news && !m.his && !state.everyone().iter().any(|a| a.id == agent && (a.archived || a.hidden))
}

/// The notification for a line, as the phone opens it from its push ([`open_notice`]): the same words, buttons,
/// thread and level. A request for leave that is not all here (longer than a notification shows, or more than
/// its short words say) offers no Allow: he opens it and reads all of what would run first.
fn opened(state: &State, m: &ChatMessage) -> Option<OpenedNotice> {
    let computer = state.owner(&m.id)?;
    let station = computer.id().to_string();
    let agent = m.agent.clone().unwrap_or_default();
    let most = airband_core::radio::NOTICE_MOST;
    let cut = m.permission && (m.long || m.text.chars().count() > most);
    let options = if m.permission || m.multiple { Vec::new() } else { m.options.clone() };
    let buttons = match (m.permission, cut, options.is_empty()) {
        (true, false, _) => NoticeButtonSet::Permit,
        (true, true, _) => NoticeButtonSet::PermitAfterReading,
        (false, _, true) => NoticeButtonSet::Reply,
        (false, _, false) => NoticeButtonSet::Answers,
    };
    let asking = state.everyone().iter().find(|a| a.id == agent).map(|a| a.state);
    // an agent is held on his answer to it: it comes through a focus he has on
    let holding = m.needs_you && state.is_open(&m.id) && asking == Some(AgentState::Asking);
    Some(OpenedNotice {
        thread: format!("{station}/{agent}"),
        tag: format!("{station}/{}", m.id),
        station,
        message: m.id.clone(),
        title: m.from.clone(),
        subtitle: m.computer_name.clone().unwrap_or_default(),
        body: airband_core::prose::cut(&m.text, most),
        badge: m.badge.clone(),
        colour: m.colour,
        room: m.room.clone(),
        agent,
        question: m.needs_you,
        options,
        permission: m.permission,
        buttons,
        level: if holding { NoticeLevel::TimeSensitive } else { NoticeLevel::Active },
        state: asking,
        // this device has the line itself: nothing to follow the chat to before it is shown
        rev: 0,
        replacing: false,
        who_for: None,
        asking: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::tests::{msg, station, Watching};

    fn desk(messages: Vec<ChatMessage>) -> Desk {
        let mut computer = station("mini", 1, &[("shop two", "shop"), ("shop three", "shop")], messages);
        computer.agents[0].state = AgentState::Asking;
        let state = State { computers: vec![computer], ..State::default() };
        Desk { shared: Arc::new(Shared::new(state, Arc::new(Watching(std::sync::atomic::AtomicBool::new(false))), crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() }
    }
    const NOW: u64 = 10_000_000_000;
    fn news(id: &str, from: &str, needs: bool) -> ChatMessage {
        ChatMessage { news: true, at: NOW - 1000, ..msg(id, 1, from, "shop", needs) }
    }
    /// The computer's chat changed: what needs him in it is open, as its computer says.
    fn set(desk: &Desk, f: impl FnOnce(&mut Vec<ChatMessage>)) {
        let mut state = desk.shared.state.lock().unwrap();
        let computer = &mut state.computers[0];
        f(&mut computer.messages);
        computer.open = computer.messages.iter().filter(|m| m.needs_you).map(|m| m.id.clone()).collect();
        state.changed();
    }

    #[test]
    fn a_line_that_becomes_news_is_shown_once_as_the_phone_opens_it_and_is_never_taken_down() {
        let desk = desk(vec![news("old", "shop three", false)]);
        // what was news before the host first asked is not shown
        assert!(desk.notices_at(false, NOW).is_empty());
        set(&desk, |m| m.push(ChatMessage { options: vec!["Ship it".into(), "Wait".into()], ..news("q1", "shop two", true) }));
        let now = desk.notices_at(false, NOW);
        let q = &now[0];
        assert_eq!((now.len(), q.message.as_str(), q.title.as_str(), q.buttons, q.level, q.question), (1, "q1", "shop two", NoticeButtonSet::Answers, NoticeLevel::TimeSensitive, true));
        assert_eq!(q.options, ["Ship it", "Wait"]);
        // its carry answers that message on that computer
        assert!(matches!(notice_carry_of(q.clone()), NoticeCarry::Message { ref message, ref station, .. } if message == "q1" && *station == q.station));
        // asked again with nothing new: nothing
        assert!(desk.notices_at(false, NOW).is_empty());
        // newer words for it: in its place, quietly
        set(&desk, |m| m.last_mut().unwrap().text = "Ship it now?".into());
        let again = desk.notices_at(false, NOW);
        assert_eq!(again.iter().map(|n| (n.body.as_str(), n.replacing, n.level)).collect::<Vec<_>>(), [("Ship it now?", true, NoticeLevel::Passive)]);
        // no longer news (answered, read elsewhere, a newer line): nothing more is shown, and nothing says to take
        // what was shown down; it stays, as history
        set(&desk, |m| m.iter_mut().for_each(|m| m.news = false));
        assert!(desk.notices_at(false, NOW).is_empty());
        assert!(desk.shared.noticed.lock().unwrap().as_ref().is_some_and(HashMap::is_empty), "what is no longer news is let go of");
    }

    #[test]
    fn nothing_is_shown_in_front_of_him_or_once_it_is_history_and_a_request_not_all_shown_offers_no_allow() {
        let desk = desk(Vec::new());
        desk.notices_at(false, NOW);
        set(&desk, |m| m.push(news("r1", "shop three", false)));
        // in front of him: taken as shown, and never shown after
        assert!(desk.notices_at(true, NOW).is_empty());
        assert!(desk.notices_at(false, NOW).is_empty());
        // history by the time it is news
        set(&desk, |m| m.push(ChatMessage { at: NOW - airband_core::radio::NOTICE_STALE_MS, ..news("r2", "shop three", false) }));
        assert!(desk.notices_at(false, NOW).is_empty());
        // a request for leave: Allow only when all of it is in the notification
        set(&desk, |m| m.push(ChatMessage { permission: true, options: vec!["x".into()], ..news("p1", "shop two", true) }));
        set(&desk, |m| m.push(ChatMessage { permission: true, long: true, ..news("p2", "shop two", true) }));
        let shown = desk.notices_at(false, NOW);
        let sets: Vec<(&str, NoticeButtonSet, bool)> = shown.iter().map(|n| (n.message.as_str(), n.buttons, n.options.is_empty())).collect();
        assert_eq!(sets, [("p1", NoticeButtonSet::Permit, true), ("p2", NoticeButtonSet::PermitAfterReading, true)]);
        // a report is not held on him
        set(&desk, |m| m.push(news("r3", "shop three", false)));
        assert_eq!(desk.notices_at(false, NOW).iter().map(|n| (n.level, n.buttons)).collect::<Vec<_>>(), [(NoticeLevel::Active, NoticeButtonSet::Reply)]);
    }

    #[test]
    fn a_waiting_agent_answers_aloud_from_its_notification_and_nothing_else_does() {
        let carry = Some(notice_carry(NoticeCarry::Waiting { agent: "a1".into() }));
        assert_eq!(notice_response(carry.clone(), Some(notice_aloud_id()), None), NoticeResponse::AnswerAloud { agent: "a1".into() });
        assert_eq!(notice_response(carry.clone(), None, None), NoticeResponse::AnswerAloud { agent: "a1".into() });
        assert_eq!(notice_response(carry.clone(), Some(notice_allow_id()), None), NoticeResponse::Nothing);
        assert!(!notice_in_front(carry));
        // the Answer button means nothing on any other notification
        let told = Some(notice_carry(NoticeCarry::Told { room: "r".into(), agent: "a1".into() }));
        assert_eq!(notice_response(told, Some(notice_aloud_id()), None), NoticeResponse::Nothing);
    }
}
