//! Bringing a session here from another of his computers. In order, so that a move that fails at any step leaves
//! it running where it was: ask for it; check this computer can carry it on (its tool moves sessions, a launcher
//! here holds that tool's agents with the settings it ran with, a folder here is its project's); pull its files
//! and check each; put its work in place when that comes too; put its files where its tool looks; and only then
//! tell the other computer to end it, and start it here.
use super::*;
use airband_core::peer::local::{Move, Moved};
use airband_core::peer::moving::{Ask, EndAsk, Ended, Offer, Offered, PartAnswer, PartAsk, at};
use airband_core::radio::wire::Endpoint;
use std::path::{Path, PathBuf};

/// How many of the folders his tools have worked in are asked which project they are.
const FOLDERS_ASKED: usize = 200;

/// The computer linked to this one that he calls `computer`, or why there is none: asked before anything else,
/// so his phone hears it at once ([`bring_later`]).
pub(in crate::tower) fn linked(app: &Arc<App>, computer: &str) -> Result<config::Peer, String> {
    let cfg = app.cfg();
    if !cfg.peers_on {
        return Err(crate::teammates::OFF.into());
    }
    cfg.peers.iter().find(|p| p.name.eq_ignore_ascii_case(computer)).cloned().ok_or_else(|| {
        let names: Vec<String> = cfg.peers.iter().map(|p| p.name.clone()).collect();
        if names.is_empty() { "No other computer is linked to this one. Your phone links them.".into() } else { format!("No computer called {computer} is linked to this one. These are: {}.", names.join(", ")) }
    })
}

/// A move his phone asked for: what can be refused at once is, and the rest goes on after the answer, for a move
/// takes longer than a phone waits. What comes of it is said in the agent's chat: "Moved here from …" here, or on
/// the other computer why it stayed. Only a move whose asking never reached the other computer is said nowhere
/// but the log.
pub(in crate::tower) fn bring_later(app: &Arc<App>, ask: Move) -> Result<(), String> {
    linked(app, &ask.from.computer)?;
    let app = app.clone();
    tokio::spawn(async move {
        // the reason is not logged: it can name a folder
        if let Moved::NotMoved { ended, .. } = bring(&app, ask).await {
            log(format!("a move his phone asked for did not happen (ended there: {ended})"));
        }
    });
    Ok(())
}

/// Bring the session `ask` names here. What came of it, in words for him.
pub(in crate::tower) async fn bring(app: &Arc<App>, ask: Move) -> Moved {
    let not = |why: String| Moved::NotMoved { why, ended: false };
    let peer = match linked(app, &ask.from.computer) {
        Ok(peer) => peer,
        Err(why) => return not(why),
    };
    let from = peer.name.clone();
    let offer = match ask_for(app, &peer, &ask).await {
        Ok(offer) => offer,
        Err(why) => return not(why),
    };
    let offered = match offer {
        Offer::Offered(o) => *o,
        Offer::Refused { why } => return not(why.said(&from)),
    };
    let ticket = offered.ticket.clone();
    let arrived = match arrive(app, &peer, &ask, &offered).await {
        Ok(arrived) => arrived,
        Err(why) => {
            // nothing ended there: it is let go, and runs on where it was, and says there why it stayed
            let_go(app, &peer, &ticket, &why).await;
            log(format!("{}: agent {} did not move here", tag(&peer.pair()), short_id(&offered.agent)));
            return not(why);
        }
    };
    match start(app, &peer, &offered, arrived).await {
        Ok(moved) => moved,
        Err(why) => Moved::NotMoved { why, ended: true },
    }
}

/// A session whose files are in place here and that has ended there: what it is carried on with.
pub(super) struct Arrived {
    pub(super) kept: held::Kept,
    pub(super) work: Option<String>,
}

