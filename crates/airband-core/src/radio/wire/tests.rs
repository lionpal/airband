use super::*;
use serde::de::DeserializeOwned;

/// What a tower's query reader does with an address: axum's `Query` is `serde_urlencoded`.
fn read_query<Q: DeserializeOwned>(q: &str) -> Q {
    serde_urlencoded::from_str(q).unwrap()
}

fn round<T: Serialize + DeserializeOwned>(v: &T) -> T {
    serde_json::from_str(&serde_json::to_string(v).unwrap()).unwrap()
}

macro_rules! every {
    ($($e:ident),* $(,)?) => {{
        let mut n = 0;
        $(
            // an empty query reads back as the default, and so does the query the default writes
            let _: <at::$e as Endpoint>::Query = read_query(&query_of(&<at::$e as Endpoint>::Query::default()));
            let _: <at::$e as Endpoint>::Query = round(&<at::$e as Endpoint>::Query::default());
            assert!(at::ALL.iter().any(|(name, m, p)| *name == stringify!($e) && *m == <at::$e as Endpoint>::METHOD && *p == <at::$e as Endpoint>::PATH));
            n += 1;
        )*
        n
    }};
}

#[test]
fn every_endpoints_query_reads_back_and_every_one_is_listed() {
    let n = every!(
        Next, Heard, Seen, Unheard, Presence, Ready, Utterance, Feed, Picture, Video, File, ReadsOffered, Reads, Message, Attachment, Accounts,
        UseAccount, Team, RenameTeam, RecolourTeam, TeamOrg, SetTeamOrg, Folders, Recent, Project, TakeOver, GiveBack, ConversationHistory, ContinueFrom, Move, Stop, Restart, Unsend, Dismiss, Taken, End, Push, Tools, Defaults, Resume, Brief,
        Commands, ForPhone, Settings, SetSetting, Archive, Hide, Remove, Peer, RenameAgent, Thread, Teams, AddClient, Clients, ClientMe, RemoveClient, Agents, AgentFile, PauseAgent, NewAgent, AgentAvatar, SetAvatar, RunAgent, Search, Around, Media, Handoff,
    );
    assert_eq!(n, at::ALL.len(), "an endpoint is missing from this test");
}

#[test]
fn no_two_routes_share_a_method_and_path_and_radio_routes_are_under_the_radio_path() {
    for (i, (name, m, p)) in at::ALL.iter().enumerate() {
        assert!(!at::ALL[..i].iter().any(|(_, m2, p2)| m2 == m && p2 == p), "{name} repeats a route");
        assert!(p.starts_with(crate::radio::PATH), "{name} is outside the radio's path");
    }
}

#[test]
fn a_feed_query_reads_back_as_it_was_written() {
    let q = FeedQuery { team: Some(crate::ids::TeamId::new("t 1&x")), since: Some(4), after: 9, roster: Some(2), wait: 99, ..Default::default() };
    let back: FeedQuery = read_query(&query_of(&q));
    assert_eq!(back, q);
    assert_eq!(q.wait_for(), std::time::Duration::from_secs(FeedQuery::WAIT_MOST.into()));
    let next = NextQuery { joined: true, have: Some("a/b".into()) };
    assert_eq!(read_query::<NextQuery>(&query_of(&next)), next);
    assert_eq!(read_query::<NextQuery>(&query_of(&NextQuery::default())), NextQuery::default());
}

#[test]
fn an_address_puts_the_id_in_its_place_and_the_query_after() {
    assert_eq!(address::<at::Message>(Some("a b"), &MessageQuery::default()), "/v1/radio/message/a%20b");
    assert_eq!(address::<at::Feed>(None, &FeedQuery { after: 3, ..Default::default() }), "/v1/radio/feed?after=3&wait=0");
}

