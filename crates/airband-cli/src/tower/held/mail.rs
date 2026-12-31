//! A phone line belongs to the addressed session even while that session has no holder.
//! Keep the batch separately while a holder may have it. A lost response is not permission
//! to send it twice.
use super::*;
use std::collections::BTreeMap;

#[derive(Default, Serialize, Deserialize)]
pub(in crate::tower) struct Mail {
    #[serde(default)]
    parked: BTreeMap<String, Vec<Queued>>,
    #[serde(default)]
    sending: BTreeMap<String, Batch>,
    // IDs only. Nothing here can be dispatched or block the next turn.
    #[serde(default, skip_serializing_if = "std::collections::VecDeque::is_empty")]
    late: std::collections::VecDeque<Late>,
}

#[derive(Serialize, Deserialize)]
struct Late {
    agent: String,
    receipt: String,
    lines: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Batch {
    #[serde(default)]
    sent_at: u64,
    receipt: String,
    lines: Vec<Queued>,
}

impl Mail {
    pub(in crate::tower) fn unconfirmed_since(&self, id: &str) -> Option<u64> {
        self.sending.get(id).map(|b| b.sent_at).filter(|at| *at != 0)
    }

    pub(in crate::tower) fn restore(&mut self, session: &mut Session) {
        if let Some(lines) = self.parked.remove(&session.agent.id) {
            session.queue.splice(0..0, lines);
        }
    }

    pub(super) fn withdraw(&mut self, line: &str, held_by: &mut Vec<String>) {
        self.parked.retain(|id, lines| {
            let before = lines.len();
            lines.retain(|q| q.line != line);
            if before != lines.len() { held_by.push(id.clone()); }
            !lines.is_empty()
        });
    }

    pub(super) fn matches(&self, id: &str, receipt: &str) -> bool {
        self.sending.get(id).is_some_and(|b| b.receipt == receipt)
    }

    pub(in crate::tower) fn sending(&self, id: &str) -> bool {
        self.sending.contains_key(id)
    }

    /// Whether this line has been written to this agent and not yet confirmed by it.
    pub(in crate::tower) fn given(&self, id: &str, line: &str) -> bool {
        self.sending.get(id).is_some_and(|b| b.lines.iter().any(|q| q.line == line))
    }

    pub(in crate::tower) fn waiting(&self, line: &str) -> bool {
        self.parked.values().chain(self.sending.values().map(|b| &b.lines))
            .any(|lines| lines.iter().any(|q| q.line == line))
    }
}

impl Inner {
    pub(in crate::tower) fn park_queue(&mut self, id: &str) {
        if let Some(s) = self.session(id).filter(|s| !s.queue.is_empty()) {
            let lines = std::mem::take(&mut s.queue);
            self.mail.parked.entry(id.to_string()).or_default().extend(lines);
        }
    }

    pub(super) fn reserve_terminal(&mut self, id: &str, receipt: &str) -> Option<(Deliver, String, String)> {
        if self.mail.sending(id) || self.restarting.contains(id) { return None }
        let s = self.session(id).filter(|s| !s.queue.is_empty() && s.at_keyboard.is_none())?;
        let how = s.agent.deliver.clone().filter(|how| *how != Deliver::Held)?;
        let first = s.queue.remove(0);
        let content = match how {
            Deliver::Harness { .. } => first.words.clone(),
            _ => format!("{}\n\n{}", deliver::FROM_PHONE, first.words),
        };
        let line = first.line.clone();
        self.mail.sending.insert(id.into(), Batch { sent_at: now_ms(), receipt: receipt.into(), lines: vec![first] });
        Some((how, line, content))
    }

    pub(super) fn terminal_result(&mut self, id: &str, receipt: &str, result: deliver::Took) {
        let Some(batch) = self.matching_mail(id, receipt) else { return };
        let held = match result {
            deliver::Took::Has => None,
            deliver::Took::Saying(r) => {
                if !self.handed.contains_key(&r) { Some(Held::TurnedAway) }
                else {
                    match self.stands(&r, &format!("terminal {r}")) {
                        handed::Stands::Has => None,
                        handed::Stands::TurnedAway => Some(Held::TurnedAway),
                        handed::Stands::Pending { .. } => Some(Held::There),
                    }
                }
            }
        };
        for q in batch.lines { self.finish_line(&q.line, held, None); }
    }

