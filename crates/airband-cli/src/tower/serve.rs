//! Running the tower: its keys settled, its state opened, everything it watches started, and its addresses served.
use super::*;

pub(crate) fn run(cfg: Config) -> Result<(), String> {
    // nobody may be at the computer: the keychain never asks him anything for the tower
    crate::adapters::logins::QUIET.store(true, std::sync::atomic::Ordering::SeqCst);
    let cfg = match cfg.keyless.clone() {
        None => cfg,
        // sealed with a key in his login keyring, which is locked until he logs in at the computer, or with one
        // systemd keeps, whose service may not be up yet: waited for, rather than stopping and being started
        // again until the system gives up on it
        Some(why) if crate::vault::opens_later() => keys_awaited(&why)?,
        Some(why) => return Err(format!("airband's keys could not be read: {why}")),
    };
    // the tower runs from one sign-in to the next: a tool he installs meanwhile is found on the PATH the system has
    // when it is started, never only on the one the tower was started with
    // Isolated test towers use the stand-ins on the PATH their suite provided.
    #[cfg(all(windows, not(feature = "stand-ins")))]
    airband_io::child::fresh_path();
    // what a tower stopped outright left vouching for a pipe of its own, which it could not take away
    #[cfg(windows)]
    crate::adapters::socket::clear_old_vouches();
    settle_keys();
    stop_whole_on_failure();
    // a program it is set up to run that it cannot find fails each time it is needed: said once now, and in
    // `airband status` for as long as it lasts
    for p in crate::programs::unfound(&cfg, &crate::programs::own_path()) {
        log(format!("cannot find {} on this PATH; run `airband install` again once it is installed", p.words()));
    }
    let port = cfg.port;
    let local_model = judge::local_model(&cfg.summarizer);
    // the database is read before anything is served, and on no thread that serves
    let app = open(cfg)?;
    app.settings.local.listen_after(port);
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let router = http::router(app.clone());
        let local = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| format!("cannot listen on 127.0.0.1:{port}: {e} (is airband already running?)"))?;
        jobs(&app, &router, local_model, local).await;
        let writer = app.clone();
        tokio::select! {
            served = serve(app, port) => served,
            code = stop_asked() => {
                // what changed in the last moment is written before the tower goes
                peers::kept::write(&writer);
                writer.flush();
                writer.tasks.stop();
                writer.replies.close().await;
                log(if code == 0 { "stopping" } else { "stopping, to start again as the version put in place" });
                // as the signal would have: nothing else waits to be finished
                std::process::exit(code)
            }
        }
    })
}

/// What the tower exits with when it is told to stop (0), or asked to start again from an update put in place
/// ([`crate::update::RESTART`], which every service manager it runs under starts it again after).
async fn stop_asked() -> i32 {
    tokio::select! {
        _ = told_to_stop() => 0,
        _ = crate::update::restart_asked() => crate::update::RESTART,
    }
}

/// When the system asks the tower to stop (launchd and systemd send SIGTERM; a terminal, an interrupt).
async fn told_to_stop() {
    #[cfg(unix)]
    {
        let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) else { return std::future::pending().await };
        tokio::select! {
            _ = term.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    // one that cannot be listened for is never taken for one that came
    #[cfg(not(unix))]
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await
    }
}

/// The settings with their keys, once what holds them opens them: read again every little while until it does.
fn keys_awaited(why: &str) -> Result<Config, String> {
    /// How often the keys are tried again.
    const AGAIN_EVERY: Duration = Duration::from_secs(10);
    log(format!("airband's keys could not be read: {why}. The tower starts once they can be."));
    loop {
        std::thread::sleep(AGAIN_EVERY);
        let cfg = crate::config::load()?;
        if cfg.keyless.is_none() {
            log("airband's keys can be read now");
            return Ok(cfg);
        }
    }
}

