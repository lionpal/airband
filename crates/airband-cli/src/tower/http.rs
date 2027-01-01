//! The tower's HTTP surface: `airband.agent/1` in, the radio protocol ([`airband_core::radio::SCHEMA`]) both
//! ways, and a status page for the command line. Handlers are thin: they lock, call into the other modules, and
//! answer.
//!
//! Every route is one endpoint of core's [`wire::at`], served by [`serve`]: its query and body are read as the
//! endpoint's types, and it answers with the endpoint's answer (a 200) or a [`Refusal`] (a 4xx). A 200 never
//! carries an error.
use super::*;
use airband_core::radio::{InVersion, SCHEMA_HEADER};
use airband_core::radio::wire::{self, Endpoint, Refusal, at};
use axum::extract::{FromRequest, FromRequestParts};
use axum::handler::Handler;

mod agents;
mod clients;
mod events;
mod feed;
mod peers;
mod engine;
mod settings;
mod talk;
mod teams;
use agents::*;
use clients::*;
pub(crate) use clients::Sealed;
use events::*;
use feed::*;
use peers::*;
pub(super) use peers::McpClaimEntry;
use engine::*;
use settings::*;
use talk::*;
use teams::*;

/// Which radio is asking: its pairing's relay channel (the id its secret gives), never its display name. A
/// request the relay link or the near listener opened carries it from the pairing whose key opened it; one on
/// the plain direct route says it in its header. Every place that keeps something per radio (settled answers, presence, push addresses)
/// goes by this one value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RadioId(pub String);

/// A request the tower will not do, as it is sent: the refusal's own status, and the refusal.
#[derive(Debug)]
pub(super) struct No(pub(super) Refusal);

impl IntoResponse for No {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.0.status()).unwrap_or(StatusCode::BAD_REQUEST);
        (status, Json(self.0)).into_response()
    }
}

/// A refusal, sent as one.
pub(super) fn refused(refusal: Refusal) -> Response {
    No(refusal).into_response()
}

/// Why it could not be done, in words for him.
pub(super) fn no(why: impl std::fmt::Display) -> No {
    No(Refusal::told(why.to_string()))
}

/// What a route of endpoint `E` answers: its answer, or why not.
pub(super) type Answer<E> = Result<Json<<E as Endpoint>::Answer>, No>;

/// Done, for a route that has nothing to say back.
pub(super) fn done() -> Result<Json<wire::Done>, No> {
    Ok(Json(wire::Done {}))
}

/// What was sent the wrong way: a query value that is not a number, a body that is not the endpoint's.
pub(super) fn bad(why: impl std::fmt::Display) -> No {
    No(Refusal::BadAsk { reason: why.to_string() })
}

/// The query of endpoint `E`, read as its type. A value that does not read is refused, never read as its
/// default.
pub(super) struct Ask<E: Endpoint>(pub(super) E::Query);

impl<E: Endpoint, S: Send + Sync> FromRequestParts<S> for Ask<E>
where
    E::Query: Send,
{
    type Rejection = No;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, state: &S) -> Result<Self, No> {
        Query::<E::Query>::from_request_parts(parts, state).await.map(|Query(q)| Ask(q)).map_err(|e| bad(e.body_text()))
    }
}

/// Which radio asked: a route kept per radio is refused, as a refusal, to a caller that names none (the
/// tower's own token without the radio header), never answered with a bare error.
impl<S: Send + Sync> FromRequestParts<S> for RadioId {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, Response> {
        parts.extensions.get::<RadioId>().cloned().ok_or_else(|| No(Shut::NoRadioNamed.refusal()).into_response())
    }
}

/// The version of the radio protocol a radio's request is in, as it said it ([`SCHEMA_HEADER`]): one this tower
/// reads, or the request was refused before any handler saw it. Every answer to it is in that version's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Speaking(pub u32);

impl<S: Send + Sync> FromRequestParts<S> for Speaking {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, Response> {
        parts.extensions.get::<Speaking>().copied().ok_or_else(|| No(Refusal::other_version("")).into_response())
    }
}

/// The body of endpoint `E`, read as its type. One that does not read is refused.
pub(super) struct Sent<E: Endpoint>(pub(super) E::Body);

impl<E: Endpoint, S: Send + Sync> FromRequest<S> for Sent<E>
where
    E::Body: Send,
{
    type Rejection = No;
    async fn from_request(req: Request, state: &S) -> Result<Self, No> {
        Json::<E::Body>::from_request(req, state).await.map(|Json(b)| Sent(b)).map_err(|e| bad(e.body_text()))
    }
}

/// Endpoint `E` served by `handler`, at its path and by its method. Two endpoints on one path (a GET and a
/// POST) share it.
fn serve<E: Endpoint, H: Handler<T, Arc<App>>, T: 'static>(router: Router<Arc<App>>, handler: H) -> Router<Arc<App>> {
    let method = match E::METHOD {
        wire::Method::Get => get(handler),
        wire::Method::Post => post(handler),
        wire::Method::Put => axum::routing::put(handler),
        wire::Method::Delete => axum::routing::delete(handler),
    };
    router.route(E::PATH, method)
}

use airband_core::token::shows;

