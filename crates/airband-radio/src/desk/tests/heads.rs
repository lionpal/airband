//! The header of a line, drawn one way everywhere from typed parts ([`crate::ChatWho`]): who wrote it, and for
//! a message between agents, who it was written to. Never from the words of `from`.
use super::*;

/// A line as a computer's feed sends it: from an agent, or between agents with both ends named.
fn wire(id: &str, from: &str, agent: Option<&str>, peer: Option<serde_json::Value>) -> ChatMessage {
    let mut m = serde_json::json!({ "seq": 1, "id": id, "at": 1, "from": from, "group": "shop", "team": "shop", "text": "words" });
    if let Some(a) = agent {
        m["agent"] = a.into();
    }
    if let Some(p) = peer {
        (m["peer"], m["kind"]) = (p, "fyi".into());
    }
    crate::chat::chat(serde_json::from_value(m).unwrap())
}

/// One end of a message between agents, as the computer that made the line names it.
fn end(computer: &str, agent: &str, id: Option<&str>, here: bool) -> serde_json::Value {
    serde_json::json!({ "computer": computer, "agent": agent, "id": id, "here": here })
}

/// A desk of these computers, with a colour for each of their teams.
fn coloured(computers: Vec<Computer>) -> Desk {
    let mut state = State { computers, ..State::default() };
    state.colours = super::super::colours::Colours::open("", 6);
    let rooms: Vec<String> = state.computers.iter().flat_map(|c| c.agents.iter().map(|a| a.room.clone())).collect();
    let _ = state.colours.see(rooms);
    desk_of(state)
}

fn ids(desk: &Desk) -> (String, String) {
    let state = desk.shared.state.lock().unwrap();
    (state.computers[0].id().to_string(), state.computers[1].id().to_string())
}

/// An agent's own line is headed by that agent: its id, its name, its badge on its team's colour, and the
/// computer it is on, when he has several. Nothing is written to.
#[test]
fn an_agents_line_is_headed_by_its_badge_name_and_computer() {
    let desk = coloured(vec![station("mini", 1, &[("shop one", "shop")], vec![wire("m1", "shop one", Some("shop one"), None)]), station("win", 2, &[("web one", "web")], Vec::new())]);
    let (mini, _) = ids(&desk);
    let line = looked(&desk, None, None).feed.into_iter().find(|m| m.id == "m1").unwrap();
    assert_eq!((line.writer.agent.as_deref(), line.writer.name.as_str(), line.writer.computer.as_deref()), (Some("shop one"), "shop one", Some(mini.as_str())));
    assert!(!line.writer.badge.is_empty() && line.writer.colour.is_some() && line.writer.colour == line.colour, "its badge on its team's colour");
    assert_eq!(line.reader, None);
    // with one computer, no computer is shown
    let one = desk_of(State { computers: vec![station("mini", 1, &[("shop one", "shop")], vec![wire("m1", "shop one", Some("shop one"), None)])], ..State::default() });
    let line = looked(&one, None, None).feed.into_iter().find(|m| m.id == "m1").unwrap();
    assert_eq!((line.writer.name.as_str(), line.writer.computer), ("shop one", None));
}

