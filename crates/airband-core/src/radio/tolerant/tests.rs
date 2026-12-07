//! A newer tower's answers, with values and fields this build does not know, read by this build: what it cannot
//! read costs it that one item or that one part, and everything else is read as it was sent.
use crate::radio::*;
use serde_json::{Value, json};

/// A feed as a tower of today answers a radio of 9, as JSON.
fn today() -> Value {
    serde_json::to_value(super::super::versions::tests::full().in_version(9)).unwrap()
}

fn read<T: serde::de::DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("it reads ({e}): {v}"))
}

#[test]
fn what_this_build_writes_it_reads_back_the_same() {
    let sent = today();
    assert_eq!(serde_json::to_value(read::<Feed>(sent.clone())).unwrap(), sent);
}

#[test]
fn a_feed_with_values_and_fields_from_a_later_tower_is_read_with_the_rest_intact() {
    let sent = today();
    let mut later = sent.clone();
    later["somewhere_new"] = json!({ "anything": [1, 2] });
    let message = sent["messages"][0].clone();
    let entry = sent["roster"][0].clone();
    let answer = sent["answers"][0].clone();

    // a message of a kind, a reason and a note not known here, with parts of shapes not known here: kept, each
    // part read as nothing in particular
    let mut odd = message.clone();
    odd["id"] = json!("m2");
    odd["kind"] = json!("urgent-later");
    odd["not_read"] = json!("muted-later");
    odd["note"] = json!("held-later");
    odd["peer"] = json!({ "thread": 7 });
    odd["ended"]["how"] = json!("expired-later");
    odd["transfer"] = json!({ "from": "a shape of its own" });
    odd["secret_send"] = json!(true);
    odd["call"] = json!(5);
    odd["account"] = json!("quota-later");
    odd["links"] = json!([message["links"][0].clone(), "not a link"]);
    odd["pictures"] = json!([message["pictures"][0].clone(), { "id": "p2" }]);
    odd["new_field"] = json!({ "x": 1 });
    // a message this build cannot read at all: in two places on its way at once
    let mut broken = message.clone();
    broken["id"] = json!("m3");
    broken["queued"] = json!(true);
    broken["cancelled"] = json!(true);
    later["messages"] = json!([message.clone(), odd, broken]);

    // an agent in a state, reached a way, taken over in a way, keyed in a way and with a task not known here
    let mut strange = entry.clone();
    strange["id"] = json!("a2");
    strange["state"] = json!("sleeping-later");
    strange["reach"] = json!({ "kind": "by-pigeon-later", "how": 1 });
    strange["taking_over"] = json!({ "kind": "paused-later" });
    strange["team_key"] = json!({ "planet": "x" });
    strange["folder_key"] = json!(3);
    strange["tasks"] = json!([{ "id": "1", "title": "a", "status": "blocked-later" }, { "id": "2" }, { "id": "3", "title": "c", "status": "done" }]);
    strange["new_field"] = json!([]);
    // and one with no id: not an agent this build can show
    let mut nameless = entry.clone();
    nameless.as_object_mut().unwrap().remove("id");
    later["roster"] = json!([entry.clone(), strange, nameless]);

    // what came of things he said: in a state not known here, and answered with an effect and a reason not known
    let mut deferred = json!({ "id": "u2", "state": "deferred-later", "until": 5 });
    deferred["more"] = json!(1);
    let mut answered = answer.clone();
    answered["id"] = json!("u3");
    answered["reply"]["effect"] = json!({ "effect": "scheduled-later", "at": 1 });
    answered["reply"]["stale_answer"]["why"] = json!("expired-later");
    answered["reply"]["new_field"] = json!("x");
    later["answers"] = json!([answer.clone(), deferred, answered, { "id": "u4", "state": "answered" }]);
    later["reading"] = json!({ "kind": "crowd-later" });
    later["reads_failed"] = json!({ "why": "melted-later" });

    let feed: Feed = read(later);

    // the lines: the one sent as today's is read as it was sent, the odd one kept, the broken one left out
    assert_eq!(feed.messages.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["m1", "m2"]);
    assert_eq!(serde_json::to_value(&feed.messages[0]).unwrap(), message);
    let m = &feed.messages[1];
    assert_eq!((m.kind, m.not_read, m.note), (Some(Kind::Unjudged), None, None));
    assert_eq!((m.peer.is_none(), m.transfer.is_none(), m.secret_send.is_none(), m.call.is_none()), (true, true, true, true));
    assert_eq!(m.ended.as_ref().map(|e| e.how), Some(RequestEnded::Other));
    assert_eq!(m.account, Some(crate::failure::AccountProblem::Other));
    assert_eq!((m.links.len(), m.pictures.len()), (1, 1));
    assert_eq!((m.text.as_str(), m.options.clone(), m.permission), ("x", vec!["yes".to_string()], true));

    // the roster: as sent, then the strange one in neutral states, and the nameless one left out
    assert_eq!(feed.roster.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["a1", "a2"]);
    assert_eq!(serde_json::to_value(&feed.roster[0]).unwrap(), entry);
    let r = &feed.roster[1];
    assert_eq!((r.state, r.reach), (AgentState::Idle, Reach::Reaches));
    assert_eq!((r.taking_over.is_none(), r.team_key.is_none(), r.folder_key.is_none()), (true, true, true));
    assert_eq!(r.tasks.iter().map(|t| (t.id.as_str(), t.status)).collect::<Vec<_>>(), [("1", crate::agent::TaskStatus::Todo), ("3", crate::agent::TaskStatus::Done)]);
    assert_eq!((r.callsign.shown(), r.harness.as_str()), (feed.roster[0].callsign.shown(), "h"));

    // what came of what he said: the state not known is still to come; the answer is read without what it
    // cannot read; one that is not an answer is left out
    assert_eq!(feed.answers.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["u1", "u2", "u3"]);
    assert_eq!(serde_json::to_value(&feed.answers[0]).unwrap(), answer);
    assert!(matches!(feed.answers[1].outcome, Outcome::Taken));
    let Outcome::Answered { reply } = &feed.answers[2].outcome else { panic!("{:?}", feed.answers[2]) };
    assert_eq!((reply.effect.is_none(), reply.stale_answer.as_ref().map(|s| s.why)), (true, Some(Stale::NotHeld)));
    assert_eq!((reply.say.as_str(), reply.ask_all, reply.undelivered.is_some()), ("x", true, true));

    // and the rest of the feed as it was sent
    assert_eq!((feed.reading, feed.reads_failed), (None, Some(crate::providers::Trouble::NotSet)));
    assert_eq!((feed.rev, feed.seq, feed.station.as_str(), feed.open.clone(), feed.roster_rev), (1, 1, "mini", vec!["m1".to_string()], 1));
}

