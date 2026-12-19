//! Another of his computers asks for one of the agents here: offered only while he lets this computer give
//! sessions away (`peers_move`), and only one between turns that the tower can end. What is offered is read once,
//! whole, as the offer is made; what is pulled is that. The agent ends here only when the other computer says it
//! carries it on, and only if it did nothing since: until then nothing here has changed.
use super::*;
use airband_core::peer::moving::{Ask, EndAsk, Ended, Offer, Offered, PartAnswer, PartAsk, Refused, at};
use airband_core::radio::wire::Endpoint;
use airband_core::relay::Call;

/// This computer, as a refusal names it in its own chat.
const HERE: &str = "this computer";

/// The answer to a call on one of a move's routes, or nothing when it is on none of them.
pub(in crate::tower) async fn answer(app: &Arc<App>, pair: &str, call: &Call) -> Option<Value> {
    let route = (call.method, call.path.as_str());
    let is = |m, p| route == (m, p);
    let body = call.body.clone();
    let answer = if is(<at::Move as Endpoint>::METHOD, <at::Move as Endpoint>::PATH) {
        let offer = match serde_json::from_value::<Ask>(body) {
            Ok(ask) => offer(app, pair, ask).await,
            Err(_) => Offer::Refused { why: Refused::NoSuchAgent { names: Vec::new() } },
        };
        serde_json::to_value(offer)
    } else if is(<at::Part as Endpoint>::METHOD, <at::Part as Endpoint>::PATH) {
        let part = match serde_json::from_value::<PartAsk>(body) {
            Ok(ask) => part(app, pair, &ask),
            Err(_) => PartAnswer::Refused { why: Refused::NoTicket },
        };
        serde_json::to_value(part)
    } else if is(<at::End as Endpoint>::METHOD, <at::End as Endpoint>::PATH) {
        let ended = match serde_json::from_value::<EndAsk>(body) {
            Ok(ask) => end(app, pair, ask).await,
            Err(_) => Ended::Refused { why: Refused::NoTicket },
        };
        serde_json::to_value(ended)
    } else if is(<at::Handoff as Endpoint>::METHOD, <at::Handoff as Endpoint>::PATH) {
        let arrived = match serde_json::from_value::<airband_core::peer::moving::Arriving>(body) {
            Ok(arriving) => handoff::arrive(app, pair, arriving).await,
            Err(_) => airband_core::peer::moving::Arrived::NotHere { why: "It came in a way this computer can't read. Update airband on both.".into() },
        };
        serde_json::to_value(arrived)
    } else {
        return None;
    };
    Some(answer.unwrap_or_default())
}

/// Which agent here the other computer named: by its id, or as an agent names one (`inbound::find`). A team
/// with no agent in it names none.
fn named(inner: &Inner, named: &str) -> Result<String, Refused> {
    if let Some(s) = inner.find(named) {
        return Ok(s.agent.id.clone());
    }
    match inbound::find(inner, named) {
        inbound::Found::Agent(id) => Ok(id),
        inbound::Found::Refused(peer::Refused::Several { names }) => Err(Refused::Several { names }),
        _ => Err(Refused::NoSuchAgent { names: inner.sessions.iter().filter(|s| !s.archived).map(|s| inner.called(s).shown).collect() }),
    }
}

/// Whether the tower can end this agent here: one it holds, or one whose process it knows.
fn endable(s: &Session) -> bool {
    s.agent.deliver == Some(Deliver::Held) || s.agent.pid.is_some()
}

/// What the other computer is called here.
fn called(app: &Arc<App>, pair: &str) -> String {
    app.cfg().peers.iter().find(|p| p.pair() == pair).map(|p| p.name.clone()).unwrap_or_else(|| "your other computer".into())
}

/// Say in an agent's chat that it did not move, and why: he may have asked from his phone, and hears of it
/// nowhere else. A report, not chatter: every chat leaves chatter out, and this answers what he asked.
fn stayed(app: &Arc<App>, session: &Session, to: &str, why: &str) {
    let mut inner = app.change();
    let said = format!("Didn't move to {to}: {why}");
    inner.record(Entry { short: Some(said.clone()), ..Entry::said(config::random_hex(8), session, Some(Kind::Report), said) });
    inner.tell();
}

