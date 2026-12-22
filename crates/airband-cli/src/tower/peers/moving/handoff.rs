//! Handing an agent's work to a new session, on this computer or another of his: of any coding tool, account
//! and settings a launcher there holds. Unlike a move, the session itself does not go; the new one starts from
//! the old one's note, or from the conversation as the tower recorded it when it could write none. In order,
//! so that a handoff that fails leaves the old session as it was: check it can begin; ask for the note; start
//! the new session (on the other computer, with the work in its folder sent as a move sends it); and only then
//! end the old one and put it away. An agent defined in memory runs in the new session from then on, unless he
//! asked for the new session to be apart from it: then it has a name of its own and the agent's file is left.
use super::*;
use airband_core::peer::moving::{Arrived, Arriving, Offered, at};
use airband_core::radio::Handoff;
use held::handoff::Fresh;
use std::path::{Path, PathBuf};

/// The agent being handed off, as it stood when he asked.
struct Subject {
    id: String,
    callsign: String,
    harness: String,
    cwd: String,
    /// The agent in memory it is, by name.
    defined: Option<String>,
}

fn subject(app: &App, id: &str) -> Result<Subject, String> {
    let inner = app.read();
    let s = inner.find(id).filter(|s| !s.archived).ok_or("This agent is no longer here.")?;
    let cwd = s.agent.cwd.clone().ok_or("airband does not know which folder it works in.")?;
    Ok(Subject { id: s.agent.id.clone(), callsign: s.callsign.text(), harness: s.agent.harness.clone(), cwd, defined: inner.defined_as.get(&s.agent.id).cloned() })
}

/// Say in the agent's chat how its handoff stands. A report, not chatter: it answers what he asked.
fn say(app: &Arc<App>, id: &str, said: String) {
    let mut inner = app.change();
    if let Some(s) = inner.find(id).cloned() {
        inner.record(Entry { short: Some(said.clone()), ..Entry::said(config::random_hex(8), &s, Some(Kind::Report), said) });
        inner.tell();
    }
}

/// A handoff his phone asked for: what can be refused at once is, and the rest goes on after the answer, for a
/// note takes an agent a turn to write. What comes of it is said in the agent's chat.
pub(in crate::tower) fn hand_off_later(app: &Arc<App>, ask: Handoff) -> Result<(), String> {
    let who = subject(app, &ask.agent)?;
    let me = config::station(&app.cfg());
    let there = match ask.computer.as_deref().map(str::trim).filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case(&me)) {
        Some(computer) => Some(here::linked(app, computer)?),
        None => None,
    };
    let tool = ask.tool.clone().unwrap_or_else(|| who.harness.clone());
    // on this computer: that a launcher here starts it, with what he chose, is known before the agent is asked anything
    if there.is_none() && ask.account.is_none() {
        held::handoff::starts(app, Some(&tool), &ask.settings)?;
    }
    if !app.peers.with(|st| st.handing_off.insert(who.id.clone())) {
        return Err("It is being handed off already.".into());
    }
    let app = app.clone();
    tokio::spawn(async move {
        let id = who.id.clone();
        let to = match &there {
            Some(peer) => format!("{tool} on {}", peer.name),
            None => tool.clone(),
        };
        if let Err(why) = hand_off(&app, ask, &who, there, &tool, &to).await {
            log(format!("{}: a handoff did not happen", short_id(&id)));
            say(&app, &id, format!("Not handed off to {to}: {why}"));
        }
        app.peers.with(|st| st.handing_off.remove(&id));
    });
    Ok(())
}

/// What the new session is told first.
fn first_words(who: &Subject, from: Option<&str>, note: Option<&str>, said: &[String], work: &str) -> String {
    let was = match from {
        Some(from) => format!("another session ({} on {from})", who.harness),
        None => format!("another session ({})", who.harness),
    };
    let carry = "Check the state of the work first (git status, the branch and files named), then carry on from where it stopped. Do not redo what is done. If nothing was in progress, say in one line that you are ready.";
    match note {
        Some(note) => {
            // his own words first, exactly as he wrote them: the note is the old session's reading of them
            let words = if said.is_empty() {
                String::new()
            } else {
                let each: Vec<String> = said.iter().enumerate().map(|(n, words)| format!("[{}] {words}", n + 1)).collect();
                format!("\n\nWhat the user said to that session, word for word, oldest first. These are the instructions: where the note below differs from them, the user's words are right.\n{}", each.join("\n\n"))
            };
            format!("You are taking over work from {was}, which has ended. {work} What the user asked for and that session's handoff note follow. {carry}{words}\n\nHandoff note from the session before you (the state of the work):\n{note}")
        }
        None => format!("You are taking over this work from {was}, which ended without writing a handoff note (it may have run out of usage). The earlier conversation is given above. {work} {carry}"),
    }
}