/// Two tokens. The tower's own opens everything. A radio's opens `/v1/radio/` only: it must not be able to
/// report as an agent, because an agent can name a command for the tower to run.
async fn auth(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let given = req.headers().get("authorization").and_then(|v| v.to_str().ok());
    let own = shows(given, &app.cfg().token);
    let radio = shows(given, &app.cfg().radio_token) && req.uri().path().starts_with(airband_core::radio::PATH);
    if !(own || radio) {
        // a token that opens nothing: 401, so the radio knows its pairing is wrong, not that this one route is shut
        return No(Refusal::NotPaired).into_response();
    }
    // everything a radio's route is asked says which version of the protocol it is in; another, or none, is
    // told so and goes no further
    let mut req = req;
    if req.uri().path().starts_with(airband_core::radio::PATH) {
        let speaks = req.headers().get(SCHEMA_HEADER).and_then(|v| v.to_str().ok()).unwrap_or_default();
        match airband_core::radio::SPEAKS.read(speaks) {
            // the handlers answer in the version it said
            airband_core::schema::Said::Speaks(version) => {
                req.extensions_mut().insert(Speaking(version));
            }
            _ => {
                log(format!("a request said it speaks {}, and this version of airband takes {}", if speaks.is_empty() { "no version" } else { speaks }, airband_core::radio::SPEAKS));
                return No(Refusal::other_version(speaks)).into_response();
            }
        }
    }
    // A radio must say which one it is. A caller with the tower's own token (the hooks, `airband status`) is no
    // radio: it may ask, naming none, what is not kept per radio (accounts); the feed is per radio, and needs one.
    let named = req.headers().get(RADIO_HEADER).is_some();
    if req.uri().path().starts_with(airband_core::radio::PATH) && req.extensions().get::<RadioId>().is_none() && (radio || named) {
        match req.headers().get(RADIO_HEADER).and_then(|v| v.to_str().ok()).filter(|v| !v.is_empty()).map(String::from) {
            Some(name) => {
                req.extensions_mut().insert(RadioId(name));
            }
            None => return bad("the request does not say which radio it is from").into_response(),
        }
    }
    next.run(req).await
}

/// Every request from a radio says where the radio stands: on a call or not, showing the chat or not. It is
/// written down before the request is run, so every rule about whether he is there reads what the radio said.
async fn presence_said(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    // a presence this build cannot read (a radio of another version) leaves what the radio said last; said in the
    // log once, as such a radio says it on every request
    static UNREAD_SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let said = req.headers().get(PRESENCE_HEADER).map(|v| v.to_str().ok().and_then(|v| serde_json::from_str::<airband_core::radio::Presence>(v).ok()));
    if let Some(None) = said
        && !UNREAD_SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
            log("a radio said where it stands in a way this tower cannot read, so what it said before stands");
        }
    if req.uri().path().starts_with(airband_core::radio::PATH)
        && let Some(Some(said)) = said
        && let Some(RadioId(radio)) = req.extensions().get::<RadioId>() {
            app.reached.by(radio);
            // said with every request: the kept tables are not looked through for it, and those waiting on the
            // tower are woken only when it stands differently
            let mut hold = app.change();
            if hold.unkept().radio_says(radio, said) {
                hold.tell();
            }
        }
    // and which version of the radio protocol it spoke, so another copy of airband can tell before it takes this
    // tower's place whether it could still talk to it (`reached::unanswered`)
    if let (Some(RadioId(radio)), Some(Speaking(version))) = (req.extensions().get::<RadioId>(), req.extensions().get::<Speaking>()) {
        app.reached.spoke(radio, *version);
        // when each client was last heard from, for his list of clients
        app.reached.seen(radio);
    }
    next.run(req).await
}

