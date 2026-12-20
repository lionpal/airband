//! The tests of asking him for leave from his phone.
use super::*;

/// With no radio heard from lately, a request for leave is put to him only when a phone can be woken.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_can_be_woken_is_someone_to_ask_with_no_radio_there() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-wake", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    let ask = || PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") }, what: "run `ls`".into(), detail: String::new(), question: None, until: None, settled_in: None, call: None };
    super::super::logged::take();
    assert_eq!(super::ask(&app, ask()).state, agent::Leave::Nobody, "nobody there and nothing to wake");
    // and the log says so, by the agent and why: the keyboard asks, and it is never silent
    assert!(super::super::logged::take().iter().any(|l| l.ends_with("a1: asks permission; not put to him, so it is asked at the keyboard: no radio is there and no phone can be woken")));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let asked = super::ask(&app, ask());
    assert_eq!(asked.state, agent::Leave::Pending, "the phone is told of it");
    let entry = app.read().log.iter().find(|e| e.permit.as_deref() == Some(asked.id.as_str())).map(|e| e.id.clone()).unwrap();
    // the phone is to be woken for it: the tower has taken it on (sent once the short wait for a radio is over)
    assert!(app.read().pushed.contains(&entry), "a notification is asked for");
    // the tool's own nudge that it asks at its keyboard tells him nothing the card does not: no second card
    let lines = app.read().log.len();
    let nudge = |leave: bool| -> airband_core::agent::AgentEvent {
        serde_json::from_value(serde_json::json!({ "schema": agent::SCHEMA, "agent": ask().agent, "event": { "type": "notice", "text": "Claude needs your permission", "leave": leave } })).unwrap()
    };
    super::super::intake::on_event(&app, nudge(true)).unwrap();
    assert_eq!(app.read().log.len(), lines, "no card for the nudge");
    assert!(super::super::logged::take().iter().any(|l| l.ends_with("its tool asks at the keyboard for what is on his phone already; not told again")));
    // a notice of another kind is still shown
    super::super::intake::on_event(&app, nudge(false)).unwrap();
    assert_eq!(app.read().log.len(), lines + 1);
    // settled at the tool's own keyboard: the card says so at once, and an answer to it now does nothing
    let again = super::ask(&app, ask());
    let card = app.read().log.iter().find(|e| e.permit.as_deref() == Some(again.id.as_str())).map(|e| e.id.clone()).unwrap();
    super::withdraw(&app, &again.id, airband_core::agent::LeaveWithdrawn::SettledThere);
    let line = app.read().log.iter().find(|e| e.id == card).cloned().unwrap();
    assert_eq!((line.short.as_deref(), line.options.is_empty()), (Some("Wants to run `ls`. Settled at the keyboard."), true));
    assert!(super::super::logged::take().iter().any(|l| l.ends_with("a1: its request for leave is taken back: it was settled at the keyboard")));
    assert!(matches!(super::asked_leave(&app, Some(&card)), Leave::Over));
    // each request that ended without his answer is no longer news: the one replaced by a newer request, and the
    // one settled at the keyboard
    let ended = |id: &str| app.read().ended.iter().any(|e| e == id);
    assert!(ended(&entry) && ended(&card), "{:?}", app.read().ended);
    let lines = app.read().log.len();
    // once nothing is waiting on his phone, the nudge is how he learns the keyboard wants him
    super::super::intake::on_event(&app, nudge(true)).unwrap();
    assert_eq!(app.read().log.len(), lines + 1);
}

/// His Allow is one line in the chat, under the id his radio sent it with: the radio shows it as on its way
/// until the chat has that id, so a line under any other id would show his answer twice.
#[tokio::test(flavor = "multi_thread")]
async fn his_answer_to_a_request_is_his_line_under_the_id_his_radio_sent_it_with() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-line-id", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let ask = || PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") }, what: "run `ls`".into(), detail: String::new(), question: None, until: None, settled_in: None, call: None };
    let card_of = |id: &str| app.read().log.iter().find(|e| e.permit.as_deref() == Some(id)).map(|e| e.id.clone()).unwrap();
    let his = || app.read().log.iter().filter(|e| e.his).map(|e| (e.id.clone(), e.full.clone())).collect::<Vec<_>>();
    let card = card_of(&super::ask(&app, ask()).id);
    let reply = super::answer(&app, ALLOW, "d0af0c1603f65c0760ed2abc", Some(&card), Some(true), false, &[], None).expect("it answers the request");
    assert!((reply.came == airband_core::radio::Came::Done));
    assert_eq!(reply.effect.as_deref(), Some(&Effect::Leave { allow: true }), "what came of it, as data");
    // and the tower's page has it as data: what it asked to do, and that he allowed it
    let asked = super::super::status::Status::of(&app).await.leave;
    assert_eq!((asked.len(), asked[0].line.as_str(), asked[0].agent.as_deref()), (1, card.as_str(), Some("a1")));
    assert_eq!((asked[0].request.what.as_deref(), asked[0].request.ended), (Some("run `ls`"), Some(RequestEnded::Allowed)));
    assert_eq!(his(), [("d0af0c1603f65c0760ed2abc".to_string(), ALLOW.to_string())]);
    // an id already in the chat is never taken twice: the line gets one of its own
    let card = card_of(&super::ask(&app, ask()).id);
    let reply = super::answer(&app, DENY, "d0af0c1603f65c0760ed2abc", Some(&card), Some(false), false, &[], None).expect("it answers the request");
    assert_eq!(reply.effect.as_deref(), Some(&Effect::Leave { allow: false }));
    let lines = his();
    assert_eq!(lines.len(), 2);
    assert_ne!(lines[1].0, lines[0].0);
}

