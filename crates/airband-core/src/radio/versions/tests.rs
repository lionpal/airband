use super::*;
use crate::ids::{QuestionId, TeamId};

/// A feed with every field said and every list holding one, so its JSON shows every key a tower can send. Each
/// type is written whole, with no `..`: a new field does not build until it is said here.
pub(crate) fn full() -> Feed {
    let message = Message {
        seq: 1,
        id: "m1".into(),
        at: 1,
        from: "shop one".into(),
        badge: "S1".into(),
        his: true,
        group: "shop".into(),
        team: Some(TeamId::new("t1")),
        to: vec!["shop one".into()],
        to_agents: vec!["a1".into()],
        kind: Some(Kind::NeedsYou),
        text: "x".into(),
        long: true,
        options: vec!["yes".into()],
        recommended: Some(0),
        multiple: true,
        read: Some("the plan".into()),
        own_session: true,
        delivery: crate::radio::Delivery::Queued,
        seen: Some(1),
        permission: true,
        always: Some("`Bash(npm test:*)` in this project".into()),
        pictures: vec![Picture { id: "p1".into(), width: 1, height: 1, bytes: 1, video: Some(PictureVideo { id: "v1".into(), bytes: 1 }) }],
        files: vec![SentFile { name: "report.pdf".into(), bytes: 1, id: None }],
        agent: Some("a1".into()),
        rev: 1,
        links: vec![crate::links::Link { address: "https://example.com".into(), kind: "k".into(), name: "n".into(), symbol: "s".into(), host: "example.com".into(), title: Some("t".into()) }],
        open: true,
        not_read: Some(NotRead::Routine),
        news: true,
        note: Some(Note::Moved),
        peer: Some(PeerLine { thread: "c1".into(), agent: Some("a1".into()), own_answer: true, wrote: true, writer: Some(PeerEnd { computer: "mac".into(), agent: "shop one".into(), id: Some("a1".into()), here: true, badge: Some("S1".into()), colour: Some(2) }), reader: Some(PeerEnd { computer: "pc".into(), agent: "web one".into(), id: None, here: false, ..PeerEnd::default() }) }),
        whole: true,
        ended: Some(LeaveEnded { how: RequestEnded::Allowed, asked: "Wants to run `make`.".into(), on: Some(crate::join::ClientKind::Mac), harness: "claude-code".into() }),
        transfer: Some(crate::peer::files::PeerTransfer { from: PeerParty { computer: "mac".into(), agent: "shop one".into() }, to: PeerParty { computer: "pc".into(), agent: "web one".into() }, count: 1, files: vec![crate::peer::files::TransferFile { name: "notes.txt".into(), bytes: 1, kind: crate::peer::files::FileKind::File }], secret: true, answer: true }),
        secret_send: Some(crate::peer::files::SecretSend { approval: "ap1".into(), files: vec![crate::peer::files::SecretFile { name: "env".into(), bytes: 1, sha256: "00".into() }], marked: true, from: PeerParty { computer: "mac".into(), agent: "shop one".into() }, to: PeerParty { computer: "pc".into(), agent: "web one".into() }, reason: "r".into(), expires: 1 }),
        call: Some(crate::tool_call::ToolCall::new(Some("db"), "drop", serde_json::json!({ "table": "orders" }))),
        account: Some(crate::failure::AccountProblem::UsageLimit),
    };
    let roster = RosterEntry {
        id: "a1".into(),
        callsign: crate::routing::Callsign { project: "shop".into(), number: "one".into(), named: true, with_team: true },
        team: TeamId::new("t1"),
        harness: "h".into(),
        waiting: true,
        state: AgentState::Asking,
        subagents: 1,
        doing: Some("x".into()),
        held: true,
        terminal: true,
        ends: true,
        model: Some("m".into()),
        effort: Some("e".into()),
        reach: Reach::NoWayIn { take_over: true },
        commands: 1,
        tasks: vec![crate::agent::Task { id: "1".into(), title: "x".into(), status: crate::agent::TaskStatus::Active }],
        stops: Some(true),
        taking_over: Some(crate::radio::TakingOver::Failed { why: crate::radio::TakeOverFailed::Busy }),
        settings: 2,
        archived: true, hidden: true,
        gives_back: Some(true),
        renames: Some(true),
        takes_over: Some(true),
        team_key: Some(crate::routing::TeamKey::Remote("github.com/him/shop".into())),
        folder_key: Some(crate::routing::TeamKey::Folder("work/shop".into())),
        team_colour: Some(2),
        numbered_at: Some(7),
        active_at: Some(60_000),
        reports_to: Some("lead".into()),
        defined_as: Some("worker".into()),
        defined_id: Some("a1b2c3d4e5f60718".into()),
        builder_for: Some("src-1".into()),
        unstarted: true,
        was_working: true,
    };
    let reply = Reply {
        say: "x".into(),
        came: crate::radio::Came::Done,
        listen: true,
        ask: vec!["a1".into()],
        ask_all: true,
        elsewhere: Some("a2".into()),
        question: Some(QuestionId::new("q1")),
        undelivered: Some(Box::new(Undelivered::Missed { missed: vec![Missed { agent: "a1".into(), why: NotReachable::TurnedAway }] })),
        pending: vec!["a1".into()],
        settles: Some(QuestionId::new("q0")),
        effect: Some(Box::new(crate::radio::Effect::Sent { to: vec!["a1".into()] })),
        stale_answer: Some(crate::radio::StaleAnswer { question: QuestionId::new("q2"), why: crate::radio::Stale::Sent }),
    };
    Feed {
        reading: Some(crate::radio::Reading::Nothing),
        schema: crate::schema::Schema::newest(),
        rev: 1,
        messages: vec![message],
        roster: vec![roster],
        seq: 1,
        quick: vec![Quick { label: "l".into(), text: "t".into() }],
        station: "mini".into(),
        model: "Mac".into(),
        direct: vec!["http://x".into()],
        reads: "r".into(),
        reads_failed: Some(crate::providers::Trouble::Unexpected { status: 500 }),
        open: vec!["m1".into()],
        roster_rev: 1,
        answers: vec![Settled { id: "u1".into(), outcome: Outcome::Answered { reply } }],
        log: "a1b2c3d4e5f60718".into(),
        engine_on: true,
        links: vec![crate::radio::PeerLink { computer: "pc".into(), reachable: Some(true), way: Some(crate::radio::LinkWay::Relay), ok_at: Some(2), error: Some("it did not answer in time".into()), error_at: Some(1) }],
    }
}