/// Everything up to its start here: checked, pulled, put in place, and ended there. Err is why not, and it then
/// runs on where it was.
pub(super) async fn arrive(app: &Arc<App>, peer: &config::Peer, ask: &Move, o: &Offered) -> Result<Arrived, String> {
    let from = peer.name.as_str();
    if o.fits().is_err() {
        return Err(format!("airband on {from} offered it in a way this computer can't take. Update airband on both."));
    }
    // this computer can carry it on, or nothing is pulled
    let moves = crate::adapters::moves(&o.harness).ok_or_else(|| format!("airband here can't move a {} session yet.", o.harness))?;
    if app.read().find(&o.agent).is_some() || app.read().held.iter().any(|k| k.id == o.agent) {
        return Err("It's on this computer already.".into());
    }
    let cfg = app.cfg();
    let launcher = match held::holder_for(&cfg, &o.harness) {
        launch::Starts::This(l) => l.to_string(),
        launch::Starts::Nobody => return Err(format!("No launcher here runs {} agents for airband. Add one, then ask again.", o.harness)),
        launch::Starts::Which(several) => {
            let named: Vec<String> = launch::sayable(&cfg, &several).into_iter().map(|(_, n)| n).collect();
            return Err(format!("Several launchers here could run it ({}). Choose your usual one, then ask again.", named.join(", ")));
        }
    };
    let carried = held::carried_as(&cfg.launchers, &launcher, &ran_read(&o.ran)).map_err(|why| why.said().replace("stays in its terminal", &format!("stays on {from}")))?;
    // where it carries on: the folder he named, or the copy of its project here (cloned when it can be)
    let top = folder_for(app, o, ask.into.as_deref(), from).await?;
    // every file, each checked against what was offered
    let files = pull_all(app, peer, o).await?;
    let mut work_said = None;
    let mut top = top;
    if let (true, Some(w)) = (ask.workspace, &o.workspace) {
        let bundle = files.iter().find(|(n, _)| n == work::BUNDLE).map(|(_, b)| b.as_slice());
        let put = work::put(app, &top, w, bundle, &o.ticket, from).await?;
        top = put.top;
        work_said = Some(put.said);
    }
    let cwd = match o.within.as_deref().filter(|w| !w.is_empty()) {
        Some(w) => {
            let inside = w.split('/').fold(top.clone(), |at, part| at.join(part));
            if inside.is_dir() { inside } else { top.clone() }
        }
        None => top.clone(),
    };
    let cwd = cwd.display().to_string();
    if !held::a_team_can_hold(&app.read(), &cwd) {
        return Err(Say::NoTeam(Unteamed::NotStarted).said());
    }
    let session_files: Vec<(String, Vec<u8>)> = files.into_iter().filter(|(n, _)| n != work::BUNDLE).collect();
    let (session, was, at) = (o.session.clone(), o.cwd.clone(), cwd.clone());
    let placed = tokio::task::spawn_blocking(move || (moves.place)(&crate::adapters::Placing { session: &session, was: &was, cwd: &at, files: &session_files })).await;
    match placed {
        Ok(Ok(())) => {}
        Ok(Err(why)) => return Err(format!("Its session couldn't be saved here: {}.", airband_core::prose::clip(&why, 80))),
        Err(_) => return Err("Its session couldn't be saved here.".into()),
    }
    // all is in place here: only now does it end there
    end_there(app, peer, &o.ticket).await?;
    let kept = held::Kept { id: o.agent.clone(), cwd, launcher, model: carried.model, effort: carried.effort, session: Some(o.session.clone()), mode: carried.mode, back: None, deny: Vec::new(), sleeping: false, extra: BTreeMap::new() };
    Ok(Arrived { kept, work: work_said })
}

/// Start it here, held, now that it has ended there. Err is what he is told: it runs nowhere.
async fn start(app: &Arc<App>, peer: &config::Peer, o: &Offered, arrived: Arrived) -> Result<Moved, String> {
    let from = peer.name.as_str();
    let cwd = arrived.kept.cwd.clone();
    if let Err(why) = held::carry_on_moved(app, arrived.kept, &o.harness).await {
        return Err(format!("It ended on {from}, but airband couldn't start it here ({}). Carry it on with {} in {cwd}.", why.trim_end_matches('.'), o.harness));
    }
    let callsign = {
        let mut inner = app.change();
        let callsign = inner.find(&o.agent).map(|s| s.callsign.text()).unwrap_or_else(|| o.callsign.clone());
        if let Some(s) = inner.find(&o.agent).cloned() {
            let said = format!("Moved here from {from}.");
            inner.record(Entry { short: Some(said.clone()), ..Entry::said(config::random_hex(8), &s, Some(Kind::Report), said) });
        }
        inner.tell();
        callsign
    };
    log(format!("{}: agent {} moved here ({} bytes, work {})", tag(&peer.pair()), short_id(&o.agent), o.bytes(), arrived.work.is_some()));
    let shown = app.read().disk.shown(Path::new(&cwd));
    Ok(Moved::Here { agent: o.agent.clone(), callsign, folder: shown, work: arrived.work })
}

/// Ask the other computer for it.
pub(super) async fn ask_for(app: &Arc<App>, peer: &config::Peer, ask: &Move) -> Result<Offer, String> {
    let body = Ask { agent: ask.from.agent.clone(), workspace: ask.workspace };
    let answer = call_on::<at::Move>(app, peer, &body).await?;
    serde_json::from_value(answer).map_err(|_| format!("airband on {} answered in a way this computer can't read. Update airband on both.", peer.name))
}

/// One call on a move's route to the other computer, its answer's body. A computer whose airband has no such
/// route (an older one) refuses it as it refuses every route it does not answer.
pub(super) async fn call_on<E: Endpoint>(app: &Arc<App>, peer: &config::Peer, body: &E::Body) -> Result<Value, String>
where
    E::Body: serde::Serialize,
{
    match outbound::call(app, peer, E::METHOD, E::PATH, serde_json::to_value(body).unwrap_or_default()).await {
        Ok((200, answer)) => Ok(answer),
        Ok((403, _)) => Err(format!("{} doesn't give sessions away: its messages between computers are off, or its airband is older than this one's.", peer.name)),
        Ok((status, _)) => Err(format!("{} answered {status}.", peer.name)),
        Err(outbound::NotCalled::OtherVersion) => Err(format!("airband on {} is a different version. Update both.", peer.name)),
        Err(outbound::NotCalled::Unreachable(why)) => {
            log(format!("{}: could not be reached ({why})", tag(&peer.pair())));
            Err(format!("{} couldn't be reached.", peer.name))
        }
    }
}

