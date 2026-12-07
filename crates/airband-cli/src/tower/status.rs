//! The tower's own page about itself, `/v1/status`, for `airband status` and the test suites: one shape, read
//! and written as the same types on both ends.
use super::*;

/// Where the tower serves this page: the one place the path is written, for the route and for `airband status`.
pub(crate) const STATUS_PATH: &str = "/v1/status";

/// How the tower stands.
#[derive(Serialize, Deserialize)]
pub(crate) struct Status {
    /// The version of airband running: what an update's watcher waits to see answer.
    #[serde(default)]
    pub(crate) version: Option<String>,
    /// A radio is on a call.
    pub(crate) phone: bool,
    /// A radio has been heard from lately (within the minute the tower counts one as there): someone to put a
    /// question to without waking a phone.
    #[serde(default)]
    pub(crate) following: bool,
    /// A radio has said to stand by.
    pub(crate) held: bool,
    /// The radios on a call, each by the name its pairing was given (a radio that came with the tower's own token
    /// is named by what it said it is called).
    pub(crate) radios: Vec<String>,
    /// Every pairing, by its name, and whether a radio has reached the tower with it.
    pub(crate) paired: Vec<Paired>,
    /// How many things he said are being worked out right now.
    pub(crate) answering: usize,
    /// Where a new agent can be started, by name, with the folder.
    pub(crate) projects: BTreeMap<String, String>,
    /// How many messages and raw events the database holds, when it could say.
    pub(crate) kept: Option<Kept>,
    pub(crate) sessions: Vec<StatusAgent>,
    /// What is waiting to be heard.
    pub(crate) pending: Vec<Pending>,
    /// The last changes to what is read out, each with what it was, what it became and why.
    pub(crate) aloud: VecDeque<AloudChange>,
    /// The last things radios said that were answered, each with how it came, as the database keeps them (for as
    /// long as it keeps their receipts); left out when the database could not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) utterances: Option<VecDeque<Answered>>,
    /// The last notifications the relay was asked to pass to a phone, each with what came of it.
    #[serde(default)]
    pub(crate) pushes: VecDeque<PushAsked>,
    /// The requests for leave in the chat, newest last: what each asked to do, and how it ended.
    #[serde(default)]
    pub(crate) leave: Vec<LeaveAsked>,
    /// The model this computer runs itself, when it reads what agents say with one: whether it is ready.
    #[serde(default)]
    pub(crate) local_model: Option<LocalModel>,
    /// The programs it is set up to run that its PATH does not lead to (`programs::needed`): each fails
    /// whenever it is needed until it is found.
    #[serde(default)]
    pub(crate) unfound: Vec<crate::programs::Program>,
    /// His other computers this one was introduced to, and how each is served.
    #[serde(default)]
    pub(crate) peers: Vec<super::peers::StatusPeer>,
    /// Messages between his computers turned on here (experimental, off unless he turned it on).
    #[serde(default)]
    pub(crate) peers_on: bool,
    /// Agents starting agents turned on here: one asked for by another computer starts without a card.
    #[serde(default)]
    pub(crate) peers_start: bool,
    /// The tasks between his computers, both ways: ids, states and hops, never words.
    #[serde(default)]
    pub(crate) peer_tasks: Vec<super::peers::StatusTask>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Paired {
    pub(crate) name: String,
    pub(crate) reached: bool,
    /// Its channel, by which every other record here names the radio.
    #[serde(default)]
    pub(crate) radio: String,
    /// How the tower serves it now; nothing before it has tried.
    #[serde(default)]
    pub(crate) link: Option<Link>,
    /// The phone has said where it can be woken with a notification.
    #[serde(default)]
    pub(crate) wakeable: bool,
}

/// How the tower serves a pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum Link {
    /// Through the relay: its channel is open there, and the tower pulls what its radio sends.
    Relay,
    /// At this computer's own addresses alone: no relay is set.
    Here,
    /// The relay would not take this tower's pull, and why: another computer serving this pairing among them.
    Refused { why: airband_core::relay::PullRefused },
    /// The relay keeps the channel closed for good: only a new pairing opens one.
    Closed,
    /// The relay cannot be reached, or would not open the channel; the tower tries again.
    Trying,
}

/// One change to where a line stands with being read out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct AloudChange {
    /// Seconds since 1970.
    pub(crate) at: u64,
    pub(crate) line: String,
    pub(crate) from: Aloud,
    pub(crate) to: Aloud,
}

impl AloudChange {
    /// For `airband status`: when, which line, and what it was and became.
    pub(crate) fn words(&self) -> String {
        format!("{:02}:{:02}:{:02}Z line {} {} → {}", self.at / 3600 % 24, self.at / 60 % 60, self.at % 60, self.line, self.from.words(), self.to.words())
    }
}