/// A tool that says how long it waits on a request: the harness waits no longer than that, one past it is
/// not put to him, and one whose time ran out says so and takes no answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_waits_no_longer_than_its_tool_gives_it() {
    // a phone that can be woken: someone to ask
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-until", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let now = airband_core::clock::now_secs();
    let ask = |until: Option<u64>| PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") }, what: "run `make release`".into(), detail: String::new(), question: None, until, settled_in: None, call: None };
    assert_eq!(super::ask(&app, ask(None)).wait_seconds, 30, "a tool that gives no time: his setting");
    let asked = super::ask(&app, ask(Some(now + 10)));
    assert!((9..=10).contains(&asked.wait_seconds), "{}", asked.wait_seconds);
    assert_eq!(super::state(&app, &asked.id, 0).await.wait_seconds.min(10), super::state(&app, &asked.id, 0).await.wait_seconds, "still bounded when asked again");
    // past its time before it came
    super::super::logged::take();
    assert_eq!(super::ask(&app, ask(Some(now.saturating_sub(1)))).state, agent::Leave::Nobody);
    assert!(super::super::logged::take().iter().any(|l| l.ends_with("a1: asks permission; not put to him, so it is asked at the keyboard: the time its tool gave it was over before it came")));
    // its time ran out: the harness says so, and the card says how it ended
    let brief = super::ask(&app, ask(Some(now + 10)));
    let card = app.read().log.iter().find(|e| e.permit.as_deref() == Some(brief.id.as_str())).map(|e| e.id.clone()).unwrap();
    super::withdraw(&app, &brief.id, airband_core::agent::LeaveWithdrawn::RanOut);
    let line = app.read().log.iter().find(|e| e.id == card).cloned().unwrap();
    assert_eq!((line.short.as_deref(), line.options.is_empty()), (Some("Wants to run `make release`. Its time ran out."), true));
    assert!(super::super::logged::take().iter().any(|l| l.ends_with("a1: its request for leave is taken back: the time its tool gave it ran out")));
    assert!(matches!(super::asked_leave(&app, Some(&card)), Leave::Over));
    // one whose harness has not said yet, once the time is up, is over too: no answer to it counts
    let late = super::ask(&app, ask(Some(now + 10)));
    let card = app.read().log.iter().find(|e| e.permit.as_deref() == Some(late.id.as_str())).map(|e| e.id.clone()).unwrap();
    app.change().permits.get_mut(&late.id).unwrap().until = Some(now.saturating_sub(1));
    assert!(matches!(super::asked_leave(&app, Some(&card)), Leave::Over));
    assert_eq!(app.read().log.iter().find(|e| e.id == card).and_then(|e| e.short.clone()).as_deref(), Some("Wants to run `make release`. Its time ran out."));
}

/// A request its tool refused itself, by its own rules (Claude Code blocking it once its countdown is up), is
/// over as that: the card says its tool refused it, a phone woken for it is told, and an answer from the
/// phone afterwards does nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_its_tool_refused_itself_is_over_as_that() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-stopped", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 180 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let asked = super::ask(&app, PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") }, what: "run `rm -rf build`".into(), detail: String::new(), question: None, until: None, settled_in: None, call: None });
    let card = app.read().log.iter().find(|e| e.permit.as_deref() == Some(asked.id.as_str())).map(|e| e.id.clone()).unwrap();
    super::super::logged::take();
    super::withdraw(&app, &asked.id, airband_core::agent::LeaveWithdrawn::RefusedByTool);
    let line = app.read().log.iter().find(|e| e.id == card).cloned().unwrap();
    assert_eq!((line.short.as_deref(), line.options.is_empty()), (Some("Wants to run `rm -rf build`. Its tool refused it."), true));
    assert_eq!(line.leave.as_ref().and_then(|r| r.ended), Some(RequestEnded::RefusedByTool));
    assert!(app.read().ended.contains(&card), "no longer news: its notification stays, and is not counted as shown");
    assert!(super::super::logged::take().iter().any(|l| l.ends_with("a1: its request for leave is taken back: its tool refused it itself")));
    assert!(matches!(super::asked_leave(&app, Some(&card)), Leave::Over));
    assert_eq!(super::state(&app, &asked.id, 0).await.state, agent::Leave::Gone, "and the harness, asking after it, is told it is gone");
}