/// Every key in a JSON value, by its path: `messages[].links[].title`.
fn keys(v: &serde_json::Value, at: &str, out: &mut std::collections::BTreeSet<String>) {
    match v {
        serde_json::Value::Object(fields) => {
            for (k, v) in fields {
                let path = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
                out.insert(path.clone());
                keys(v, &path, out);
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|v| keys(v, &format!("{at}[]"), out)),
        _ => {}
    }
}

/// Every key a feed of version 8 has. Fixed: what a radio of version 8 reads is what it was when 8 shipped. A
/// field that is not here is never sent to it ([`InVersion`]).
const EIGHT: &[&str] = &[
    "answers", "answers[].id", "answers[].reply", "answers[].reply.ask", "answers[].reply.done",
    "answers[].reply.elsewhere", "answers[].reply.listen", "answers[].reply.pending", "answers[].reply.question",
    "answers[].reply.request_over", "answers[].reply.say", "answers[].reply.settles", "answers[].reply.undelivered",
    "answers[].reply.undelivered.missed", "answers[].reply.undelivered.missed[].agent",
    "answers[].reply.undelivered.missed[].why", "answers[].reply.undelivered.why", "answers[].state", "direct",
    "messages", "messages[].agent", "messages[].at", "messages[].badge", "messages[].cancelled", "messages[].from",
    "messages[].group", "messages[].held_there", "messages[].his", "messages[].id", "messages[].kind",
    "messages[].links", "messages[].links[].address", "messages[].links[].host", "messages[].links[].kind",
    "messages[].links[].name", "messages[].links[].symbol", "messages[].links[].title", "messages[].long",
    "messages[].news", "messages[].not_read", "messages[].note", "messages[].open", "messages[].options",
    "messages[].own_session", "messages[].permission", "messages[].pictures", "messages[].pictures[].bytes",
    "messages[].pictures[].height", "messages[].pictures[].id", "messages[].pictures[].width", "messages[].queued",
    "messages[].read", "messages[].recommended", "messages[].rev", "messages[].seen", "messages[].seq",
    "messages[].team", "messages[].text", "messages[].to", "messages[].to_agents", "model", "open", "quick",
    "quick[].label", "quick[].text", "reads", "reads_failed", "reads_failed.status", "reads_failed.why", "rev",
    "roster", "roster[].callsign", "roster[].callsign.named", "roster[].callsign.number", "roster[].callsign.project",
    "roster[].commands", "roster[].doing", "roster[].effort", "roster[].ends", "roster[].harness", "roster[].held",
    "roster[].id", "roster[].model", "roster[].reach", "roster[].reach.kind", "roster[].reach.take_over",
    "roster[].state", "roster[].subagents", "roster[].tasks", "roster[].tasks[].id", "roster[].tasks[].status",
    "roster[].tasks[].title", "roster[].team", "roster[].terminal", "roster[].waiting", "roster_rev", "schema", "seq",
    "station",
];

#[test]
fn a_radio_of_version_8_is_never_sent_a_field_8_does_not_have() {
    let mut eight = std::collections::BTreeSet::new();
    keys(&serde_json::to_value(full().in_version(8)).unwrap(), "", &mut eight);
    let known: std::collections::BTreeSet<String> = EIGHT.iter().map(|k| k.to_string()).collect();
    let extra: Vec<&String> = eight.difference(&known).collect();
    assert!(extra.is_empty(), "a feed in version 8 carries what 8 does not have: {extra:?}\n{eight:?}");
    // and what 9 added is sent to a radio of 9
    let mut nine = std::collections::BTreeSet::new();
    keys(&serde_json::to_value(full().in_version(9)).unwrap(), "", &mut nine);
    for added in ["answers[].reply.effect", "answers[].reply.stale_answer", "answers[].reply.ask_all", "roster[].active_at", "roster[].builder_for", "roster[].defined_id", "roster[].unstarted", "roster[].was_working", "roster[].stops", "roster[].taking_over", "roster[].gives_back", "roster[].settings", "roster[].archived", "roster[].hidden", "roster[].renames", "roster[].takes_over", "roster[].callsign.with_team", "roster[].team_key", "roster[].team_key.remote", "roster[].folder_key", "roster[].folder_key.folder", "roster[].team_colour", "messages[].multiple", "messages[].peer", "messages[].peer.thread", "messages[].peer.agent", "messages[].peer.own_answer", "messages[].peer.writer.badge", "messages[].peer.writer.colour", "messages[].whole", "messages[].ended", "messages[].ended.how", "messages[].ended.asked", "messages[].ended.on", "messages[].ended.harness", "messages[].call", "messages[].call.server", "messages[].call.tool", "messages[].call.input", "messages[].account", "links", "links[].computer", "links[].reachable", "links[].way", "links[].ok_at", "links[].error", "links[].error_at"] {
        assert!(nine.contains(added), "a feed in version 9 leaves out {added}");
    }
}

#[test]
fn an_answer_says_the_version_it_is_in() {
    for version in SPEAKS.oldest..=SPEAKS.newest {
        let feed = serde_json::to_value(full().in_version(version)).unwrap();
        assert_eq!(feed["schema"], SPEAKS.at(version));
    }
}

/// Each value of each enum a feed carries, as version 8 spells it. Matched whole: a new value does not build
/// until it is said here, and one 8 does not have is spelled as [`InVersion`] says it for 8.
#[test]
fn every_value_of_every_enum_in_a_feed_is_one_version_8_spells() {
    // a value is its name, or an object tagged with it
    let in8 = |v: serde_json::Value| v.as_str().or_else(|| v.get("kind").or(v.get("why")).and_then(|k| k.as_str())).map(String::from).unwrap();
    for kind in [Kind::NeedsYou, Kind::Report, Kind::Fyi, Kind::Stalled, Kind::Unjudged] {
        let eight = match kind {
            Kind::NeedsYou => "needs-you",
            Kind::Report => "report",
            Kind::Fyi => "fyi",
            Kind::Stalled => "stalled",
            Kind::Unjudged => "unjudged",
        };
        assert_eq!(in8(serde_json::to_value(kind.in_version(8)).unwrap()), eight);
    }
    for state in [AgentState::Working, AgentState::Asking, AgentState::Stalled, AgentState::Idle] {
        let eight = match state {
            AgentState::Working => "working",
            AgentState::Asking => "asking",
            AgentState::Stalled => "stalled",
            AgentState::Idle => "idle",
        };
        assert_eq!(in8(serde_json::to_value(state.in_version(8)).unwrap()), eight);
    }
    for why in [NotRead::Routine, NotRead::Superseded, NotRead::Answered, NotRead::Dismissed, NotRead::AgentGone, NotRead::Stale, NotRead::PermissionEnded] {
        let eight = match why {
            NotRead::Routine => "routine",
            NotRead::Superseded => "superseded",
            NotRead::Answered => "answered",
            NotRead::Dismissed => "dismissed",
            NotRead::AgentGone => "agent_gone",
            NotRead::Stale => "stale",
            NotRead::PermissionEnded => "permission_ended",
        };
        assert_eq!(in8(serde_json::to_value(why.in_version(8)).unwrap()), eight);
    }
    for note in [Note::AtKeyboard, Note::LeaveAtKeyboard, Note::TurnFailed, Note::Moved] {
        let eight = match note {
            Note::AtKeyboard => "at-keyboard",
            Note::LeaveAtKeyboard => "leave-at-keyboard",
            Note::TurnFailed => "turn-failed",
            Note::Moved => "moved",
        };
        assert_eq!(in8(serde_json::to_value(note.in_version(8)).unwrap()), eight);
    }
    for reach in [Reach::Reaches, Reach::NoWayIn { take_over: true }] {
        let eight = match reach {
            Reach::Reaches => "reaches",
            Reach::NoWayIn { .. } => "no_way_in",
        };
        assert_eq!(in8(serde_json::to_value(reach.in_version(8)).unwrap()), eight);
    }
    for why in [NotReachable::NoWayIn, NotReachable::Gone, NotReachable::Failed, NotReachable::TurnedAway, NotReachable::Untold] {
        let eight = match why {
            NotReachable::NoWayIn => "no_way_in",
            NotReachable::Gone => "gone",
            NotReachable::Failed => "failed",
            NotReachable::TurnedAway => "turned_away",
            NotReachable::Untold => "untold",
        };
        assert_eq!(in8(serde_json::to_value(why.in_version(8)).unwrap()), eight);
    }
    for why in [Undelivered::Missed { missed: Vec::new() }, Undelivered::NobodyRunning, Undelivered::Files, Undelivered::TeamGone] {
        let eight = match why {
            Undelivered::Missed { .. } => "missed",
            Undelivered::NobodyRunning => "nobody_running",
            Undelivered::Files => "files",
            Undelivered::TeamGone => "team_gone",
        };
        assert_eq!(in8(serde_json::to_value(why.in_version(8)).unwrap()), eight);
    }
    for status in [crate::agent::TaskStatus::Todo, crate::agent::TaskStatus::Active, crate::agent::TaskStatus::Done] {
        let eight = match status {
            crate::agent::TaskStatus::Todo => "todo",
            crate::agent::TaskStatus::Active => "active",
            crate::agent::TaskStatus::Done => "done",
        };
        assert_eq!(in8(serde_json::to_value(status).unwrap()), eight);
    }
    let Rejected::TooOld = Rejected::TooOld.in_version(8);
    assert_eq!(in8(serde_json::to_value(Rejected::TooOld).unwrap()), "too_old");
}

/// What can only be one of several is one value in Rust, and on the wire still the flags a peer of before reads
/// and writes: an answer done or over, a message queued, held there or cancelled, a push sent or not. Two at
/// once is no state at all, and is refused as it is read.
#[test]
fn a_state_that_is_one_of_several_is_one_and_says_it_as_before() {
    use crate::radio::{Came, Delivery};
    use crate::relay::{NotPushed, PushAnswer};
    let reply = |came| serde_json::to_value(Reply { came, ..Reply::default() }).unwrap();
    assert_eq!((reply(Came::Done)["done"].clone(), reply(Came::Done).get("request_over")), (serde_json::json!(true), None));
    assert_eq!((reply(Came::RequestOver)["request_over"].clone(), reply(Came::RequestOver).get("done")), (serde_json::json!(true), None));
    assert!(reply(Came::Told).get("done").is_none() && reply(Came::Told).get("request_over").is_none());
    for (json, came) in [(r#"{"say":"x"}"#, Came::Told), (r#"{"say":"x","done":true}"#, Came::Done), (r#"{"say":"x","request_over":true}"#, Came::RequestOver)] {
        assert_eq!(serde_json::from_str::<Reply>(json).unwrap().came, came);
    }
    assert!(serde_json::from_str::<Reply>(r#"{"say":"x","done":true,"request_over":true}"#).is_err());
    let message = |extra: serde_json::Value| {
        let mut m = serde_json::to_value(full().messages[0].clone()).unwrap();
        for k in ["queued", "held_there", "cancelled"] {
            m.as_object_mut().unwrap().remove(k);
        }
        m.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        serde_json::from_value::<Message>(m)
    };
    assert_eq!(message(serde_json::json!({})).unwrap().delivery, Delivery::Free);
    assert_eq!(message(serde_json::json!({ "queued": true })).unwrap().delivery, Delivery::Queued);
    assert_eq!(message(serde_json::json!({ "held_there": true })).unwrap().delivery, Delivery::HeldThere);
    assert_eq!(message(serde_json::json!({ "cancelled": true })).unwrap().delivery, Delivery::Cancelled);
    assert!(message(serde_json::json!({ "queued": true, "cancelled": true })).is_err());
    let held = serde_json::to_value(Message { delivery: Delivery::HeldThere, ..full().messages[0].clone() }).unwrap();
    assert!(held["held_there"] == true && held.get("queued").is_none() && held.get("cancelled").is_none());
    assert_eq!(serde_json::to_value(PushAnswer::Sent).unwrap(), serde_json::json!({ "sent": true, "why": null }));
    assert_eq!(serde_json::from_str::<PushAnswer>(r#"{"sent":false,"why":"gone"}"#).unwrap(), PushAnswer::NotSent(NotPushed::Gone));
    assert_eq!(serde_json::from_str::<PushAnswer>(r#"{"sent":false}"#).unwrap(), PushAnswer::Unsaid);
    assert!(serde_json::from_str::<PushAnswer>(r#"{"sent":true,"why":"gone"}"#).is_err());
}