/// How something a radio said came to the tower.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Via {
    /// Straight, with the radio token: a radio on this computer.
    Straight,
    /// Through the relay.
    Relay,
    /// Through the relay, which kept it while the tower was away.
    RelayKept,
    /// Sealed, straight from a radio on his own network.
    OwnNetwork,
}

impl Via {
    /// What the tower's own link puts in [`VIA_HEADER`]; nothing for a request that came straight.
    pub(crate) fn header(self) -> &'static str {
        match self {
            Via::Straight => "straight",
            Via::Relay => "relay",
            Via::RelayKept => "relay_kept",
            Via::OwnNetwork => "own_network",
        }
    }
    /// How a request came, as its header says: straight when it has none. `None` for a header that is not one
    /// the tower's own link writes.
    pub(crate) fn of(header: Option<&str>) -> Option<Via> {
        match header {
            None => Some(Via::Straight),
            Some(said) => [Via::Straight, Via::Relay, Via::RelayKept, Via::OwnNetwork].into_iter().find(|v| v.header() == said),
        }
    }
    /// For the log.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Via::Straight => "this computer",
            Via::Relay => "the relay",
            Via::RelayKept => "the relay, kept while the tower was away",
            Via::OwnNetwork => "the local network",
        }
    }
}

/// Something a radio said, answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Answered {
    /// The utterance's id.
    pub(crate) id: String,
    pub(crate) radio: String,
    /// How it came; nothing when the request said it came some way the tower's own link does not write.
    pub(crate) via: Option<Via>,
    /// How long it took to answer, in milliseconds.
    pub(crate) took_ms: u64,
}

/// A request for leave, as its line in the chat keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct LeaveAsked {
    /// Its line's id in the chat.
    pub(crate) line: String,
    /// The agent that asked.
    pub(crate) agent: Option<String>,
    #[serde(flatten)]
    pub(crate) request: super::permit::Request,
}

/// A notification the relay was asked to pass on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PushAsked {
    /// The radio it was for, by its channel.
    pub(crate) radio: String,
    /// The line it shows. Nothing for a count of the agents waiting on him, which shows nothing.
    pub(crate) line: Option<String>,
    pub(crate) came: Pushed,
}

/// What came of asking the relay to pass a notification on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "came", rename_all = "snake_case")]
pub(crate) enum Pushed {
    Sent,
    /// The push service says the address is no longer good: it is forgotten.
    Gone,
    /// The relay did not send it, and said why.
    NotSent { why: airband_core::relay::NotPushed },
    /// The relay answered with no word on whether it was sent.
    Unsaid,
    /// The relay could not be reached.
    Unreached,
    /// Too long to send in a notification, however much of it was cut.
    TooLong,
}

/// Where the model this computer runs itself stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LocalModel {
    /// Being fetched or started.
    Starting,
    Ready,
    /// It could not be started; the log says why.
    Failed,
}

/// The most of each kind of record the tower keeps for this page.
const KEPT: usize = 50;

/// What the tower keeps of what happened lately, as data, for this page: what the suites and `airband status`
/// read in place of the log.
#[derive(Default)]
pub(crate) struct Trail(Mutex<Lately>);

#[derive(Default)]
struct Lately {
    links: HashMap<String, Link>,
    pushes: VecDeque<PushAsked>,
    local_model: Option<LocalModel>,
}

fn keep<T>(list: &mut VecDeque<T>, one: T) {
    list.push_back(one);
    while list.len() > KEPT {
        list.pop_front();
    }
}