/// The tower watches the tool's own record of the call, so a request settled at the tool is closed on the
/// phone however the hook that asked ended (Claude Code ends it with no word when it blocks the request): at
/// once while it is on his phone, and on the card still after it moved to the keyboard.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_settled_at_its_tool_is_seen_there_whatever_became_of_the_hook() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-record", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 180 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let dir = std::env::temp_dir().join(format!("airband-record-{}", config::random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    let input = serde_json::json!({ "command": "rm -rf build" });
    let used = |id: &str| serde_json::json!({ "message": { "content": [{ "type": "tool_use", "id": id, "name": "Bash", "input": input }] } }).to_string() + "\n";
    let blocked = |id: &str| serde_json::json!({ "message": { "content": [{ "type": "tool_result", "tool_use_id": id, "is_error": true }] }, "permissionDecision": { "decision": "reject", "source": "config" } }).to_string() + "\n";
    let asking = |record: &std::path::Path| {
        let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "claude-code") };
        let settled_in = Some(airband_core::agent::CallRecord { record: record.display().to_string(), tool: "Bash".into(), input: input.clone() });
        super::ask(&app, PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent, what: "run `rm -rf build`".into(), detail: String::new(), question: None, until: None, settled_in, call: None })
    };
    let line_of = |id: &str| app.read().log.iter().find(|e| e.permit.as_deref() == Some(id)).map(|e| e.id.clone()).unwrap();
    let short = |line: &str| app.read().log.iter().find(|e| e.id == line).and_then(|e| e.short.clone()).unwrap_or_default();
    // the job that looks at the records, as it runs every second
    let becomes = |line: &str, want: &str| {
        (0..50).any(|_| {
            super::look_at_records(&app);
            short(line) == want || {
                std::thread::sleep(Duration::from_millis(100));
                false
            }
        })
    };
    // refused by the tool while on his phone, the hook that asked long gone
    let first = dir.join("first.jsonl");
    std::fs::write(&first, used("t1")).unwrap();
    let asked = asking(&first);
    let line = line_of(&asked.id);
    std::fs::write(&first, used("t1") + &blocked("t1")).unwrap();
    assert!(becomes(&line, "Wants to run `rm -rf build`. Its tool refused it."), "{}", short(&line));
    assert!(matches!(super::asked_leave(&app, Some(&line)), Leave::Over));
    // his time to answer from the phone ran out first: the card says it is at the keyboard, then how it ended
    let second = dir.join("second.jsonl");
    std::fs::write(&second, used("t2")).unwrap();
    let asked = asking(&second);
    let line = line_of(&asked.id);
    super::withdraw(&app, &asked.id, airband_core::agent::LeaveWithdrawn::Unanswered);
    assert_eq!(short(&line), "Wants to run `rm -rf build`. It's asking at the keyboard now.");
    std::fs::write(&second, used("t2") + &blocked("t2")).unwrap();
    assert!(becomes(&line, "Wants to run `rm -rf build`. Its tool refused it."), "{}", short(&line));
    assert!(crate::lock::held(&app.watching.0).is_empty(), "a request that is over is no longer watched");
    std::fs::remove_dir_all(dir).ok();
}

/// A tool whose connection dropped while its request was on his phone is not said to be asking at the
/// keyboard: the card says the tool was lost, the agent may still be waiting, and an answer now does nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_whose_tool_could_no_longer_be_heard_says_so() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-lost", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 180 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let asked = super::ask(&app, PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") }, what: "run `make`".into(), detail: String::new(), question: None, until: None, settled_in: None, call: None });
    let card = app.read().log.iter().find(|e| e.permit.as_deref() == Some(asked.id.as_str())).map(|e| e.id.clone()).unwrap();
    super::super::logged::take();
    super::withdraw(&app, &asked.id, airband_core::agent::LeaveWithdrawn::ToolLost);
    let line = app.read().log.iter().find(|e| e.id == card).cloned().unwrap();
    assert_eq!((line.short.as_deref(), line.options.is_empty()), (Some("Wants to run `make`. Lost touch with its tool."), true));
    assert_eq!(line.leave.as_ref().and_then(|r| r.ended), Some(RequestEnded::ToolLost));
    assert!(super::super::logged::take().iter().any(|l| l.ends_with("a1: its request for leave is taken back: its tool could no longer be heard; it is asked on the phone again once it can be")));
    assert!(app.change().session("a1").unwrap().waiting, "its tool may still be waiting at its keyboard");
    assert!(matches!(super::asked_leave(&app, Some(&card)), Leave::Over));
}