/// A message an agent on one computer wrote to an agent on another is headed by both, each as the desk knows
/// it now, each on its own computer: whichever computer wrote it, and with one copy of it or both.
#[test]
fn a_line_between_agents_is_headed_by_its_writer_and_reader_each_on_its_computer() {
    // the agent on the mini asked the one on the PC: the mini knows only the PC agent's name, the PC the mini one's id
    let asked_on_mini = wire("ask", "mini · shop one → win · web one", None, Some(serde_json::json!({ "thread": "th", "agent": "shop one", "wrote": true, "writer": end("mini", "shop one", Some("shop one"), true), "reader": end("win", "web one", None, false) })));
    let asked_on_win = wire("ask", "mini · shop one → win · web one", None, Some(serde_json::json!({ "thread": "th", "agent": "web one", "writer": end("mini", "shop one", Some("shop one"), false), "reader": end("win", "web one", Some("web one"), true) })));
    // and the PC agent's answer: the mini has it as a line to its agent, the PC as its agent's own answer
    let answered_on_mini = wire("back", "win · web one → mini · shop one", None, Some(serde_json::json!({ "thread": "th", "agent": "shop one", "writer": end("win", "web one", None, false), "reader": end("mini", "shop one", Some("shop one"), true) })));
    let answered_on_win = wire("back", "win · web one → mini · shop one", None, Some(serde_json::json!({ "thread": "th", "agent": "web one", "own_answer": true, "writer": end("win", "web one", Some("web one"), true), "reader": end("mini", "shop one", Some("shop one"), false) })));
    let shop = |mini: &str| ("shop one".to_string(), "shop one".to_string(), mini.to_string(), true);
    let web = |win: &str| ("web one".to_string(), "web one".to_string(), win.to_string(), true);
    let who = |w: &ChatWho| (w.agent.clone().unwrap_or_default(), w.name.clone(), w.computer.clone().unwrap_or_default(), !w.badge.is_empty() && w.colour.is_some());
    let head = |feed: &[ChatMessage], id: &str| {
        let m = feed.iter().find(|m| m.id == id).unwrap();
        (who(&m.writer), m.reader.as_ref().map(who))
    };
    // both computers have both lines: each end is the agent as the desk has it, on its own computer
    let desk = coloured(vec![station("mini", 1, &[("shop one", "shop")], vec![asked_on_mini.clone(), answered_on_mini.clone()]), station("win", 2, &[("web one", "web")], vec![asked_on_win, answered_on_win])]);
    let ((mini, win), feed) = (ids(&desk), looked(&desk, None, None).feed);
    assert_eq!(head(&feed, "ask"), (shop(&mini), Some(web(&win))), "mini to PC, though the mini never had the PC agent's id");
    assert_eq!(head(&feed, "back"), (web(&win), Some(shop(&mini))), "PC to mini");
    // the PC has not sent its copies yet: its agent is still found where the mini's line is all there is to go by
    let desk = coloured(vec![station("mini", 1, &[("shop one", "shop")], vec![asked_on_mini, answered_on_mini]), station("win", 2, &[("web one", "web")], Vec::new())]);
    let ((mini, _), feed) = (ids(&desk), looked(&desk, None, None).feed);
    let unknown = ("".to_string(), "web one".to_string(), "".to_string(), false);
    assert_eq!(head(&feed, "ask"), (shop(&mini), Some(unknown.clone())), "an end not known by id is its name alone");
    assert_eq!(head(&feed, "back"), (unknown, Some(shop(&mini))));
}

/// An agent at the other end that no computer he is paired with has is headed by the name it was given, with
/// no badge and no computer: nothing is guessed from its words.
#[test]
fn an_agent_on_no_computer_he_has_is_headed_by_its_name_alone() {
    let line = wire("ask", "lab · data one → mini · shop one", None, Some(serde_json::json!({ "thread": "th", "agent": "shop one", "writer": end("lab", "data one", Some("data one"), false), "reader": end("mini", "shop one", Some("shop one"), true) })));
    let desk = desk_of(State { computers: vec![station("mini", 1, &[("shop one", "shop")], vec![line]), station("win", 2, &[("web one", "web")], Vec::new())], ..State::default() });
    let (mini, _) = ids(&desk);
    let m = looked(&desk, None, None).feed.into_iter().find(|m| m.id == "ask").unwrap();
    assert_eq!(m.writer, ChatWho { agent: Some("data one".into()), name: "data one".into(), team: None, badge: String::new(), colour: None, computer: None });
    let reader = m.reader.unwrap();
    assert_eq!((reader.name.as_str(), reader.computer.as_deref()), ("shop one", Some(mini.as_str())));
    // and from a computer whose airband is older, with no ends: its words, as they were, and no one written to
    let old = wire("old", "lab · data one → mini · shop one", None, Some(serde_json::json!({ "thread": "th", "agent": "shop one" })));
    let desk = desk_of(State { computers: vec![station("mini", 1, &[("shop one", "shop")], vec![old])], ..State::default() });
    let m = looked(&desk, None, None).feed.into_iter().find(|m| m.id == "old").unwrap();
    assert_eq!((m.writer.name.as_str(), m.reader), ("lab · data one → mini · shop one", None));
}

