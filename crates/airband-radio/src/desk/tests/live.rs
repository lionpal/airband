//! The live panel: the last lines of what the agents said and did, including steps received while closed.
use super::*;
use super::super::live::{LIVE_MOST, Live};

fn one(messages: Vec<ChatMessage>) -> State {
    State { computers: vec![station("mini", 1, &[("shop two", "shop")], messages)], ..State::default() }
}

fn said(n: u64) -> ChatMessage {
    ChatMessage { fyi: true, ..msg(&format!("m{n}"), n, "shop two", "shop", false) }
}

#[test]
fn the_panel_keeps_only_the_latest_lines() {
    let mut state = one((1..=250).map(said).collect());
    let mut live = Live::default();
    live.take(&state, 0);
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
    let mut live = Live::default();
    live.take(&state, 0);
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
    let mut live = Live::default();
    live.take(&state, 10);
    // both computers' lines, by when each was said; his own are not there
    let shown: Vec<(String, LiveKind)> = live.shown(&state, None, None).into_iter().map(|i| (i.text, i.kind)).collect();
    assert_eq!(shown, vec![("f1".into(), LiveKind::Note)]);
    // a step, then a message: each after what was there
    state.computers[1].agents[0].doing = Some("reading the logs".into());
    live.take(&state, 11);
    state.computers[0].messages.push(msg("d2", 6, "shop two", "shop", false));
    live.take(&state, 12);
    let texts: Vec<String> = live.shown(&state, None, None).into_iter().map(|i| i.text).collect();
    assert_eq!(texts, ["f1", "reading the logs"]);
    let ids: HashSet<String> = live.shown(&state, None, None).into_iter().map(|i| i.id).collect();
    assert_eq!(ids.len(), 2, "each line has an id of its own");
    // in one agent's chat, only that agent's lines
    let one: Vec<String> = live.shown(&state, None, Some("shop two")).into_iter().map(|i| i.text).collect();
    assert!(one.is_empty());
}

#[test]
fn the_panel_keeps_steps_received_before_opening_and_between_visits() {
    let desk = desk_of(two());
    let step = |words: &str| {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].agents[0].doing = Some(words.into());
        state.live_take();
    };
    step("packing");
    step("checking");
    assert!(desk.view().live.is_empty());
    desk.show_live(true);
    let first = desk.view().live;
    assert_eq!(first.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["packing", "checking"]);
    desk.show_live(false);
    step("finished checking");
    desk.show_live(true);
    let next = desk.view().live;
    assert_eq!(next[..2], first);
    assert_eq!(next.len(), 3);
    assert_eq!(next[2].text, "finished checking");
}

#[test]
fn a_busy_computer_cannot_push_another_agents_steps_out_of_its_chat() {
    let mut state = two();
    let mut live = Live::default();
    let room = state.computers[0].agents[0].room.clone();
    state.computers[0].agents[0].doing = Some("building".into());
    live.take(&state, 1);
    let first = live.shown(&state, None, None);
    assert_eq!(first.len(), 1);
    // The other computer sends several panels' worth while the first agent stays on one step.
    for n in 0..3 * LIVE_MOST {
        state.computers[1].agents[0].doing = Some(format!("step {n}"));
        live.take(&state, 2 + n as u64);
    }
    assert_eq!(live.shown(&state, None, Some("shop two")), first);
    assert_eq!(live.shown(&state, Some(&room), None), first);
    assert_eq!(live.len(), LIVE_MOST + 1);
    let all = live.shown(&state, None, None);
    assert_eq!(all.len(), LIVE_MOST);
    assert!(all.iter().all(|i| i.agent == "ff one"));

    state.computers[0].agents[0].doing = Some("testing".into());
    live.take(&state, 500);
    let mixed = live.shown(&state, None, None);
    assert_eq!(mixed[..LIVE_MOST - 1], all[1..]);
    assert_eq!(mixed.last().unwrap().text, "testing");
    state.computers[0].agents[0].hidden = true;
    live.take(&state, 501);
    assert!(live.shown(&state, None, Some("shop two")).is_empty());
    assert_eq!(live.shown(&state, None, None), all);
}