async fn offer(app: &Arc<App>, pair: &str, ask: Ask) -> Offer {
    let found = {
        let inner = app.read();
        named(&inner, &ask.agent).map(|id| inner.find(&id).cloned())
    };
    let to = called(app, pair);
    // an agent named is told why it stayed; a name that is no agent here is only refused
    let refused = |why: Refused, session: Option<&Session>| {
        log(format!("{}: did not offer a session ({why:?})", tag(pair)));
        if let Some(s) = session {
            stayed(app, s, &to, &why.said(HERE));
        }
        Offer::Refused { why }
    };
    let session = match found {
        Ok(Some(s)) => s,
        Ok(None) => return refused(Refused::NoSuchAgent { names: Vec::new() }, None),
        Err(why) => return refused(if app.cfg().peers_move { why } else { Refused::Off }, None),
    };
    if !app.cfg().peers_move {
        return refused(Refused::Off, Some(&session));
    }
    let refused = |why: Refused| refused(why, Some(&session));
    let id = session.agent.id.clone();
    if !session.waiting {
        return refused(Refused::Busy);
    }
    if !endable(&session) {
        return refused(Refused::CannotEnd);
    }
    let Some(moves) = crate::adapters::moves(&session.agent.harness) else { return refused(Refused::CannotMove { harness: session.agent.harness.clone() }) };
    let Some(cwd) = session.agent.cwd.clone() else { return refused(Refused::Unreadable) };
    let ticket = airband_core::encode::random_hex(16);
    // one offer of an agent at a time, and a few from one computer
    let room = app.peers.with(|st| {
        st.let_old_offers_go(now_ms());
        if st.away.values().any(|a| a.agent == id) {
            return Err(Refused::Moving);
        }
        if st.away.values().filter(|a| a.pair == pair).count() >= STANDING_MOST {
            return Err(Refused::Moving);
        }
        // held for it while its files are read, so a second ask waits its turn
        st.away.insert(ticket.clone(), Away { pair: pair.into(), agent: id.clone(), made: now_ms(), files: Vec::new(), bundle: None });
        Ok(())
    });
    if let Err(why) = room {
        return refused(why);
    }
    let made = make_offer(app, &session, moves, &cwd, &ticket, ask.workspace).await;
    match made {
        Ok((offered, files, bundle)) => {
            log(format!("{}: offered agent {} ({} files, {} bytes, work {})", tag(pair), short_id(&id), offered.files.len(), offered.bytes(), offered.workspace.is_some()));
            app.peers.with(|st| {
                if let Some(a) = st.away.get_mut(&ticket) {
                    a.files = files;
                    a.bundle = bundle;
                }
            });
            Offer::Offered(Box::new(offered))
        }
        Err(why) => {
            app.peers.with(|st| st.away.remove(&ticket));
            refused(why)
        }
    }
}

type Made = (Offered, Vec<(String, Vec<u8>)>, Option<Vec<u8>>);