/// Keys a run without the keychain had to seal in a file go into the keychain when this one can use it; keys
/// sealed by the machine's id alone are sealed again under a secret of his own where this run has one.
fn settle_keys() {
    if crate::vault::carry_asked().exists() {
        // asked for from a shell that could not read the keychain: this run can
        airband_io::files::remove(&crate::vault::carry_asked()).ok();
        match crate::vault::carry() {
            Ok(true) => log("the keys are out of the keychain and sealed in a file, ready for a copy signed with another certificate"),
            Ok(false) => {}
            Err(e) => log(format!("the keys could not be carried out of the keychain: {e}")),
        }
    } else {
        match crate::vault::settle() {
            Ok(true) => log("the keys are now in the keychain"),
            Ok(false) => {}
            Err(e) => log(format!("the keys could not be moved into the keychain, so they stay sealed in the file: {e}")),
        }
    }
    match crate::vault::strengthen() {
        Ok(Some(by)) => log(format!("the keys are now sealed {}", by.under())),
        Ok(None) => {}
        Err(e) => log(format!("the keys could not be sealed under a secret of yours, so they stay as they were: {e}")),
    }
    match crate::adapters::strengthen_saved_logins() {
        Ok(true) => log("the saved Claude Code logins are now sealed the same way"),
        Ok(false) => {}
        Err(e) => log(format!("the saved Claude Code logins could not be sealed under a secret of yours, so they stay as they were: {e}")),
    }
    if let Some(weaker) = crate::vault::weaker() {
        log(weaker);
    }
}

/// A tower with one part dead answers nothing and looks alive. Anything that goes wrong badly enough to stop a
/// thread stops the tower, which is then started again (launchd, systemd), whole.
/// What has been handed to the database's writer is written first, as far as it can be in a moment: a receipt
/// already answered must not lose its chat line.
fn stop_whole_on_failure() {
    /// How long what was handed to the database's writer has to be written before the tower stops.
    const FLUSH_WITHIN: Duration = Duration::from_secs(3);
    std::panic::set_hook(Box::new(move |info| {
        // where, never what: a panic's message can hold anything it was formatting, his words among them
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_else(|| "an unknown place".into());
        // and the job it happened in, by name, when it was one of the tower's
        let job = tasks::current().map(|job| format!(" in '{job}'")).unwrap_or_default();
        log(format!("the tower stopped itself after an internal failure{job} at {at}"));
        if let Some(saver) = SAVER.get() {
            saver.flush_within(FLUSH_WITHIN);
        }
        std::process::exit(101);
    }));
}
/// The tower's writer, for the failure hook to finish with.
static SAVER: std::sync::OnceLock<saver::Flusher> = std::sync::OnceLock::new();

