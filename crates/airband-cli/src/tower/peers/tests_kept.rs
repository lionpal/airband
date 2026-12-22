//! Tasks between computers that are open when a tower restarts (`kept`): the answer an agent gives after its
//! tower restarted still goes back, an agent whose own tower restarted still gets its answer, and one whose
//! task the other computer lost is told so, never left waiting.
use super::tests::{agent, as_agent, tower_linked, until};
use super::*;
use crate::tower::edges::deliver::FakeWays;

const ASKED: &str = "install zebra-build-77 and restart";

/// Two computers that reach each other by name: `a1` on `mac` asks, `b1` on `pc` is asked.
struct Two {
    mac: Arc<App>,
    pc: Arc<App>,
    mac_got: Arc<FakeWays>,
    pc_got: Arc<FakeWays>,
    names: (String, String),
}

fn two(name: &str) -> Two {
    let names = (format!("mac-k{name}"), format!("pc-k{name}"));
    let (mac, mac_got) = tower_linked(&format!("pk-{name}-mac"), &names.0, &names.1, "a");
    let (pc, pc_got) = tower_linked(&format!("pk-{name}-pc"), &names.1, &names.0, "b");
    outbound::in_process::link(&names.1, &pc);
    outbound::in_process::link(&names.0, &mac);
    agent(&mac, "a1", "/w/mac");
    agent(&pc, "b1", "/w/pc");
    Two { mac, pc, mac_got, pc_got, names }
}

impl Two {
    async fn ask(&self) -> peer::local::TaskView {
        let to = peer::Address { computer: self.names.1.clone(), agent: here_name(&self.pc.read(), "b1").unwrap() };
        let t = outbound::send(&self.mac, peer::local::Send { from: as_agent("a1"), to, text: ASKED.into(), thread: None, start: false, send_now: false, start_as: None, files: Vec::new(), reason: None, secret: false }).await;
        assert_eq!(t.state, TaskState::Submitted, "{t:?}");
        let pc_got = self.pc_got.clone();
        until(move || !crate::lock::held(&pc_got.0).is_empty()).await;
        t
    }
    /// The tower of `pc` started again: a new one in its place, with what the old one kept, or nothing.
    fn restart_pc(&mut self, kept: bool) -> String {
        let (pc, pc_got) = tower_linked(&format!("pk-{}-pc2", self.names.1), &self.names.1, &self.names.0, "b");
        agent(&pc, "b1", "/w/pc");
        let text = if kept { kept::carried_for_test(&self.pc, &pc) } else { String::new() };
        outbound::in_process::link(&self.names.1, &pc);
        kept::restore(&pc);
        // the call held open on the old one breaks, as it does when a tower stops
        self.pc.peers.with(|st| st.inbound.values_mut().for_each(|t| t.rev += 1));
        (self.pc, self.pc_got) = (pc, pc_got);
        text
    }
    fn restart_mac(&mut self) -> String {
        let (mac, mac_got) = tower_linked(&format!("pk-{}-mac2", self.names.0), &self.names.0, &self.names.1, "a");
        agent(&mac, "a1", "/w/mac");
        let text = kept::carried_for_test(&self.mac, &mac);
        // the old one is gone: nothing of it follows the task any more
        self.mac.peers.with(|st| st.outbound.clear());
        outbound::in_process::link(&self.names.0, &mac);
        kept::restore(&mac);
        (self.mac, self.mac_got) = (mac, mac_got);
        text
    }
    async fn told_a1(&self, what: &str) -> String {
        let got = self.mac_got.clone();
        let what = what.to_string();
        until(move || crate::lock::held(&got.0).iter().any(|(a, w)| a == "a1" && w.contains(&what))).await;
        crate::lock::held(&self.mac_got.0).iter().find(|(a, _)| a == "a1").map(|(_, w)| w.clone()).unwrap()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_given_after_the_asked_computer_restarted_still_comes_back() {
    let mut t2 = two("in");
    let t = t2.ask().await;
    let kept = t2.restart_pc(true);
    assert!(kept.contains(&t.id) && !kept.contains("zebra-build"), "kept without its words: {kept}");
    // its turn is still the peer's: what it sends now is one hop further
    assert_eq!(t2.pc.peers.look(|st| st.hop_for("b1")), 2);
    turn_ended(&t2.pc, "b1", TurnEnd::Said("Installed; on the new version now.".into()));
    let back = t2.told_a1("Installed; on the new version now.").await;
    assert!(back.starts_with("Reply from "), "{back}");
    assert_eq!(outbound::view(&t2.mac, &t.id, 0).await.unwrap().state, TaskState::Completed);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_whose_own_tower_restarted_still_gets_its_answer() {
    let mut t2 = two("out");
    let t = t2.ask().await;
    let kept = t2.restart_mac();
    assert!(kept.contains(&t.id) && !kept.contains("zebra-build"), "kept without its words: {kept}");
    // the agent that asked can still look its task up
    assert!(!outbound::view(&t2.mac, &t.id, 0).await.unwrap().state.ended());
    turn_ended(&t2.pc, "b1", TurnEnd::Said("Done here.".into()));
    t2.told_a1("Done here.").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_the_other_computer_lost_is_told_to_the_agent_that_asked() {
    let mut t2 = two("lost");
    let t = t2.ask().await;
    // started again with nothing kept, as a tower from before this kept nothing
    t2.restart_pc(false);
    // the loss is put in the log for the agent that asked, and gives it no turn of its own
    until(|| t2.mac.read().log.iter().any(|e| e.agent.as_deref() == Some("a1") && e.kind == Some(Kind::Fyi) && e.full.contains("did not confirm completion"))).await;
    assert!(crate::lock::held(&t2.mac_got.0).is_empty());
    let view = outbound::view(&t2.mac, &t.id, 0).await.unwrap();
    assert_eq!(view.state, TaskState::Failed);
    let reply = view.reply.unwrap_or_default();
    assert!(reply.contains("no longer has this task") && reply.contains(&t2.names.1), "{reply}");
}