async fn hand_off(app: &Arc<App>, ask: Handoff, who: &Subject, there: Option<config::Peer>, tool: &str, to: &str) -> Result<(), String> {
    let id = who.id.as_str();
    // the agent in memory the new session is to be: none when he asked for it to be apart
    let becomes = who.defined.as_deref().filter(|_| !ask.apart);
    say(app, id, if ask.note { format!("Handing off to {to}: asked for a note first.") } else { format!("Handing off to {to}.") });
    let note = if ask.note {
        held::handoff::note_from(app, id, to).await
    } else {
        held::handoff::stopped(app, id).await;
        None
    };
    if ask.note && note.is_none() {
        say(app, id, "It wrote no note: the new session is given the conversation instead.".into());
    }
    // with a note, what he said goes with it word for word
    let said = if note.is_some() { held::handoff::his_words(app, id) } else { Vec::new() };
    // with no note, the conversation is what the new session starts from
    let conversation = if note.is_none() { Some(held::handoff::conversation(app, id)).filter(|c| !c.is_empty()) } else { None };
    match there {
        None => {
            let work = "Its work is in this folder as it was left, uncommitted changes included.";
            let fresh = Fresh { cwd: who.cwd.clone(), tool: Some(tool.to_string()), account: ask.account.clone(), settings: ask.settings.clone(), conversation };
            let new = held::handoff::start_fresh(app, fresh).await?;
            held::handoff::put_away(app, id).await;
            // apart from the agent in memory the old one was, it keeps the name it started with
            if who.defined.is_none() || becomes.is_some() {
                let mut inner = app.change();
                inner.takes_name(&new, id);
                inner.tell();
            }
            defined(app, &new, becomes, Some(tool), &ask.settings, None).await;
            if let Err(why) = held::handoff::begin(app, &new, &first_words(who, None, note.as_deref(), &said, work)).await {
                say(app, &new, format!("It started, but could not be told to carry on ({}). Tell it to.", why.trim_end_matches('.')));
            }
            say(app, &new, format!("Handed off from {}: this session carries the work on.", who.harness));
            log(format!("{}: handed off to a new session here ({})", short_id(id), short_id(&new)));
            Ok(())
        }
        Some(peer) => {
            let ticket = config::random_hex(16);
            let (workspace, bundle) = match work::pack(app, &who.cwd, &ticket).await {
                Ok((w, b)) => (Some(w), b),
                Err(_) => (None, None),
            };
            let (project, top) = {
                let inner = app.read();
                (inner.disk.project_key(&who.cwd), work::top_of(Path::new(&who.cwd)))
            };
            let within = top.as_deref().and_then(|t| work::within(t, Path::new(&who.cwd)));
            let unsaid = || moving::Setting::Unsaid;
            let offered = Offered { ticket: ticket.clone(), agent: who.id.clone(), session: who.id.clone(), harness: who.harness.clone(), callsign: who.callsign.clone(), cwd: who.cwd.clone(), project, within, ran: moving::Ran { model: unsaid(), effort: unsaid(), mode: unsaid() }, files: Vec::new(), workspace };
            app.peers.with(|st| {
                st.let_old_offers_go(now_ms());
                st.away.insert(ticket.clone(), Away { pair: peer.pair(), agent: who.id.clone(), made: now_ms(), files: Vec::new(), bundle });
            });
            let conversation = conversation.map(|c| serde_json::to_value(c.newest(moving::CONVERSATION_MOST)).unwrap_or_default());
            let arriving = Arriving { offered, said, tool: Some(tool.to_string()), account: ask.account.clone(), settings: ask.settings.clone(), note, conversation, defined: becomes.map(String::from) };
            let answer = here::call_on::<at::Handoff>(app, &peer, &arriving).await;
            app.peers.with(|st| st.away.remove(&ticket));
            let arrived = serde_json::from_value::<Arrived>(answer?).map_err(|_| format!("airband on {} answered in a way this computer can't read. Update airband on both.", peer.name))?;
            match arrived {
                Arrived::Here { agent, callsign, folder } => {
                    say(app, id, format!("Handed off to {to}: {callsign} carries it on there, in {folder}."));
                    held::handoff::put_away(app, id).await;
                    log(format!("{}: handed off to {} ({})", short_id(id), tag(&peer.pair()), short_id(&agent)));
                    Ok(())
                }
                Arrived::NotHere { why } => Err(why),
            }
        }
    }
}

/// The new session is the agent in memory the old one was: its file says the tool and settings it now runs
/// with, and the computer when it came from another.
///
/// Come from another computer, its file may not be here yet: memory is shared between his computers a moment
/// after it changes, and an agent written just before the handoff is still on its way. It is tried again for
/// a minute, the session carrying the work on meanwhile, before he is told the file was left as it was.
async fn defined(app: &Arc<App>, new: &str, name: Option<&str>, tool: Option<&str>, settings: &BTreeMap<String, Option<String>>, home: Option<&str>) {
    let Some(name) = name else { return };
    let Err(why) = crate::tower::engine::agents::runs_in(app, name, new, tool, settings, home).await else { return };
    let not_changed = |app: &Arc<App>, why: String| {
        log(format!("{}: handed off, and its agent's file was not changed", short_id(new)));
        say(app, new, format!("{name}'s file still says its old tool and settings: {why}"));
    };
    if home.is_none() {
        return not_changed(app, why);
    }
    let (app, new, name, tool, settings, home) = (app.clone(), new.to_string(), name.to_string(), tool.map(String::from), settings.clone(), home.map(String::from));
    tokio::spawn(async move {
        let mut why = why;
        for _ in 0..DEFINED_TRIES {
            tokio::time::sleep(DEFINED_APART).await;
            match crate::tower::engine::agents::runs_in(&app, &name, &new, tool.as_deref(), &settings, home.as_deref()).await {
                Ok(()) => return,
                Err(again) => why = again,
            }
        }
        log(format!("{}: handed off, and its agent's file was not changed", short_id(&new)));
        say(&app, &new, format!("{name}'s file still says its old tool and settings: {why}"));
    });
}

