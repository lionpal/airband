//! Waking his phone. When a message deserves it and his phone does not already have it in front of him, the
//! tower seals a notification with that phone's pairing key and asks the relay to hand it to the phone's push
//! service. The relay and the push service pass on bytes they cannot read.
//!
//! What deserves one: a line that is news, judged to need him or to be a report, a permission card, a question
//! a harness puts to him. Never chatter, a stall, or his own words. Not to a radio that has the chat open and has
//! it: such a radio asks for what follows a line as soon as it gets it, and that request is how the tower knows.
//! A report is not sent to a radio on a call either (it is read out there); something that needs him is,
//! because a call can be held, or quiet, or in his pocket with the screen off.
//!
//! One line, one notification, kept by the push service and the phone under the line's tag
//! (`Keys::notice_tag`), which says nothing of the line. The words are the line's as the chat shows them. Once
//! shown, a notification stays in his history: the tower never takes one down, whatever ends the line (heard, a
//! newer line from its agent, his answer, the request being over, or he has it on screen on another device). An
//! Allow or an answer given on one whose request is over does nothing, and he is told so (`permit::Leave::Over`).
//!
//! A line whose summary was not made in time for its notification (`judge::NOTICE_DEADLINE`) wakes him with
//! the message as written. When the summary comes, each phone still showing that notification and still news is
//! sent the line again in its new words, under the same tag, softly: it takes the place of the one shown without
//! a sound or a banner, and the phone shows nothing for it once he has put that one away (`Notice::replacing`).
//!
//! The icon badge counts the agents waiting on him; when fewer do, a phone is sent the new count alone, to its
//! app in the background, and nothing is shown for it (`badge`).
//!
//! Here: whom to wake for which line, and when. `send` seals and sends one; `ended` lets go of lines no longer
//! news.
//!
//! Nothing here knows which push service a phone uses: an address is a provider's name and a token, as the
//! phone gave them. The log says when a notification was asked for and what came back, and never an address or
//! a message's words.
use super::*;
use airband_core::radio::{Notice, PushTarget, Pushed, deserves_notice};
use airband_core::relay::{Direction, Keys, NotPushed, PUSH_MOST, PushAnswer, PushRequest, Route};

mod badge;
mod ended;
mod send;
#[cfg(test)]
mod tests;
mod who_for;
pub(super) use badge::badge_drops;
pub(super) use who_for::{who_for, who_for_settled};
pub(super) use send::{channel_of, radio_name};
use send::send;
#[cfg(test)]
use send::requests;
pub(super) use ended::{forget_ended, read_on};
#[cfg(test)]
use ended::forget_now;

/// The longest the tower waits for a radio that says it is showing the chat to ask for what follows a message
/// it was just handed. That request is the fact waited on: a radio that has it asks again at once (the phone's
/// follow loop does not pause after an answer), so it comes within one round trip through the relay. A radio
/// that does not ask by then is not showing it (its app was put away with the request open): it is woken.
/// With no radio saying it shows the chat, nothing is waited for.
///
/// The bound itself is a rule of this product, not a fact: a phone whose app is put away mid-request says
/// nothing more (iOS gives it no time to), so no fact ever says "not on screen" for it. Four seconds is a
/// round trip through the relay many times over; a radio slower than that to ask is woken, which costs him a
/// notification he did not need, never one he did.
const GRACE: Duration = Duration::from_secs(4);
/// A message older than this when its short version is made is history, not news.
const STALE_MS: u64 = airband_core::radio::NOTICE_STALE_MS;
/// How many addresses one pairing keeps: a pairing is one phone, and a phone's address changes now and then.
const ADDRESSES: usize = 3;
/// How many lines' notifications are remembered as shown. One stays until its line stops being news, which
/// every line does; this bounds what one that left the log meanwhile could hold.
const SHOWN_MOST: usize = 1000;

