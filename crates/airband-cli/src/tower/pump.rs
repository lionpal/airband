//! Call mode's queue: hand the radio one transmission at a time, what needs him first, and never what is routine.
use super::*;

/// How many lines waiting to be read out are given a short version at once.
const SHORTENED_AT_ONCE: usize = 6;
/// How long after he last heard an unanswered question it is put to him again, by how many times it has been
/// offered: ten minutes, then half an hour, then every hour.
const REMIND_AFTER: [Duration; 3] = [Duration::from_secs(600), Duration::from_secs(1800), Duration::from_secs(3600)];

pub(super) async fn pump_loop(app: Arc<App>) {
    loop {
        app.kick.notified().await;
        pump(&app).await;
    }
}

pub(super) async fn pump(app: &Arc<App>) {
    let todo: Vec<String> = {
        let inner = app.read();
        if inner.free_radio().is_none() {
            return;
        }
        // what waits to be read out and has no short version yet; one being made already is left to that
        inner.unheard().filter(|e| e.short.is_none() && !inner.judging.contains(&e.id)).take(SHORTENED_AT_ONCE).map(|e| e.id.clone()).collect()
    };
    // all of them, so a blocking question further back can jump the queue; what is not worth his ears leaves the
    // queue as it is judged, and stays in the chat, dimmed; a radio on a call hears it, and another that is
    // neither on a call nor showing the chat is woken
    judge_marked(app, todo, usize::MAX).await;
    let mut inner = app.change();
    // what was just read is written down when this is let go, whatever follows
    // read out under what its agent is called now, or was called when it said it, if it has gone
    let ready: Vec<Entry> = inner.log.iter().filter(|e| e.aloud == Aloud::Waiting && e.short.is_some()).cloned().collect();
    // one transmission goes to one radio: whichever is on a call and free
    let Some(radio) = inner.free_radio() else { return };
    let Some(next) = ready.iter().min_by_key(|e| airband_core::radio::rules::reading_order(e.kind, e.at)) else {
        // a reminder is a matter of the call, which is not kept
        return remind(app, &mut inner, &radio);
    };
    let waiting = inner.unheard().count() as u32 - 1;
    let t = transmission(&inner, next, next.kind.unwrap_or(Kind::Unjudged), waiting);
    // the line by its id and length: what agents say is never written in the log
    log(format!("→ {}: ({:?}) line {} ({} characters)", radio_tag(&radio), t.kind, t.id, t.say.chars().count()));
    inner.set_aloud(&next.id, Aloud::Handed { radio: radio.clone(), at: now_ms() });
    transmit(app, &mut inner, &radio, t);
}

/// What is read out for a line: who said it, then the line in the very words the chat shows and its
/// notification says. Nothing else is added and nothing is said in their place. A line read again as a
/// reminder, and a question read to him before he answers it, are read in these words too.
pub(super) fn aloud_line(inner: &Inner, e: &Entry) -> String {
    let asked = aloud_parts(inner, e);
    airband_core::radio::rules::aloud(&asked.from, &asked.words)
}

/// The two parts [`aloud_line`] puts together: who said the line, and the line. A request for leave is said
/// by the opening of what it asks ([`said_short`]): a command of nine lines read out whole is noise, and the
/// whole of it is on the card in front of him.
pub(super) fn aloud_parts(inner: &Inner, e: &Entry) -> airband_core::radio::wire::Asked {
    let words = if e.leave.is_some() { said_short(&e.line()) } else { e.line() };
    airband_core::radio::wire::Asked { from: inner.sender_name(e), words }
}

/// How much of a command, a path or anything else in backticks is said aloud, in characters.
const SAID_OF_CODE: usize = 40;

/// A line with what is in its backticks said by its opening: the first line of each, cut after a whole word to
/// [`SAID_OF_CODE`] characters, with "…" where there is more; the backticks themselves are not said. The words
/// around them stay as they are. A backtick with no partner is left as it stands.
fn said_short(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        let Some(len) = rest[open + 1..].find('`') else { break };
        out.push_str(&rest[..open]);
        let code = &rest[open + 1..open + 1 + len];
        let first = code.lines().next().unwrap_or_default().trim_end();
        let said = airband_core::prose::cut(first, SAID_OF_CODE);
        out.push_str(&said);
        if said == first && code.trim_end().len() > first.len() {
            out.push('\u{2026}');
        }
        rest = &rest[open + 1 + len + 1..];
        // cut, it ends on "…": the stop after it is not said again
        if out.ends_with('\u{2026}') {
            rest = rest.strip_prefix('.').unwrap_or(rest);
        }
    }
    out.push_str(rest);
    out
}