#[test]
fn an_answer_to_what_he_said_in_a_state_not_known_here_is_still_to_come() {
    assert!(matches!(read::<Outcome>(json!({ "state": "queued-later", "position": 3 })), Outcome::Taken));
    assert!(matches!(read::<Outcome>(json!({ "state": "taken" })), Outcome::Taken));
    let Outcome::Answered { reply } = read::<Outcome>(json!({ "state": "answered", "reply": { "say": "Sent.", "done": true, "effect": { "effect": "later" }, "new": 1 } })) else { panic!() };
    assert_eq!((reply.say.as_str(), reply.came, reply.effect), ("Sent.", Came::Done, None));
    // why an agent did not get his words, by a reason not known here: handing them over failed
    let missed: Missed = read(json!({ "agent": "a1", "why": "asleep-later" }));
    assert_eq!(missed.why, NotReachable::Failed);
    // what goes unchanged on the wire still says what it said
    assert_eq!(serde_json::to_value(Outcome::Taken).unwrap(), json!({ "state": "taken" }));
    assert_eq!(serde_json::to_value(NotReachable::Failed).unwrap(), json!("failed"));
    assert_eq!(serde_json::to_value(Reach::Reaches).unwrap(), json!({ "kind": "reaches" }));
}

#[test]
fn a_transmission_and_a_notice_of_a_kind_not_known_here_are_still_told() {
    let t: Transmission = read(json!({ "id": "m1", "callsign": "shop one", "kind": "whisper-later", "say": "shop one: done", "later": true }));
    assert_eq!((t.kind, t.say.as_str()), (Kind::Unjudged, "shop one: done"));
    let n: Notice = read(json!({ "id": "m1", "from": "shop one", "text": "Done.", "rev": 1, "kind": "whisper-later", "state": "sleeping-later", "who_for": { "held": 1 } }));
    assert_eq!((n.kind, n.state, n.who_for, n.text.as_str()), (Some(Kind::Unjudged), Some(AgentState::Idle), None, "Done."));
    assert!(deserves_notice(n.kind), "a kind not known here is told as a report is");
}