/// The tool's nudge and its request come by two hooks in no set order: either way he gets one card. A
/// question of the agent's is asked in the same prompt, and Claude Code nudges for it the same way ("Claude
/// needs your permission", seen on Windows): it too is one card, and never a line telling him to go to the keyboard.
#[tokio::test(flavor = "multi_thread")]
async fn a_nudge_and_its_request_make_one_card_in_whichever_order_they_come() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-nudge", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") };
    let ask = |question: Option<airband_core::agent::Asked>| PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: agent.clone(), what: "run `ls`".into(), detail: String::new(), question, until: None, settled_in: None, call: None };
    let nudge = || -> airband_core::agent::AgentEvent {
        serde_json::from_value(serde_json::json!({ "schema": agent::SCHEMA, "agent": agent, "event": { "type": "notice", "text": "Claude needs your permission", "leave": true } })).unwrap()
    };
    let from_agent = |app: &App| app.read().log.iter().filter(|e| e.agent.as_deref() == Some("a1")).map(|e| (e.id.clone(), e.permit.is_some())).collect::<Vec<_>>();
    // the nudge first: the card takes its line
    super::super::intake::on_event(&app, nudge()).unwrap();
    let before = from_agent(&app);
    assert_eq!(before.len(), 1);
    super::super::logged::take();
    let asked = super::ask(&app, ask(None));
    let after = from_agent(&app);
    assert_eq!(after, [(before[0].0.clone(), true)], "one line, and it is the card");
    assert!(super::super::logged::take().iter().any(|l| l.ends_with("a1: its request takes the place of its tool's nudge that it asks at the keyboard")));
    assert!(app.read().pushed.contains(&after[0].0), "the card is sent as a notification of its own");
    super::withdraw(&app, &asked.id, airband_core::agent::LeaveWithdrawn::SettledThere);
    // a question of the agent's, then the tool's nudge for it: the question is all he sees
    let which = || ask(Some(airband_core::agent::Asked { text: "Which one?".into(), choices: Vec::new(), multiple: false }));
    let question = super::ask(&app, which());
    let lines = app.read().log.len();
    super::super::intake::on_event(&app, nudge()).unwrap();
    assert_eq!(app.read().log.len(), lines, "no line telling him to go to the keyboard");
    assert!(super::super::logged::take().iter().any(|l| l.ends_with("its tool asks at the keyboard for what is on his phone already; not told again")));
    super::withdraw(&app, &question.id, airband_core::agent::LeaveWithdrawn::SettledThere);
    // the nudge first, then the question: the question takes its line
    super::super::intake::on_event(&app, nudge()).unwrap();
    let nudged = from_agent(&app).last().unwrap().0.clone();
    super::ask(&app, which());
    assert_eq!(from_agent(&app).last().unwrap(), &(nudged, true), "the question takes the nudge's line");
}

/// A question that takes several answers: its line says so while its tool waits, the notification offers none
/// to tap alone, and the several he picks go back to the harness as a list, in the order it offered them.
#[tokio::test(flavor = "multi_thread")]
async fn several_answers_he_picks_go_back_to_the_harness_as_a_list() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-several", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let question = airband_core::agent::Asked { text: "Which extras?".into(), choices: vec!["Redis".into(), "Kafka".into(), "S3".into()], multiple: true };
    let ask = |q: airband_core::agent::Asked| PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") }, what: "ask you something".into(), detail: String::new(), question: Some(q), until: None, settled_in: None, call: None };
    let card_of = |id: &str| app.read().log.iter().find(|e| e.permit.as_deref() == Some(id)).map(|e| e.id.clone()).unwrap();
    let message_of = |card: &str| {
        let inner = app.read();
        inner.message(inner.log.iter().find(|e| e.id == card).unwrap())
    };
    let asked = super::ask(&app, ask(question.clone()));
    let card = card_of(&asked.id);
    let message = message_of(&card);
    assert!(message.multiple && message.options.len() == 3, "the phone is told it takes several");
    let notice = {
        let inner = app.read();
        push::notice(&inner, inner.log.iter().find(|e| e.id == card).unwrap(), "mini")
    };
    assert!(notice.options.is_empty(), "no single answer to tap from the lock screen");
    // picked out of order, one twice: the list is in the question's order, each once
    super::answer(&app, "S3, Redis", "u1", Some(&card), None, false, &[2, 0, 2], None).expect("it answers the question");
    let state = super::state(&app, &asked.id, 0).await;
    assert_eq!((state.state, state.picked), (agent::Leave::Deny, vec!["Redis".to_string(), "S3".to_string()]));
    // a place it did not offer: his words are the answer, as for anything else he says
    assert_eq!(super::answer::picked(&question.choices, &[0, 7]), Vec::<String>::new());
    // a question that takes one answer never gives a list, whatever is sent
    let one = super::ask(&app, ask(airband_core::agent::Asked { multiple: false, ..question }));
    let card = card_of(&one.id);
    assert!(!message_of(&card).multiple);
    super::answer(&app, "Kafka", "u2", Some(&card), None, false, &[1], None).expect("it answers the question");
    let state = super::state(&app, &one.id, 0).await;
    assert_eq!((state.message.as_str(), state.picked.len()), ("Kafka", 0));
}

