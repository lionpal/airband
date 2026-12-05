//! Sending a notification: sealed with the pairing's keys and handed to the relay, for each of a radio's
//! addresses, and what the relay said of it.
use super::*;

/// Seal one notification for one radio and ask the relay to pass it to each of that radio's addresses, under
/// its line's tag.
pub(super) fn send(app: &App, radio: &str, targets: &[PushTarget], pushed: Pushed) {
    let cfg = app.cfg();
    // only a radio paired through a relay can be woken: the relay is what holds the push service's key
    let (Some(relay), Some(pairing)) = (cfg.relay.clone(), cfg.pairings.iter().find(|p| channel_of(p).as_deref() == Some(radio))) else { return };
    let Ok(keys) = Keys::derive(&pairing.secret) else { return };
    let what = match &pushed {
        // never sent by this tower: what an older one sent to take a notification down
        Pushed::Withdraw { id, .. } => format!("line {id} (no longer news)"),
        Pushed::Count { asking } => format!("its badge ({asking} agents waiting here), in the background"),
        Pushed::Show { notice: n } if n.who_for.is_some() => format!("question {} (who the words are for)", n.id),
        Pushed::Show { notice: n } => format!("line {} ({}{})", n.id, if n.permission { "permission" } else if n.kind == Some(Kind::NeedsYou) { "question" } else { "report" }, if n.replacing { ", in newer words, quietly in place of the one shown" } else { "" }),
    };
    let (line, asking) = (pushed.line().map(String::from), pushed.asking());
    let record = |came: super::super::status::Pushed| app.trail.pushed(super::super::status::PushAsked { radio: radio.to_string(), line: line.clone(), came });
    let Some(asks) = requests(&keys, pushed, targets) else {
        record(super::super::status::Pushed::TooLong);
        return log(format!("push: {what} is too long to send to {}", radio_tag(radio)));
    };
    #[cfg(test)]
    crate::lock::held(&app.push.asked).extend(asks.iter().map(|a| (radio.to_string(), a.clone())));
    let client = airband_io::http::Client::new(PUSH_WITHIN);
    let mut any_sent = false;
    for (target, ask) in targets.iter().zip(asks) {
        let res = client.send(airband_io::http::Ask::post(keys.to(&relay, Route::Push)).header("authorization", keys.as_tower()).json(&ask));
        use super::super::status::Pushed as Came;
        let (came, outcome) = match res {
            Err(e) => (Came::Unreached, format!("the relay could not be reached ({e})")),
            Ok(mut res) => {
                let status = res.status().as_u16();
                // what the relay says, typed
                match res.body_mut().read_json::<PushAnswer>() {
                    Ok(PushAnswer::Sent) => (Came::Sent, "sent".into()),
                    Ok(PushAnswer::NotSent(NotPushed::Gone)) => {
                        let mut all = crate::lock::held(&app.push.targets);
                        if let Some(mine) = all.get_mut(radio) {
                            mine.retain(|t| t != target);
                            if mine.is_empty() {
                                all.remove(radio);
                            }
                        }
                        app.push.keep_targets(&all);
                        (Came::Gone, format!("{}; forgotten", NotPushed::Gone))
                    }
                    Ok(PushAnswer::NotSent(why)) => (Came::NotSent { why }, format!("not sent: {why}")),
                    // no answer of the push route's shape: what the status says, and nothing more is claimed
                    Ok(PushAnswer::Unsaid) => (Came::Unsaid, format!("the relay answered {status} with no word on whether it was sent")),
                    Err(_) => (Came::Unsaid, format!("the relay answered {:?} with no push answer", crate::tower::RelaySaid::of(status))),
                }
            }
        };
        any_sent |= matches!(came, Came::Sent);
        record(came);
        log(format!("push: asked the relay to wake {} for {what}: {outcome}", radio_tag(radio)));
    }
    // what its icon badge shows now
    if let (true, Some(asking)) = (any_sent, asking) {
        badge::told(app, radio, asking);
    }
}

/// How long the relay has to take one push.
const PUSH_WITHIN: Duration = Duration::from_secs(20);
/// A notification too long for one push keeps this part of its words at each cut (two thirds), and is not sent
/// once fewer than `SHORTEST` characters would be left.
const CUT_KEEPS: (usize, usize) = (2, 3);
const SHORTEST: usize = 20;
/// His words in a question are cut no shorter than this, so he still knows which words they were.
const WORDS_SHORTEST: usize = 30;

/// What the relay is asked to pass on to each of these addresses: the notification sealed with the pairing's key,
/// kept under its line's tag. Nothing for one that will not fit in a push however much of its words are cut.
pub(super) fn requests(keys: &Keys, mut pushed: Pushed, targets: &[PushTarget]) -> Option<Vec<PushRequest>> {
    let sealed = loop {
        let sealed = keys.seal(Direction::Push, &serde_json::to_vec(&pushed).unwrap());
        if sealed.len() <= PUSH_MOST {
            break sealed;
        }
        // too long for one push: he gets the opening, and the rest when he opens it
        let Pushed::Show { notice: note } = &mut pushed else { return None };
        // his words a question carries are cut before the question is
        if let Some(who_for) = note.who_for.as_mut().filter(|w| w.words.chars().count() >= WORDS_SHORTEST) {
            let keep = who_for.words.chars().count() * CUT_KEEPS.0 / CUT_KEEPS.1;
            who_for.words = airband_core::prose::cut(&who_for.words, keep);
            who_for.cut = true;
            continue;
        }
        let keep = note.text.chars().count() * CUT_KEEPS.0 / CUT_KEEPS.1;
        if keep < SHORTEST {
            return None;
        }
        note.text = airband_core::prose::cut(&note.text, keep);
        // cut: never an Allow under part of a command, and still a request for leave
        note.cut |= note.permission;
    };
    let sealed = airband_core::encode::base64(&sealed);
    // every notification about a line is kept under its tag: newer words for it take its place
    let replaces = pushed.line().map(|line| keys.notice_tag(line));
    // Newer words in place of one shown are shown softly: he was woken for it once. A count is quiet: it goes to
    // the app in the background and nothing is shown for it, so no stand-in words can appear in his notifications.
    let (question, quiet, passive, until) = match &pushed {
        Pushed::Show { notice } => (notice.kind == Some(Kind::NeedsYou), false, notice.replacing, notice.until),
        Pushed::Count { .. } | Pushed::Withdraw { .. } => (false, true, false, None),
    };
    Some(targets.iter().map(|t| PushRequest { provider: t.provider, to: t.token.clone(), sealed: sealed.clone(), question, replaces: replaces.clone(), quiet, passive, until }).collect())
}

/// What a radio is called where he reads about it (the log, `airband status`): the name its pairing was given,
/// found by the channel the radio is known by; a radio that came with the tower's own token is known by its name.
pub(in crate::tower) fn radio_name(cfg: &Config, radio: &str) -> String {
    cfg.pairings.iter().find(|p| channel_of(p).as_deref() == Some(radio)).map_or_else(|| radio.to_string(), |p| p.name.clone())
}

/// A pairing's id as its radio is known by: the relay channel its secret gives. Nothing for one whose secret
/// gives no keys.
pub(in crate::tower) fn channel_of(pairing: &config::PairedRadio) -> Option<String> {
    Keys::derive(&pairing.secret).ok().map(|k| k.channel)
}