/// Where each paired radio can be woken, by the radio's id: its pairing's relay channel; and the lines each
/// was woken for that are still news, which may yet be sent again in newer words.
pub(super) struct Wake {
    /// Where what changes here is written.
    keeper: super::saver::Keeper,
    pub(super) targets: Mutex<BTreeMap<String, Vec<PushTarget>>>,
    /// The radios woken for each line still news, by the line's id. Kept across a restart, so a line whose
    /// summary comes after one is still sent again in it.
    shown: Mutex<BTreeMap<String, Woken>>,
    /// For each radio, the most agents its icon badge may show as waiting on him (`badge`): what the last
    /// notification it was sent said, or more if more have waited on him since.
    badges: Mutex<BTreeMap<String, u32>>,
    /// Every notification asked for, by radio, as the relay was handed it: what the tests look at.
    #[cfg(test)]
    pub(super) asked: Mutex<Vec<(String, PushRequest)>>,
    /// Each "Who is that for?" the tower considered waking a phone for, and what came of it: woken, not woken
    /// and why, or settled first. What the tests look at.
    #[cfg(test)]
    pub(super) who_for: Mutex<Vec<(airband_core::ids::QuestionId, who_for::Considered)>>,
}

/// The radios woken for one line.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Woken {
    pub(super) radios: Vec<String>,
    /// When it was shown, in milliseconds since 1970: the oldest go first past [`SHOWN_MOST`].
    pub(super) at: u64,
    /// Its notification is being sent.
    #[serde(skip)]
    sending: bool,
    /// It stopped being news, or is on no phone, while that was being sent: let go once it is.
    #[serde(skip)]
    over: bool,
    /// The line's change count as its notification last showed it.
    #[serde(default)]
    pub(super) rev: u64,
    /// The line has newer words than the notification on its way: sent again in them once that is sent.
    #[serde(skip)]
    changed: bool,
}

impl Wake {
    /// The addresses kept, each under its radio's channel.
    pub(super) fn load(store: &Store, keeper: super::saver::Keeper) -> Result<Wake, String> {
        Ok(Wake {
            keeper,
            targets: Mutex::new(store.push_targets()?),
            shown: Mutex::new(store.notified()?),
            badges: Mutex::default(),
            #[cfg(test)]
            asked: Mutex::default(),
            #[cfg(test)]
            who_for: Mutex::default(),
        })
    }
    /// Keep where each radio can be woken.
    fn keep_targets(&self, targets: &BTreeMap<String, Vec<PushTarget>>) {
        self.keeper.keep("push", targets);
    }
    /// Keep which lines' notifications are on a phone.
    fn keep_shown(&self, shown: &BTreeMap<String, Woken>) {
        self.keeper.keep("notified", shown);
    }
    /// Is there any phone to wake at all?
    pub(super) fn any(&self) -> bool {
        !crate::lock::held(&self.targets).is_empty()
    }
    /// Can a phone be woken now: one paired through the relay has said where it can be. Then a request for
    /// leave has someone to be put to even with no radio there, because that phone will be told of it.
    pub(super) fn can_wake(&self, cfg: &Config) -> bool {
        cfg.relay.is_some() && crate::lock::held(&self.targets).keys().any(|radio| cfg.pairings.iter().any(|p| channel_of(p).as_deref() == Some(radio.as_str())))
    }
}

/// A radio says where it can be woken, or (with no token) that it no longer can.
pub(super) fn register(app: &App, radio: &str, target: PushTarget) {
    // a service this tower does not know (a newer phone's) is never kept: no relay of its time could send to it
    if target.provider == airband_core::relay::PushService::Unknown {
        return;
    }
    if !(target.token.is_empty() || airband_core::relay::push_address(&target.token)) {
        return;
    }
    let mut targets = crate::lock::held(&app.push.targets);
    let mine = targets.entry(radio.to_string()).or_default();
    let before = mine.clone();
    if target.token.is_empty() {
        mine.retain(|t| t.provider != target.provider);
    } else if !mine.contains(&target) {
        mine.push(target);
        let extra = mine.len().saturating_sub(ADDRESSES);
        mine.drain(..extra);
    }
    if *mine != before {
        log(format!("push: {} {}", radio_tag(radio), if mine.is_empty() { "can no longer be woken" } else { "can be woken with a notification" }));
        if mine.is_empty() {
            targets.remove(radio);
        }
        app.push.keep_targets(&targets);
    }
}

