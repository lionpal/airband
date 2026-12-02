//! His words handed to an agent's tool that says afterwards what came of them: it may hold them at his computer
//! until he lets them in there, let them in, or turn them away (`airband_core::agent::SocketNews`). Until it
//! says, the radio that sent them keeps them (`Reply::pending`), and his line shows as held while it is. What the
//! tool says is applied here, by the id the message went under; hearing it is an edge (`edges::replies`).
//!
//! A tool that lets a message straight in says nothing: then the first word of it is the agent's own record
//! taking it in (`Inner::took`).
use super::*;
use airband_core::agent::{Came, MessageStatus, TurnedAway};
use airband_core::radio::{Missed, NotReachable, Undelivered};

/// How many answers that waited on a tool are kept once settled, besides those still waiting.
const DUE_KEEP: usize = 512;

/// One message handed over, under the id it went under.
#[derive(Debug, Clone)]
pub(super) struct Handed {
    /// The agent it went to, by id.
    agent: String,
    /// The address its session speaks from: what comes from any other is not about this message.
    #[cfg_attr(all(not(unix), not(test)), expect(dead_code, reason = "only a Unix socket hears what a session says back: this system has none yet"))]
    from: String,
    /// The chat lines it carried.
    lines: Vec<String>,
    /// The utterance it came of, once that is known.
    said: Option<String>,
    /// The tool said it holds it at his computer.
    held: bool,
    /// What the tool said that settled it, said before the utterance was known.
    ended: Option<Result<(), TurnedAway>>,
}

/// Where one message stands with its tool when the answer to his utterance is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stands {
    /// It has it.
    Has,
    /// It turned it away.
    TurnedAway,
    /// It has yet to say; `held` when it said it holds it at his computer.
    Pending { held: bool },
}

impl Inner {
    /// A message is about to go under `receipt` to `agent`, whose session speaks `from` that address: what it
    /// says about it is listened for from now, before it can say anything.
    pub(super) fn hand(&mut self, receipt: &str, agent: &str, from: String, lines: &[String]) {
        self.handed.insert(receipt.to_string(), Handed { agent: agent.to_string(), from, lines: lines.to_vec(), said: None, held: false, ended: None });
    }

    /// It never went: nothing will be said about it.
    pub(super) fn unhand(&mut self, receipt: &str) {
        self.handed.remove(receipt);
    }

    /// The answer to `utterance` is being made: where the message under `receipt` stands. One still to be
    /// settled is from now on settled again with that utterance.
    pub(super) fn stands(&mut self, receipt: &str, utterance: &str) -> Stands {
        let Some(h) = self.handed.get_mut(receipt) else { return Stands::Has };
        match h.ended {
            Some(Ok(())) => {
                self.handed.remove(receipt);
                Stands::Has
            }
            Some(Err(_)) => {
                self.handed.remove(receipt);
                Stands::TurnedAway
            }
            None => {
                h.said = Some(utterance.to_string());
                Stands::Pending { held: h.held }
            }
        }
    }

    /// The answer to an utterance leaves agents pending: it is kept, to be changed and told again as each tool says.
    pub(super) fn due(&mut self, utterance: &str, radio: &str, reply: &Reply) {
        if !reply.pending.is_empty() {
            self.due.insert(utterance.to_string(), (radio.to_string(), reply.clone()));
        }
    }

    /// What a session said back. Only a message that went to the session it speaks for is changed. How many
    /// messages it was about.
    #[cfg_attr(all(not(unix), not(test)), expect(dead_code, reason = "only a Unix socket hears what a session says back: this system has none yet"))]
    pub(super) fn news(&mut self, status: &MessageStatus) -> usize {
        let came = status.came();
        let mine: Vec<String> = status.ids().into_iter().filter(|id| self.handed.get(id).is_some_and(|h| h.from == status.from)).collect();
        for id in &mine {
            self.came(id, came);
        }
        mine.len()
    }

    /// What came of the message under `receipt`, as its tool says, or as the agent's own record shows.
    pub(super) fn came(&mut self, receipt: &str, came: Came) {
        let Some(h) = self.handed.get_mut(receipt) else { return };
        match came {
            Came::Held => {
                h.held = true;
                let lines = h.lines.clone();
                for line in lines {
                    self.mark(&line, Some(Held::There));
                }
            }
            Came::Delivered => self.ended(receipt, Ok(())),
            Came::TurnedAway(why) => self.ended(receipt, Err(why)),
        }
    }