/// A line as a radio is handed it to read out: in its [`aloud_line`] words, whether it is news or a reminder.
pub(super) fn transmission(inner: &Inner, e: &Entry, kind: Kind, waiting: u32) -> Transmission {
    Transmission { id: e.id.as_str().into(), agent: said_by(e).into(), callsign: inner.sender_name(e), kind, say: aloud_line(inner, e), words: e.line(), waiting }
}

/// Who said a line, as a transmission names it: the agent's id, or the empty id the radio protocol gives
/// airband's own words (`Transmission::agent`). The one place that is decided.
fn said_by(e: &Entry) -> String {
    e.agent.clone().unwrap_or_default()
}

/// Hand a radio its next transmission. If it takes it and never says it is ready for another, it is assumed
/// free again after a while, and what it had goes back in the queue, so one radio that went quiet cannot
/// hold the queue or lose anything from it.
fn transmit(app: &Arc<App>, inner: &mut Inner, radio: &str, t: Transmission) {
    // the tower's own doing: it says nothing about whether the radio is there, so it is not taken as a sign of it
    let Some(call) = inner.calls.get_mut(radio) else { return };
    call.outbox = Some(t);
    call.handed = None;
    call.ready = false;
    call.epoch += 1;
    let (epoch, app, radio) = (call.epoch, app.clone(), radio.to_string());
    app.clone().tasks.now("a call not answered in time", async move {
        tokio::time::sleep(READY_TIMEOUT).await;
        let mut inner = app.change();
        // a radio whose call has been let go meanwhile is not called back: what it had goes back in the queue
        let Some(call) = inner.calls.get_mut(&radio) else {
            inner.give_back(&radio);
            inner.tell();
            return;
        };
        if call.epoch == epoch && !call.ready {
            log(format!("{} never said it was ready; carrying on", radio_tag(&radio)));
            call.ready = true;
            call.outbox = None;
            inner.give_back(&radio);
            inner.tell();
        }
    });
}

/// How long after he last heard an unanswered question it is put to him again: ten minutes, then half an hour,
/// then every hour.
fn remind_after(times_offered: u32) -> Duration {
    // for trying reminders without waiting ten minutes
    if let Some(secs) = crate::adapters::stand_in("AIRBAND_REMIND_SECONDS").and_then(|s| s.parse().ok()) {
        return Duration::from_secs(secs);
    }
    REMIND_AFTER[(times_offered.saturating_sub(1) as usize).min(REMIND_AFTER.len() - 1)]
}

/// Nothing new to say on the call. If someone has been waiting on him long enough, say so again.
fn remind(app: &Arc<App>, inner: &mut Inner, radio: &str) {
    let Some(e) = reminder(inner, radio) else { return };
    let t = transmission(inner, &e, Kind::NeedsYou, 0);
    log(format!("→ {}: (reminder) line {} ({} characters)", radio_tag(radio), t.id, t.say.chars().count()));
    transmit(app, inner, radio, t);
}

/// The open question this radio's call is owed a reminder of now, if any.
pub(super) fn reminder(inner: &mut Inner, radio: &str) -> Option<Entry> {
    let open = inner.open_ids();
    // reminders are only owed for what is still open; the rest is forgotten, so this never grows
    inner.offered.retain(|id, _| open.contains(id));
    // only what was asked since he joined: turning listening on does not play back the afternoon. What was
    // asked before is in the chat, still marked as waiting on him.
    let began = inner.calls.get(radio)?.began;
    inner.log.iter().find(|e| e.at >= began && open.contains(&e.id) && e.short.is_some() && inner.offered.get(&e.id).is_none_or(|o| o.last.elapsed() >= remind_after(o.times))).cloned()
}

#[cfg(test)]
mod said_short_tests {
    use super::said_short;

    #[test]
    fn what_a_request_asks_is_said_by_its_opening_and_the_words_around_it_stay() {
        assert_eq!(said_short("Wants to run `make`. Allow?"), "Wants to run make. Allow?");
        assert_eq!(said_short("Wants to run `cd ~/site && du -sh build\nrm -r build`. Allow?"), "Wants to run cd ~/site && du -sh build\u{2026} Allow?");
        let long = said_short("Wants to run `find ~/Companies/airband -maxdepth 4 -type d -name node_modules -prune -exec rm -rf {} +`. Allow?");
        assert!(long.starts_with("Wants to run find ~/Companies/airband") && long.ends_with("\u{2026} Allow?") && !long.contains('`'), "{long}");
        assert!(long.chars().count() < 70, "{long}");
        assert_eq!(said_short("Wants to edit `a.rs` and `b.rs`."), "Wants to edit a.rs and b.rs.");
        assert_eq!(said_short("A lone ` stays."), "A lone ` stays.");
    }
}