/// Is this line news: an agent's, of a kind that deserves a notification, its short version made, and still to
/// be heard? One that a newer line, his answer or anything else took out of the reading queue is not. The feed
/// says this of each line (`Message::news`), so a radio's copy follows the notification's life.
pub(super) fn news(e: &Entry) -> bool {
    !e.his && e.agent.is_some() && e.short.is_some() && e.aloud.unheard() && deserves_notice(e.kind)
}

/// Does this line deserve a notification at all? Only while it is news, and not history already.
pub(super) fn deserves(e: &Entry, now_ms: u64) -> bool {
    news(e) && now_ms.saturating_sub(e.at) < STALE_MS
}

/// Why a radio is not woken for a line that deserves it, as the log says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotWoken {
    /// It asked for what follows the line while showing the chat.
    HasIt,
    /// It is on a call, which reads the report out.
    OnCall,
}

/// Whether to wake this radio for the line (as of change count `rev`), and why not. It has the line in front of
/// him when it asked for what follows it while showing the chat; a report is also had on a call, which reads it
/// out. Something that needs him is not taken as had because a call is on.
pub(super) fn wake(call: Option<&Call>, rev: u64, needs_him: bool) -> Result<(), NotWoken> {
    match call {
        Some(c) if c.has >= rev => Err(NotWoken::HasIt),
        Some(c) if !needs_him && c.connected() => Err(NotWoken::OnCall),
        _ => Ok(()),
    }
}

/// Is this radio saying it shows the chat without yet having asked for what follows the line? Then the tower
/// waits for it to ask (see [`GRACE`]).
fn may_ask(call: Option<&Call>, rev: u64) -> bool {
    call.is_some_and(|c| c.presence.showing_chat() && c.has < rev)
}

/// The notification for a line, as the phone will open it.
pub(super) fn notice(inner: &Inner, e: &Entry, station: &str) -> Notice {
    let m = inner.message(e);
    const MOST: usize = airband_core::radio::NOTICE_MOST;
    let text = airband_core::prose::cut(&m.text, MOST);
    // A request for leave that does not fit is still a request for leave, shown by its opening: it offers no
    // Allow from the lock screen. He opens it, reads all of what would run, and answers there.
    // A file transfer always needs the details on its card, even when the notification fits.
    let cut = m.permission && (m.secret_send.is_some() || m.text.chars().count() > MOST);
    // an agent waits on his answer to it: a request for leave or a question through its tool, not yet over
    let held = e.permit.as_ref().and_then(|id| inner.permits.get(id)).filter(|p| p.decided.is_none());
    Notice { id: m.id.into_string(), from: m.from, agent: m.agent.map(|a| a.into_string()), badge: m.badge, group: m.group, team: m.team, station: station.into(), text, kind: m.kind, options: if m.permission || m.multiple { Vec::new() } else { m.options }, permission: m.permission, cut, holding: held.is_some(), rev: m.rev, until: held.and_then(|p| p.until), replacing: false, state: agent_state(inner, e), who_for: None, asking: Some(asking_now(inner)) }
}

/// How many of the agents here wait on him now: what each notification carries for his phone's icon badge.
pub(super) fn asking_now(inner: &Inner) -> u32 {
    u32::try_from(inner.asking().len()).unwrap_or(u32::MAX)
}

/// What the line's agent is doing now, as the roster says it. Nothing for a line no agent on the roster said.
fn agent_state(inner: &Inner, e: &Entry) -> Option<airband_core::radio::AgentState> {
    let s = inner.sessions.iter().find(|s| e.agent.as_deref() == Some(s.agent.id.as_str()))?;
    Some(inner.state_of(s, &inner.open_ids()))
}

/// How many of the lines a notification was decided for are remembered: only what is recent can be new to them,
/// and the oldest is let go first.
const DECIDED_KEPT: usize = 4000;