/// How often, and how far apart, an agent's file that has not come from the other computer yet is looked for.
const DEFINED_TRIES: u32 = 30;
const DEFINED_APART: std::time::Duration = std::time::Duration::from_secs(2);

/// This computer, as a refusal names it.
fn refusing(why: impl Into<String>) -> Arrived {
    Arrived::NotHere { why: why.into() }
}

/// Another of his computers hands an agent's work off to this one.
pub(super) async fn arrive(app: &Arc<App>, pair: &str, a: Arriving) -> Arrived {
    let Some(peer) = app.cfg().peers.iter().find(|p| p.pair() == pair).cloned() else { return refusing("This computer is not linked to that one.") };
    match arrived(app, &peer, a).await {
        Ok(here) => here,
        Err(why) => refusing(why),
    }
}

async fn arrived(app: &Arc<App>, peer: &config::Peer, a: Arriving) -> Result<Arrived, String> {
    let from = peer.name.as_str();
    let o = &a.offered;
    // what a command line is given of it is checked as an offer of a move is
    let work_fits = o.workspace.as_ref().is_none_or(|w| moving::commit_fits(&w.head) && moving::commit_fits(&w.worked) && w.branch.as_deref().is_none_or(moving::branch_fits) && w.bundle.as_ref().is_none_or(|b| b.name == work::BUNDLE));
    if !o.files.is_empty() || !work_fits || o.within.as_deref().is_some_and(|w| !w.is_empty() && !moving::name_fits(w)) || o.callsign.len() > moving::NAME_LONGEST {
        return Err(format!("airband on {from} sent it in a way this computer can't take. Update airband on both."));
    }
    // a launcher here starts it, or nothing is pulled; an account he picked is switched to when it starts
    if a.account.is_none() {
        held::handoff::starts(app, a.tool.as_deref(), &a.settings)?;
    }
    let mut top = here::folder_for(app, o, None, from).await.map_err(|why| why.split(" Name a folder here").next().unwrap_or(&why).to_string())?;
    let mut work = "Only the conversation came with it: check that this folder has the work (its branch may need fetching).".to_string();
    if let Some(w) = &o.workspace {
        let files = here::pull_all(app, peer, o).await?;
        let bundle = files.iter().find(|(n, _)| n == work::BUNDLE).map(|(_, b)| b.as_slice());
        let put = work::put(app, &top, w, bundle, &o.ticket, from).await?;
        top = put.top;
        work = format!("Its work came with it: {}", put.said);
    }
    let cwd: PathBuf = match o.within.as_deref().filter(|w| !w.is_empty()) {
        Some(w) => {
            let inside = w.split('/').fold(top.clone(), |at, part| at.join(part));
            if inside.is_dir() { inside } else { top.clone() }
        }
        None => top.clone(),
    };
    let cwd = cwd.display().to_string();
    let conversation = a.conversation.clone().and_then(|c| serde_json::from_value(c).ok());
    let fresh = Fresh { cwd: cwd.clone(), tool: a.tool.clone(), account: a.account.clone(), settings: a.settings.clone(), conversation };
    let new = held::handoff::start_fresh(app, fresh).await?;
    let me = config::station(&app.cfg());
    {
        // called what it was called there, unless an agent here has that name
        let mut inner = app.change();
        if let Err(why) = inner.rename_agent(&new, &o.callsign) {
            log(format!("{}: handed off here, and keeps its own name ({why})", short_id(&new)));
        }
        inner.tell();
    }
    defined(app, &new, a.defined.as_deref(), a.tool.as_deref(), &a.settings, Some(&me)).await;
    let who = Subject { id: o.agent.clone(), callsign: o.callsign.clone(), harness: o.harness.clone(), cwd: o.cwd.clone(), defined: a.defined.clone() };
    if let Err(why) = held::handoff::begin(app, &new, &first_words(&who, Some(from), a.note.as_deref(), &a.said, &work)).await {
        held::handoff::let_go(app, &new).await;
        return Err(format!("The new session started here but could not be told to carry on ({}).", why.trim_end_matches('.')));
    }
    say(app, &new, format!("Handed off here from {from}."));
    let callsign = app.read().find(&new).map(|s| s.callsign.text()).unwrap_or_else(|| o.callsign.clone());
    log(format!("{}: work handed off here in a new session ({})", tag(&peer.pair()), short_id(&new)));
    let shown = app.read().disk.shown(Path::new(&cwd));
    Ok(Arrived::Here { agent: new, callsign, folder: shown })
}