#[test]
fn a_refusal_says_what_it_is_and_one_this_build_does_not_have_is_not_read() {
    for r in [Refusal::told("no"), Refusal::BadAsk { reason: "x".into() }, Refusal::other_version("airband.radio/7"), Refusal::NotNow { reason: "later".into() }, Refusal::TooBig, Refusal::Gone, Refusal::not_allowed("why"), Refusal::NotPaired] {
        assert_eq!(round(&r), r);
        // a no is a 4xx; "not now" is the one refusal that is not a no
        assert!((400..500).contains(&r.status()) || matches!(r, Refusal::NotNow { .. }) && r.status() == 503);
    }
    assert_eq!(serde_json::to_value(Refusal::told("no")).unwrap(), serde_json::json!({"refusal": "told", "reason": "no"}));
    assert!(serde_json::from_str::<Refusal>(r#"{"refusal":"something_new","x":1}"#).is_err());
}

/// "Not allowed" says why. A tower from before the words sent its tag alone, read as no words; and a radio from
/// before them, whose "not allowed" was its tag alone, still reads one that carries them.
#[test]
fn not_allowed_carries_its_reason_and_reads_both_ways_across_versions() {
    let said = Refusal::not_allowed("only a paired phone may ask that");
    assert_eq!(serde_json::to_value(&said).unwrap(), serde_json::json!({"refusal": "not_allowed", "reason": "only a paired phone may ask that"}));
    assert_eq!(said.reason(), Some("only a paired phone may ask that"));
    let older: Refusal = serde_json::from_str(r#"{"refusal":"not_allowed"}"#).unwrap();
    assert_eq!(older, Refusal::not_allowed(""));
    assert_eq!(older.reason(), None);
    // the shape a radio of then had
    #[derive(Debug, PartialEq, serde::Deserialize)]
    #[serde(tag = "refusal", rename_all = "snake_case")]
    enum Then {
        NotAllowed,
    }
    assert_eq!(serde_json::from_value::<Then>(serde_json::to_value(&said).unwrap()).unwrap(), Then::NotAllowed);
}

#[test]
fn answers_round_trip() {
    assert_eq!(round(&MessageText { text: "hi".into(), asked: None }), MessageText { text: "hi".into(), asked: None });
    let asked = MessageText { text: "Shop one. Ship it?".into(), asked: Some(Asked { from: "shop one".into(), words: "Ship it?".into() }) };
    assert_eq!(round(&asked), asked);
    // from a tower older than the parts: the text alone
    assert_eq!(serde_json::from_str::<MessageText>(r#"{"text":"hi"}"#).unwrap(), MessageText { text: "hi".into(), asked: None });
    assert_eq!(round(&AttachmentNext { next: 7 }), AttachmentNext { next: 7 });
    assert_eq!(round(&ReadsSet { reads: "r".into() }), ReadsSet { reads: "r".into() });
    assert_eq!(round(&ReadyAnswer { waiting: 2 }), ReadyAnswer { waiting: 2 });
    assert_eq!(round(&Done {}), Done {});
    let nothing: Option<crate::radio::Transmission> = serde_json::from_str("null").unwrap();
    assert!(nothing.is_none());
}

#[test]
fn the_protocol_page_lists_every_route_and_the_version() {
    let page = include_str!("../../../../../docs/protocols.md");
    assert!(page.contains(crate::radio::SCHEMA), "docs/protocols.md does not name {}", crate::radio::SCHEMA);
    for (name, m, p) in at::ALL.iter().chain(crate::agent::at::ALL) {
        assert!(page.contains(&format!("{} {p}", m.as_str())), "docs/protocols.md does not list {name}: {} {p}", m.as_str());
    }
}

#[test]
fn a_refusal_for_another_version_says_what_this_tower_reads_and_an_old_radio_still_reads_it() {
    use crate::schema::Older;
    let ours = crate::radio::SPEAKS;
    let no = Refusal::other_version("airband.radio/99");
    assert_eq!(no, Refusal::OtherVersion { speaks: ours.schema(), reads: Some(ours.range()), older: Some(Older::Answerer) });
    assert_eq!(Refusal::other_version(""), Refusal::OtherVersion { speaks: ours.schema(), reads: Some(ours.range()), older: Some(Older::Asker) });
    // a radio of version 8 reads the same refusal by its one field, and what it does not know is passed over
    #[derive(Deserialize)]
    #[serde(tag = "refusal", rename_all = "snake_case")]
    enum Eight {
        OtherVersion { speaks: String },
    }
    let Eight::OtherVersion { speaks } = serde_json::from_value(serde_json::to_value(&no).unwrap()).unwrap();
    assert_eq!(speaks, ours.schema());
    // and this build reads a tower of version 8's, which says only the version it speaks
    let eight: Refusal = serde_json::from_str(r#"{"refusal":"other_version","speaks":"airband.radio/8"}"#).unwrap();
    assert_eq!(eight, Refusal::OtherVersion { speaks: "airband.radio/8".into(), reads: None, older: None });
    }

#[test]
fn a_radio_speaks_the_newest_version_both_read_or_says_which_side_to_update() {
    use crate::schema::{Older, Range};
    let ours = crate::radio::SPEAKS;
    let range = |oldest, newest| Some(Range { oldest, newest });
    // a tower that reads only 8, as one older than 9 says it
    assert_eq!(OtherVersion::agree(ours.newest, "airband.radio/8", None, None), OtherVersion::Speak(8));
    // a newer one that still reads this radio's newest
    assert_eq!(OtherVersion::agree(ours.oldest, "airband.radio/12", range(9, 12), None), OtherVersion::Speak(ours.newest));
    // nothing in common: the side to update, from the versions themselves
    assert_eq!(OtherVersion::agree(ours.newest, "airband.radio/7", None, None), OtherVersion::Update(Some(Older::Answerer)));
    assert_eq!(OtherVersion::agree(ours.newest, "airband.radio/20", range(15, 20), Some(Older::Asker)), OtherVersion::Update(Some(Older::Asker)));
    // the version it was asked in is one it says it reads: which side is older is not known
    assert_eq!(OtherVersion::agree(ours.newest, &ours.schema(), None, None), OtherVersion::Update(None));
    assert_eq!(OtherVersion::agree(ours.newest, "something else", None, Some(Older::Answerer)), OtherVersion::Update(Some(Older::Answerer)));
    assert_eq!(OtherVersion::agree(ours.newest, "something else", None, None), OtherVersion::Update(None));
}