    /// The tool has said the last of the message under `receipt`.
    fn ended(&mut self, receipt: &str, outcome: Result<(), TurnedAway>) {
        let Some(h) = self.handed.get_mut(receipt) else { return };
        // said before the answer to his words is made: that answer takes it from here
        let Some(said) = h.said.clone() else {
            h.ended = Some(outcome);
            return;
        };
        let Some(h) = self.handed.remove(receipt) else { return };
        log(format!("agent {}: its tool says the message under {} {}", short_id(&h.agent), &receipt[..8.min(receipt.len())], match outcome {
            Ok(()) => "is let in".to_string(),
            Err(why) => format!("is turned away ({why:?})"),
        }));
        for line in &h.lines {
            match outcome {
                Ok(()) => self.let_in(line),
                Err(_) => self.turned_away(line, &h.agent),
            }
        }
        let Some((radio, mut reply)) = self.due.get(&said).cloned() else { return };
        reply.pending.retain(|a| *a != h.agent);
        if outcome.is_err() {
            let name = self.find(&h.agent).map(|s| s.callsign.text()).unwrap_or_else(|| "That agent".into());
            missed(&mut reply, &h.agent, NotReachable::TurnedAway);
            reply.say = format!("{name} did not get it.");
        }
        self.told_again(&said, &radio, reply);
    }

    /// The answer to an utterance has changed: written down, and told to the radio that said it. It is kept
    /// here too, so a radio that asks again meanwhile is told it as it now is, whether or not the database has
    /// it yet; the oldest settled ones make way, long since written.
    fn told_again(&mut self, utterance: &str, radio: &str, reply: Reply) {
        self.answered.push((utterance.to_string(), reply.clone()));
        self.due.insert(utterance.to_string(), (radio.to_string(), reply.clone()));
        if self.due.len() > DUE_KEEP {
            let settled: Vec<String> = self.due.iter().filter(|(_, (_, r))| r.pending.is_empty()).map(|(u, _)| u.clone()).collect();
            for u in settled.into_iter().take(self.due.len() - DUE_KEEP) {
                self.due.remove(&u);
            }
        }
        self.settle(radio, utterance, airband_core::radio::Outcome::Answered { reply });
    }

    /// The answer kept for an utterance, asked after again: as it stands now. One that waited on a tool this
    /// tower no longer listens to (it has restarted since) can never hear: it is not known whether those agents
    /// have his words, and he is told so.
    pub(super) fn answer_now(&mut self, utterance: &str, kept: Reply) -> Reply {
        if let Some((_, reply)) = self.due.get(utterance) {
            return reply.clone();
        }
        if kept.pending.is_empty() {
            return kept;
        }
        let mut reply = Reply { pending: Vec::new(), ..kept.clone() };
        for agent in &kept.pending {
            missed(&mut reply, agent, NotReachable::Untold);
        }
        reply.say = "airband restarted before it was let in.".into();
        self.answered.push((utterance.to_string(), reply.clone()));
        reply
    }

    /// A line his words are, now let in: no longer held, unless another tool it went to still holds it.
    fn let_in(&mut self, line: &str) {
        let still = self.handed.values().any(|h| h.held && h.lines.iter().any(|l| l == line));
        if !still && self.log.iter().any(|e| e.id == line && e.held == Some(Held::There)) {
            self.mark(line, None);
        }
    }

    /// A line his words are, turned away by this agent's tool: the agent is no longer among those it went to,
    /// and one that went to nobody now did not go.
    fn turned_away(&mut self, line: &str, agent: &str) {
        let Some(e) = self.log.iter_mut().find(|e| e.id == line) else { return };
        if let Some(at) = e.to_agents.iter().position(|a| a == agent) {
            e.to_agents.remove(at);
            if at < e.to.len() {
                e.to.remove(at);
            }
        }
        let nobody = e.to_agents.is_empty();
        self.touch(line);
        if nobody {
            self.mark(line, Some(Held::TurnedAway));
        } else {
            self.let_in(line);
        }
    }

    /// Where one line stands, changed.
    fn mark(&mut self, line: &str, held: Option<Held>) {
        if let Some(e) = self.log.iter_mut().find(|e| e.id == line && !matches!(e.held, Some(Held::Cancelled | Held::TurnedAway))) {
            e.held = held;
            self.touch(line);
        }
    }
}