/// Everything the tower keeps doing while it runs, started in one place: each job by its name, with how often it
/// runs ([`tasks::every`]). `local_model`: the model on this computer that reads, started now so it is ready when
/// the first message comes (until it is, a message is given as written).
async fn jobs(app: &Arc<App>, router: &Router, local_model: Option<(String, String)>, local: tokio::net::TcpListener) {
    use tasks::every;
    let tasks = &app.tasks;
    let on = |app: &Arc<App>| app.clone();
    {
        let app = on(app);
        tasks.thread("settings", every::SETTINGS, move || app.settings.look());
    }
    tasks.thread("catalogue", every::CATALOGUE, || {
        let (changed, lines) = crate::catalog::refresh();
        lines.into_iter().for_each(log);
        if changed {
            log(format!("catalog: now rev {}", airband_core::catalog::current().rev));
        }
    });
    if let Some((model, server)) = local_model {
        let (app, here) = (on(app), app.settings.local.clone());
        app.trail.local_model(status::LocalModel::Starting);
        tasks.once("local model", move || match here.ensure(&model, &server, local::Patience::Long) {
            Ok(_) => {
                app.trail.local_model(status::LocalModel::Ready);
                log("local model: ready")
            }
            Err(why) => {
                app.trail.local_model(status::LocalModel::Failed);
                log(format!("local model: {why}"))
            }
        });
    }
    // the tasks between computers open when it last stopped, before anything asks after them
    peers::kept::restore(app);
    tasks.run("tasks between computers kept", peers::kept::keep_loop(on(app)));
    tasks.run("call queue", pump_loop(on(app)));
    {
        let app = on(app);
        tasks.every("accounts", accounts::LOOK_EVERY, move || {
            let app = app.clone();
            accounts::maintain(app)
        });
    }
    {
        let app = on(app);
        // at the start, then now and then
        tasks.run("menus", async move {
            loop {
                held::ask_menus(&app).await;
                tokio::time::sleep(held::ASK_MENUS_EVERY).await;
            }
        });
    }
    tasks.run("notes on the way", progress_loop(on(app)));
    tasks.run("what agents are doing", activity_loop(on(app)));
    tasks.run("turns that ended unsaid", settle_loop(on(app)));
    tasks.run("words not taken in", taken_in_loop(on(app)));
    tasks.run("archived and hidden agents that are gone", gone_loop(on(app)));
    {
        let app = on(app);
        tasks.every("idle held agents put to sleep", every::IDLE_HOLDERS, move || {
            let app = app.clone();
            async move { held::sleep_idle(&app).await }
        });
    }
    tasks.run("defaults for new agents", peers::defaults::share_loop(on(app)));
    tasks.run("account rate limits", peers::usage::share_loop(on(app)));
    tasks.run("engine: telling the other computers", engine::sync::share_loop(on(app)));
    tasks.run("engine: memory backed up to git", engine::backup::backup_loop(on(app)));
    listen_then_recover(app, router.clone(), local, held::carry_on(app)).await;
    // A stop may have been saved just before the previous tower could
    // flush the queue. Resume only holders already waiting for input.
    let ready: Vec<_> = app.read().sessions.iter()
        .filter(|s| s.waiting && !s.interrupting && s.agent.deliver == Some(Deliver::Held))
        .map(|s| (s.agent.id.clone(), !s.queue.is_empty())).collect();
    for (id, queued) in ready {
        if queued {
            let tower = on(app);
            app.tasks.now("restored phone queue", async move { held::flush(&tower, &id).await });
        } else {
            peers::wake(app, &id);
        }
    }
    {
        let app2 = on(app);
        app.tasks.now("agents the computer's restart ended, carried on", async move { held::carry_on_ended_by_restart(&app2).await });
    }
    watch_tools(app);
    {
        let app = on(app);
        tasks.thread("worked folders", every::WORKED, move || read_worked_folders(&app));
    }
    {
        // what hooks that were ended part way left in the folder long ago goes, once, as the tower starts
        match crate::adapters::sweep_spool() {
            0 => {}
            left => log(format!("spool: {left} reports left half written more than a day ago were removed")),
        }
        let (app, runtime) = (on(app), tokio::runtime::Handle::current());
        tasks.thread("spool", every::SPOOL, move || drain_spool(&app, &runtime));
    }
    {
        let (app, router, runtime) = (on(app), router.clone(), tokio::runtime::Handle::current());
        let mut links = relay_link::Links::default();
        tasks.thread("relay links", every::RELAY_LINKS, move || links.watch(&app, &router, &runtime));
    }
    {
        let app = on(app);
        let mut told = peers::ToolsTold::default();
        tasks.thread("airband's tools in the coding tools", every::RELAY_LINKS, move || peers::tell_tools(&app, &mut told));
    }
    {
        let app = on(app);
        tasks.thread("permission records", every::PERMISSION_RECORDS, move || {
            permit::look_at_records(&app);
            // a request whose tool stopped waiting is closed on every radio within a second, not at the next tidy
            permit::close_unwaited(&app);
        });
    }
    {
        let app = on(app);
        // it asks the system after processes and folders: on a thread of its own
        tasks.thread("tidy", every::TIDY, move || app.reap());
    }
    {
        // his switch for leaving every question to its agent: what waits is answered, looked at every few seconds
        let app = on(app);
        tasks.every("your calls", Duration::from_secs(3), move || {
            let app = app.clone();
            async move { route::your_calls(&app).await }
        });
    }
    {
        // on a thread of its own: it must speak while everything else waits for the database
        let app = on(app);
        tasks.thread("what holds the database", every::DATABASE_HELD, move || {
            if let Some(line) = app.store.held_too_long() {
                log(line);
            }
        });
    }
    {
        let app = on(app);
        tasks.thread("the database's log", every::DATABASE_LOG, move || app.store.settle_log());
    }
    {
        let app = on(app);
        tasks.every("prune", every::PRUNE, move || {
            let app = app.clone();
            async move {
                tokio::task::spawn_blocking(pictures::prune).await.ok();
                prune_records(&app).await;
            }
        });
    }
    {
        let app = on(app);
        tasks.every("engine", schedules::LOOK_EVERY, move || {
            let app = app.clone();
            async move {
                engine::tick(&app).await;
                schedules::tick(&app).await;
            }
        });
    }
    tasks.run("lines no longer news", push::forget_ended(on(app)));
    tasks.run("the icon badge brought down", push::badge_drops(on(app)));
    updates::start(app);
    log(format!("running: {}", tasks.names().join(", ")));
}