async fn make_offer(app: &Arc<App>, session: &Session, moves: &'static crate::adapters::Moves, cwd: &str, ticket: &str, workspace: bool) -> Result<Made, Refused> {
    let agent = session.agent.clone();
    let read = tokio::task::spawn_blocking(move || ((moves.files)(&agent), crate::adapters::ran(&agent))).await;
    let (moving, ran) = match read {
        Ok((Ok(m), ran)) => (m, ran),
        Ok((Err(why), _)) => {
            log(format!("a session's files could not be read: {why}"));
            return Err(Refused::Unreadable);
        }
        Err(_) => return Err(Refused::Unreadable),
    };
    let (project, top) = {
        let inner = app.read();
        (inner.disk.project_key(cwd), work::top_of(std::path::Path::new(cwd)))
    };
    let within = top.as_deref().and_then(|t| work::within(t, std::path::Path::new(cwd)));
    let (workspace, bundle) = if workspace {
        let (w, b) = work::pack(app, cwd, ticket).await.map_err(|why| Refused::NoWorkspace { why })?;
        (Some(w), b)
    } else {
        (None, None)
    };
    let offered = Offered {
        ticket: ticket.into(),
        agent: session.agent.id.clone(),
        session: moving.session.clone(),
        harness: session.agent.harness.clone(),
        callsign: session.callsign.text(),
        cwd: cwd.into(),
        project,
        within,
        ran: ran_said(&ran),
        files: packed(&moving.files),
        workspace,
    };
    match offered.fits() {
        Ok(()) => Ok((offered, moving.files, bundle)),
        Err(moving::Unfit::TooLarge | moving::Unfit::TooMany) => Err(Refused::TooLarge { bytes: offered.bytes() }),
        Err(unfit) => {
            log(format!("a session's files cannot be moved as they are ({unfit:?})"));
            Err(Refused::Unreadable)
        }
    }
}

fn part(app: &Arc<App>, pair: &str, ask: &PartAsk) -> PartAnswer {
    app.peers.with(|st| {
        st.let_old_offers_go(now_ms());
        let Some(a) = st.away.get(&ask.ticket).filter(|a| a.pair == pair) else { return PartAnswer::Refused { why: Refused::NoTicket } };
        match file_of(a, &ask.file).and_then(|bytes| moving::part_of(bytes, ask.at)) {
            Some(part) => PartAnswer::Bytes { data: airband_core::encode::base64(part) },
            None => PartAnswer::Refused { why: Refused::NoTicket },
        }
    })
}

async fn end(app: &Arc<App>, pair: &str, ask: EndAsk) -> Ended {
    // taken out whatever comes of it: an offer is ended once
    let away = app.peers.with(|st| {
        st.let_old_offers_go(now_ms());
        match st.away.get(&ask.ticket) {
            Some(a) if a.pair == pair => st.away.remove(&ask.ticket),
            _ => None,
        }
    });
    let Some(away) = away else { return Ended::Refused { why: Refused::NoTicket } };
    let to = called(app, pair);
    let session = app.read().find(&away.agent).cloned();
    if !ask.done {
        log(format!("{}: let an offer of agent {} go", tag(pair), short_id(&away.agent)));
        if let (Some(s), Some(why)) = (&session, &ask.why) {
            stayed(app, s, &to, why);
        }
        return Ended::LetGo;
    }
    let refused = |why: Refused| {
        log(format!("{}: agent {} did not move ({why:?})", tag(pair), short_id(&away.agent)));
        if let Some(s) = &session {
            stayed(app, s, &to, &why.said(HERE));
        }
        Ended::Refused { why }
    };
    let Some(session) = session.clone() else { return refused(Refused::NoSuchAgent { names: Vec::new() }) };
    if !session.waiting {
        return refused(Refused::Changed);
    }
    // it is ended only as it was offered: read again, its files are the same
    let Some(moves) = crate::adapters::moves(&session.agent.harness) else { return refused(Refused::CannotMove { harness: session.agent.harness.clone() }) };
    let agent = session.agent.clone();
    let now = tokio::task::spawn_blocking(move || (moves.files)(&agent)).await;
    match now {
        Ok(Ok(m)) if m.files == away.files => {}
        _ => return refused(Refused::Changed),
    }
    let ended = match (&session.agent.deliver, session.agent.pid) {
        (Some(Deliver::Held), _) => held::end(app, &away.agent).await,
        (_, Some(pid)) => edges::procs::end_and_wait(&*app.procs, pid).await.is_ok(),
        _ => false,
    };
    if !ended {
        return refused(Refused::CannotEnd);
    }
    {
        let mut inner = app.change();
        let said = format!("Moved to {to}.");
        inner.record(Entry { short: Some(said.clone()), ..Entry::said(config::random_hex(8), &session, Some(Kind::Report), said) });
        inner.tell();
    }
    log(format!("{}: agent {} moved there", tag(pair), short_id(&away.agent)));
    Ended::Ended
}