/// `agent` did not get his words, for `why`: among what the answer says was not delivered.
fn missed(reply: &mut Reply, agent: &str, why: NotReachable) {
    let one = Missed { agent: agent.to_string(), why };
    match reply.undelivered.as_deref_mut() {
        Some(Undelivered::Missed { missed }) => missed.push(one),
        _ => reply.undelivered = Some(Box::new(Undelivered::Missed { missed: vec![one] })),
    }
    reply.done = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::agent::Status;
    #[cfg(unix)]
    use airband_core::agent::{SocketControl, SocketNews};

    /// What a session at `from` says of the message under `id`.
    fn status(from: &str, id: &str, status: Status) -> MessageStatus {
        MessageStatus { status, status_detail: None, from: from.into(), orig_msg_id: Some(id.into()), dropped_msg_ids: Vec::new() }
    }

    /// A tower with one agent, `a`, and a line of his that went to it under `r1`, from utterance `u1`.
    fn handed_one(name: &str) -> Arc<App> {
        let app = crate::tower::http::tests::app(name);
        let mut inner = app.change();
        inner.check_in(&airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") }).unwrap();
        let to = vec![inner.find("a").unwrap().clone()];
        inner.record(Entry::his("l1".into(), &to, "ship it".into()));
        inner.hand("r1", "a", "uds:/s/1.sock".into(), &["l1".to_string()]);
        drop(inner);
        app
    }

    fn line(app: &App) -> airband_core::radio::Message {
        let inner = app.read();
        inner.message(inner.log.iter().find(|e| e.id == "l1").unwrap())
    }

    fn told(app: &App) -> Vec<Reply> {
        app.read().settled_for("radio", None).into_iter().filter(|s| s.id == "u1").filter_map(|s| match s.outcome {
            airband_core::radio::Outcome::Answered { reply } => Some(reply),
            _ => None,
        }).collect()
    }

    #[tokio::test]
    async fn a_message_held_at_his_computer_shows_so_until_it_is_let_in_and_the_radio_is_told_once_it_is() {
        let app = handed_one("handed-let-in");
        assert_eq!(app.change().stands("r1", "u1"), Stands::Pending { held: false });
        app.change().due("u1", "radio", &Reply { say: "Sent to shop one.".into(), done: true, pending: vec!["a".into()], ..Reply::default() });
        // news from another session is not about this message, whatever id it names
        assert_eq!(app.change().news(&status("uds:/s/2.sock", "r1", Status::Held)), 0);
        assert!(!line(&app).held_there);
        assert_eq!(app.change().news(&status("uds:/s/1.sock", "r1", Status::Held)), 1);
        assert!(line(&app).held_there);
        assert!(told(&app).is_empty(), "held is no outcome: the radio keeps it as handed over");
        app.change().news(&status("uds:/s/1.sock", "r1", Status::Delivered));
        assert!(!line(&app).held_there && !line(&app).cancelled);
        let told = told(&app);
        assert_eq!(told.len(), 1);
        assert!(told[0].pending.is_empty() && told[0].undelivered.is_none() && told[0].done, "{:?}", told[0]);
        // asked again, it is answered as it now stands, before the database has it
        assert!(app.change().answer_now("u1", Reply { pending: vec!["a".into()], ..Reply::default() }).pending.is_empty());
    }

    #[tokio::test]
    async fn a_message_turned_away_is_not_delivered_and_goes_back_to_the_radio_with_why() {
        for (how, said) in [(Status::Denied, None), (Status::Expired, None), (Status::Expired, Some(airband_core::agent::StatusDetail::Refused)), (Status::Refused, None), (Status::Dropped, None)] {
            let app = handed_one("handed-turned-away");
            app.change().stands("r1", "u1");
            app.change().due("u1", "radio", &Reply { say: "Sent to shop one.".into(), done: true, pending: vec!["a".into()], ..Reply::default() });
            app.change().news(&status("uds:/s/1.sock", "r1", Status::Held));
            app.change().news(&MessageStatus { status_detail: said, ..status("uds:/s/1.sock", "r1", how) });
            // the line did not go: the radio keeps his words as not delivered, and offers to send them again
            assert!(line(&app).cancelled && !line(&app).held_there, "{how:?}");
            let told = told(&app);
            assert_eq!(told.len(), 1, "{how:?}");
            assert!(told[0].pending.is_empty() && !told[0].done, "{how:?}");
            assert_eq!(told[0].undelivered.as_deref(), Some(&Undelivered::Missed { missed: vec![Missed { agent: "a".into(), why: NotReachable::TurnedAway }] }), "{how:?}");
            // never read later as delivered
            app.change().took("r1", 5);
            assert!(line(&app).seen.is_none() && line(&app).cancelled);
        }
    }

    #[tokio::test]
    async fn what_a_tool_says_before_his_answer_is_made_settles_it_there() {
        let app = handed_one("handed-early");
        app.change().news(&status("uds:/s/1.sock", "r1", Status::Held));
        assert_eq!(app.change().stands("r1", "u1"), Stands::Pending { held: true });
        let app = handed_one("handed-early-refused");
        app.change().news(&MessageStatus { status_detail: Some(airband_core::agent::StatusDetail::Refused), ..status("uds:/s/1.sock", "r1", Status::Expired) });
        assert_eq!(app.change().stands("r1", "u1"), Stands::TurnedAway);
        assert!(told(&app).is_empty(), "said in the answer itself");
    }

    #[tokio::test]
    async fn the_agents_own_record_taking_it_in_settles_one_its_tool_let_straight_in() {
        let app = handed_one("handed-took");
        app.change().stands("r1", "u1");
        app.change().due("u1", "radio", &Reply { done: true, pending: vec!["a".into()], ..Reply::default() });
        app.change().receipts.insert("r1".into(), vec!["l1".into()]);
        app.change().took("r1", 7);
        assert_eq!(line(&app).seen, Some(7));
        assert!(told(&app)[0].pending.is_empty());
    }

    #[tokio::test]
    async fn an_answer_that_waited_on_a_tool_a_restarted_tower_no_longer_hears_says_it_is_not_known() {
        let app = crate::tower::http::tests::app("handed-restarted");
        let kept = Reply { say: "Sent to shop one.".into(), done: true, pending: vec!["a".into()], ..Reply::default() };
        let now = app.change().answer_now("u1", kept);
        assert!(now.pending.is_empty() && !now.done);
        assert_eq!(now.undelivered.as_deref(), Some(&Undelivered::Missed { missed: vec![Missed { agent: "a".into(), why: NotReachable::Untold }] }));
    }

    /// A stand-in for a session that holds what it is sent: it takes one message on its socket, says back on
    /// the socket the message names that it holds it, and once `go` says so, what `then` says. What the message
    /// said is handed back.
    #[cfg(unix)]
    fn holding_session(folder: &std::path::Path, then: Status, go: std::sync::mpsc::Receiver<()>) -> (String, std::thread::JoinHandle<serde_json::Value>) {
        use std::io::{Read, Write};
        let path = folder.join("1.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let session = path.display().to_string();
        let from = airband_core::agent::SocketLine::address(&session);
        let held = std::thread::spawn(move || {
            let (mut c, _) = listener.accept().unwrap();
            let mut text = String::new();
            c.read_to_string(&mut text).unwrap();
            let line: serde_json::Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
            let back = line["from"].as_str().unwrap().strip_prefix("uds:").unwrap().to_string();
            for status in [Status::Held, then] {
                if status == then {
                    go.recv().unwrap();
                }
                let news = SocketNews::Control(SocketControl::PeerMessageStatus(MessageStatus { status, status_detail: None, from: from.clone(), orig_msg_id: line["msg_id"].as_str().map(String::from), dropped_msg_ids: Vec::new() }));
                let mut out = std::os::unix::net::UnixStream::connect(&back).unwrap();
                out.write_all((serde_json::to_string(&news).unwrap() + "\n").as_bytes()).unwrap();
            }
            line
        });
        (session, held)
    }

    #[cfg(unix)]
    async fn until(app: &App, what: impl Fn(&App) -> bool) -> bool {
        for _ in 0..200 {
            if what(app) {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        false
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn his_words_to_a_session_that_holds_them_wait_there_and_are_not_delivered_when_it_turns_them_away() {
        // short: a socket's path has to fit in about a hundred bytes
        let folder = std::path::PathBuf::from(format!("/tmp/abh-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(&folder).unwrap();
        let (go, wait) = std::sync::mpsc::channel();
        let (session, held) = holding_session(&folder, Status::Denied, wait);
        let app = crate::tower::http::tests::app("handed-socket");
        app.change().check_in(&airband_core::agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(Deliver::Socket { path: session, token: None, replies: Some(folder.display().to_string()) }), ..crate::adapters::agent_with("a", "test") }).unwrap();
        let reply = route::on_utterance(&app, "radio", "ship it", &airband_core::radio::Utterance { text: "ship it".into(), id: "u1".into(), ..Default::default() }).await;
        // handed over: not yet known to be let in, so the radio keeps it
        assert_eq!(reply.pending, ["a"]);
        let held_there = |app: &App| {
            let inner = app.read();
            inner.log.iter().any(|e| e.his && inner.message(e).held_there)
        };
        assert!(until(&app, held_there).await, "shown as held at his computer");
        go.send(()).unwrap();
        let line = held.join().unwrap();
        // it named the tower's socket in the session's own folder, under the id it went under, and claimed no mode
        assert_eq!(line["from"], format!("uds:{}", folder.join("airband.sock").display()));
        assert_eq!(line["msg_id"], line["uuid"]);
        assert!(line.get("from_mode").is_none());
        // turned away at his computer: the radio is told it was not delivered, and the line did not go
        assert!(until(&app, |app| told(app).iter().any(|r| r.undelivered.is_some())).await, "{:?}", told(&app));
        let inner = app.read();
        let his = inner.log.iter().find(|e| e.his).unwrap();
        assert!(inner.message(his).cancelled);
        drop(inner);
        std::fs::remove_dir_all(&folder).ok();
    }
}