/// The lines a notification has been decided for, so each is decided once: the newest [`DECIDED_KEPT`], the oldest
/// let go first. Never let go all at once, which would let a recent line be decided again.
#[derive(Default)]
pub(crate) struct Decided {
    ids: HashSet<String>,
    order: std::collections::VecDeque<String>,
}

impl Decided {
    /// Remember this line. False when it was already remembered.
    pub(crate) fn insert(&mut self, id: &str) -> bool {
        if !self.ids.insert(id.to_string()) {
            return false;
        }
        self.order.push_back(id.to_string());
        while self.order.len() > DECIDED_KEPT {
            if let Some(oldest) = self.order.pop_front() {
                self.ids.remove(&oldest);
            }
        }
        true
    }
    /// Forget this line: it may be decided again.
    pub(crate) fn remove(&mut self, id: &str) {
        if self.ids.remove(id) {
            self.order.retain(|o| o != id);
        }
    }
    #[cfg(test)]
    pub(crate) fn contains(&self, id: &str) -> bool {
        self.ids.contains(id)
    }
}

/// A line's short version has just been made, or a card was put to him: wake whichever phones should know.
/// Decided once: at once when no radio says it is showing the chat, else once each that does has asked for what
/// follows the line or [`GRACE`] has gone by.
pub(super) fn consider(app: &Arc<App>, inner: &mut Inner, id: &str) {
    // a line of an agent that reports to another goes to that one, never to him
    if crate::tower::engine::reporting::divert(app, inner, id) {
        return;
    }
    if !app.push.any() {
        return;
    }
    // (what agents say to each other wakes nobody, a question for him among it included: it waits in the chat)
    let Some(e) = inner.log.iter().find(|e| e.id == id).filter(|e| e.peer_turn != Some(PeerTurn::Between) && deserves(e, now_ms())) else { return };
    let rev = e.rev;
    if !inner.pushed.insert(id) {
        return;
    }
    let (app, id) = (app.clone(), id.to_string());
    app.clone().tasks.now("a notification", async move {
        let until = tokio::time::Instant::now() + GRACE;
        let mut changes = app.watch_changes();
        loop {
            let waiting = {
                let inner = app.read();
                let targets = crate::lock::held(&app.push.targets);
                targets.keys().any(|radio| may_ask(inner.calls.get(radio), rev))
            };
            if !waiting || tokio::time::timeout_at(until, changes.changed()).await.is_err() {
                break;
            }
        }
        let station = config::station(&app.cfg());
        let (note, to): (Notice, Vec<(String, Vec<PushTarget>)>) = {
            let inner = app.read();
            // a report from an agent he put away wakes nothing (one that asks him has been brought back)
            let Some(e) = inner.log.iter().find(|e| e.id == id).filter(|e| deserves(e, now_ms()) && !inner.is_archived(e.agent.as_deref()) && !inner.is_hidden(e.agent.as_deref())) else {
                return log(format!("push: line {id} stopped being news before it was sent; no notification"));
            };
            let needs_him = e.kind == Some(Kind::NeedsYou);
            let targets = crate::lock::held(&app.push.targets);
            let mut to = Vec::new();
            for (radio, t) in targets.iter() {
                match wake(inner.calls.get(radio), rev, needs_him) {
                    Ok(()) => to.push((radio.clone(), t.clone())),
                    Err(NotWoken::HasIt) => log(format!("push: {} has line {id} on screen; not woken", radio_tag(radio))),
                    Err(NotWoken::OnCall) => log(format!("push: {} is on a call, which reads line {id} out; not woken", radio_tag(radio))),
                }
            }
            let note = notice(&inner, e, &station);
            // written down before it is sent, under the lock its line stops being news under: an ending that
            // comes while it is on its way finds it, and waits for it to be sent
            if !to.is_empty() {
                shown(&app, &id, to.iter().map(|(r, _)| r.clone()).collect(), e.at, note.rev);
            }
            (note, to)
        };
        if to.is_empty() {
            return;
        }
        let pushed = Pushed::Show { notice: note };
        for (radio, targets) in to {
            let (app, pushed) = (app.clone(), pushed.clone());
            tokio::task::spawn_blocking(move || send(&app, &radio, &targets, pushed)).await.ok();
        }
        settle(&app, &id).await;
    });
}