    pub(in crate::tower) fn reserve_remote(&mut self, id: &str, receipt: &str) -> Option<(Agent, String, Vec<String>)> {
        if self.restarting.contains(id) || self.mail.sending(id) { return None }
        if self.permits.values().any(|p| p.agent_id == id && p.decided.is_none() && p.question != Some(airband_core::agent::QuestionBehavior::Nonblocking)) {
            return None;
        }
        if !self.find(id).is_some_and(|s| crate::tower::remote::candidate(self, s) && s.waiting && !s.interrupting && !s.queue.is_empty()) {
            return None;
        }
        let s = self.session(id)?;
        s.waiting = false;
        let agent = s.agent.clone();
        let take = next_turn(&s.queue);
        let lines: Vec<_> = s.queue.drain(..take).collect();
        let words = lines.iter().map(|q| q.words.as_str()).collect::<Vec<_>>().join("\n\n");
        let ids = lines.iter().map(|q| q.line.clone()).collect();
        self.mail.sending.insert(id.into(), Batch { sent_at: now_ms(), receipt: receipt.into(), lines });
        self.no_longer_waiting(id);
        Some((agent, words, ids))
    }

    pub(in crate::tower) fn reserve_mail(&mut self, id: &str, receipt: &str) -> Option<(String, Vec<String>)> {
        if self.restarting.contains(id) || self.mail.sending(id) { return None }
        let s = self.session(id).filter(|s| s.agent.deliver == Some(Deliver::Held) && s.waiting && !s.interrupting && !s.queue.is_empty())?;
        s.waiting = false;
        let take = next_turn(&s.queue);
        let lines: Vec<_> = s.queue.drain(..take).collect();
        let words = lines.iter().map(|q| q.words.as_str()).collect::<Vec<_>>().join("\n\n");
        let ids = lines.iter().map(|q| q.line.clone()).collect();
        self.mail.sending.insert(id.into(), Batch { sent_at: now_ms(), receipt: receipt.into(), lines });
        self.no_longer_waiting(id);
        Some((words, ids))
    }

    /// Send now for an agent that reads what it is given between the steps of its turn: the line he chose, and
    /// those he said before it, are claimed while it works. It is not marked as starting a turn: it is in one.
    /// None when the line cannot go this way (a command of its tool's, which needs a turn of its own, among them).
    pub(super) fn reserve_within_turn(&mut self, id: &str, line: &str, receipt: &str) -> Option<(String, Vec<Queued>)> {
        if self.restarting.contains(id) || self.mail.sending(id) { return None }
        let s = self.session(id).filter(|s| s.agent.deliver == Some(Deliver::Held) && !s.waiting && !s.interrupting && s.at_keyboard.is_none())?;
        let at = s.queue.iter().position(|q| q.line == line)?;
        if s.queue[..=at].iter().any(|q| q.words.starts_with('/')) { return None }
        let lines: Vec<_> = s.queue.drain(..=at).collect();
        let words = lines.iter().map(|q| q.words.as_str()).collect::<Vec<_>>().join("\n\n");
        self.mail.sending.insert(id.into(), Batch { sent_at: now_ms(), receipt: receipt.into(), lines: lines.clone() });
        Some((words, lines))
    }

    /// What was claimed within a turn was not written to its holder: it waits again, in front, and whether the
    /// agent is in a turn is left as it is. The turn may have ended meanwhile and closed the claim as turned
    /// away ([`Inner::end_mail`]): a line known not to have been written is no such thing, and is his queued
    /// line again, unless he took it back.
    pub(super) fn put_back(&mut self, id: &str, receipt: &str, claimed: Vec<Queued>) {
        let lines = match self.matching_mail(id, receipt) {
            Some(batch) => batch.lines,
            None => {
                let Some(at) = self.mail.late.iter().position(|r| r.agent == id && r.receipt == receipt) else { return };
                self.mail.late.remove(at);
                let mut back = Vec::new();
                for q in claimed {
                    let Some(e) = self.log.iter_mut().find(|e| e.id == q.line) else { continue };
                    if e.held != Some(Held::TurnedAway) || e.seen.is_some() { continue }
                    e.held = Some(Held::Queued);
                    self.touch(&q.line);
                    back.push(q);
                }
                back
            }
        };
        match self.session(id) {
            Some(s) => { s.queue.splice(0..0, lines); }
            None => { self.mail.parked.entry(id.into()).or_default().splice(0..0, lines); }
        }
    }