/// "Which of these?": the pictures and files an agent sent him just before it asks go with its question, as they
/// go with anything it says, and are not kept back for a message that may never come.
#[tokio::test]
async fn the_pictures_an_agent_sent_go_with_the_question_it_asks() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-pictures", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") };
    crate::tower::intake::take(&app, airband_core::agent::AgentEvent::new(agent.clone(), airband_core::agent::Event::Checkin)).unwrap();
    let picture = |id: &str| airband_core::radio::Picture { id: id.into(), width: 4, height: 3, bytes: 10, video: None };
    app.change().session("a1").unwrap().pictures.extend([
        crate::tower::pictures::Seen { picture: picture("p1"), shown: true },
        crate::tower::pictures::Seen { picture: picture("p2"), shown: true },
        crate::tower::pictures::Seen { picture: picture("scrap"), shown: false },
    ]);
    // and what it sent him by name (`send_to_user`) goes first
    let file = airband_core::radio::SentFile { name: "plan.pdf".into(), bytes: 9, id: Some("cd".repeat(12)) };
    {
        let mut inner = app.change();
        let sending = &mut inner.session("a1").unwrap().sending;
        sending.pictures.push(picture("s1"));
        sending.files.push(file.clone());
    }
    let question = airband_core::agent::Asked { text: "Which picture?".into(), choices: vec!["One".into(), "Two".into()], multiple: false };
    let asked = super::ask(&app, PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent, what: "ask you something".into(), detail: String::new(), question: Some(question), until: None, settled_in: None, call: None });
    let inner = app.read();
    let card = inner.log.iter().find(|e| e.permit.as_deref() == Some(asked.id.as_str())).unwrap();
    assert_eq!(card.pictures.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["s1", "p1", "p2"]);
    assert_eq!(card.files, [file]);
    assert!(inner.find("a1").unwrap().pictures.is_empty(), "sent once, with the question");
    assert!(inner.find("a1").unwrap().sending.is_empty());
}

/// His Allow from a radio says on every radio where he gave it. A late one, tapped on a card whose request had
/// already ended before his radio heard so, allows nothing: the harness is never told yes, nothing is passed to
/// the agent, and the reply says so as data (`request_over`), so a radio tells it as news and not as a failure.
#[tokio::test(flavor = "multi_thread")]
async fn an_allow_says_where_it_was_given_and_a_late_one_allows_nothing() {
    use airband_core::radio::{Act, Came, RequestEnded as How, Utterance};
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-late", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "clients": { "phone": { "kind": "mac" } }, "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let ask = || PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "claude-code") }, what: "run `make`".into(), detail: String::new(), question: None, until: None, settled_in: None, call: None };
    let card_of = |id: &str| app.read().log.iter().find(|e| e.permit.as_deref() == Some(id)).map(|e| e.id.clone()).unwrap();
    let message_of = |card: &str| {
        let inner = app.read();
        inner.message(inner.log.iter().find(|e| e.id == card).unwrap())
    };
    let allow = |card: &str, id: &str| Utterance { text: ALLOW.into(), id: id.into(), re: Some(card.into()), act: Some(Act::Verdict { allow: true, always: false }), ..Utterance::default() };
    // in time, from his Mac: allowed, and every radio's line says where
    let asked = super::ask(&app, ask());
    let card = card_of(&asked.id);
    let reply = crate::tower::route::on_utterance(&app, &channel, ALLOW, &allow(&card, "u1")).await;
    assert!(reply.came == Came::Done, "{reply:?}");
    let ended = message_of(&card).ended.expect("how it ended");
    assert_eq!((ended.how, ended.on, ended.harness.as_str()), (How::Allowed, Some(airband_core::join::ClientKind::Mac), "claude-code"));
    assert_eq!(super::state(&app, &asked.id, 0).await.state, agent::Leave::Allow);
    // its tool stopped waiting (the time it gave ran out), and nothing has swept it yet: the card on his phone
    // still has Allow
    let asked = super::ask(&app, ask());
    let card = card_of(&asked.id);
    app.change().permits.get_mut(&asked.id).unwrap().until = Some(airband_core::clock::now_secs().saturating_sub(1));
    let his_lines = |app: &App| app.read().log.iter().filter(|e| e.his).count();
    let before = his_lines(&app);
    let reply = crate::tower::route::on_utterance(&app, &channel, ALLOW, &allow(&card, "u2")).await;
    assert!(reply.came == Came::RequestOver, "{reply:?}");
    assert_eq!(reply.say, airband_core::radio::rules::REQUEST_OVER);
    assert!(reply.effect.is_none(), "nothing was allowed or refused");
    assert_eq!(his_lines(&app), before, "and nothing of his goes to the agent as an answer");
    assert_eq!(super::state(&app, &asked.id, 0).await.state, agent::Leave::Gone, "the harness is never told yes");
    let over = message_of(&card);
    assert_eq!(over.ended.map(|e| e.how), Some(How::RanOut), "the card now says how it ended");
    assert!(!over.permission && over.options.is_empty());
    // a second tap, after the card closed, is the same
    let reply = crate::tower::route::on_utterance(&app, &channel, ALLOW, &allow(&card, "u3")).await;
    assert!(reply.came == Came::RequestOver && reply.effect.is_none());
}

/// A request whose tool stopped waiting is closed on every radio by the job that runs every second, without
/// waiting for the next tidy or for him to answer it.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_nobody_waits_on_is_closed_within_a_second() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-sweep", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let asked = super::ask(&app, PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") }, what: "run `make`".into(), detail: String::new(), question: None, until: None, settled_in: None, call: None });
    let card = app.read().log.iter().find(|e| e.permit.as_deref() == Some(asked.id.as_str())).map(|e| e.id.clone()).unwrap();
    // still waited on: nothing changes, and the state is not even taken to change
    let rev = app.read().rev();
    super::close_unwaited(&app);
    assert_eq!(app.read().rev(), rev);
    // its harness stopped asking after it
    app.change().permits.get_mut(&asked.id).unwrap().polled = Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
    super::close_unwaited(&app);
    let inner = app.read();
    let line = inner.log.iter().find(|e| e.id == card).unwrap();
    // its tool ended the hook and shows its own prompt still: it is asked at the keyboard now
    assert_eq!(line.leave.as_ref().and_then(|r| r.ended), Some(RequestEnded::AtKeyboard));
    assert!(line.rev > rev && line.options.is_empty() && !inner.permits.contains_key(&asked.id));
}