/// Each end of a header carries its team's name as the desk has it now: an agent's own line, both ends of a
/// line between agents, and the one agent his own line went to. A team renamed shows its new name.
#[test]
fn every_end_of_a_header_names_its_team_as_it_is_now() {
    let between = wire("ask", "mini · shop one → win · web one", None, Some(serde_json::json!({ "thread": "th", "agent": "shop one", "wrote": true, "writer": end("mini", "shop one", Some("shop one"), true), "reader": end("win", "web one", Some("web one"), false) })));
    let his = ChatMessage { to: vec!["web one".into()], to_agents: vec!["web one".into()], ..msg("his", 3, "you", "", false) };
    let desk = coloured(vec![station("mini", 1, &[("shop one", "shop")], vec![wire("own", "shop one", Some("shop one"), None), between]), station("win", 2, &[("web one", "web")], vec![his])]);
    let (_, win) = ids(&desk);
    let heads = |desk: &Desk| {
        let feed = looked(desk, None, None).feed;
        let line = |id: &str| feed.iter().find(|m| m.id == id).unwrap().clone();
        let team = |w: Option<&ChatWho>| w.and_then(|w| w.team.clone());
        let (own, ask, his) = (line("own"), line("ask"), line("his"));
        (team(Some(&own.writer)), team(Some(&ask.writer)), team(ask.reader.as_ref()), team(his.reader.as_ref()), his.reader.map(|r| (r.name, r.computer)))
    };
    let (own, writer, reader, his, to) = heads(&desk);
    assert_eq!((own.as_deref(), writer.as_deref(), reader.as_deref(), his.as_deref()), (Some("shop"), Some("shop"), Some("web"), Some("web")));
    assert_eq!(to, Some(("web one".to_string(), Some(win))), "his line names the agent it went to, on its computer");
    // the team on the mini is renamed: every header shows its new name
    {
        let mut state = desk.shared.state.lock().unwrap();
        for a in state.computers_mut().flat_map(|s| s.agents.iter_mut()).filter(|a| a.group == "shop") {
            a.call(airband_core::routing::Callsign { project: "store".into(), ..a.parts() });
        }
        state.name_everyone();
    }
    let (own, writer, reader, _, _) = heads(&desk);
    assert_eq!((own.as_deref(), writer.as_deref(), reader.as_deref()), (Some("store"), Some("store"), Some("web")));
}

/// An end whose agent no computer he has knows has no team: nothing is guessed. And an agent called just what
/// its team is never has its team said twice.
#[test]
fn a_team_unknown_or_the_agents_own_name_is_not_shown() {
    let line = wire("ask", "lab · data one → mini · shop one", None, Some(serde_json::json!({ "thread": "th", "agent": "shop one", "writer": end("lab", "data one", Some("data one"), false), "reader": end("mini", "shop one", Some("shop one"), true) })));
    let desk = desk_of(State { computers: vec![station("mini", 1, &[("shop one", "shop"), ("mcat", "mcat")], vec![line, wire("own", "mcat", Some("mcat"), None)]), station("win", 2, &[("web one", "web")], Vec::new())], ..State::default() });
    let feed = looked(&desk, None, None).feed;
    let ask = feed.iter().find(|m| m.id == "ask").unwrap();
    assert_eq!((ask.writer.team.as_deref(), ask.reader.as_ref().and_then(|r| r.team.as_deref())), (None, Some("shop")), "an agent on no computer he has: no team");
    let own = feed.iter().find(|m| m.id == "own").unwrap();
    assert_eq!((own.writer.name.as_str(), own.writer.team.as_deref()), ("mcat", None), "never \"mcat · mcat\"");
}
