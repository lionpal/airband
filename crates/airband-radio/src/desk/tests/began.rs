//! The agent's message to him that was the newest when he began what he says: set at his first keystroke in an
//! empty box or as the microphone opens, never moved by what arrives after, and sent with his words only when his
//! computer works out who they are for.
use super::*;

fn last(message: &str, agent: &str) -> Option<crate::LastToHim> {
    Some(crate::LastToHim { message: message.into(), agent: agent.into() })
}
fn began(desk: &Desk) -> Option<Option<crate::LastToHim>> {
    desk.shared.state.lock().unwrap().began.as_ref().map(|b| b.last_to_him.clone())
}
/// A message an agent on the first computer wrote him, arriving now.
fn arrives(desk: &Desk, line: ChatMessage) {
    let mut state = desk.shared.state.lock().unwrap();
    let room = state.computers[0].agents.iter().find(|a| Some(&a.id) == line.agent.as_ref()).map(|a| a.room.clone()).unwrap_or_default();
    state.changing().computers[0].messages.push(ChatMessage { room, ..line });
}
/// The two computers of `two`, the first his main one: words nobody addressed go there.
fn desk_main() -> Desk {
    let desk = desk_of(two());
    {
        let mut state = desk.shared.state.lock().unwrap();
        let main = state.computers[0].id();
        state.read.marks.main = Some(main);
    }
    desk
}
fn sent(desk: &Desk) -> Vec<Outgoing> {
    desk.shared.state.lock().unwrap().computers[0].radio.unsent()
}

#[test]
fn his_first_keystroke_marks_the_newest_message_to_him_and_what_arrives_after_does_not_move_it() {
    let desk = desk_main();
    desk.typing(String::new(), None);
    assert_eq!(began(&desk), None, "nothing typed, nothing begun");
    desk.typing("s".into(), None);
    let at = desk.shared.state.lock().unwrap().began.as_ref().map(|b| b.at);
    assert_eq!(began(&desk), Some(last("q2", "ff one")));
    // shop two writes while he types: he began after ff one's, and still did
    arrives(&desk, msg("n1", 10, "shop two", "shop", false));
    desk.typing("sh".into(), None);
    desk.typing("ship it".into(), None);
    assert_eq!(began(&desk), Some(last("q2", "ff one")));
    assert_eq!(desk.shared.state.lock().unwrap().began.as_ref().map(|b| b.at), at, "when he began moved as he typed on");
    // sent: it goes with his words, and the box begins afresh
    assert_eq!(desk.send("ship it".into(), None, None, None), None);
    assert_eq!(sent(&desk).last().map(|o| o.began_after.clone()), Some(last("q2", "ff one")));
    assert_eq!(sent(&desk).last().map(|o| o.utterance().began_after), Some(Some(airband_core::radio::BeganAfter { message: "q2".into(), agent: "ff one".into() })));
    assert_eq!(began(&desk), None);
    // the next words begin after what is newest now
    desk.typing("a".into(), None);
    assert_eq!(began(&desk), Some(last("n1", "shop two")));
}

#[test]
fn an_emptied_box_begins_again_and_only_an_agents_own_words_to_him_count() {
    let desk = desk_main();
    desk.typing("x".into(), None);
    desk.typing(String::new(), None);
    assert_eq!(began(&desk), None, "an emptied box is still begun");
    arrives(&desk, msg("n1", 10, "shop two", "shop", false));
    // his own line, a routine one and one agent's message to another are not words to him
    arrives(&desk, msg("h1", 11, "you", "", false));
    arrives(&desk, ChatMessage { fyi: true, ..msg("f1", 12, "backoffice login fix", "backoffice", false) });
    arrives(&desk, ChatMessage { peer: Some(crate::chat::ChatPeer { thread: "t".into(), agents: Vec::new(), writer: None }), ..msg("p1", 13, "backoffice login fix", "backoffice", false) });
    desk.typing("y".into(), None);
    assert_eq!(began(&desk), Some(last("n1", "shop two")));
}

#[test]
fn in_a_team_it_is_the_newest_message_of_that_team() {
    let desk = desk_main();
    let shop = room(&desk.shared.state.lock().unwrap(), "shop");
    desk.look(Some(shop.clone()), None);
    desk.typing("y".into(), None);
    assert_eq!(began(&desk), Some(last("q1", "shop two")), "a message of another team was taken");
    // sent in that room, it goes with his words
    assert_eq!(desk.send("yes".into(), None, Some(shop), None), None);
    assert_eq!(sent(&desk).last().and_then(|o| o.began_after.clone()), last("q1", "shop two"));
}

#[test]
fn words_already_addressed_go_without_it() {
    let desk = desk_main();
    for (text, agent) in [("@shop2 go", None), ("go", Some("shop two".to_string()))] {
        desk.typing(text.into(), agent.clone());
        assert!(began(&desk).is_some());
        assert_eq!(desk.send(text.into(), None, None, agent), None);
        assert_eq!(sent(&desk).last().map(|o| o.began_after.clone()), Some(None), "{text}");
    }
    // a message he picked to answer
    desk.typing("yes".into(), None);
    desk.pick(Some("q1".into()));
    assert_eq!(desk.send("yes".into(), None, None, None), None);
    assert_eq!(sent(&desk).last().map(|o| (o.re.clone(), o.began_after.clone())), Some((Some("q1".into()), None)));
}