/// Claude Code asks two things in one form; the first is on his phone when Claude Code ends the hook that was
/// waiting on him, saying nothing, with its form still open at the keyboard. The agent is shown waiting on him
/// there, and what he says to it meanwhile is held, said to be held, and goes once, when it has moved on: never
/// typed into the form.
#[tokio::test(flavor = "multi_thread")]
async fn a_choice_its_hook_stopped_waiting_on_keeps_the_agent_at_the_keyboard_and_his_words_wait_for_it() {
    use airband_core::radio::AgentState;
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let ways = Arc::new(super::super::edges::deliver::FakeWays::default());
    let app = super::super::http::tests::app_on("permit-keyboard", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()] }), Arc::new(super::super::edges::procs::FakeProcs::ending_after(Some(0))), Some(ways.clone()));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(airband_core::agent::Deliver::Harness { name: "claude-code".into(), session: "s1".into() }), ..crate::adapters::agent_with("a1", "claude-code") };
    let event = |id: &str, event: serde_json::Value| -> airband_core::agent::AgentEvent { serde_json::from_value(serde_json::json!({ "schema": agent::SCHEMA, "id": id, "agent": agent, "event": event })).unwrap() };
    super::super::intake::take(&app, event("e1", serde_json::json!({ "type": "working" }))).unwrap();
    // the first of its two questions, as the hook puts each on its own
    let first = airband_core::agent::Asked { text: "1 of 2: Which search data?".into(), choices: vec!["Search data".into(), "Size plan".into()], multiple: false };
    let asked = super::ask(&app, PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: agent.clone(), what: "ask you something".into(), detail: String::new(), question: Some(first), until: None, settled_in: None, call: None });
    assert_eq!(asked.state, agent::Leave::Pending);
    let state = || {
        let inner = app.read();
        let open = inner.open_ids();
        inner.state_of(inner.find("a1").unwrap(), &open)
    };
    assert_eq!(state(), AgentState::Asking);
    // Claude Code ended the hook at its own time: nothing asks after the question any more
    app.change().permits.get_mut(&asked.id).unwrap().polled = Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
    super::close_unwaited(&app);
    assert!(app.read().permits.is_empty());
    // it is still waiting on him, at the computer, and he is told the question is there now
    assert_eq!(state(), AgentState::Asking, "not working, not idle: on a choice at the keyboard");
    assert!(app.read().log.iter().any(|e| e.agent.as_deref() == Some("a1") && e.note == Some(airband_core::radio::Note::AtKeyboard) && e.full.contains("open on the computer")));
    // an event that says nothing of the agent moving on leaves it there
    super::super::intake::take(&app, event("e2", serde_json::json!({ "type": "model", "name": "Opus" }))).unwrap();
    assert_eq!(state(), AgentState::Asking);
    // what he says to it meanwhile is held, and he is told so: nothing reaches the form
    let said = airband_core::radio::Utterance { text: "use the NAS".into(), id: "u1".into(), to: vec!["a1".into()], ..Default::default() };
    let reply = crate::tower::route::on_utterance(&app, &channel, "use the NAS", &said).await;
    assert!(reply.say.starts_with("Held: ") && reply.say.contains("on a choice at the computer"), "{reply:?}");
    assert_ne!(reply.came, airband_core::radio::Came::Done, "a note he sees, not only his line");
    assert!(reply.undelivered.is_none() && reply.pending.is_empty(), "his phone lets go of it: the tower keeps it");
    {
        let inner = app.read();
        let his = inner.log.iter().find(|e| e.his).unwrap();
        assert_eq!(inner.message(his).delivery, airband_core::radio::Delivery::Queued, "shown held");
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(crate::lock::held(&ways.0).is_empty(), "never typed into the form");
    assert_eq!(state(), AgentState::Asking);
    // answered at the keyboard: its next step shows it, and what waited goes, once
    super::super::intake::take(&app, event("e3", serde_json::json!({ "type": "activity", "text": "Searching the NAS" }))).unwrap();
    let reached = || crate::lock::held(&ways.0).iter().filter(|(a, w)| a == "a1" && w.contains("use the NAS")).count();
    for _ in 0..100 {
        if reached() > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(reached(), 1, "{:?}", crate::lock::held(&ways.0));
    assert_ne!(state(), AgentState::Asking);
    super::super::intake::take(&app, event("e4", serde_json::json!({ "type": "working" }))).unwrap();
    // the line lets go of its hold once its delivery settles, which happens after it is reached: wait on that
    let delivery = || {
        let inner = app.read();
        let his = inner.log.iter().find(|e| e.his).unwrap();
        inner.message(his).delivery
    };
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while delivery() != airband_core::radio::Delivery::Free && std::time::Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(reached(), 1, "once");
    assert_eq!(delivery(), airband_core::radio::Delivery::Free, "no longer held");
}

/// A request to call a tool its agent's tool has no words for goes to every radio as the call itself, typed, and
/// its line says it in words: never what it was given as JSON, waiting or over.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_to_call_a_tool_reaches_the_radio_as_the_call_itself_and_never_as_json() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-call", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let input = serde_json::json!({ "to": "charles's Mac mini/airband three", "text": "Hi \u{2014} can you run the UI tests?" });
    let call = crate::adapters::leave::call("mcp__airband__send_to_agent", &input, "__");
    let ask = PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") }, what: call.asks(), detail: call.detail(), question: None, until: None, settled_in: None, call: Some(call.clone()) };
    let asked = super::ask(&app, ask);
    assert_eq!(asked.state, agent::Leave::Pending);
    let line = || {
        let inner = app.read();
        let entry = inner.log.iter().find(|e| e.leave.is_some()).cloned().unwrap();
        inner.message(&entry)
    };
    let waiting = line();
    assert_eq!(waiting.call.as_ref(), Some(&call));
    assert_eq!(waiting.text, "Wants to write to charles's Mac mini/airband three: Hi \u{2014} can you run the UI tests? Allow?");
    super::withdraw(&app, &asked.id, airband_core::agent::LeaveWithdrawn::SettledThere);
    let over = line();
    assert_eq!(over.call.as_ref(), Some(&call), "the line keeps its call once it is over");
    for said in [waiting.text, over.text, over.ended.unwrap().asked] {
        assert!(!said.contains('{') && !said.contains("mcp__"), "{said}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_async_question_can_expire_while_a_later_held_turn_is_working() {
    let app = super::super::http::tests::app_with("async-question", serde_json::json!({ "permission_wait": 30 }));
    app.change().call("phone").presence.says(airband_core::radio::Presence { on_call: false, showing_chat: true });
    let agent = agent::Agent { deliver: Some(agent::Deliver::Held), cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
    let ask = |behavior| serde_json::from_value::<PermissionAsk>(serde_json::json!({
        "schema": airband_core::schema::Schema::<agent::Protocol>::newest(), "agent": agent, "what": "choose",
        "question": { "text": "Which one?", "choices": ["One", "Two"] }, "question_behavior": behavior,
    })).unwrap();
    let first = super::ask(&app, ask(Some(QuestionBehavior::Nonblocking)));
    let second = super::ask(&app, ask(Some(QuestionBehavior::Nonblocking)));
    assert!(!app.read().find("a").unwrap().waiting);
    {
        let mut inner = app.change();
        inner.session("a").unwrap().turn = Some("later-turn".into());
        assert!(inner.open_ids().contains(&inner.permits[&first.id].entry));
        assert!(inner.open_ids().contains(&inner.permits[&second.id].entry));
    }
    let first_entry = app.read().permits[&first.id].entry.clone();
    super::withdraw(&app, &first.id, agent::LeaveWithdrawn::Unanswered);
    let inner = app.read();
    let session = inner.find("a").unwrap();
    assert!(!inner.permits.contains_key(&first.id) && inner.permits.contains_key(&second.id));
    assert!(!inner.open_ids().contains(&first_entry));
    assert!(!session.waiting && session.at_keyboard.is_none());
    assert_eq!(inner.state_of(session, &inner.open_ids()), airband_core::radio::AgentState::Working);
    assert!(!inner.log.iter().any(|e| e.kind == Some(Kind::Stalled)));
    drop(inner);
    // The async question can also close while a separate blocking question is pending.
    let blocking = super::ask(&app, ask(None));
    super::withdraw(&app, &second.id, agent::LeaveWithdrawn::Unanswered);
    let inner = app.read();
    assert!(inner.permits.contains_key(&blocking.id) && inner.find("a").unwrap().waiting);
}

#[tokio::test(flavor = "multi_thread")]
async fn questions_asked_while_it_works_each_wake_the_phone_and_stay_open_together() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-independent", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") };
    crate::tower::intake::take(&app, airband_core::agent::AgentEvent::new(agent.clone(), airband_core::agent::Event::Checkin)).unwrap();
    let ask = |words: &str| super::ask(&app, PermissionAsk {
        always: None,
        question_behavior: Some(QuestionBehavior::Nonblocking), schema: airband_core::schema::Schema::newest(), agent: agent.clone(), what: words.into(), detail: String::new(),
        question: Some(airband_core::agent::Asked {text:words.into(),choices:vec!["Yes".into(),"Later".into()],multiple:false}),
        until: None, settled_in: None, call: None,
    });
    let first = ask("Publish?");
    let second = ask("Run the demo?");
    assert_eq!(first.state, agent::Leave::Pending);
    assert_eq!(second.state, agent::Leave::Pending);
    let entry = |id: &str| app.read().permits[id].entry.clone();
    let (one, two) = (entry(&first.id), entry(&second.id));
    assert!(app.read().open_ids().is_superset(&[one.clone(),two.clone()].into_iter().collect()));
    assert!(app.read().pushed.contains(&one) && app.read().pushed.contains(&two));
    app.change().close_permit(&second.id, super::Ended::AtKeyboard);
    assert!(app.read().open_ids().contains(&one));
}