impl Trail {
    fn lately(&self) -> std::sync::MutexGuard<'_, Lately> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// How the pairing with this channel is served now; `None` once it is not served at all.
    pub(crate) fn link(&self, channel: &str, link: Option<Link>) {
        let mut lately = self.lately();
        match link {
            Some(link) => lately.links.insert(channel.to_string(), link),
            None => lately.links.remove(channel),
        };
    }
    pub(crate) fn pushed(&self, one: PushAsked) {
        keep(&mut self.lately().pushes, one);
    }
    /// Where the model this computer runs itself stands now.
    pub(crate) fn local_model(&self, now: LocalModel) {
        self.lately().local_model = Some(now);
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Kept {
    pub(crate) messages: u64,
    pub(crate) events: u64,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct StatusAgent {
    pub(crate) callsign: String,
    pub(crate) harness: String,
    pub(crate) cwd: Option<String>,
    pub(crate) state: AgentState,
    /// His words can be got to it.
    pub(crate) reachable: bool,
    pub(crate) meta: serde_json::Map<String, Value>,
    /// For one airband runs: the permission mode it is carried on in, by its held launcher's id for it; for one
    /// he took over, the one it ran in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) mode: Option<String>,
    /// For one airband runs: the model it is carried on on, by its tool's id for it, as he asked for it or as it
    /// ran when he took it over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) carried_model: Option<String>,
    /// For one airband runs: the effort it is carried on at, as the model above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) carried_effort: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Pending {
    /// Who said it, as it is called now.
    pub(crate) callsign: String,
    /// What it was read as, when it has been read.
    pub(crate) kind: Option<Kind>,
    pub(crate) say: Option<String>,
    pub(crate) aloud: Aloud,
}

/// How long the page waits for the database to count what it holds: it may be busy writing, and the page is
/// never held up by it. Past this, the counts are not given.
const COUNTED_WITHIN: Duration = Duration::from_secs(2);

impl Status {
    pub(super) async fn of(app: &App) -> Status {
        app.reap();
        let cfg = app.cfg();
        let kept = tokio::time::timeout(COUNTED_WITHIN, app.db(|store| store.counts())).await.ok().flatten().map(|(messages, events)| Kept { messages, events });
        let utterances = match tokio::time::timeout(COUNTED_WITHIN, app.db(|store| store.answered_lately(KEPT))).await {
            Ok(Ok(lately)) => Some(lately),
            Ok(Err(why)) => {
                log(format!("database: what was answered lately could not be read ({why})"));
                None
            }
            Err(_) => None,
        };
        // its PATH is looked through on the disk
        let unfound = {
            let cfg = cfg.clone();
            tokio::task::spawn_blocking(move || crate::programs::unfound(&cfg, &crate::programs::own_path())).await.unwrap_or_default()
        };
        let worked = app.worked();
        let (peers, peer_tasks) = { let links = app.trail.lately().links.clone(); super::peers::status(app, &links) };
        let inner = app.read();
        let open = inner.open_ids();
        let lately = app.trail.lately();
        let wakeable = app.push.targets.lock().unwrap_or_else(|e| e.into_inner()).keys().cloned().collect::<HashSet<String>>();
        Status {
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            phone: inner.connected(),
            following: inner.following(),
            held: inner.calls.values().any(|c| c.held),
            radios: inner.calls.iter().filter(|(_, c)| c.connected()).map(|(id, _)| super::push::radio_name(&cfg, id)).collect(),
            paired: cfg
                .pairings
                .iter()
                .map(|p| {
                    let radio = super::push::channel_of(p).unwrap_or_default();
                    Paired { name: p.name.clone(), reached: app.reached.has(p), link: lately.links.get(&radio).copied(), wakeable: wakeable.contains(&radio), radio }
                })
                .collect(),
            answering: inner.answering.len(),
            projects: inner.launchable(&worked).into_iter().map(|p| (p.name, p.folder)).collect(),
            kept,
            sessions: inner.sessions.iter().map(|s| StatusAgent { callsign: s.callsign.text(), harness: s.agent.harness.clone(), cwd: s.agent.cwd.clone(), state: inner.state_of(s, &open), reachable: s.agent.deliver.is_some(), meta: s.agent.meta.clone(), mode: inner.kept_held(&s.agent.id).and_then(|k| k.mode), carried_model: inner.kept_held(&s.agent.id).and_then(|k| k.model), carried_effort: inner.kept_held(&s.agent.id).and_then(|k| k.effort) }).collect(),
            pending: inner.unheard().map(|e| Pending { callsign: inner.sender_name(e), kind: e.kind, say: e.short.clone(), aloud: e.aloud.clone() }).collect(),
            aloud: inner.aloud_trail.clone(),
            leave: {
                let mut asked: Vec<LeaveAsked> = inner.log.iter().filter_map(|e| Some(LeaveAsked { line: e.id.clone(), agent: e.agent.clone(), request: e.leave.clone()? })).collect();
                asked.drain(..asked.len().saturating_sub(KEPT));
                asked
            },
            utterances,
            pushes: lately.pushes.clone(),
            local_model: lately.local_model,
            unfound,
            peers,
            peers_on: cfg.peers_on,
            peers_start: cfg.peers_start,
            peer_tasks,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_pairing_is_in_use_only_once_a_radio_has_reached_the_tower_with_it() {
        let app = super::super::http::tests::app("status-reached");
        let pairing = config::PairedRadio { name: "phone".into(), secret: "cd".repeat(32).into() };
        app.settings.change(|cfg| cfg.pairings.push(pairing.clone())).unwrap();
        let reached = || async { Status::of(&app).await.paired.iter().map(|p| p.reached).collect::<Vec<_>>() };
        assert_eq!(reached().await, [false], "its code was shown, and nothing came");
        app.reached.by("another radio");
        assert_eq!(reached().await, [false]);
        app.reached.by(&super::super::push::channel_of(&pairing).unwrap());
        assert_eq!(reached().await, [true]);
        // and it is still known to a tower started again on the same database
        app.flush();
        assert!(super::super::reached::Reached::load(&app.store, app.saver.keeper()).unwrap().has(&pairing));
    }

    #[tokio::test]
    async fn a_radio_on_a_call_is_shown_by_its_pairings_name_not_its_channel() {
        let app = super::super::http::tests::app("status-names");
        let pairing = config::PairedRadio { name: "phone".into(), secret: "ab".repeat(32).into() };
        let channel = super::super::push::channel_of(&pairing).unwrap();
        app.settings.change(|cfg| cfg.pairings.push(pairing.clone())).unwrap();
        {
            let mut inner = app.change();
            let _ = inner.call(&channel).presence.says(airband_core::radio::Presence { on_call: true, showing_chat: false });
            let _ = inner.call("desk phone").presence.says(airband_core::radio::Presence { on_call: true, showing_chat: false });
        }
        let mut shown = Status::of(&app).await.radios;
        shown.sort();
        assert_eq!(shown, vec!["desk phone".to_string(), "phone".to_string()]);
        // the log calls it by its id, never by the name he gave it
        assert_eq!(super::super::Aloud::Heard { radio: channel.clone(), at: 0 }.words(), format!("heard on radio {}", &channel[..8]));
    }

    #[tokio::test]
    async fn how_each_pairing_is_served_and_what_was_pushed_and_answered_are_on_the_page_as_data() {
        let app = super::super::http::tests::app("status-trail");
        let pairing = config::PairedRadio { name: "phone".into(), secret: "ef".repeat(32).into() };
        let channel = super::super::push::channel_of(&pairing).unwrap();
        app.settings.change(|cfg| cfg.pairings.push(pairing.clone())).unwrap();
        let paired = || async { serde_json::to_value(&Status::of(&app).await.paired[0]).unwrap() };
        let first = paired().await;
        assert_eq!((first["radio"].as_str(), first["link"].clone(), first["wakeable"].clone()), (Some(channel.as_str()), serde_json::Value::Null, false.into()), "not tried yet");
        app.trail.link(&channel, Some(Link::Refused { why: airband_core::relay::PullRefused::AnotherTower }));
        assert_eq!(paired().await["link"], serde_json::json!({ "state": "refused", "why": { "refused": "another_tower" } }));
        app.trail.link(&channel, Some(Link::Relay));
        assert_eq!(paired().await["link"]["state"], "relay");
        app.push.targets.lock().unwrap().insert(channel.clone(), vec![airband_core::radio::PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) }]);
        assert_eq!(paired().await["wakeable"], true);
        app.trail.link(&channel, None);
        assert_eq!(paired().await["link"], serde_json::Value::Null, "no longer served");
        app.trail.pushed(PushAsked { radio: channel.clone(), line: Some("l1".into()), came: Pushed::Gone });
        let answered = |one: Answered| {
            assert!(matches!(app.store.begin_receipt(&one.id), super::super::store::Receipt::Begun));
            app.store.note_answered(&one).unwrap();
        };
        answered(Answered { id: "u1".into(), radio: channel.clone(), via: Via::of(Some(Via::RelayKept.header())), took_ms: 3 });
        let page = serde_json::to_value(Status::of(&app).await).unwrap();
        assert_eq!(page["pushes"][0]["came"], serde_json::json!({ "came": "gone" }));
        assert_eq!(page["utterances"][0]["via"], "relay_kept");
        // only so many are kept
        for n in 0..KEPT + 5 {
            answered(Answered { id: format!("u{n}"), radio: channel.clone(), via: Some(Via::Straight), took_ms: 1 });
        }
        let lately = Status::of(&app).await.utterances.unwrap();
        assert_eq!(lately.len(), KEPT);
        assert_eq!(lately.back().map(|a| a.id.clone()), Some(format!("u{}", KEPT + 4)), "the newest last");
    }

    #[test]
    fn a_request_says_how_it_came_by_a_word_of_the_towers_own_or_it_is_unknown() {
        for via in [Via::Straight, Via::Relay, Via::RelayKept, Via::OwnNetwork] {
            assert_eq!(Via::of(Some(via.header())), Some(via));
        }
        assert_eq!(Via::of(None), Some(Via::Straight), "nothing on it: it came straight");
        assert_eq!(Via::of(Some("the relay")), None, "the words the log uses are not a way");
    }
}