#[test]
fn words_put_back_in_the_box_are_still_begun_when_they_were() {
    // two computers and no main one: nothing can take them yet, and they come back to the box
    let desk = desk_of(two());
    desk.typing("ship it".into(), None);
    let was = desk.shared.state.lock().unwrap().began.clone();
    assert_eq!(desk.send("ship it".into(), None, None, None), Some("ship it".into()));
    assert_eq!(desk.shared.state.lock().unwrap().began, was);
}

#[test]
fn the_last_lines_in_front_of_him_go_with_words_his_computer_works_out_who_they_are_for() {
    let desk = desk_main();
    // his own line, a routine one and one agent's message to another, after the three agents' lines on both computers
    arrives(&desk, ChatMessage { to_agents: vec!["ff one".into()], agent: None, ..msg("h1", 11, "you", "", false) });
    arrives(&desk, ChatMessage { fyi: true, ..msg("f1", 12, "backoffice login fix", "backoffice", false) });
    arrives(&desk, ChatMessage { peer: Some(crate::chat::ChatPeer { thread: "t".into(), agents: Vec::new(), writer: None }), ..msg("p1", 13, "backoffice login fix", "backoffice", false) });
    assert_eq!(desk.send("why 142".into(), None, None, None), None);
    let recent = sent(&desk).last().map(|o| o.utterance().recent).unwrap();
    let who: Vec<(Option<&str>, bool, &str)> = recent.iter().map(|r| (r.agent.as_ref().map(|a| a.as_str()), r.his, r.said.as_str())).collect();
    assert_eq!(who, [(Some("shop two"), false, "q1"), (Some("backoffice login fix"), false, "d1"), (Some("ff one"), false, "q2"), (None, true, "h1")]);
    assert_eq!(recent[3].to.iter().map(|a| a.as_str()).collect::<Vec<_>>(), ["ff one"]);
    // words already addressed go without them
    assert_eq!(desk.send("@shop2 go".into(), None, None, None), None);
    assert!(sent(&desk).last().is_some_and(|o| o.recent.is_empty()));
    assert_eq!(desk.send("go".into(), None, None, Some("shop two".into())), None);
    assert!(sent(&desk).last().is_some_and(|o| o.recent.is_empty()));
}

/// What happened to him on 0.9.30, on his phone: ff one (on the second computer) wrote shop two (on his main one)
/// and was answered, then asked him a question on a card. A reply from the card's keyboard carries the card (its
/// `re`), to the computer that has it, and nothing for a model to read; the card's microphone does the same
/// (the take's aim, in `mic::responding_to_a_message_with_a_backup_that_fails_at_once_is_drawn_the_same_as_any_turn`). The box at the bottom with the card still open goes as ever: to his
/// main computer, for its model to read with the lines in front of him, among which the two agents' lines are not.
/// An agent he picked there wins.
#[test]
fn a_reply_from_a_question_card_carries_the_card_and_the_box_goes_as_ever_without_what_agents_said_to_each_other() {
    let desk = desk_main();
    {
        let mut state = desk.shared.state.lock().unwrap();
        let peer = Some(crate::chat::ChatPeer { thread: "t".into(), agents: vec!["shop two".into()], writer: Some("ff one".into()) });
        let lines = [
            ChatMessage { peer: peer.clone(), fyi: true, agent: None, ..msg("p1", 11, "ff one", "ff", false) },
            ChatMessage { peer, fyi: true, agent: None, ..msg("p2", 12, "shop two", "shop", false) },
            msg("q9", 13, "ff one", "ff", true),
        ];
        let room = state.computers[1].agents[0].room.clone();
        state.changing().computers[1].messages.extend(lines.into_iter().map(|m| ChatMessage { room: room.clone(), ..m }));
    }
    let sent_on = |at: usize| desk.shared.state.lock().unwrap().computers[at].radio.unsent();
    // the card's keyboard: it picks the card, and what he types answers it
    desk.pick(Some("q9".into()));
    assert_eq!(desk.send("No".into(), None, None, None), None);
    let card = sent_on(1).last().cloned().expect("to the computer that has the card");
    assert_eq!((card.re.as_deref(), card.to.as_slice(), card.recent.is_empty()), (Some("q9"), &["ff one".to_string()][..], true));
    // the box, nothing picked: to his main computer for its model, with no line between agents in front of it
    desk.pick(None);
    assert_eq!(desk.send("No".into(), None, None, None), None);
    let typed = sent_on(0).last().cloned().unwrap();
    assert_eq!((typed.re.as_deref(), typed.to.as_slice()), (None, &[][..]));
    let said: Vec<&str> = typed.recent.iter().map(|r| r.said.as_str()).collect();
    assert!(said.contains(&"q9") && !said.contains(&"p1") && !said.contains(&"p2"), "{said:?}");
    // an agent he picked: his words go to it
    assert_eq!(desk.send("No".into(), None, None, Some("shop two".into())), None);
    assert_eq!(sent_on(0).last().map(|o| o.to.clone()), Some(vec!["shop two".to_string()]));
}
