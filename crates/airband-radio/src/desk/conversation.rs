//! A conversation between agents on two of his computers, opened from one of its messages in an agent's chat:
//! who asked whom, each message in order, and where each task stands. Asked of every computer that has a
//! message of it, put together by the messages' ids, and asked again when a computer's chat brings a new one.
use super::*;
use airband_core::radio::{PeerState, PeerThread};

#[uniffi::export]
impl Desk {
    /// He tapped a message between agents on two of his computers ([`ChatMessage::peer`]): its whole
    /// conversation is fetched, and the view has it, or that it is on its way, or why it could not be had
    /// ([`DeskView::thread`]). Returns at once.
    pub fn open_thread(&self, thread: String) {
        {
            let mut state = self.shared.state.lock().unwrap();
            if state.thread.as_ref().is_some_and(|t| t.id == thread && !matches!(t.state, DeskThreadState::Failed { .. })) {
                return;
            }
            state.thread = Some(DeskThread { id: thread.clone(), state: DeskThreadState::Loading });
        }
        self.shared.host.changed();
        self.fetch_thread(thread);
    }
    /// He closed the conversation: what was fetched of it is let go.
    pub fn close_thread(&self) {
        self.shared.state.lock().unwrap().thread = None;
        self.shared.host.changed();
    }
}

impl Desk {
    /// Ask every computer that has a message of the conversation for it, on a thread of its own, and put what
    /// comes in the view while it is still open. Asked again while it is on screen, a failure leaves what he
    /// is reading as it was.
    pub(super) fn fetch_thread(&self, id: String) {
        let radios: Vec<Arc<Radio>> = self.shared.state.lock().unwrap().computers.iter().filter(|s| s.messages.iter().any(|m| m.peer.as_ref().is_some_and(|p| p.thread == id))).map(|s| s.radio.clone()).collect();
        let shared = self.shared.clone();
        thread::spawn(move || {
            let mut got = Vec::new();
            let mut failed = RadioError::gone("conversation");
            for radio in radios {
                match radio.thread(&id) {
                    Ok(t) => got.push(t),
                    Err(e) => failed = e,
                }
            }
            {
                let mut state = shared.state.lock().unwrap();
                let Some(open) = state.thread.as_mut().filter(|t| t.id == id) else { return };
                match (got.is_empty(), &open.state) {
                    (true, DeskThreadState::Here { .. }) => return,
                    (true, _) => open.state = DeskThreadState::Failed { why: failed.said() },
                    (false, _) => open.state = DeskThreadState::Here { turns: turns_of(got) },
                }
            }
            shared.host.changed();
        });
    }
}

/// The conversation as each computer has it, put together: each message once, oldest first (an answer after
/// what it answers), and the state of each task under its last message when it has no answer.
pub(super) fn turns_of(threads: Vec<PeerThread>) -> Vec<ThreadTurn> {
    let mut seen = HashSet::new();
    let mut all: Vec<airband_core::radio::PeerTurn> = threads.into_iter().flat_map(|t| t.turns).filter(|t| seen.insert(t.id.clone())).collect();
    all.sort_by_key(|t| (t.at, t.answer));
    let answered: HashSet<String> = all.iter().filter(|t| t.answer).map(|t| t.task.clone()).collect();
    let last: HashMap<String, usize> = all.iter().enumerate().map(|(i, t)| (t.task.clone(), i)).collect();
    all.iter()
        .enumerate()
        .map(|(i, t)| {
            let open = last.get(&t.task) == Some(&i) && !answered.contains(&t.task);
            // a task that finished saying nothing is done: the message above says what was asked
            let state = Some(t.state).filter(|s| open && *s != PeerState::Done);
            ThreadTurn { id: t.id.to_string(), at: t.at, from: t.from.clone(), to: t.to.clone(), answer: t.answer, text: t.text.clone(), state }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::radio::{PeerParty, PeerTurn};

    fn turn(id: &str, task: &str, at: u64, answer: bool, state: PeerState) -> PeerTurn {
        let (a, b) = (PeerParty { computer: "mac".into(), agent: "shop 1".into() }, PeerParty { computer: "windows".into(), agent: "web 2".into() });
        let (from, to) = if answer { (b, a) } else { (a, b) };
        PeerTurn { id: id.into(), task: task.into(), at, from, to, answer, text: id.into(), state }
    }

    #[test]
    fn a_conversation_from_both_computers_is_each_message_once_in_order_with_the_state_of_what_is_unanswered() {
        // the same exchange from each side, under the same ids, and a newer question only one has yet
        let mac = PeerThread { id: "th".into(), turns: vec![turn("ask", "t1", 10, false, PeerState::Done), turn("back", "t1", 20, true, PeerState::Done), turn("again", "t2", 30, false, PeerState::Working)] };
        let windows = PeerThread { id: "th".into(), turns: vec![turn("back", "t1", 21, true, PeerState::Done), turn("ask", "t1", 11, false, PeerState::Done)] };
        let turns = turns_of(vec![mac, windows]);
        let shown: Vec<(&str, bool, Option<PeerState>)> = turns.iter().map(|t| (t.id.as_str(), t.answer, t.state)).collect();
        assert_eq!(shown, vec![("ask", false, None), ("back", true, None), ("again", false, Some(PeerState::Working))]);
        assert_eq!((turns[1].from.agent.as_str(), turns[1].to.agent.as_str()), ("web 2", "shop 1"), "who answered whom");
        // one that ended without an answer says how; one that finished saying nothing says nothing
        let ended = turns_of(vec![PeerThread { id: "th".into(), turns: vec![turn("a", "t1", 1, false, PeerState::TurnedDown), turn("b", "t2", 2, false, PeerState::Done)] }]);
        assert_eq!(ended.iter().map(|t| t.state).collect::<Vec<_>>(), vec![Some(PeerState::TurnedDown), None]);
    }
}