/// Drop the old records from the database, a few at a time: whatever else wants the database gets it in between.
async fn prune_records(app: &App) {
    let began = std::time::Instant::now();
    let mut at = store::Pruning::from(super::now_ms());
    loop {
        let so_far = at.clone();
        match app.db(move |store| store.prune_some(so_far)).await {
            Some(next) => at = next,
            None => break,
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    if at.dropped > 0 || at.longest > Duration::from_millis(250) {
        log(format!("database: dropped {} old records in {} ms, holding it for {} ms at most", at.dropped, began.elapsed().as_millis(), at.longest.as_millis()));
    }
}

/// Has the computer started since the tower last wrote its state at `db`? Then every process it knew of ended
/// with the computer, and the tower is starting with it.
fn computer_restarted_since(db: &std::path::Path) -> bool {
    let written = [db.to_path_buf(), airband_io::files::beside(db, "-wal")]
        .iter()
        .filter_map(|p| airband_io::files::metadata(p).ok()?.modified().ok())
        .filter_map(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .max();
    restarted_since(crate::platform::booted_at(), written)
}

/// Did the computer start (`booted`) after the tower last wrote (`written`), both in seconds since 1970? Not
/// when either is unknown: then nothing is carried on.
pub(super) fn restarted_since(booted: Option<u64>, written: Option<u64>) -> bool {
    matches!((booted, written), (Some(booted), Some(written)) if booted > written)
}

/// The tower's state as it was kept, settled for this run, and written again if settling changed it.
fn open(cfg: Config) -> Result<Arc<App>, String> {
    // asked before the store is opened, which writes to it
    let restarted = computer_restarted_since(&config::dir().join("airband.db"));
    let store = Arc::new(Store::open(&config::dir().join("airband.db"))?);
    let (saved, entries) = store.load(LOG_KEEP)?;
    let (seq, rev) = store.last_counts()?;
    let mut inner = Inner::default();
    inner.mail = saved.mail;
    (inner.sessions, inner.teams, inner.here, inner.held, inner.menus, inner.tools, inner.placed, inner.log, inner.archived, inner.hidden, inner.hidden_ids, inner.archived_ids, inner.given, inner.team_choices, inner.elsewhere) = (saved.sessions, saved.teams, config::station(&cfg), saved.held, saved.menus, saved.tools, saved.placed, entries, saved.archived, saved.hidden, saved.hidden_ids, saved.archived_ids, saved.given, saved.team_choices, saved.elsewhere);
    let mut session_commands = saved.session_commands;
    let had_separate_commands = !session_commands.is_empty();
    let mut had_inline_commands = false;
    for s in &mut inner.sessions {
        if s.tool_commands.is_some() {
            had_inline_commands = true;
        } else if let Some(list) = session_commands.remove(&s.agent.id) {
            s.tool_commands = Some(list);
        }
    }
    if had_inline_commands && !had_separate_commands {
        inner.tool_commands_dirty = true;
    }
    engine::ownership::restore(&store, &mut inner)?;
    inner.numbers_from_before();
    inner.counted_before(seq, rev);
    inner.log_id = store.log_id()?;
    inner.remove_unselected_sessions();
    #[cfg(windows)]
    for s in &mut inner.sessions {
        if s.listed && s.hooked && crate::adapters::tools::antigravity_cli::remote::candidate(&s.agent) {
            s.listed = false;
        }
    }
    inner.teams_at_start(&cfg.projects);
    inner.links = links::Book::settled(saved.links);
    if restarted {
        inner.ended_by_the_restart(cfg.resume_terminal_chats);
    }
    let looked = Looked::now(&inner);
    inner.reap(&looked);
    inner.close_requests_from_before();
    sent::clear_empty_summaries(&mut inner);
    // kept lines masked again by this build's rules: a credential one of them catches is masked now, and sent to
    // every radio again as it is
    let leaked: Vec<String> = inner.log.iter_mut().filter_map(|e| e.scrub().then(|| e.id.clone())).collect();
    if !leaked.is_empty() {
        log(format!("masked a credential in {} kept message{}", leaked.len(), if leaked.len() == 1 { "" } else { "s" }));
        leaked.iter().for_each(|id| inner.touch(id));
    }
    pictures::prune();
    attachments::prune();
    peers::files::prune();
    inner.settle_reading();
    let saver = saver::Saver::start(store.clone());
    let push = push::Wake::load(&store, saver.keeper())?;
    let reached = reached::Reached::load(&store, saver.keeper())?;
    SAVER.set(saver.flusher()).ok();
    let procs: Arc<dyn edges::procs::Procs + Send> = Arc::new(edges::procs::SystemProcs);
    let app = Arc::new(App { push, reached, settings: Settings::new(cfg), store, saver, inner: Mutex::new(inner), worked: Default::default(), events_taken: Default::default(), readers: Default::default(), kick: Notify::new(), changed: tokio::sync::watch::channel(0).0, said: Mutex::new(HashMap::new()), accounts: accounts::Kept::on_disk(), commands: Default::default(), served: Default::default(), trail: Default::default(), reviving: Default::default(), tasks: Default::default(), watching: Default::default(), attachments: attachments::Attachments::new(procs.clone()), procs, deliverer: None, listening: Default::default(), replies: Default::default(), peers: Default::default(), schedules: Default::default(), engine: Default::default(), mcp_claims: Default::default() });
    // what was changed while starting (a credential masked in a kept message) is written now, not at the next
    // thing an agent says
    drop(app.change());
    Ok(app)
}

/// Tools that have no hooks and are watched (a server of the tool's own): each adapter that watches is started,
/// and tells the tower what it sees the same way an event over HTTP is taken. Which of each tool's sessions are
/// open now is found by one look for all of them.
fn watch_tools(app: &Arc<App>) {
    let (watched, runtime) = (app.clone(), tokio::runtime::Handle::current());
    let following = watched.clone();
    let app = watched.clone();
    let tower = move || {
        let (taking, runtime, holding, having) = (app.clone(), runtime.clone(), app.clone(), app.clone());
        let (finding, entering, hooking) = (app.clone(), runtime.clone(), app.clone());
        crate::adapters::Tower {
            event: Box::new(move |event| {
                let _here = runtime.enter();
                intake::record_and_take(&taking, event).is_ok()
            }),
            holds: Box::new(move |session| held::holds(&holding.read(), session)),
            found: Box::new(move |agent, idle| {
                let _here = entering.enter();
                found(&finding, agent, idle)
            }),
            // one the tower runs itself is reported by its own driver, whatever its tool lists
            hooked: Box::new(move |session| hooking.read().find(session).is_some_and(|s| s.hooked)),
            listed: Box::new(move |harness, all| having.read().external_sessions(harness, all)),
            forget_children: {
                let app = app.clone();
                Box::new(move |harness, ids| {
                    let mut inner = app.change();
                    inner.forget_children(harness, ids);
                    inner.tell();
                })
            },
        }
    };
    crate::adapters::watch_all(&tower);
    let open_sessions = tower();
    watched.tasks.once("open sessions", move || crate::adapters::find_all(open_sessions, |name| following.read().follows_tool(name)));
}

/// A session its tool lists as open: checked in as any agent is, and marked as listed (and, when it is new to the
/// tower and doing nothing, as waiting for him rather than working).
fn found(app: &Arc<App>, agent: Agent, idle: bool) -> bool {
    let id = agent.id.clone();
    if !app.read().follows_tool(&agent.harness) { return false; }
    let new = app.read().find(&id).is_none();
    let event = AgentEvent::new(agent, Event::Checkin);
    if intake::record_and_take(app, event).is_err() {
        return false;
    }
    // asked every few seconds for every open session: only one that is to be marked is changed
    if !app.read().find(&id).is_some_and(|s| !s.listed || (new && idle)) {
        return true;
    }
    let mut inner = app.change();
    if let Some(s) = inner.session(&id) {
        s.listed = true;
        s.waiting = s.waiting || (new && idle);
    }
    true
}

/// The folders his coding tools have had sessions in, read now and every minute: a new agent can be started in any
/// of them by name.
fn read_worked_folders(app: &App) {
    // their records are read, and each folder made real, with nothing held
    let worked = crate::adapters::worked_all(|name| app.read().follows_tool(name));
    let disk = app.read().disk.clone();
    worked.iter().for_each(|(folder, ..)| drop(disk.real(folder)));
    *crate::lock::held(&app.worked) = worked;
}

/// What an agent's tool could not hand over while the tower was away is taken now, and whenever more is left: read
/// from the folder and taken as any event is, with no request to itself.
fn drain_spool(app: &Arc<App>, runtime: &tokio::runtime::Handle) {
    crate::adapters::drain_spool(|event| {
        let _here = runtime.enter();
        intake::record_and_take(app, event)
    });
}

/// Local tools and the updater must be able to reach the tower while old holders come back.
/// Peer state is restored first. Schedules and remote listeners still wait for recovery.
async fn listen_then_recover(app: &Arc<App>, router: Router, local: tokio::net::TcpListener, recovery: impl std::future::Future<Output = ()>) {
    let router = relay_link::at_this_computer(app.clone(), router);
    if let Ok(addr) = local.local_addr() {
        log(format!("listening on {addr}"));
    }
    app.tasks.run("listening on this computer", async move { drop(axum::serve(local, router).await) });
    recovery.await;
}

#[tokio::test]
async fn startup_answers_before_recovery_finishes() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let app = crate::tower::http::tests::app_with("startup-listen", serde_json::json!({}));
    let local = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = local.local_addr().unwrap();
    let router = Router::new().route("/ready", axum::routing::get(|| async { "ready" }));
    let probe = async {
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        stream.write_all(b"GET /ready HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.ends_with("ready"), "{response}");
    };
    tokio::time::timeout(Duration::from_secs(5), listen_then_recover(&app, router, local, probe)).await.unwrap();
    app.tasks.stop();
}

/// Network addresses only serve paired radios' sealed requests.
async fn serve(app: Arc<App>, port: u16) -> Result<(), String> {
    // read once: `airband lan` says a restart is needed, and the feed tells radios only what is bound here
    let lan = app.cfg().lan;
    // The end-to-end suite that times opening the app (tools/e2e-reopen.py) has the phone given an address of
    // this computer's that nothing answers at, first, as a phone away from his network is. Only a build with the
    // `stand-ins` feature reads it; the airband he installs never does.
    if let Some(addr) = crate::adapters::stand_in("AIRBAND_STAND_IN_UNREACHABLE").and_then(|a| a.parse().ok()) {
        crate::lock::held(&app.listening).push(addr);
    }
    let mut bound = HashSet::new();
    loop {
        for addr in config::direct_addrs(lan) {
            if bound.contains(&addr) {
                continue;
            }
            match tokio::net::TcpListener::bind((addr, port)).await {
                Ok(l) => {
                    log(format!("listening on {addr}:{port}, for a paired radio"));
                    bound.insert(addr);
                    crate::lock::held(&app.listening).push(addr);
                    let router = relay_link::on_a_network(app.clone());
                    app.tasks.run("listening on an address", async move { drop(axum::serve(l, router).await) });
                }
                Err(e) => log(format!("cannot listen on {addr}:{port}: {e}")),
            }
        }
        tokio::time::sleep(tasks::every::ADDRESSES).await;
    }
}