/// A request whose tool offers to allow it from now on offers him that too, in the tool's words; his Always allow
/// is the harness's answer only there, and only as a yes. A plain Allow stays this once.
#[tokio::test(flavor = "multi_thread")]
async fn always_allow_is_offered_where_its_tool_offers_it_and_given_only_there() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-always", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let ask = |always: Option<&str>| PermissionAsk { always: always.map(String::from), question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") }, what: "run `npm test`".into(), detail: String::new(), question: None, until: None, settled_in: None, call: None };
    let card_of = |id: &str| app.read().log.iter().find(|e| e.permit.as_deref() == Some(id)).map(|e| e.id.clone()).unwrap();
    let message = |card: &str| { let inner = app.read(); inner.message(inner.log.iter().find(|e| e.id == card).unwrap()) };
    // offered: the card says what it would allow, and his Always allow goes back as from now on
    let asked = super::ask(&app, ask(Some("`Bash(npm test:*)` in this project")));
    let card = card_of(&asked.id);
    assert_eq!(message(&card).always.as_deref(), Some("`Bash(npm test:*)` in this project"));
    super::answer(&app, airband_core::radio::ALWAYS_ALLOW, "u1", Some(&card), Some(true), true, &[], None).expect("it answers the request");
    assert_eq!(message(&card).always, None, "once answered it offers nothing");
    let state = super::state(&app, &asked.id, 0).await;
    assert_eq!((state.state, state.always), (agent::Leave::Allow, true));
    // a plain Allow on the same offer is this once
    let asked = super::ask(&app, ask(Some("`Bash(npm test:*)` in this project")));
    super::answer(&app, ALLOW, "u2", Some(&card_of(&asked.id)), Some(true), false, &[], None).unwrap();
    assert!(!super::state(&app, &asked.id, 0).await.always);
    // not offered: a radio that sends it anyway allows this once, and shows no third answer
    let asked = super::ask(&app, ask(None));
    let card = card_of(&asked.id);
    assert_eq!(message(&card).always, None);
    super::answer(&app, airband_core::radio::ALWAYS_ALLOW, "u3", Some(&card), Some(true), true, &[], None).unwrap();
    let state = super::state(&app, &asked.id, 0).await;
    assert_eq!((state.state, state.always), (agent::Leave::Allow, false));
    // and a no is never from now on
    let asked = super::ask(&app, ask(Some("this from now on")));
    super::answer(&app, DENY, "u4", Some(&card_of(&asked.id)), Some(false), true, &[], None).unwrap();
    let state = super::state(&app, &asked.id, 0).await;
    assert_eq!((state.state, state.always), (agent::Leave::Deny, false));
}