    pub(in crate::tower) fn return_mail(&mut self, id: &str, receipt: &str) {
        let Some(batch) = self.matching_mail(id, receipt) else { return };
        let restore_waiting = self.find(id).is_some_and(|s| s.agent.deliver == Some(Deliver::Held) || crate::tower::remote::candidate(self, s));
        if let Some(s) = self.session(id) {
            if restore_waiting { s.waiting = true; }
            s.queue.splice(0..0, batch.lines);
        } else {
            self.mail.parked.entry(id.into()).or_default().splice(0..0, batch.lines);
        }
    }

    /// Give up on a queued remote-conversation batch after repeated open failures: keep the user's lines
    /// visible in the chat marked as not delivered (`Held::TurnedAway`) and restore the session to waiting.
    pub(in crate::tower) fn fail_remote_mail(&mut self, id: &str, receipt: &str) -> bool {
        let Some(batch) = self.matching_mail(id, receipt) else { return false };
        if let Some(s) = self.session(id) {
            s.waiting = true;
        }
        for q in batch.lines {
            self.finish_line(&q.line, Some(Held::TurnedAway), None);
        }
        true
    }

    fn matching_mail(&mut self, id: &str, receipt: &str) -> Option<Batch> {
        self.mail.sending.get(id).filter(|b| b.receipt == receipt)?;
        self.mail.sending.remove(id)
    }

    /// A stop before acknowledgement leaves the line unconfirmed. Never use the
    /// next turn's answer, or the mere disappearance of a receipt, as proof.
    pub(in crate::tower) fn end_mail(&mut self, id: &str) {
        if let Some(batch) = self.mail.sending.remove(id) {
            log(format!("{}: {} queued lines ended without acknowledgement", short_id(id), batch.lines.len()));
            self.mail.late.push_back(Late {
                agent: id.to_string(), receipt: batch.receipt,
                lines: batch.lines.iter().map(|q| q.line.clone()).collect(),
            });
            while self.mail.late.len() > 256 { self.mail.late.pop_front(); }
            for q in batch.lines {
                self.finish_line(&q.line, Some(Held::TurnedAway), None);
            }
        }
    }

    /// The tool can record the exact receipt after the previous turn ended.
    /// Reconcile only that line, without claiming or ending the current turn.
    pub(in crate::tower) fn late_mail(&mut self, id: &str, receipt: &str, at: u64) {
        let Some(index) = self.mail.late.iter().position(|r| r.agent == id && r.receipt == receipt) else { return };
        let Some(batch) = self.mail.late.remove(index) else { return };
        for line in batch.lines {
            if self.mail.waiting(&line) || self.sessions.iter().any(|s| s.queue.iter().any(|q| q.line == line)) { continue }
            if let Some(e) = self.log.iter_mut().find(|e| e.id == line)
                && e.his && e.held == Some(Held::TurnedAway) && e.seen.is_none()
                && matches!(e.to_agents.as_slice(), [to] if to == id)
            {
                e.held = None;
                e.seen = Some(at);
                self.touch(&line);
            }
        }
    }

    pub(in crate::tower) fn accept_mail(&mut self, id: &str, receipt: &str, at: u64) -> bool {
        let Some(batch) = self.matching_mail(id, receipt) else { return false };
        for q in batch.lines { self.finish_line(&q.line, None, Some(at)); }
        true
    }