#[test]
fn the_other_answers_a_tower_can_grow_leave_out_only_what_cannot_be_read() {
    // a conversation between agents: a state not known here is under way; a turn with no words is left out
    let turn = json!({ "id": "t1", "task": "k", "at": 1, "from": { "computer": "mac", "agent": "shop one" }, "to": { "computer": "pc", "agent": "web one" }, "text": "hi", "state": "done" });
    let mut later = turn.clone();
    later["id"] = json!("t2");
    later["state"] = json!("paused-later");
    let mut wordless = turn.clone();
    wordless.as_object_mut().unwrap().remove("text");
    let thread: PeerThread = read(json!({ "id": "c1", "turns": [turn, later, wordless], "new": 1 }));
    assert_eq!(thread.turns.iter().map(|t| (t.id.as_str(), t.state)).collect::<Vec<_>>(), [("t1", PeerState::Done), ("t2", PeerState::Working)]);

    // commands: a kind and a source not known here are not said; one run a way not known here is not run from here
    let commands: crate::commands::Commands = read(json!({ "items": [
        { "name": "/a", "runs": "here", "kind": "macro-later", "source": "store-later" },
        { "name": "/b", "runs": "by-voice-later" },
        { "runs": "here" },
    ] }));
    assert_eq!(commands.items.iter().map(|c| (c.name.as_str(), c.kind, c.source, c.runs)).collect::<Vec<_>>(), [("/a", None, None, crate::commands::Runs::Here), ("/b", None, None, crate::commands::Runs::AtComputer)]);

    // settings: one of a role or a way of changing not known here is left out, the others kept
    let model = json!({ "id": "model", "role": "model", "name": "Model", "changes": { "kind": "live" } });
    let settings: crate::settings::AgentSettings = read(json!({ "agent": "a1", "settings": [
        { "id": "mood", "role": "mood-later", "name": "Mood", "changes": { "kind": "live" } },
        { "id": "fast", "role": "speed", "name": "Speed", "changes": { "kind": "on-sunday-later" } },
        model,
    ] }));
    assert_eq!(settings.settings.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["model"]);

    // clients: a kind not known here is another kind; one with no id is left out
    let clients: crate::join::Clients = read(json!({ "clients": [{ "id": "c1", "name": "Watch", "kind": "watch-later", "new": 1 }, { "name": "no id" }] }));
    assert_eq!(clients.clients.iter().map(|c| (c.id.as_str(), c.kind)).collect::<Vec<_>>(), [("c1", Some(crate::join::ClientKind::Other))]);

    // accounts: who one is, said a way not known here, is not known; one with no id is left out
    let accounts: Accounts = read(json!({ "schema": "airband.radio/9", "accounts": [
        { "id": "x", "harness": "h", "label": "me", "identity": { "kind": "passkey-later", "rp": "r" } },
        { "harness": "h", "label": "none" },
    ] }));
    assert_eq!(accounts.accounts.iter().map(|a| (a.id.as_str(), a.identity.clone())).collect::<Vec<_>>(), [("x", crate::identity::AccountIdentity::None)]);

    // what reads: why it failed, and offers, read the same way
    let offered: ReadsOffered = read(json!({ "failed": { "why": "melted-later" }, "offers": [{ "provider": "p", "offer": "o", "label": "O", "new": 1 }, 5] }));
    assert_eq!((offered.failed, offered.offers.len()), (Some(crate::providers::Trouble::NotSet), 1));
}

#[test]
fn a_file_of_a_kind_not_known_here_is_a_file() {
    assert_eq!(read::<crate::peer::files::FileKind>(json!("hologram-later")), crate::peer::files::FileKind::File);
}
