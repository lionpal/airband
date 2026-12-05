//! "Who is that for?" on his phone. The tower could not tell which agent words of his were for, holds them, and
//! asks him back in its answer. That answer reaches him in the app; when he is not in front of it (the app put
//! away while a model worked out who the words were for), the phone that said them is woken with the question,
//! its candidates and his words, sealed like every notification. He answers it as he would in the app, and the
//! tower sends the words it holds once. When the question is settled, the notification stays in his history; an
//! answer from it then sends nothing and says why (`StaleAnswer`).
use super::*;
use airband_core::ids::QuestionId;
use airband_core::radio::{Candidate, WhoFor};

/// The longest the tower waits for its answer to be in the feed of the radio that said the words. The answer is
/// written down first, which is quick; one not there by then has not reached him, and he is woken.
const SETTLING: Duration = Duration::from_secs(30);
/// How much of his words a notification carries: the opening, and the rest is held on the computer.
const WORDS_MOST: usize = 400;

/// What came of considering waking his phone to ask who his words are for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tower) enum Considered {
    Woken,
    /// He has the answer in front of him, for this reason.
    NotWoken(NotWoken),
    /// He settled the question before it was sent.
    SettledFirst,
}

/// The words he said from `radio` as `utterance` are held under `question`, and he is asked who they are for,
/// among `options` in the order the tower ranks them. His phone is woken with the question unless he has the
/// answer in front of him: the app is showing the chat and has asked for what follows it (as for a line, see
/// [`GRACE`]), or he is on a call, which reads it out. Once.
pub(in crate::tower) fn who_for(app: &Arc<App>, radio: &str, utterance: &str, question: &QuestionId, words: &str, options: &[Session]) {
    let Some(targets) = crate::lock::held(&app.push.targets).get(radio).cloned() else { return };
    let note = who_for_notice(&app.read(), &config::station(&app.cfg()), question, words, options);
    let (app, radio, utterance, question) = (app.clone(), radio.to_string(), utterance.to_string(), question.clone());
    app.clone().tasks.now("a who-is-that-for notification", async move {
        let considered = ask(&app, &radio, &utterance, &question, note, targets).await;
        #[cfg(test)]
        crate::lock::held(&app.push.who_for).push((question, considered));
        #[cfg(not(test))]
        let _ = considered;
    });
}

/// Wake the radio with the question, unless he has the answer in front of him or has settled it already.
async fn ask(app: &Arc<App>, radio: &str, utterance: &str, question: &QuestionId, note: Notice, targets: Vec<PushTarget>) -> Considered {
    let mut changes = app.watch_changes();
    // the change count the answer was put in his feed at
    let until = tokio::time::Instant::now() + SETTLING;
    let rev = loop {
        if let Some(rev) = app.read().settled_at(radio, utterance) {
            break Some(rev);
        }
        if tokio::time::timeout_at(until, changes.changed()).await.is_err() {
            break None;
        }
    };
    // a radio that says it shows the chat and has not yet asked past the answer is waited for, as for a line
    if let Some(rev) = rev {
        let until = tokio::time::Instant::now() + GRACE;
        while may_ask(app.read().calls.get(radio), rev) {
            if tokio::time::timeout_at(until, changes.changed()).await.is_err() {
                break;
            }
        }
    }
    let tag = radio_tag(radio);
    {
        let inner = app.read();
        let call = inner.calls.get(radio);
        if !call.is_some_and(|c| c.asked_for(Some(question.as_str())).is_some()) {
            log(format!("push: question {question} was settled before {tag} was woken for it; not woken"));
            return Considered::SettledFirst;
        }
        match rev.map(|rev| wake(call, rev, false)) {
            Some(Err(NotWoken::HasIt)) => {
                log(format!("push: {tag} has the answer asking who for on screen; not woken"));
                return Considered::NotWoken(NotWoken::HasIt);
            }
            Some(Err(NotWoken::OnCall)) => {
                log(format!("push: {tag} is on a call, which reads out the question who for; not woken"));
                return Considered::NotWoken(NotWoken::OnCall);
            }
            Some(Ok(())) => {}
            None => log(format!("push: the answer asking who for was not in {tag}'s feed after {} s; woken", SETTLING.as_secs())),
        }
        // written down before it is sent: a question settled while it is on its way is let go once it is
        shown(app, question.as_str(), vec![radio.to_string()], now_ms(), 0);
    }
    let (app_, radio_) = (app.clone(), radio.to_string());
    tokio::task::spawn_blocking(move || send(&app_, &radio_, &targets, Pushed::Show { notice: note })).await.ok();
    settle(app, question.as_str()).await;
    Considered::Woken
}

/// The notification that asks him who his words are for: the question in words, for a phone that does not read
/// `who_for`, and as data.
pub(super) fn who_for_notice(inner: &Inner, station: &str, question: &QuestionId, words: &str, options: &[Session]) -> Notice {
    let said: Vec<String> = options.iter().map(|s| inner.called(s).said).collect();
    let candidates = options.iter().map(|s| Candidate { agent: s.agent.id.as_str().into(), name: inner.called(s).shown, badge: s.callsign.badge(), computer: station.into() }).collect();
    let cut = words.chars().count() > WORDS_MOST;
    let who_for = WhoFor { held: question.clone(), words: airband_core::prose::cut(words, WORDS_MOST), cut, candidates };
    Notice { id: question.to_string(), station: station.into(), text: Say::WhoFor(&said).said(), who_for: Some(who_for), asking: Some(super::asking_now(inner)), ..Notice::default() }
}

/// A "Who is that for?" is settled: the notification that asked it, if one did, stays where it is, and is no
/// longer counted as shown.
pub(in crate::tower) fn who_for_settled(inner: &mut Inner, question: &QuestionId) {
    inner.ended.push(question.to_string());
}