/// Every file of the offer, each part by part and checked whole against what was offered.
pub(super) async fn pull_all(app: &Arc<App>, peer: &config::Peer, o: &Offered) -> Result<Vec<(String, Vec<u8>)>, String> {
    let all: Vec<&moving::Packed> = o.files.iter().chain(o.workspace.as_ref().and_then(|w| w.bundle.as_ref())).collect();
    let mut got = Vec::with_capacity(all.len());
    for p in all {
        let mut bytes = Vec::with_capacity(usize::try_from(p.size).unwrap_or(0));
        for n in 0..p.parts() {
            let ask = PartAsk { ticket: o.ticket.clone(), file: p.name.clone(), at: n * moving::PART_MOST as u64 };
            let answer = call_on::<at::Part>(app, peer, &ask).await?;
            match serde_json::from_value::<PartAnswer>(answer) {
                Ok(PartAnswer::Bytes { data }) => bytes.extend(airband_core::encode::unbase64(&data).ok_or("A part of it came damaged.")?),
                Ok(PartAnswer::Refused { why }) => return Err(why.said(&peer.name)),
                Err(_) => return Err("A part of it came in a way this computer can't read.".into()),
            }
            if bytes.len() as u64 > p.size {
                return Err("It came larger than it was offered.".into());
            }
        }
        if !p.is(&bytes) {
            return Err("It came different from what was offered.".into());
        }
        got.push((p.name.clone(), bytes));
    }
    Ok(got)
}

/// Tell the other computer it carries on here: it ends there. Err says why it did not.
async fn end_there(app: &Arc<App>, peer: &config::Peer, ticket: &str) -> Result<(), String> {
    let answer = call_on::<at::End>(app, peer, &EndAsk { ticket: ticket.into(), done: true, why: None }).await?;
    match serde_json::from_value::<Ended>(answer) {
        Ok(Ended::Ended) => Ok(()),
        Ok(Ended::Refused { why }) => Err(why.said(&peer.name)),
        Ok(Ended::LetGo) | Err(_) => Err(format!("airband on {} didn't end it, so it stayed there.", peer.name)),
    }
}

/// Let the offer go: it stays where it was.
async fn let_go(app: &Arc<App>, peer: &config::Peer, ticket: &str, why: &str) {
    call_on::<at::End>(app, peer, &EndAsk { ticket: ticket.into(), done: false, why: Some(why.into()) }).await.ok();
}

/// The folder here it carries on in: the one he named, which must be there; else the copy of its project here,
/// by its project's key, the same on every computer of his ([`airband_core::routing::TeamKey`]): a team's
/// folder, or a folder his tools have worked in. With no copy here, a project with a remote is cloned, as a new
/// project he names is. The top folder of the copy, when it is a git project.
pub(super) async fn folder_for(app: &Arc<App>, o: &Offered, into: Option<&str>, from: &str) -> Result<PathBuf, String> {
    if let Some(into) = into {
        let at = PathBuf::from(into);
        if !app.read().disk.exists(into) {
            return Err(format!("There's no folder {into} on this computer."));
        }
        // a folder he named is where it goes; when it is in a git project, its work goes in that project
        return Ok(if o.workspace.is_some() { work::top_of(&at).unwrap_or(at) } else { at });
    }
    let Some(key) = o.project.clone() else { return Err(format!("airband on {from} couldn't say which project it works in. Name a folder here: airband move {from}/{} --into <folder>.", o.callsign)) };
    let worked = app.worked();
    let found = {
        let inner = app.read();
        let teams = inner.teams.values().filter(|t| t.key.as_ref() == Some(&key)).filter_map(|t| t.live_folder(&inner.missing));
        let folders: Vec<String> = teams.chain(worked.iter().take(FOLDERS_ASKED).map(|(f, _, _)| f.clone())).filter(|f| inner.disk.exists(f)).collect();
        folders.into_iter().find(|f| inner.disk.project_key(f).as_ref() == Some(&key))
    };
    if let Some(f) = found {
        let at = PathBuf::from(&f);
        return Ok(work::top_of(&at).unwrap_or(at));
    }
    if let airband_core::routing::TeamKey::Remote(remote) = &key {
        let address = o.workspace.as_ref().and_then(|w| w.remote.clone()).unwrap_or_else(|| remote.clone());
        let place = new_project::cloned(app, &address).await?;
        return Ok(PathBuf::from(place.folder));
    }
    Err(format!("There's no copy of its project on this computer. Name a folder here: airband move {from}/{} --into <folder>.", o.callsign))
}