    fn finish_line(&mut self, line: &str, outcome: Option<Held>, at: Option<u64>) {
        let still_waiting = self.mail.waiting(line) || self.sessions.iter().any(|s| s.queue.iter().any(|q| q.line == line));
        if let Some(e) = self.log.iter_mut().find(|e| e.id == line) {
            if matches!(e.held, Some(Held::Cancelled | Held::TurnedAway)) { return }
            if outcome.is_some() || !still_waiting { e.held = outcome; }
            if !still_waiting && e.seen.is_none() { e.seen = at; }
            self.touch(line);
        } else if let Some(at) = at.filter(|_| !still_waiting) && self.early_reads.len() < LOG_KEEP {
            self.early_reads.entry(line.into()).or_insert(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addressed() -> (Arc<App>, Agent) {
        let app = crate::tower::http::tests::app(&format!("queued-mail-{}", config::random_hex(4)));
        let agent = Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("recipient", "test") };
        {
            let mut inner = app.change();
            inner.check_in(&agent).unwrap();
            let s = inner.session("recipient").unwrap();
            s.waiting = true;
            s.queue.push(Queued { line: "line".into(), words: "verify this".into() });
            inner.record(Entry { id: "line".into(), full: "verify this".into(), his: true, to_agents: vec!["recipient".into()], held: Some(Held::Queued), ..Entry::default() });
        }
        (app, agent)
    }

    #[tokio::test]
    async fn saved_queue_follows_only_the_same_session_and_is_consumed_once() {
        let (app, agent) = addressed();
        let mut inner = app.change();
        inner.remove("recipient");
        inner.mail = serde_json::from_slice(&serde_json::to_vec(&inner.mail).unwrap()).unwrap();
        inner.check_in(&Agent { id: "replacement".into(), ..agent.clone() }).unwrap();
        assert!(inner.find("replacement").unwrap().queue.is_empty());
        inner.check_in(&agent).unwrap();
        inner.session("recipient").unwrap().waiting = true;
        let (words, _) = inner.reserve_mail("recipient", "claim").unwrap();
        assert_eq!(words, "verify this");
        inner.mail = serde_json::from_slice(&serde_json::to_vec(&inner.mail).unwrap()).unwrap();
        inner.session("recipient").unwrap().waiting = true;
        assert!(inner.reserve_mail("recipient", "again").is_none());
        assert!(!inner.accept_mail("replacement", "claim", 10));
        assert!(!inner.accept_mail("recipient", "other", 11));
        assert_eq!(inner.entry("line").unwrap().held, Some(Held::Queued));
        assert!(inner.entry("line").unwrap().seen.is_none());
        assert!(inner.accept_mail("recipient", "claim", 12));
        assert!(!inner.accept_mail("recipient", "claim", 13));
        assert_eq!(inner.entry("line").unwrap().seen, Some(12));
        assert_eq!(inner.entry("line").unwrap().held, None);
    }

    #[tokio::test]
    async fn saved_queue_failed_handoff_can_be_withdrawn_in_the_replacement_gap() {
        let (app, agent) = addressed();
        {
            let mut inner = app.change();
            inner.reserve_mail("recipient", "claim").unwrap();
            inner.remove("recipient");
            inner.return_mail("recipient", "claim");
        }
        unsend(&app, "line").unwrap();
        let mut inner = app.change();
        inner.check_in(&agent).unwrap();
        assert!(inner.find("recipient").unwrap().queue.is_empty());
        assert!(!inner.accept_mail("recipient", "claim", 10));
        assert_eq!(inner.entry("line").unwrap().held, Some(Held::Cancelled));
        assert!(inner.entry("line").unwrap().seen.is_none());
    }

    #[tokio::test]
    async fn a_line_sent_within_a_turn_is_claimed_without_ending_or_starting_one() {
        let (app, _) = addressed();
        let mut inner = app.change();
        // between turns there is nothing to send it into
        assert!(inner.reserve_within_turn("recipient", "line", "now").is_none());
        let s = inner.session("recipient").unwrap();
        s.waiting = false;
        s.queue.push(Queued { line: "later".into(), words: "and this".into() });
        s.queue.push(Queued { line: "command".into(), words: "/compact".into() });
        // a command of its tool's needs a turn of its own
        assert!(inner.reserve_within_turn("recipient", "command", "now").is_none());
        let (words, claimed) = inner.reserve_within_turn("recipient", "later", "now").unwrap();
        assert_eq!(words, "verify this\n\nand this");
        assert_eq!(claimed.iter().map(|q| q.line.as_str()).collect::<Vec<_>>(), ["line", "later"]);
        let s = inner.find("recipient").unwrap();
        assert!(!s.waiting && s.queue.len() == 1);
        // one claim at a time, and one that did not go waits in front again
        assert!(inner.reserve_within_turn("recipient", "command", "again").is_none());
        inner.put_back("recipient", "now", claimed);
        let s = inner.find("recipient").unwrap();
        assert!(!s.waiting);
        assert_eq!(s.queue.iter().map(|q| q.line.as_str()).collect::<Vec<_>>(), ["line", "later", "command"]);
        inner.reserve_within_turn("recipient", "line", "second").unwrap();
        assert!(inner.accept_mail("recipient", "second", 12));
        assert_eq!(inner.entry("line").unwrap().seen, Some(12));
    }

    #[tokio::test]
    async fn a_line_claimed_within_a_turn_that_ended_before_it_was_written_is_queued_again() {
        let (app, _) = addressed();
        let claimed = {
            let mut inner = app.change();
            inner.session("recipient").unwrap().waiting = false;
            inner.reserve_within_turn("recipient", "line", "now").unwrap().1
        };
        // the turn ends before the holder is written to: the claim is closed as turned away
        release(&app, "recipient");
        let mut inner = app.change();
        assert_eq!(inner.entry("line").unwrap().held, Some(Held::TurnedAway));
        // another claim's failure changes nothing
        inner.put_back("recipient", "other", claimed.clone());
        assert_eq!(inner.entry("line").unwrap().held, Some(Held::TurnedAway));
        inner.put_back("recipient", "now", claimed.clone());
        assert_eq!(inner.entry("line").unwrap().held, Some(Held::Queued));
        let s = inner.find("recipient").unwrap();
        assert!(s.waiting, "the turn's end stands");
        assert_eq!(s.queue.iter().map(|q| q.line.as_str()).collect::<Vec<_>>(), ["line"]);
        // only once, and never a line the agent has since said it read
        inner.put_back("recipient", "now", claimed);
        assert_eq!(inner.find("recipient").unwrap().queue.len(), 1);
    }

    #[tokio::test]
    async fn a_receipt_for_a_line_given_within_a_turn_counts_even_after_the_turn_ended() {
        let (app, _) = addressed();
        {
            let mut inner = app.change();
            inner.session("recipient").unwrap().waiting = false;
            inner.reserve_within_turn("recipient", "line", "now").unwrap();
        }
        // written, the answer lost, and the turn over before the tool recorded it
        release(&app, "recipient");
        let mut inner = app.change();
        inner.took_from("recipient", "now", 21);
        let line = inner.entry("line").unwrap();
        assert_eq!((line.held, line.seen), (None, Some(21)));
        assert!(inner.find("recipient").unwrap().queue.is_empty());
    }

    #[tokio::test]
    async fn saved_queue_stopped_before_receipt_keeps_the_unread_line() {
        let (app, _) = addressed();
        app.change().reserve_mail("recipient", "claim").unwrap();
        release(&app, "recipient");
        let mut inner = app.change();
        assert!(!inner.accept_mail("recipient", "claim", 10));
        let line = inner.entry("line").unwrap();
        assert_eq!(line.held, Some(Held::TurnedAway));
        assert!(line.seen.is_none());
        assert_eq!(line.full, "verify this");
    }

    #[tokio::test]
    async fn saved_queue_late_native_receipt_corrects_only_the_old_single_recipient_line() {
        let (app, _) = addressed();
        let mut inner = app.change();
        inner.reserve_mail("recipient", "first").unwrap();
        inner.end_mail("recipient");
        let saved = serde_json::to_string(&inner.mail).unwrap();
        assert!(!saved.contains("verify this"));
        inner.mail = serde_json::from_str(&saved).unwrap();
        let s = inner.session("recipient").unwrap();
        s.waiting = true;
        s.queue.push(Queued { line: "next".into(), words: "verify this".into() });
        inner.reserve_mail("recipient", "second").unwrap();
        inner.took_from("other", "first", 11);
        inner.took_from("recipient", "unknown", 12);
        assert_eq!(inner.entry("line").unwrap().held, Some(Held::TurnedAway));
        inner.took_from("recipient", "first", 13);
        inner.took_from("recipient", "first", 14);
        let old = inner.entry("line").unwrap();
        assert_eq!(old.held, None);
        assert_eq!(old.seen, Some(13));
        assert!(inner.mail.matches("recipient", "second"));
        assert!(!inner.find("recipient").unwrap().waiting);
        assert!(inner.find("recipient").unwrap().queue.is_empty());
    }

    #[tokio::test]
    async fn saved_queue_late_receipt_cannot_clear_a_cancelled_or_shared_line() {
        for shared in [false, true] {
            let (app, _) = addressed();
            let mut inner = app.change();
            inner.reserve_mail("recipient", "first").unwrap();
            inner.end_mail("recipient");
            let old = inner.log.iter_mut().find(|e| e.id == "line").unwrap();
            if shared { old.to_agents.push("other".into()); } else { old.held = Some(Held::Cancelled); }
            inner.took_from("recipient", "first", 11);
            let old = inner.entry("line").unwrap();
            assert!(old.seen.is_none());
            assert_eq!(old.held, Some(if shared { Held::TurnedAway } else { Held::Cancelled }));
        }
    }
}
