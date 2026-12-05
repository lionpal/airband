//! What the chat shows around its lines ([`super::super::feed`]), and a desktop's notification with its buttons
//! ([`super::super::toast`]).
use super::*;

fn his(id: &str, at: u64, to: &[&str]) -> ChatMessage {
    ChatMessage { at, his: true, to: to.iter().map(|s| s.to_string()).collect(), ..msg(id, at, "you", "", false) }
}

#[test]
fn his_line_to_the_same_agents_within_minutes_sits_under_the_one_before() {
    let minute = 60 * 1000;
    let feed = vec![
        his("a", 0, &["shop two"]),
        his("b", 3 * minute, &["shop two"]),
        // to someone else: says whom again
        his("c", 4 * minute, &["ff one"]),
        // the same agent, but long after
        his("d", 30 * minute, &["ff one"]),
        msg("e", 31 * minute, "ff one", "ff", false),
        his("f", 32 * minute, &["ff one"]),
        // on its way, still with nobody to say: never joined to the one before
        his("g", 33 * minute, &[]),
    ];
    assert_eq!(feed_following(feed), ["b"]);
}

#[test]
fn a_line_no_model_shortened_is_cut_once_it_is_long_and_a_long_one_is_left_to_its_own_rule() {
    let unjudged = |text: String, long: bool| ChatMessage { text, long, marks: vec![LineMark::Unjudged], ..msg("m", 1, "shop two", "shop", false) };
    assert!(feed_cut(unjudged("w".repeat(281), false)));
    assert!(!feed_cut(unjudged("w".repeat(280), false)), "short enough to show whole");
    assert!(!feed_cut(unjudged("w".repeat(900), true)), "long: folded by its own rule, with the rest fetched");
    assert!(!feed_cut(ChatMessage { marks: Vec::new(), ..unjudged("w".repeat(900), false) }), "shortened by a model: shown as it came");
}

#[test]
fn every_kind_of_link_the_catalogue_names_has_a_mark_on_windows() {
    for kind in &airband_core::catalog::built().links {
        assert!(!link_glyph(kind.symbol.clone()).is_empty(), "no Windows mark for {}", kind.symbol);
    }
    assert!(link_glyph("not.a.symbol".into()).is_empty());
}

#[test]
fn a_conversation_between_computers_is_titled_by_who_asked_whom() {
    let party = |computer: &str, agent: &str| airband_core::radio::PeerParty { computer: computer.into(), agent: agent.into() };
    let turn = ThreadTurn { id: "t".into(), at: 1, from: party("mini", "shop two"), to: party("macbook", "ff one"), answer: false, text: "hi".into(), state: Some(airband_core::radio::PeerState::TurnedDown) };
    assert_eq!(thread_title(vec![turn.clone()]), "shop two and ff one");
    assert_eq!(thread_title(Vec::new()), feed_words().conversation);
    assert_eq!(thread_turn_head(turn), "mini \u{b7} shop two \u{2192} macbook \u{b7} ff one");
    assert_eq!(peer_state_words(airband_core::radio::PeerState::TurnedDown), "Turned down");
}

/// A desk whose one computer has a question, as `edit` makes it.
fn asking(edit: impl FnOnce(&mut ChatMessage)) -> Desk {
    let mut state = two();
    let q = &mut state.computers[0].messages[0];
    q.options = vec!["Merge".into(), "Keep both".into(), "Ask the customer".into(), "Wait".into()];
    edit(q);
    desk_of(state)
}

fn notice(desk: &Desk) -> DeskNotice {
    let view = desk.view();
    let (room, m) = view.rooms.iter().flat_map(|r| r.members.iter().map(move |m| (r, m))).find(|(_, m)| m.question_id == "q1").unwrap();
    DeskNotice { question: "q1".into(), agent: m.id.clone(), room: room.id.clone(), title: "shop two needs you".into(), body: "Merge them?".into() }
}

#[test]
fn a_desktop_notification_offers_the_question_answers_and_a_reply_and_each_does_what_the_phone_does() {
    let desk = asking(|_| {});
    let toast = desk.toast(notice(&desk));
    assert_eq!(toast.buttons.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["Merge", "Keep both", "Ask the customer"], "as many as a notification carries");
    let reply = toast.reply.clone().unwrap();
    match notice_response(Some(toast.carry.clone()), Some(toast.buttons[1].id.clone()), None) {
        NoticeResponse::Answer { message, text, tapped, .. } => assert_eq!((message.as_str(), text.as_str(), tapped), ("q1", "Keep both", Some(Tapped::Option { index: 1 }))),
        other => panic!("{other:?}"),
    }
    match notice_response(Some(toast.carry.clone()), Some(reply.id), Some(" only the newer one ".into())) {
        NoticeResponse::Answer { text, tapped, .. } => assert_eq!((text.as_str(), tapped), ("only the newer one", None)),
        other => panic!("{other:?}"),
    }
    match notice_response(Some(toast.carry), None, None) {
        NoticeResponse::Open { message, words, .. } => assert_eq!((message.as_str(), words.as_str()), ("q1", "Merge them?"), "a click opens on it, in its words until the chat has it"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn leave_is_allowed_from_a_notification_only_when_all_of_it_is_shown_and_several_answers_are_marked_in_the_app() {
    let leave = asking(|q| q.permission = true);
    let ids: Vec<String> = leave.toast(notice(&leave)).buttons.into_iter().map(|b| b.id).collect();
    assert_eq!(ids, [notice_allow_id(), notice_deny_id()]);
    let long = asking(|q| {
        q.permission = true;
        q.long = true;
    });
    assert_eq!(long.toast(notice(&long)).buttons.into_iter().map(|b| b.id).collect::<Vec<_>>(), [notice_deny_id()]);
    let several = asking(|q| q.multiple = true);
    let toast = several.toast(notice(&several));
    assert!(toast.buttons.is_empty() && toast.reply.is_some());
}

#[test]
fn a_notification_of_a_question_no_longer_in_the_chat_only_opens_its_agent() {
    let desk = asking(|_| {});
    let gone = DeskNotice { question: "nowhere".into(), ..notice(&desk) };
    let toast = desk.toast(gone.clone());
    assert!(toast.buttons.is_empty() && toast.reply.is_none());
    assert_eq!(notice_response(Some(toast.carry), None, None), NoticeResponse::Look { room: gone.room, agent: gone.agent });
}
