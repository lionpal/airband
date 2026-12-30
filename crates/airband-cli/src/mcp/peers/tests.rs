use super::*;
use serde_json::json;

fn directory() -> local::Peers {
    let computer = |name: &str, first: usize| local::Computer {
        name: name.into(),
        here: first == 0,
        tools: vec!["codex".into()],
        teams: vec!["shop".into()],
        agents: Some((first..first + 81).map(|i| Card {
            agent: format!("00000000-0000-0000-0000-{i:012}"),
            callsign: format!("shop build {i}"),
            working: i % 2 == 0,
            team: "shop".into(),
            harness: Some("codex".into()),
            model: Some("example".into()),
            can_interrupt: Some(false),
            family: Some(Default::default()),
            role: None,
            group: None,
            reports_to: None,
        }).collect()),
    };
    local::Peers { computers: vec![computer("desktop", 0), computer("laptop", 81)], ..Default::default() }
}

fn search(args: Value) -> Value {
    Search::parse(args).unwrap().result(directory()).unwrap()
}

#[test]
fn compact_roster_preserves_every_address_and_full_details_are_opt_in() {
    let full = search(json!({"details":true}));
    assert_eq!(full, serde_json::to_value(directory()).unwrap());
    let compact = search(Value::Null);
    assert_eq!(compact, search(json!({})));
    for (c, old) in compact["computers"].as_array().unwrap().iter().zip(full["computers"].as_array().unwrap()) {
        assert_eq!(c["name"], old["name"]);
        assert_eq!(c["here"], old["here"]);
        assert_eq!(c["agents"].as_array().unwrap().len(), 81);
        for i in 0..81 {
            let card = &old["agents"][i];
            assert_eq!(c["agents"][i], json!({"callsign":card["callsign"], "working":card["working"]}));
        }
    }
    let single = search(json!({"computer":" LAPTOP ", "query":"158   BUILD", "team":"Shop", "working":true}));
    assert_eq!(single, json!({"computers":[{"name":"laptop","agents":[{"callsign":"shop build 158","working":true}]}]}));
    let (large, small, one) = (full.to_string().len(), compact.to_string().len(), single.to_string().len());
    println!("162 agents: {large} bytes in full, {small} compact, {one} for one match");
    assert!(small * 3 < large && one < 128);
}

#[test]
fn page_across_computers_after_filtering_and_keep_unreachable_distinct() {
    let page = search(json!({"working":false,"offset":39,"limit":2}));
    assert_eq!(page["computers"][0]["agents"][0]["callsign"], "shop build 79");
    assert_eq!(page["computers"][1]["agents"][0]["callsign"], "shop build 81");
    assert_eq!(page["total"], 81);
    assert_eq!(page["next_offset"], 41);
    let mut list = directory();
    list.computers[1].agents = None;
    let page = Search::parse(json!({"team":"elsewhere","limit":1})).unwrap().result(list).unwrap();
    assert_eq!(page["total"], 0);
    assert!(page.get("next_offset").is_none());
    assert_eq!(page["computers"][0]["agents"], json!([]));
    assert!(page["computers"][1].get("agents").is_none());
    for bad in [json!({"limit":0}), json!({"offset":-1}), json!({"typo":"something"})] {
        assert!(Search::parse(bad).is_err());
    }
    assert!(Search::default().result(local::Peers {off:true, ..Default::default()}).is_err());
}

#[test]
fn only_a_miss_gets_bounded_suggestions() {
    let names: Vec<_> = (0..100).map(|i| format!("laptop/shop build {i}")).collect();
    let rejected = |why| {
        let task = local::TaskView {
            send_now_hint: None, id: "t-1".into(), to: Address::anywhere("shop build 92"),
            thread: "th".into(), state: airband_core::peer::a2a::TaskState::Rejected, reply: None,
            note: airband_core::peer::Note {refused: Some(why), ..Default::default()}, files: Vec::new(),
        };
        receipt(task).unwrap_err()
    };
    let miss = rejected(Refused::NoSuchAgent {names:names.clone()});
    assert!(miss.contains("shop build 92") && miss.contains("query"));
    assert_eq!(miss.matches("laptop/").count(), 5);
    assert!(rejected(Refused::NoSuchAgent { names: Vec::new() }).contains("Do not retry"));
    let blocked = rejected(Refused::File { file: "video.mp4".into(), why: NotShared::Private });
    assert!(blocked.contains("Do not retry") && !blocked.contains(SECRET_NEEDS_REASON));
    assert!(rejected(Refused::SelfAddress).contains("your own session"));
    let unknown = rejected(Refused::UnknownSender);
    assert!(unknown.contains("not currently checked in") && unknown.contains("not a team or permission restriction"));
    assert!(rejected(Refused::NeedsReason).contains(SECRET_NEEDS_REASON));
    assert_eq!(rejected(Refused::Several {names}).matches("laptop/").count(), 100);
}

#[test]
fn search_matches_and_exposes_defined_agent_name_when_different_from_callsign() {
    let mut list = directory();
    let card = &mut list.computers[1].agents.as_mut().unwrap()[0];
    card.callsign = "project thread one".into();
    card.family = Some(airband_core::peer::Family { name: Some("quality lead".into()), parent: None, worker: false });
    let found = Search::parse(json!({"query": "quality lead"})).unwrap().result(list).unwrap();
    assert_eq!(found["computers"][0]["agents"], json!([]));
    assert_eq!(
        found["computers"][1]["agents"],
        json!([{"callsign": "project thread one", "name": "quality lead", "working": false}])
    );
}

/// One call names several agents: each gets the same message as a task of its own, once, and a conversation is
/// refused since it is with one agent. What comes back says where it went and where not in a few words.
#[test]
fn one_call_sends_the_same_message_to_several_agents() {
    let from = local::Sender::default();
    let sends = messages(&from, serde_json::json!({"to":"mini/shop","to_all":["pc/web","mini/shop"," ","garden"],"text":"Rebase now."})).unwrap();
    assert_eq!(sends.len(), 3);
    assert!(sends.iter().all(|s| s.text == "Rebase now." && s.thread.is_none()));
    assert_eq!(messages(&from, serde_json::json!({"to_all":["pc/web"],"text":"hi","thread":"t1"})).unwrap().len(), 1);
    assert!(messages(&from, serde_json::json!({"to_all":["pc/web","mini/shop"],"text":"hi","thread":"t1"})).unwrap_err().contains("thread"));
    assert!(messages(&from, serde_json::json!({"text":"hi"})).is_err());
    let many: Vec<String> = (0..=TO_MOST).map(|i| format!("pc/a{i}")).collect();
    assert!(messages(&from, serde_json::json!({"to_all":many,"text":"hi"})).unwrap_err().contains("at most"));
    let came = receipts(vec![
        ("pc/web".into(), Ok(serde_json::json!({"id":"t1","thread":"th1","state":"TASK_STATE_SUBMITTED","note":{"hop":1}}))),
        ("mini/shop".into(), Err("no such agent".into())),
    ]).unwrap();
    assert_eq!(came, serde_json::json!({"sent":[{"to":"pc/web","id":"t1","thread":"th1"}],"failed":[{"to":"mini/shop","error":"no such agent"}]}));
    assert!(receipts(vec![("mini/shop".into(), Err("no such agent".into()))]).is_err());
}