/// His switch for allowing everything: a request for leave is allowed as it comes, with no radio there and
/// nobody woken, and its line says it was allowed. A question of the agent's still waits on him. Turned on,
/// it allows what already waited. Off, a request waits as ever.
#[tokio::test(flavor = "multi_thread")]
async fn with_everything_allowed_a_request_for_leave_is_allowed_as_it_comes() {
    use airband_core::radio::RequestEnded as How;
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = push::channel_of(&phone).unwrap();
    let app = super::super::http::tests::app_with("permit-all", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30, "approve_all": true }));
    let ask = |question: Option<airband_core::agent::Asked>| PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a1", "test") }, what: "run `make`".into(), detail: String::new(), question, until: None, settled_in: None, call: None };
    let line_of = |card: &str| app.read().log.iter().find(|e| e.id == card).cloned().unwrap();
    // no radio is there and no phone can be woken: it is allowed all the same, and the harness has its yes
    let asked = super::ask(&app, ask(None));
    assert_eq!(asked.state, agent::Leave::Pending);
    // answered already, its line no longer names the request: it is the agent's request for leave in the chat
    let card = app.read().log.iter().rev().find(|e| e.leave.is_some()).map(|e| e.id.clone()).unwrap();
    assert_eq!(super::state(&app, &asked.id, 1).await.state, agent::Leave::Allow);
    let line = line_of(&card);
    assert_eq!((line.leave.as_ref().and_then(|r| r.ended), line.options.is_empty()), (Some(How::Allowed), true));
    assert!(!app.read().pushed.contains(&card), "nobody is woken for what is allowed by itself");
    assert!(app.read().find("a1").is_some_and(|s| !s.waiting), "the agent does not wait on him");
    // a question of the agent's has its own answers: it waits on him
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let question = super::ask(&app, ask(Some(airband_core::agent::Asked { text: "Which one?".into(), choices: vec!["Ship it".into(), "Wait".into()], multiple: false })));
    assert_eq!(super::state(&app, &question.id, 0).await.state, agent::Leave::Pending);
    // the switch is kept with his other settings
    assert!(app.cfg().approve_all);

    // off, a request waits; turned on, what waits is allowed
    let app = super::super::http::tests::app_with("permit-all-off", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()], "permission_wait": 30 }));
    push::register(&app, &channel, airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    let waits = super::ask(&app, ask(None));
    assert_eq!(super::state(&app, &waits.id, 0).await.state, agent::Leave::Pending);
    assert_eq!(app.change().allow_waiting(), 1);
    assert_eq!(super::state(&app, &waits.id, 0).await.state, agent::Leave::Allow);
}
