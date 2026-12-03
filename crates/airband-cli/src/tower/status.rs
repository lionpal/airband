//! The tower's own page about itself, `/v1/status`, for `airband status` and the test suites: one shape, read
//! and written as the same types on both ends.
use super::*;

/// Where the tower serves this page: the one place the path is written, for the route and for `airband status`.
pub(crate) const STATUS_PATH: &str = "/v1/status";

/// How the tower stands.
#[derive(Serialize, Deserialize)]
pub(crate) struct Status {
    /// A radio is on a call.
    pub(crate) phone: bool,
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
    pub(crate) aloud: VecDeque<String>,
    /// The programs it is set up to run that its PATH does not lead to (`programs::needed`): each fails
    /// whenever it is needed until it is found.
    #[serde(default)]
    pub(crate) unfound: Vec<crate::programs::Program>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Paired {
    pub(crate) name: String,
    pub(crate) reached: bool,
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
        // its PATH is looked through on the disk
        let unfound = {
            let cfg = cfg.clone();
            tokio::task::spawn_blocking(move || crate::programs::unfound(&cfg, &crate::programs::own_path())).await.unwrap_or_default()
        };
        let worked = app.worked();
        let inner = app.read();
        let open = inner.open_ids();
        Status {
            phone: inner.connected(),
            held: inner.calls.values().any(|c| c.held),
            radios: inner.calls.iter().filter(|(_, c)| c.connected()).map(|(id, _)| super::push::radio_name(&cfg, id)).collect(),
            paired: cfg.pairings.iter().map(|p| Paired { name: p.name.clone(), reached: app.reached.has(p) }).collect(),
            answering: inner.answering.len(),
            projects: inner.launchable(&worked).into_iter().map(|p| (p.name, p.folder)).collect(),
            kept,
            sessions: inner.sessions.iter().map(|s| StatusAgent { callsign: s.callsign.text(), harness: s.agent.harness.clone(), cwd: s.agent.cwd.clone(), state: inner.state_of(s, &open), reachable: s.agent.deliver.is_some(), meta: s.agent.meta.clone() }).collect(),
            pending: inner.unheard().map(|e| Pending { callsign: inner.sender_name(e), kind: e.kind, say: e.short.clone(), aloud: e.aloud.clone() }).collect(),
            aloud: inner.aloud_trail.clone(),
            unfound,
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
}
