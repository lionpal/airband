//! The live panel: the last lines of what the agents said and did, kept only while it is open.
use super::*;
use super::super::live::{LIVE_MOST, Live};

fn one(messages: Vec<ChatMessage>) -> State {
    State { computers: vec![station("mini", 1, &[("shop two", "shop")], messages)], ..State::default() }
}

fn said(n: u64) -> ChatMessage {
    msg(&format!("m{n}"), n, "shop two", "shop", false)
}

#[test]
fn the_panel_keeps_only_the_latest_lines() {
    let mut state = one((1..=250).map(said).collect());
    let mut live = Live::opened(&state, 0);
    let texts = |live: &Live, state: &State| live.shown(state, None, None).into_iter().map(|i| i.text).collect::<Vec<_>>();
    assert_eq!(live.len(), LIVE_MOST);
    assert_eq!(texts(&live, &state).first().map(String::as_str), Some("m151"), "the oldest went first");
    assert_eq!(texts(&live, &state).last().map(String::as_str), Some("m250"));
    // more comes in: still no more than the bound, the newest last
    state.computers[0].messages.extend((251..=300).map(said));
    live.take(&state, 0);
    assert_eq!(live.len(), LIVE_MOST);
    assert_eq!(texts(&live, &state).first().map(String::as_str), Some("m201"));
    assert_eq!(texts(&live, &state).last().map(String::as_str), Some("m300"));
    // what was taken is not taken again
    live.take(&state, 0);
    assert_eq!(texts(&live, &state).last().map(String::as_str), Some("m300"));
    assert_eq!(texts(&live, &state).iter().filter(|t| *t == "m300").count(), 1);
}

#[test]
fn a_step_an_agent_is_still_on_is_one_line() {
    let mut state = one(Vec::new());
    state.computers[0].agents[0].doing = Some("running the tests".into());
    let mut live = Live::opened(&state, 0);
    live.take(&state, 1);
    live.take(&state, 2);
    assert_eq!(live.len(), 1, "the same step seen again is not a new line");
    state.computers[0].agents[0].doing = Some("fixing the build".into());
    live.take(&state, 3);
    live.take(&state, 4);
    let shown = live.shown(&state, None, None);
    assert_eq!(shown.iter().map(|i| (i.kind, i.text.as_str())).collect::<Vec<_>>(), vec![(LiveKind::Doing, "running the tests"), (LiveKind::Doing, "fixing the build")]);
    assert_eq!(shown[1].agent, "shop two");
    // an agent no longer at work gives no line for what it last said it was doing
    state.computers[0].agents[0].state = AgentState::Idle;
    state.computers[0].agents[0].doing = Some("idle now".into());
    live.take(&state, 5);
    assert_eq!(live.len(), 2);
}

#[test]
fn lines_come_in_the_order_they_arrived_with_only_what_agents_said() {
    let mut state = two();
    let mut mine = msg("h1", 4, "you", "shop", false);
    mine.agent = None;
    state.computers[0].messages.push(mine);
    let mut note = msg("f1", 5, "ff one", "ff", false);
    note.fyi = true;
    state.computers[1].messages.push(note);
    let mut live = Live::opened(&state, 10);
    // both computers' lines, by when each was said; his own are not there
    let shown: Vec<(String, LiveKind)> = live.shown(&state, None, None).into_iter().map(|i| (i.text, i.kind)).collect();
    assert_eq!(shown, vec![("q1".into(), LiveKind::NeedsYou), ("d1".into(), LiveKind::Said), ("q2".into(), LiveKind::NeedsYou), ("f1".into(), LiveKind::Note)]);
    // a step, then a message: each after what was there
    state.computers[1].agents[0].doing = Some("reading the logs".into());
    live.take(&state, 11);
    state.computers[0].messages.push(msg("d2", 6, "shop two", "shop", false));
    live.take(&state, 12);
    let texts: Vec<String> = live.shown(&state, None, None).into_iter().map(|i| i.text).collect();
    assert_eq!(&texts[4..], ["reading the logs", "d2"]);
    let ids: HashSet<String> = live.shown(&state, None, None).into_iter().map(|i| i.id).collect();
    assert_eq!(ids.len(), 6, "each line has an id of its own");
    // in one agent's chat, only that agent's lines
    let one: Vec<String> = live.shown(&state, None, Some("shop two")).into_iter().map(|i| i.text).collect();
    assert_eq!(one, ["q1", "d2"]);
}

#[test]
fn the_panel_is_kept_only_while_it_is_open() {
    let mut state = two();
    state.computers[0].agents[0].doing = Some("packing".into());
    let desk = desk_of(state);
    // shut: nothing is kept, and what comes in is not kept either
    desk.shared.state.lock().unwrap().live_take();
    assert!(desk.shared.state.lock().unwrap().live.is_none());
    assert!(desk.view().live.is_empty());
    desk.show_live(true);
    let open = desk.view().live;
    assert_eq!(open.len(), 4, "what they said, then the step one is on");
    assert_eq!(open.last().map(|i| (i.kind, i.text.as_str())), Some((LiveKind::Doing, "packing")));
    // closing it lets all of it go
    desk.show_live(false);
    assert!(desk.shared.state.lock().unwrap().live.is_none());
    assert!(desk.view().live.is_empty());
}
