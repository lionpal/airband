//! His answer to a request for leave, or to a question an agent's tool put to him, said in reply to it.
use super::*;

/// What `re` is, as far as permission goes.
pub(in crate::tower) enum Leave {
    /// Not a request for leave: an ordinary message, or a question of the agent's (whatever he says to that
    /// is its answer).
    No,
    /// A request for leave the harness is still waiting on.
    Waiting,
    /// A request for leave that is over: answered, withdrawn, replaced by a newer one, or from before the
    /// tower last started. Nothing he says to it now allows or refuses anything, and nothing is passed on.
    Over,
}

/// Is what he just said a reply to a request for leave, and does that request still wait? A request whose
/// harness has stopped asking after it is closed here, so he is never told "Allowed" about one nobody will
/// collect.
pub(in crate::tower) fn asked_leave(app: &App, re: Option<&str>) -> Leave {
    let mut inner = app.change();
    let Some(entry) = re else { return Leave::No };
    if !inner.log.iter().any(|e| e.id == entry && e.leave.is_some()) {
        return Leave::No;
    }
    match inner.permits.iter().find(|(_, p)| p.entry == entry && p.decided.is_none()).map(|(id, p)| (id.clone(), p.live())) {
        Some((_, true)) => Leave::Waiting,
        Some((id, false)) => {
            let ended = inner.permits[&id].unwaited();
            inner.close_permit(&id, ended);
            Leave::Over
        }
        None => Leave::Over,
    }
}

/// His answer to a request, said in reply to it. `verdict` is what his words came to for a request for leave:
/// yes, no, or (None) his own words that are not a yes, which refuse it and go back as the reason. `said` is the
/// id the radio sent his answer under: his line in the chat takes it. `picks` are the places of the answers he
/// picked of a question that takes several (`Utterance::picks`). `on` is the kind of client he answered on, when
/// it said ([`client_kind`]): every radio's line says where it was answered.
#[allow(clippy::too_many_arguments)]
pub(in crate::tower) fn answer(app: &App, text: &str, said: &str, re: Option<&str>, verdict: Option<bool>, always: bool, picks: &[u32], on: Option<airband_core::join::ClientKind>) -> Option<Reply> {
    let say = |s: &str| Some(reply(s, false));
    let mut inner = app.change();
    let waiting = |p: &Permit| p.decided.is_none();
    let on_question = re.and_then(|r| inner.permits.iter().find(|(_, p)| p.entry == r && waiting(p)).map(|(id, _)| id.clone()));
    let id = on_question?;
    let question = inner.permits[&id].question.is_some();
    // to a question of the agent's, whatever he says is the answer
    let (allow, reason) = match verdict.filter(|_| !question) {
        Some(allow) => (allow, String::new()),
        None => (false, text.trim().to_string()),
    };
    let (agent_id, entry, asker) = (inner.permits[&id].agent_id.clone(), inner.permits[&id].entry.clone(), inner.permits[&id].asker.clone());
    let picked = if inner.permits[&id].multiple { picked(inner.log.iter().find(|e| e.id == entry).map(|e| e.options.as_slice()).unwrap_or_default(), picks) } else { Vec::new() };
    // from now on only where its tool offered that, and only for a yes
    let always = always && allow && inner.permits[&id].always.is_some();
    inner.close_permit(&id, Ended::Answered { allow, reason: reason.clone(), picked, on });
    if let Some(Some(d)) = inner.permits.get_mut(&id).map(|p| p.decided.as_mut()) {
        d.always = always;
    }
    // a request to start an agent for another computer's has no agent here yet: his answer is to the request.
    // An `ask_user` question leaves `agent_id` empty on the permit so it survives turn/session transitions,
    // while its log entry carries the asking agent (matching `entries.rs`); resolve it here so the reply stays
    // attached to that agent's chat.
    let target_agent = if agent_id.is_empty() {
        inner.log.iter().rev().find(|e| e.id == entry).and_then(|e| e.agent.clone())
    } else {
        Some(agent_id.clone())
    };
    let session = target_agent.as_deref().and_then(|a| inner.find(a)).cloned();
    if session.is_none() && asker.is_none() {
        return say("That agent has gone.");
    }
    let to: Vec<Session> = session.into_iter().collect();
    let about = to.first().map_or_else(|| format!("start request {}", short_id(&id)), |s| short_id(&s.agent.id).to_string());
    log(format!("← radio: {} characters → {about} is {} {}", text.chars().count(), if question { "answered" } else if always { "allowed from now on" } else if allow { "allowed" } else { "refused" }, if reason.is_empty() || question { String::new() } else { "with a reason".into() }));
    let shown = if always { airband_core::radio::ALWAYS_ALLOW.to_string() } else if allow { ALLOW.to_string() } else if reason.is_empty() { DENY.into() } else { reason };
    // under the id the radio sent it with, as any line of his: the radio shows it as on its way until the chat
    // has that id, and would otherwise show his answer twice
    let line = inner.his_line_id(said);
    inner.record(Entry::his(line, &to, shown));
    inner.touch(&entry);
    // his answer was taken as he gave it, and is in the chat as his own line: the words only confirm it
    let effect = if question { Effect::Answered } else { Effect::Leave { allow } };
    say(&if question { Say::SentToIt } else { Say::Answered { allow } }.said()).map(|r| Reply { came: airband_core::radio::Came::Done, effect: Some(Box::new(effect)), ..r })
}

/// The answers he picked, by their places among those a question offered: in the order it offered them, each
/// once. Nothing when any place is not one it offered: his words are then the answer, as they are for anything
/// else he says to it.
pub(super) fn picked(offered: &[String], picks: &[u32]) -> Vec<String> {
    let mut places: Vec<u32> = picks.to_vec();
    places.sort_unstable();
    places.dedup();
    places.iter().map(|&at| offered.get(at as usize).cloned()).collect::<Option<Vec<_>>>().unwrap_or_default()
}

/// The kind of client the radio `radio` is (a phone, a Mac, a PC), as it said when it was paired. Nothing for a
/// radio this computer has no pairing for, or one that did not say.
pub(in crate::tower) fn client_kind(cfg: &Config, radio: &str) -> Option<airband_core::join::ClientKind> {
    let pairing = cfg.pairings.iter().find(|p| crate::tower::push::channel_of(p).as_deref() == Some(radio))?;
    cfg.clients.get(&pairing.name)?.kind
}