/// Every route the tower serves: each endpoint of [`wire::at`], and the status page for the command line. The
/// relay link hands sealed requests to this same router, so a request is handled identically however it arrived.
pub(super) fn router(app: Arc<App>) -> Router {
    let r = Router::new();
    let r = serve::<agent::at::Events, _, _>(r, events);
    let r = serve::<agent::at::Permission, _, _>(r, permission_ask);
    let r = serve::<agent::at::PermissionAnswer, _, _>(r, permission_state);
    let r = serve::<agent::at::PermissionWithdraw, _, _>(r, permission_withdraw);
    let r = serve::<at::Next, _, _>(r, next);
    let r = serve::<at::Heard, _, _>(r, heard);
    let r = serve::<at::Seen, _, _>(r, seen);
    let r = serve::<at::Presence, _, _>(r, presence);
    let r = serve::<at::Unheard, _, _>(r, unheard);
    let r = serve::<at::Ready, _, _>(r, ready);
    let r = serve::<at::Utterance, _, _>(r, utterance);
    let r = serve::<at::Feed, _, _>(r, feed);
    let r = serve::<at::Picture, _, _>(r, picture_part);
    let r = serve::<at::Video, _, _>(r, video_part);
    let r = serve::<at::File, _, _>(r, file_part);
    let r = serve::<at::ReadsOffered, _, _>(r, reads_offered);
    let r = serve::<at::Reads, _, _>(r, feed::reads);
    let r = serve::<at::Message, _, _>(r, message);
    let r = serve::<at::Attachment, _, _>(r, attachment);
    let r = serve::<at::Accounts, _, _>(r, accounts_list);
    let r = serve::<at::UseAccount, _, _>(r, accounts_use);
    let r = serve::<at::Team, _, _>(r, team);
    let r = serve::<at::RenameTeam, _, _>(r, team_rename);
    let r = serve::<at::RecolourTeam, _, _>(r, team_colour);
    let r = serve::<at::RenameAgent, _, _>(r, agent_rename);
    let r = serve::<at::Teams, _, _>(r, team_choices);
    let r = serve::<at::TeamOrg, _, _>(r, team_org_get);
    let r = serve::<at::SetTeamOrg, _, _>(r, team_org_set);
    let r = serve::<at::Folders, _, _>(r, folders);
    let r = serve::<at::Recent, _, _>(r, recent);
    let r = serve::<at::Search, _, _>(r, search);
    let r = serve::<at::Around, _, _>(r, around);
    let r = serve::<at::Media, _, _>(r, media);
    let r = serve::<at::Project, _, _>(r, project);
    let r = serve::<at::TakeOver, _, _>(r, takeover);
    let r = serve::<at::GiveBack, _, _>(r, giveback);
    let r = serve::<at::Move, _, _>(r, move_here);
    let r = serve::<at::Handoff, _, _>(r, handoff);
    let r = serve::<at::Restart, _, _>(r, restart_agent);
    let r = serve::<at::Stop, _, _>(r, stop_agent);
    let r = serve::<at::Unsend, _, _>(r, unsend);
    let r = serve::<at::Dismiss, _, _>(r, dismiss);
    let r = serve::<at::Taken, _, _>(r, taken);
    let r = serve::<at::End, _, _>(r, end_agent);
    let r = serve::<at::Push, _, _>(r, push_target);
    let r = serve::<at::Tools, _, _>(r, uses_tools);
    let r = serve::<at::Brief, _, _>(r, summary_brief);
    let r = serve::<at::Resume, _, _>(r, resume_chats);
    let r = serve::<at::Defaults, _, _>(r, agent_defaults);
    let r = serve::<at::ForPhone, _, _>(r, for_phone);
    let r = serve::<at::ConversationHistory, _, _>(r, conversation_history);
    let r = serve::<at::ContinueFrom, _, _>(r, continue_from);
    let r = serve::<at::Commands, _, _>(r, agent_commands);
    let r = serve::<at::Settings, _, _>(r, agent_settings);
    let r = serve::<at::SetSetting, _, _>(r, set_setting);
    let r = serve::<at::Archive, _, _>(r, archive);
    let r = serve::<at::Hide, _, _>(r, hide);
    let r = serve::<at::Remove, _, _>(r, remove_agents);
    let r = serve::<at::Agents, _, _>(r, phone_agents);
    let r = serve::<at::AgentFile, _, _>(r, phone_agent_file);
    let r = serve::<at::PauseAgent, _, _>(r, phone_agent_pause);
    let r = serve::<at::NewAgent, _, _>(r, phone_agent_new);
    let r = serve::<at::RunAgent, _, _>(r, phone_agent_run);
    let r = serve::<at::AgentAvatar, _, _>(r, phone_agent_avatar);
    let r = serve::<at::SetAvatar, _, _>(r, phone_agent_set_avatar);
    let r = serve::<at::Peer, _, _>(r, peer_change);
    let r = serve::<at::Thread, _, _>(r, peer_thread);
    let r = serve::<at::AddClient, _, _>(r, client_add);
    let r = serve::<at::Clients, _, _>(r, clients_list);
    let r = serve::<at::ClientMe, _, _>(r, client_me);
    let r = serve::<at::RemoveClient, _, _>(r, client_remove);
    let r = serve::<agent::at::Send, _, _>(r, agent_send);
    let r = serve::<agent::at::Caller, _, _>(r, agent_caller);
    let r = serve::<agent::at::Managed, _, _>(r, agent_managed);
    let r = serve::<agent::at::Peers, _, _>(r, agent_peers);
    let r = serve::<agent::at::Agents, _, _>(r, agent_agents);
    let r = serve::<agent::at::Move, _, _>(r, agent_move);
    let r = serve::<agent::at::Task, _, _>(r, agent_task);
    let r = serve::<agent::at::Cancel, _, _>(r, agent_cancel);
    let r = serve::<agent::at::Manage, _, _>(r, agent_manage);
    let r = serve::<agent::at::McpTools, _, _>(r, agent_mcp_tools);
    let r = serve::<agent::at::McpCall, _, _>(r, agent_mcp_call);
    let r = serve::<agent::at::McpClaim, _, _>(r, agent_mcp_claim);
    let r = serve::<agent::at::Share, _, _>(r, agent_share);
    let r = serve::<agent::at::AnswerFiles, _, _>(r, agent_answer_files);
    let r = serve::<agent::at::PublishEvent, _, _>(r, event_publish);
    let r = serve::<agent::at::Recall, _, _>(r, recall);
    let r = serve::<agent::at::Engine, _, _>(r, engine_list);
    let r = serve::<agent::at::RunAgent, _, _>(r, agent_run);
    let r = serve::<agent::at::SetWorker, _, _>(r, worker_set);
    let r = serve::<agent::at::Finish, _, _>(r, agent_finish);
    let r = serve::<agent::at::Ask, _, _>(r, question_ask);
    let r = serve::<agent::at::Asked, _, _>(r, question_asked);
    let r = serve::<agent::at::TeamOrg, _, _>(r, agent_org);
    let r = serve::<agent::at::Decide, _, _>(r, agent_decide);
    // the command line's page about the tower: its type is the command line's own, not part of the wire
    r.route(super::STATUS_PATH, get(status))
        .route(super::ALIVE_PATH, get(alive))
        .layer(middleware::from_fn_with_state(app.clone(), presence_said))
        .layer(middleware::from_fn_with_state(app.clone(), auth))
        .with_state(app)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use tower::ServiceExt;

    /// A tower with nothing in it, its state in a folder of its own.
    pub(in crate::tower) fn app(name: &str) -> Arc<App> {
        app_with(name, serde_json::json!({}))
    }

    /// A tower with nothing in it, with these settings beside its tokens.
    pub(in crate::tower) fn app_with(name: &str, settings: serde_json::Value) -> Arc<App> {
        app_on(name, settings, Arc::new(edges::procs::SystemProcs), None)
    }

    /// A tower with nothing in it whose processes and ways to agents are these stand-ins.
    pub(in crate::tower) fn app_on(name: &str, mut settings: serde_json::Value, procs: Arc<dyn edges::procs::Procs + Send>, deliverer: Option<Arc<dyn edges::deliver::Deliverer + Send>>) -> Arc<App> {
        for (token, is) in [("token", "own"), ("radio_token", "radio")] {
            if settings.get(token).is_none() {
                settings[token] = is.into();
            }
        }
        // a file of its own every time: a test that makes more than one under one name never has one take the
        // file from under another whose saver is still writing it
        let path = std::env::temp_dir().join(format!("airband-http-{name}-{}.db", crate::config::random_hex(6)));
        let _ = std::fs::remove_file(&path);
        let store = Arc::new(Store::open(&path).unwrap());
        let cfg: Config = serde_json::from_value(settings).unwrap();
        let saver = saver::Saver::start(store.clone());
        let push = push::Wake::load(&store, saver.keeper()).unwrap();
        let reached = reached::Reached::load(&store, saver.keeper()).unwrap();
        Arc::new(App { push, reached, settings: Settings::held(cfg), store, saver, inner: Mutex::new(Inner::default()), worked: Default::default(), events_taken: Default::default(), readers: Default::default(), kick: Notify::new(), changed: tokio::sync::watch::channel(0).0, said: Mutex::new(HashMap::new()), accounts: accounts::Kept::default(), commands: Default::default(), served: Default::default(), trail: Default::default(), reviving: Default::default(), tasks: Default::default(), watching: Default::default(), attachments: attachments::Attachments::new(procs.clone()), procs, deliverer, listening: Default::default(), replies: Default::default(), peers: Default::default(), schedules: Default::default(), engine: Default::default(), mcp_claims: Default::default() })
    }

    #[tokio::test]
    async fn the_caller_check_distinguishes_a_terminal_agents_descendant_from_the_users_shell() {
        let app = app("command-caller");
        let agent: airband_core::agent::Agent = serde_json::from_value(serde_json::json!({
            "id": "fixture-worker", "harness": "fixture", "cwd": "/work/example", "pid": 43121
        })).unwrap();
        app.change().check_in(&agent);
        for (ancestors, known) in [(vec![22, 43121, 1], true), (vec![33, 1], false)] {
            let request = axum::http::Request::builder().method("POST").uri("/v1/agent/caller")
                .header("authorization", "Bearer own").header("content-type", "application/json")
                .body(axum::body::Body::from(serde_json::json!({ "ancestors": ancestors }).to_string())).unwrap();
            let response = router(app.clone()).oneshot(request).await.unwrap();
            assert_eq!(response.status(), 200);
            let body = axum::body::to_bytes(response.into_body(), 64).await.unwrap();
            assert_eq!(serde_json::from_slice::<bool>(&body).unwrap(), known);
        }
    }

    /// The tower answers the radio contract as the demo's computer does (the phone runs the same script against
    /// it in `airband-radio`): the world of the contract is set up in it, and each step goes through its routes.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_tower_answers_the_radio_contract_as_the_demo_does() {
        use airband_core::radio::contract::{Answers, WORLD};
        let held = serde_json::json!({ "harness": "test", "argv": ["true"], "held": { "by": "lines", "fresh": [], "resume": [], "line": "{text}", "stop": "{id}" } });
        let app = app_with("contract", serde_json::json!({ "launchers": { "held": held } }));
        {
            let mut inner = app.change();
            let cwd = format!("/w/{}", WORLD.project);
            for a in WORLD.agents {
                inner.check_in(&airband_core::agent::Agent { cwd: Some(cwd.clone()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(a.id, "test") }).unwrap();
                inner.held.push(held::Kept { id: a.id.into(), cwd: cwd.clone(), launcher: "held".into(), ..held::Kept::default() });
                inner.session(a.id).unwrap().waiting = !a.working;
            }
            for l in WORLD.lines {
                let s = inner.sessions.iter().find(|s| s.agent.id == l.agent).unwrap().clone();
                let kind = if l.asks.is_some() { Kind::NeedsYou } else { Kind::Report };
                let options = l.asks.map(|o| o.iter().map(|o| o.to_string()).collect()).unwrap_or_default();
                inner.record(Entry { short: Some("words".into()), options, ..Entry::said(l.id.into(), &s, Some(kind), "words".into()) });
            }
        }
        struct Tower(Arc<App>);
        impl Answers for Tower {
            fn answer(&mut self, method: wire::Method, path: &'static str, id: Option<&str>, query: serde_json::Value, body: serde_json::Value) -> (u16, serde_json::Value) {
                let path = id.map_or_else(|| path.to_string(), |id| path.replace("{id}", &airband_core::encode::address_part(id)));
                let query = wire::query_of(&query);
                let uri = if query.is_empty() { path } else { format!("{path}?{query}") };
                let req = Request::builder().method(method.as_str()).uri(uri).header("authorization", "Bearer radio").header(SCHEMA_HEADER, airband_core::radio::SCHEMA).header("content-type", "application/json").extension(RadioId("phone".into()));
                let req = if method == wire::Method::Get { req.body(axum::body::Body::empty()) } else { req.body(axum::body::Body::from(body.to_string())) }.unwrap();
                let app = self.0.clone();
                tokio::task::block_in_place(|| {
                    tokio::runtime::Handle::current().block_on(async move {
                        let res = router(app).oneshot(req).await.unwrap();
                        let status = res.status().as_u16();
                        let body = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
                        (status, serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null))
                    })
                })
            }
        }
        airband_core::radio::contract::run(&mut Tower(app));
    }

    fn presence(radio: Option<RadioId>, header: Option<&str>) -> Request {
        let mut req = Request::builder().method("POST").uri("/v1/radio/presence").header("authorization", "Bearer radio").header(SCHEMA_HEADER, airband_core::radio::SCHEMA).header("content-type", "application/json");
        if let Some(h) = header {
            req = req.header(RADIO_HEADER, h);
        }
        if let Some(r) = radio {
            req = req.extension(r);
        }
        req.body(axum::body::Body::from(r#"{"on_call":true,"showing_chat":false}"#)).unwrap()
    }

    /// `airband status` reads the page as the type the tower writes it from, at the one path both use.
    #[tokio::test(flavor = "multi_thread")]
    async fn airband_status_reads_the_towers_page_as_its_type() {
        let app = app("status-page");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(axum::serve(listener, router(app.clone())).into_future());
        let cfg: Config = serde_json::from_value(serde_json::json!({ "token": "own", "radio_token": "radio", "port": port })).unwrap();
        let status = tokio::task::spawn_blocking(move || crate::adapters::TowerHere::here(&cfg, Duration::from_secs(5)).status()).await.unwrap();
        let status = status.expect("the page reads as a Status");
        assert!(!status.phone && status.sessions.is_empty());
        // with the wrong token the tower does not take it, and nothing is read
        let wrong: Config = serde_json::from_value(serde_json::json!({ "token": "not-it", "radio_token": "radio", "port": port })).unwrap();
        assert!(tokio::task::spawn_blocking(move || crate::adapters::TowerHere::here(&wrong, Duration::from_secs(5)).status()).await.unwrap().is_none());
    }

    /// The database held up (a slow disk, or the writer in the middle of a write) holds up only what needs its
    /// answer: an agent's event and something he said wait for it, off the threads that answer, and meanwhile the
    /// feed and the status page answer. One thread answers here, so anything that waited for the database on it
    /// would hold up everything after it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn a_database_held_up_holds_up_only_what_needs_its_answer() {
        let app = app("held-database");
        drop(app.change());
        app.flush();
        let (holding, holds) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        // let go however the test ends, so one that fails ends too
        struct LetGo(std::sync::mpsc::Sender<()>);
        impl Drop for LetGo {
            fn drop(&mut self) {
                self.0.send(()).ok();
            }
        }
        let release = LetGo(release);
        let holder = {
            let app = app.clone();
            std::thread::spawn(move || {
                let _db = app.store.hold();
                holding.send(()).unwrap();
                released.recv().ok();
            })
        };
        holds.recv().unwrap();
        let ask = |req: Request| {
            let (app, (done, answer)) = (app.clone(), std::sync::mpsc::channel());
            tokio::spawn(async move {
                let res = router(app).oneshot(req).await.unwrap();
                let status = res.status();
                let body = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
                done.send((status, body)).ok();
            });
            answer
        };
        let event = AgentEvent::new(airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") }, Event::Checkin);
        let event = Request::builder().method("POST").uri(<agent::at::Events as Endpoint>::PATH).header("authorization", "Bearer own").header("content-type", "application/json").body(axum::body::Body::from(serde_json::to_string(&event).unwrap())).unwrap();
        let said = Request::builder().method("POST").uri(<at::Utterance as Endpoint>::PATH).header("authorization", "Bearer radio").header(SCHEMA_HEADER, airband_core::radio::SCHEMA).header("content-type", "application/json").extension(RadioId("kitchen".into())).body(axum::body::Body::from(r#"{"text":"","id":"u1"}"#)).unwrap();
        let feed = Request::builder().method("GET").uri(format!("{}?since=0&wait=0", <at::Feed as Endpoint>::PATH)).header("authorization", "Bearer radio").header(SCHEMA_HEADER, airband_core::radio::SCHEMA).extension(RadioId("kitchen".into())).body(axum::body::Body::empty()).unwrap();
        let status = Request::builder().method("GET").uri(super::super::STATUS_PATH).header("authorization", "Bearer own").body(axum::body::Body::empty()).unwrap();
        // the two that need the database go first, so on one thread they would be in front of the rest
        let (event, said) = (ask(event), ask(said));
        let (feed, status) = (ask(feed), ask(status));
        let within = Duration::from_secs(10);
        assert_eq!(feed.recv_timeout(within).expect("the feed answered while the database was held").0, StatusCode::OK);
        let (code, page) = status.recv_timeout(within).expect("the status page answered while the database was held");
        assert_eq!(code, StatusCode::OK);
        assert!(serde_json::from_slice::<Status>(&page).unwrap().kept.is_none(), "what the database holds is not given while it cannot say");
        assert!(event.try_recv().is_err() && said.try_recv().is_err(), "what needs the database waits for it");
        drop(release);
        holder.join().unwrap();
        assert_eq!(event.recv_timeout(within).expect("the event was taken once the database was free").0, StatusCode::OK);
        assert_eq!(said.recv_timeout(within).expect("what he said was taken once the database was free").0, StatusCode::OK);
        assert!(app.read().find("a").is_some());
    }

    #[tokio::test]
    async fn a_radio_turns_bringing_back_terminal_chats_on_and_off_and_can_only_ask() {
        let app = app("resume-radio");
        let ask = |on: Option<bool>| {
            let app = app.clone();
            async move { resume_chats(State(app), Sent(airband_core::radio::ResumeChats { on })).await.map(|j| j.0.on).ok() }
        };
        assert_eq!(ask(None).await, Some(false), "off unless he turns it on");
        assert_eq!(ask(Some(true)).await, Some(true));
        assert!(app.cfg().resume_terminal_chats, "kept in this computer's settings");
        assert_eq!(ask(None).await, Some(true), "asking changes nothing");
        assert_eq!(ask(Some(false)).await, Some(false));
    }

    #[tokio::test]
    async fn his_summary_brief_is_kept_reset_and_one_too_long_is_refused() {
        let app = app("brief");
        let post = |body: String| Request::builder().method("POST").uri("/v1/radio/brief").header("authorization", "Bearer radio").header(SCHEMA_HEADER, airband_core::radio::SCHEMA).header("content-type", "application/json").extension(RadioId("kitchen".into())).body(axum::body::Body::from(body)).unwrap();
        let res = router(app.clone()).oneshot(post(r#"{"text":"  Call me sir.  "}"#.into())).await.unwrap();
        assert_eq!(res.status(), 200);
        assert_eq!(app.cfg().summary_brief.as_deref(), Some("Call me sir."));
        // too long: refused, and what he had stands
        let long = serde_json::json!({ "text": "a".repeat(airband_core::summary::MOST + 1) }).to_string();
        assert!(router(app.clone()).oneshot(post(long)).await.unwrap().status().is_client_error());
        assert_eq!(app.cfg().summary_brief.as_deref(), Some("Call me sir."));
        // the usual text, sent back as his, is kept as his; only nothing is the usual text
        let usual = serde_json::json!({ "text": airband_core::summary::USUAL }).to_string();
        assert_eq!(router(app.clone()).oneshot(post(usual)).await.unwrap().status(), 200);
        assert_eq!(app.cfg().summary_brief.as_deref(), Some(airband_core::summary::USUAL));
        assert_eq!(router(app.clone()).oneshot(post(r#"{"text":null}"#.into())).await.unwrap().status(), 200);
        assert_eq!(app.cfg().summary_brief, None);
    }

    #[tokio::test]
    async fn an_older_phone_saying_agents_write_for_it_is_answered_so_it_stops_sending_it() {
        let app = app("for-phone");
        let post = |body: &str| Request::builder().method("POST").uri("/v1/radio/for-phone").header("authorization", "Bearer radio").header(SCHEMA_HEADER, airband_core::radio::SCHEMA).header("content-type", "application/json").extension(RadioId("kitchen".into())).body(axum::body::Body::from(body.to_string())).unwrap();
        assert_eq!(router(app.clone()).oneshot(post(r#"{"on":true}"#)).await.unwrap().status(), 200);
    }

    #[tokio::test]
    async fn the_tools_he_says_he_uses_never_make_the_first_of_them_start_a_new_agent() {
        let app = app_with("uses-tools", serde_json::json!({ "launchers": {
            "x": { "harness": "tool-one", "argv": ["true"] },
            "y": { "harness": "tool-two", "argv": ["true"] },
        } }));
        let post = |tools: &[&str]| Request::builder().method("POST").uri("/v1/radio/tools").header("authorization", "Bearer radio").header(SCHEMA_HEADER, airband_core::radio::SCHEMA).header("content-type", "application/json").extension(RadioId("kitchen".into())).body(axum::body::Body::from(serde_json::to_string(&airband_core::radio::UsesTools { tools: tools.iter().map(|t| t.to_string()).collect() }).unwrap())).unwrap();
        let started = || launch::starter(&app, &Idea::default(), None).map(|(name, _)| name);
        // two of his tools, in either order: he is asked which, by name, and neither is taken for being first
        for tools in [["tool-one", "tool-two"], ["tool-two", "tool-one"]] {
            assert_eq!(router(app.clone()).oneshot(post(&tools)).await.unwrap().status(), 200);
            let asked = started().unwrap_err();
            assert!(matches!(&asked, launch::Unsettled::Which { what: None, among } if among.len() == 2), "{asked:?}");
            assert!(asked.words().starts_with("Which should start it: "), "{}", asked.words());
        }
        // the tool he names: that tool's launcher, wherever it stands in his list
        assert_eq!(launch::starter(&app, &Idea { tool: Some("tool-two".into()), ..Idea::default() }, None).map(|(n, _)| n), Ok("y".into()));
        // his usual launcher, whichever of his tools is listed first
        app.settings.change(|cfg| cfg.launcher = Some(airband_core::ids::LauncherId::new("y"))).unwrap();
        assert_eq!(started(), Ok("y".into()));
        app.settings.change(|cfg| cfg.launcher = None).unwrap();
        // one tool of his: its only launcher
        assert_eq!(router(app.clone()).oneshot(post(&["tool-two"])).await.unwrap().status(), 200);
        assert_eq!(started(), Ok("y".into()));
    }

    #[tokio::test]
    async fn a_query_value_that_is_not_a_number_is_refused_not_read_as_none() {
        let app = app("query-numbers");
        let get = |uri: &str, token: &str| Request::builder().method("GET").uri(uri).header("authorization", format!("Bearer {token}")).header(SCHEMA_HEADER, airband_core::radio::SCHEMA).extension(RadioId("kitchen".into())).body(axum::body::Body::empty()).unwrap();
        let res = router(app.clone()).oneshot(get("/v1/radio/picture/abcd?from=middle", "radio")).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        let res = router(app.clone()).oneshot(get("/v1/agent/permission/p1?wait=soon", "own")).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_radio_is_known_by_its_pairing_name_exactly_and_never_by_a_made_up_one() {
        let app = app("radio-id");
        // from a pairing whose name is not plain letters: kept under that name, as push and settled answers find it
        let res = router(app.clone()).oneshot(presence(Some(RadioId("Sam's phone ☎".into())), None)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert!(app.read().calls.contains_key("Sam's phone ☎"));
        // a header cannot stand in for a pairing the link already named
        let res = router(app.clone()).oneshot(presence(Some(RadioId("kitchen".into())), Some("someone else"))).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert!(app.read().calls.contains_key("kitchen") && !app.read().calls.contains_key("someone else"));
        // the plain direct route says its name; saying none is refused, never called "radio"
        let res = router(app.clone()).oneshot(presence(None, Some("desk phone"))).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert!(app.read().calls.contains_key("desk phone"));
        let res = router(app.clone()).oneshot(presence(None, None)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        assert!(!app.read().calls.contains_key("radio"));
    }

    /// A request as a radio of this version makes it, with an empty object for a body.
    fn as_radio(method: wire::Method, path: &str) -> Request {
        let path = path.replace("{id}", "x");
        let req = Request::builder().method(method.as_str()).uri(path).header("authorization", "Bearer own").header(SCHEMA_HEADER, airband_core::radio::SCHEMA).header("content-type", "application/json").extension(RadioId("phone".into()));
        req.body(axum::body::Body::from(if method == wire::Method::Get { "" } else { "{}" })).unwrap()
    }

    /// A radio's token opens the radio's routes and nothing else: every route an agent or the tower's own tools
    /// call is refused to it, whatever it asks. An agent's route can name a command for the tower to run.
    #[tokio::test]
    async fn a_radios_token_opens_no_route_but_the_radios() {
        let app = app("radio-token-bounds");
        for (name, method, path) in agent::at::ALL {
            let mut req = as_radio(*method, path);
            req.headers_mut().insert("authorization", "Bearer radio".parse().unwrap());
            let res = router(app.clone()).oneshot(req).await.unwrap();
            assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{name} ({method:?} {path}) let a radio's token in");
        }
    }

    #[tokio::test]
    async fn every_route_of_the_wire_is_served_by_its_method() {
        let app = app("every-route");
        // the routes that wait for something new wait with time paused
        tokio::time::pause();
        for (name, method, path) in at::ALL.iter().chain(agent::at::ALL) {
            // a route that is served answers: anything but "no such route" (404 with no body) or "not that method"
            let res = router(app.clone()).oneshot(as_radio(*method, path)).await.unwrap();
            let status = res.status();
            let body = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
            assert!(status != StatusCode::METHOD_NOT_ALLOWED && !(status == StatusCode::NOT_FOUND && body.is_empty()), "{name} ({method} {path}) is not served: {status}");
        }
    }

    /// A button with no words is something he said: the route hands it on, and the router acts on it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_button_sent_with_no_words_is_acted_on() {
        let app = app("act-wordless");
        let mut req = as_radio(wire::Method::Post, "/v1/radio/utterance");
        let act = airband_core::radio::Act::Control { control: airband_core::routing::Control::Hold };
        *req.body_mut() = axum::body::Body::from(serde_json::to_string(&airband_core::radio::Utterance { id: "u1".into(), act: Some(act), ..Default::default() }).unwrap());
        assert_eq!(router(app.clone()).oneshot(req).await.unwrap().status(), StatusCode::OK);
        let held = || app.change().call("phone").held;
        for _ in 0..100 {
            if held() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the hold was not acted on");
    }

    /// The phone sends something he said straight and through the relay at once when it does not know which way
    /// reaches (`airband-radio`'s `Link::race`): both copies arrive, under the utterance's one id, and the agent
    /// is handed his words once.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_same_words_arriving_two_ways_at_once_reach_the_agent_once() {
        let ways = Arc::new(edges::deliver::FakeWays::default());
        let app = app_on("two-ways", serde_json::json!({}), Arc::new(edges::procs::FakeProcs::ending_after(Some(0))), Some(ways.clone()));
        let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), pid: Some(std::process::id()), deliver: Some(Deliver::Socket { path: "/tmp/two-ways.sock".into(), token: None, replies: None }), ..crate::adapters::agent_with("a", "test") };
        app.change().check_in(&agent).unwrap();
        let said = airband_core::radio::Utterance { id: "u-two-ways".into(), text: "ship it".into(), to: vec!["a".into()], ..Default::default() };
        let send = |via: &'static str| {
            let mut req = as_radio(wire::Method::Post, "/v1/radio/utterance");
            req.headers_mut().insert(VIA_HEADER, via.parse().unwrap());
            *req.body_mut() = axum::body::Body::from(serde_json::to_string(&said).unwrap());
            router(app.clone()).oneshot(req)
        };
        let (straight, relayed) = tokio::join!(send("own network"), send("relay"));
        assert_eq!((straight.unwrap().status(), relayed.unwrap().status()), (StatusCode::OK, StatusCode::OK));
        // handed over once it is worked out, and never a second time
        for _ in 0..100 {
            if !ways.0.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        // asked again after (the way that lost, arriving late): the answer on record, nothing handed over again
        assert_eq!(send("relay").await.unwrap().status(), StatusCode::OK);
        tokio::time::sleep(Duration::from_millis(300)).await;
        let handed = ways.0.lock().unwrap().clone();
        assert_eq!(handed.iter().map(|(agent, _)| agent.as_str()).collect::<Vec<_>>(), ["a"], "{} times", handed.len());
        assert!(handed[0].1.ends_with("ship it"));
    }

    #[tokio::test]
    async fn a_refusal_is_a_4xx_carrying_the_refusal_and_never_an_error_in_a_200() {
        let app = app("refusals");
        let mut req = as_radio(wire::Method::Post, "/v1/radio/dismiss");
        *req.body_mut() = axum::body::Body::from(r#"{"message":"no such line"}"#);
        let res = router(app.clone()).oneshot(req).await.unwrap();
        assert_eq!(res.status().as_u16(), 409);
        let body: Refusal = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(body, Refusal::told("That message is gone."));
        // a body that is not the endpoint's is the request's fault, said as such
        let mut req = as_radio(wire::Method::Post, "/v1/radio/dismiss");
        *req.body_mut() = axum::body::Body::from(r#"{"messag":1}"#);
        let res = router(app.clone()).oneshot(req).await.unwrap();
        assert_eq!(res.status().as_u16(), 400);
        let body: Refusal = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert!(matches!(body, Refusal::BadAsk { .. }), "{body:?}");
        // what has nothing to say back says only that it was done
        let res = router(app.clone()).oneshot(as_radio(wire::Method::Post, "/v1/radio/ready")).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let ready: wire::ReadyAnswer = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(ready.waiting, 0);
    }

    #[tokio::test]
    async fn a_token_that_opens_nothing_is_told_as_not_paired_and_a_route_kept_per_radio_needs_one_named() {
        let app = app("not-paired");
        let req = Request::builder().method("POST").uri("/v1/radio/ready").header("authorization", "Bearer wrong").header(RADIO_HEADER, "phone").header(SCHEMA_HEADER, airband_core::radio::SCHEMA);
        let res = router(app.clone()).oneshot(req.body(axum::body::Body::empty()).unwrap()).await.unwrap();
        let body: Refusal = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(body, Refusal::NotPaired);
        // the tower's own token naming no radio, on a route kept per radio: a refusal, not a bare error
        let req = Request::builder().method("POST").uri("/v1/radio/ready").header("authorization", "Bearer own").header(SCHEMA_HEADER, airband_core::radio::SCHEMA);
        let res = router(app.clone()).oneshot(req.body(axum::body::Body::empty()).unwrap()).await.unwrap();
        assert_eq!(res.status().as_u16(), 403);
        let body: Refusal = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(body, Shut::NoRadioNamed.refusal(), "it says why");
    }

    /// What the guard asks is answered while the state can be held, and not while it cannot: a tower that hangs
    /// never says it is there.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_tower_whose_state_is_held_does_not_say_it_is_there() {
        let app = app("alive");
        let ask = || {
            let (app, (done, answer)) = (app.clone(), std::sync::mpsc::channel());
            tokio::spawn(async move {
                let req = Request::builder().method("GET").uri(super::super::ALIVE_PATH).header("authorization", "Bearer own").body(axum::body::Body::empty()).unwrap();
                let res = router(app).oneshot(req).await.unwrap();
                done.send(axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).ok();
            });
            answer
        };
        let said = ask().recv_timeout(Duration::from_secs(10)).expect("it is there");
        assert_eq!(serde_json::from_slice::<Alive>(&said).unwrap(), Alive { version: env!("CARGO_PKG_VERSION").into(), pid: std::process::id() });
        let held = app.read();
        let answer = ask();
        assert!(answer.recv_timeout(Duration::from_millis(500)).is_err(), "it cannot say so");
        drop(held);
        answer.recv_timeout(Duration::from_secs(10)).expect("and can again");
    }

    /// A token left empty in the settings opens nothing: no header, and an empty one, are no token.
    #[tokio::test]
    async fn an_empty_token_opens_nothing_even_where_the_settings_left_one_empty() {
        let app = app_with("empty-token", serde_json::json!({ "token": "", "radio_token": "" }));
        for auth in [None, Some("Bearer ")] {
            let mut req = Request::builder().method("GET").uri(super::super::STATUS_PATH);
            if let Some(a) = auth {
                req = req.header("authorization", a);
            }
            let res = router(app.clone()).oneshot(req.body(axum::body::Body::empty()).unwrap()).await.unwrap();
            assert_eq!(res.status().as_u16(), 401, "{auth:?}");
        }
    }

    #[tokio::test]
    async fn a_radio_that_speaks_another_version_or_none_is_told_which_this_one_is() {
        let app = app("versions");
        for speaks in [Some("airband.radio/3"), None] {
            let mut req = Request::builder().method("POST").uri("/v1/radio/ready").header("authorization", "Bearer radio").header(RADIO_HEADER, "phone");
            if let Some(v) = speaks {
                req = req.header(SCHEMA_HEADER, v);
            }
            let res = router(app.clone()).oneshot(req.body(axum::body::Body::empty()).unwrap()).await.unwrap();
            assert_eq!(res.status().as_u16(), 426);
            let body: Refusal = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
            assert_eq!(body, Refusal::other_version(speaks.unwrap_or_default()));
            // which side is older, and what this tower reads, as data a phone acts on
            let Refusal::OtherVersion { reads: range, older, .. } = body else { unreachable!() };
            assert_eq!((range, older), (Some(airband_core::radio::SPEAKS.range()), Some(airband_core::schema::Older::Asker)));
        }
        // a phone a version behind is answered: an old app keeps working with a new tower
        let older = airband_core::radio::SPEAKS.at(airband_core::radio::SPEAKS.oldest);
        let req = Request::builder().method("POST").uri("/v1/radio/ready").header("authorization", "Bearer radio").header(RADIO_HEADER, "phone").header(SCHEMA_HEADER, &older);
        assert_eq!(router(app.clone()).oneshot(req.body(axum::body::Body::empty()).unwrap()).await.unwrap().status(), StatusCode::OK);
        // and what it spoke is kept, for a later build to check before it takes this tower's place
        assert_eq!(app.reached.spoken_by("phone"), Some(airband_core::radio::SPEAKS.oldest));
        // and answered in its own version: the feed it reads says so, and is in that version's shape
        for speaks in [older, airband_core::radio::SCHEMA.to_string()] {
            let req = Request::builder().method("GET").uri("/v1/radio/feed?after=0&wait=0").header("authorization", "Bearer radio").header(RADIO_HEADER, "phone").header(SCHEMA_HEADER, &speaks);
            let res = router(app.clone()).oneshot(req.body(axum::body::Body::empty()).unwrap()).await.unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            let feed: Value = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
            assert_eq!(feed["schema"], speaks.as_str());
        }
        // an agent's tool in a version of the agent protocol this tower does not read is told which side is older
        let event = serde_json::json!({ "schema": "airband.agent/2", "agent": { "id": "a1", "harness": "h" }, "event": { "type": "checkin" } });
        let req = Request::builder().method("POST").uri(<agent::at::Events as Endpoint>::PATH).header("authorization", "Bearer own").header("content-type", "application/json").body(axum::body::Body::from(event.to_string())).unwrap();
        let res = router(app.clone()).oneshot(req).await.unwrap();
        assert_eq!(res.status().as_u16(), 426);
        let body: Refusal = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(body, Refusal::OtherVersion { speaks: agent::SCHEMA.into(), reads: Some(agent::SPEAKS.range()), older: Some(airband_core::schema::Older::Answerer) });
        // the tower's own reporters are not radios: they speak the agent protocol, and are not asked this
        let req = Request::builder().method("DELETE").uri("/v1/agent/permission/p1").header("authorization", "Bearer own").body(axum::body::Body::empty()).unwrap();
        assert_eq!(router(app.clone()).oneshot(req).await.unwrap().status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn nothing_to_hand_over_is_null_in_a_200_not_an_empty_answer() {
        let app = app("next-null");
        // held open for nothing the whole time, with time paused
        tokio::time::pause();
        let res = router(app.clone()).oneshot(as_radio(wire::Method::Get, "/v1/radio/next")).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let next: Option<Transmission> = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert!(next.is_none());
    }

    #[tokio::test]
    async fn a_feed_asked_with_a_number_that_is_not_one_is_refused_and_not_read_as_none() {
        let app = app("feed-query");
        let ask = |query: &str| Request::builder().method("GET").uri(format!("/v1/radio/feed?{query}")).header("authorization", "Bearer radio").header(SCHEMA_HEADER, airband_core::radio::SCHEMA).extension(RadioId("phone".into())).body(axum::body::Body::empty()).unwrap();
        assert_eq!(router(app.clone()).oneshot(ask("after=0&wait=0")).await.unwrap().status(), 200);
        assert_eq!(router(app.clone()).oneshot(ask("after=seven&wait=0")).await.unwrap().status(), 400);
    }

    #[tokio::test]
    async fn a_radio_is_told_only_the_addresses_the_tower_is_listening_on() {
        let app = app("feed-direct");
        crate::lock::held(&app.listening).push(std::net::Ipv4Addr::new(10, 0, 0, 5));
        let req = Request::builder().method("GET").uri("/v1/radio/feed?after=0&wait=0").header("authorization", "Bearer radio").header(SCHEMA_HEADER, airband_core::radio::SCHEMA).extension(RadioId("phone".into())).body(axum::body::Body::empty()).unwrap();
        let res = router(app.clone()).oneshot(req).await.unwrap();
        let feed: Feed = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(feed.direct, [format!("http://10.0.0.5:{}", app.cfg().port)]);
    }
}