/// A line's short version was made after he was woken with the message as written: each phone still showing
/// that notification is sent the line again in its new words, softly, in its place. Nothing for a line never
/// notified, one he has on screen (`read_on`), or one no longer news: he is never woken for it again.
pub(super) fn replace(app: &Arc<App>, inner: &Inner, id: &str) {
    let Some(e) = inner.log.iter().find(|e| e.id == id) else { return };
    {
        let mut shown = crate::lock::held(&app.push.shown);
        let Some(w) = shown.get_mut(id).filter(|w| !w.over && w.rev < e.rev) else { return };
        if !e.aloud.unheard() {
            return;
        }
        // one still on its way is sent again once it is there
        if w.sending {
            w.changed = true;
            return;
        }
        w.sending = true;
    }
    let (app, id) = (app.clone(), id.to_string());
    app.clone().tasks.now("a notification sent again", async move {
        again(&app, &id).await;
        settle(&app, &id).await;
    });
}

/// Send the line's notification again, in the words it has now and softly in place of the one shown, to the
/// radios still showing it. Nothing once it is no longer news.
async fn again(app: &Arc<App>, id: &str) {
    let station = config::station(&app.cfg());
    let to: Vec<(String, Vec<PushTarget>)>;
    let note = {
        let inner = app.read();
        let Some(e) = inner.log.iter().find(|e| e.id == id).filter(|e| e.aloud.unheard()) else { return };
        let note = Notice { replacing: true, ..notice(&inner, e, &station) };
        let radios = {
            let mut shown = crate::lock::held(&app.push.shown);
            let Some(w) = shown.get_mut(id) else { return };
            w.rev = note.rev;
            w.radios.clone()
        };
        let targets = crate::lock::held(&app.push.targets);
        to = radios.into_iter().filter_map(|r| targets.get(&r).map(|t| (r, t.clone()))).collect();
        note
    };
    let pushed = Pushed::Show { notice: note };
    for (radio, targets) in to {
        let (app, pushed) = (app.clone(), pushed.clone());
        tokio::task::spawn_blocking(move || send(&app, &radio, &targets, pushed)).await.ok();
    }
}

/// A line's notification has been sent: kept as shown, or let go if its line stopped being news meanwhile; sent
/// again in its newer words if it has them.
async fn settle(app: &Arc<App>, id: &str) {
    while let Sent::Changed = sent(app, id) {
        again(app, id).await;
    }
}

/// A line's notification is on its way to these radios, showing the line at change count `rev`.
fn shown(app: &App, id: &str, radios: Vec<String>, at: u64, rev: u64) {
    let mut shown = crate::lock::held(&app.push.shown);
    shown.insert(id.to_string(), Woken { radios, at, sending: true, over: false, rev, changed: false });
    let extra = shown.len().saturating_sub(SHOWN_MOST);
    if extra > 0 {
        let mut by_age: Vec<(u64, String)> = shown.iter().map(|(id, w)| (w.at, id.clone())).collect();
        by_age.sort();
        by_age.into_iter().take(extra).for_each(|(_, id)| {
            shown.remove(&id);
        });
    }
}

/// What follows a line's notification being sent.
#[derive(Debug, PartialEq, Eq)]
enum Sent {
    /// It is kept as shown, or let go: its line stopped being news meanwhile.
    Done,
    /// The line has newer words meanwhile: still on its way, to be sent again in them.
    Changed,
}

/// A line's notification has been sent: what follows.
fn sent(app: &App, id: &str) -> Sent {
    let mut shown = crate::lock::held(&app.push.shown);
    let next = match shown.get_mut(id) {
        Some(w) if w.over => {
            shown.remove(id);
            Sent::Done
        }
        Some(w) if w.changed => {
            w.changed = false;
            Sent::Changed
        }
        Some(w) => {
            w.sending = false;
            Sent::Done
        }
        None => Sent::Done,
    };
    app.push.keep_shown(&shown);
    next
}
