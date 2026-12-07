//! A new client added from one he already has (`airband.join/1`, docs/pairing-from-phone.md). One side shows a
//! code, the other scans it (or, for an invitation, pastes it); they meet at the relay; the side that showed the
//! code compares the check code; the inviter says yes, after the device's own unlock; and each of his computers
//! hands the joiner a pairing of its own, sealed to the joiner's one-time key, through the inviter. Every rule and
//! every word is here: the host draws [`JoinView`] and answers with [`Desk::join_yes`] and [`Desk::join_cancel`].
use super::*;
use airband_core::join::{AddClient, ClientKind, Code, Inner, Message, Missed, NotACode, OneTime, Role, Sealed, Shared as Key, Side};

/// Where two meet when the side that shows the code has no relay of its own: airband's.
pub(crate) const RELAY: &str = "https://relay.airband.dev";

/// How a meeting is reached: the relay's routes, or a stand-in in tests.
pub(crate) trait Meet: Send + Sync {
    /// Open the meeting, until then (seconds since 1970).
    fn open(&self, relay: &str, meeting: &str, until: u64) -> Result<(), String>;
    /// Leave one message there.
    fn speak(&self, relay: &str, meeting: &str, said: &str) -> Result<(), String>;
    /// The messages after the `after`th, waiting a while for one.
    fn listen(&self, relay: &str, meeting: &str, after: u32) -> Result<Vec<String>, String>;
}

/// The relay's meeting routes.
struct AtRelay;

/// What he is told when the relay cannot be reached, or does not have meetings yet.
const NO_RELAY: &str = "Couldn\u{2019}t reach airband\u{2019}s relay. Check the connection and try again.";
const OLD_RELAY: &str = "This relay can\u{2019}t add devices yet.";
const GONE: &str = "The code ran out. Show a new one.";
/// How long the side that shows a code is given to open its meeting at the relay, as long as its request may take.
const OPENING: Duration = Duration::from_secs(15);
/// How long a hello that came before its meeting rests before it is said again.
const HELLO_AGAIN: Duration = Duration::from_millis(250);
/// How long a waiting invitation rests after the relay could not be reached, before it listens again.
#[cfg(not(test))]
const LISTEN_AGAIN: Duration = Duration::from_secs(3);
#[cfg(test)]
const LISTEN_AGAIN: Duration = Duration::from_millis(20);

impl AtRelay {
    fn at(relay: &str, meeting: &str) -> String {
        format!("{}{}", relay.trim_end_matches('/'), airband_core::template::filled(airband_core::join::MEETING_ROUTE, &[("meeting", meeting)]))
    }
    fn status(res: Result<crate::net::Response, airband_io::http::Error>) -> Result<crate::net::Response, String> {
        match res {
            Ok(r) if r.status().as_u16() == 200 => Ok(r),
            Ok(r) if r.status().as_u16() == 404 => Err(GONE.into()),
            Ok(r) if r.status().as_u16() == 405 => Err(OLD_RELAY.into()),
            Ok(_) | Err(_) => Err(NO_RELAY.into()),
        }
    }
}

impl Meet for AtRelay {
    fn open(&self, relay: &str, meeting: &str, until: u64) -> Result<(), String> {
        let ask = crate::net::Ask::put(Self::at(relay, meeting)).header(airband_core::join::UNTIL_HEADER, until.to_string());
        match crate::net::Client::new(OPENING).send(ask) {
            Ok(r) if r.status().as_u16() == 404 => Err(OLD_RELAY.into()),
            res => Self::status(res).map(|_| ()),
        }
    }
    fn speak(&self, relay: &str, meeting: &str, said: &str) -> Result<(), String> {
        let ask = crate::net::Ask::post(Self::at(relay, meeting)).bytes("application/json", said.as_bytes().to_vec());
        Self::status(crate::net::Client::new(Duration::from_secs(15)).send(ask)).map(|_| ())
    }
    fn listen(&self, relay: &str, meeting: &str, after: u32) -> Result<Vec<String>, String> {
        let ask = crate::net::Ask::get(format!("{}?after={after}", Self::at(relay, meeting)));
        let mut res = Self::status(crate::net::Client::new(Duration::from_secs(40)).send(ask))?;
        res.body_mut().read_json::<airband_core::join::Meeting>().map(|m| m.said).map_err(|_| NO_RELAY.to_string())
    }
}

/// Where the screens stand, to choose a layout by. Every word is in the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum JoinStage {
    /// A code to scan, waiting for the other side.
    Showing,
    /// The check code shown, waiting for the other device to say it matched.
    Checking,
    /// A question for him: the check code to compare, or a device to add.
    Asking,
    /// His computers are being asked.
    Working,
    Done,
    Failed,
}

/// A QR code as squares: `size` rows of `size`, row by row, dark where true. No margin: the host leaves one.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct JoinQr {
    pub size: u32,
    pub dots: Vec<bool>,
}

/// One of his computers as the adding goes.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct JoinComputer {
    pub name: String,
    /// Where it stands, in words: "Adding…", "Added", or why not.
    pub state: String,
    pub added: bool,
}

/// What the screens show of a device being added: every word from here.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct JoinView {
    pub stage: JoinStage,
    pub title: String,
    pub body: String,
    /// The code to scan, while it is shown.
    pub qr: Option<JoinQr>,
    /// The code as a link, for Copy: an invitation's alone. A joiner's code is scanned, never pasted.
    pub link: Option<String>,
    /// Copy's words, with `link`.
    pub copy: Option<String>,
    /// The check code, "482 193", once both sides have it.
    pub code: Option<String>,
    /// The other device, as it says it is: "Charles's PC, a PC".
    pub joining: Option<String>,
    pub computers: Vec<JoinComputer>,
    /// The button that says yes, when he is asked.
    pub yes: Option<String>,
    /// The button that cancels, or closes once it is over.
    pub no: String,
    /// His yes needs the device's own unlock first (Face ID, Windows Hello): the host checks before
    /// [`Desk::join_yes`].
    pub owner: bool,
    /// The new pairings are here: the host calls [`Desk::join_keep`] and keeps the links as after `pair`.
    pub keep: bool,
    /// An invitation waiting for the new device (or one that ran out waiting): he may leave its screen to send
    /// the link, and it goes on until it runs out or he cancels it. Drawn only on its own screen; once the new
    /// device arrives this is false, and the host shows the adding wherever he is.
    pub waits: bool,
}

// a code is never written down: what is shown of a view says where it stands
impl std::fmt::Debug for JoinView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JoinView").field("stage", &self.stage).field("title", &self.title).field("computers", &self.computers).finish_non_exhaustive()
    }
}

/// What the other side said it is.
#[derive(Clone)]
struct Other {
    name: String,
    kind: ClientKind,
    device: String,
}

/// One adding, from its code to its end.
pub(crate) struct Joining {
    /// Which adding this is: a thread of an older one finds it changed and stops.
    turn: u64,
    role: Role,
    side: Side,
    /// This side's one-time key: the shown key's secret for the side that shows, the hello's for the scanner.
    me: OneTime,
    /// The code: shown here, or scanned.
    code: Code,
    key: Option<Key>,
    other: Option<Other>,
    /// The hello's key, at the side that showed the code.
    their_key: Option<[u8; 32]>,
    /// He said yes here (the check code matched, or add it).
    yes_here: bool,
    /// The other side said yes.
    yes_there: bool,
    working: bool,
    computers: Vec<JoinComputer>,
    /// The joiner's new pairing links, until the host keeps them.
    links: Vec<String>,
    /// The inviter's main computer, by name, for the joiner to take as its own.
    main: Option<String>,
    /// The rest of what he chose on the inviter, for the joiner to take where it has chosen nothing ([`Carried`]).
    carried: Option<serde_json::Value>,
    kept: bool,
    done: bool,
    failed: Option<String>,
    /// How many messages of the meeting have been read.
    read: u32,
    /// The demo's pretend adding ([`Desk::demo_join`]): no meeting, and its computers are the demo's.
    demo: bool,
}

impl Joining {
    /// The joiner's one-time key: the one its pairings are sealed to.
    fn joiner_key(&self) -> Option<[u8; 32]> {
        match (self.role, self.side) {
            (Role::Joiner, _) => Some(self.me.public()),
            (Role::Inviter, Side::Scanner) => Some(self.code.key),
            (Role::Inviter, Side::Shower) => self.their_key,
        }
    }
    /// Whether the check code was compared on the side that showed the code, and he said yes there.
    fn checked(&self) -> bool {
        match self.side {
            Side::Shower => self.yes_here,
            Side::Scanner => self.yes_there,
        }
    }
    /// An invitation shown here that no device has come to yet.
    fn waits(&self) -> bool {
        self.role == Role::Inviter && self.side == Side::Shower && self.key.is_none() && !self.done
    }
    fn fail(&mut self, why: impl Into<String>) {
        if !self.done && self.failed.is_none() {
            self.failed = Some(why.into());
        }
    }
}

/// What kind of client this device is, as a code says it.
fn kind_of(on: DeviceKind) -> ClientKind {
    match on {
        DeviceKind::Phone => ClientKind::Phone,
        DeviceKind::Mac => ClientKind::Mac,
        DeviceKind::Pc => ClientKind::Pc,
    }
}

/// What this device calls itself in a code: what he calls its kind.
fn name_of(on: DeviceKind) -> String {
    match on {
        DeviceKind::Phone => "iPhone".into(),
        DeviceKind::Mac => "Mac".into(),
        DeviceKind::Pc => "PC".into(),
    }
}

/// "studio", "studio and linux", "studio, linux and mini".
pub(crate) fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn qr_of(link: &str) -> Option<JoinQr> {
    let code = qrcode::QrCode::with_error_correction_level(link.as_bytes(), qrcode::EcLevel::M).ok()?;
    let size = code.width() as u32;
    Some(JoinQr { size, dots: code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect() })
}

/// This device's id, kept with the app's own files: the label that puts its pairings on his computers in one row.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
struct DeviceId {
    id: String,
}
impl airband_core::schema::Versioned for DeviceId {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.device", oldest: 1, newest: 1 };
}
impl airband_io::kept::Keepable for DeviceId {}
impl crate::kept::Rejoin for DeviceId {
    fn rejoin(&mut self, since: DeviceId) {
        if self.id.is_empty() {
            *self = since;
        }
    }
}

impl Desk {
    /// This device's id, made the first time it is asked for.
    pub(crate) fn device_id(&self) -> String {
        let (mut now, file) = crate::kept::File::<DeviceId>::open(&self.data_dir, "device.json", "This device's id", "This device's id is not kept.");
        if now.id.is_empty() {
            now.id = airband_core::encode::random_hex(12);
            drop(file.save(&now).saved());
        }
        now.id
    }
    fn meet(&self) -> Arc<dyn Meet> {
        self.shared.meet.get_or_init(|| Arc::new(AtRelay)).clone()
    }
    /// His computers an inviter adds a device to: each paired by a link, never the demo's. With their names.
    fn his_computers(&self) -> Vec<(String, Arc<Radio>)> {
        let state = self.shared.state.lock().unwrap();
        state.computers.iter().filter(|c| c.origin.link().is_some()).map(|c| (state.computer_name(&c.id()), c.radio.clone())).collect()
    }
    /// The relay a code shown here names: one of his computers', else airband's.
    fn relay_here(&self) -> String {
        self.his_computers().iter().find_map(|(_, r)| r.link.relay()).unwrap_or_else(|| RELAY.to_string())
    }

    fn start(&self, joining: Joining) -> JoinView {
        let turn = joining.turn;
        *self.shared.joining.lock().unwrap() = Some(joining);
        let desk = self.clone_handle();
        thread::spawn(move || desk.follow_meeting(turn));
        self.join_view().unwrap_or_else(|| failed_view("Something went wrong. Try again."))
    }

    fn clone_handle(&self) -> Desk {
        Desk { shared: self.shared.clone(), data_dir: self.data_dir.clone() }
    }

    fn next_turn(&self) -> u64 {
        self.shared.join_turns.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
    }

    /// Change the adding of this turn, if it is still the one, and tell the host. What it gives back.
    fn with_joining<R>(&self, turn: u64, f: impl FnOnce(&mut Joining) -> R) -> Option<R> {
        let r = {
            let mut j = self.shared.joining.lock().unwrap();
            let j = j.as_mut().filter(|j| j.turn == turn)?;
            f(j)
        };
        self.shared.host.changed();
        Some(r)
    }

    /// Read the meeting until the adding ends, acting on what is said there.
    fn follow_meeting(&self, turn: u64) {
        let meet = self.meet();
        let Some((relay, meeting, side, until)) = self.with_joining(turn, |j| (j.code.relay.clone(), j.code.meeting(), j.side, j.code.until)) else { return };
        if side == Side::Shower
            && let Err(why) = meet.open(&relay, &meeting, until)
        {
            self.with_joining(turn, |j| j.fail(why));
            return;
        }
        if side == Side::Scanner {
            let on = self.shared.chooser.kind();
            let me = Inner::Hello { name: name_of(on), kind: kind_of(on), device: self.device_id() };
            let hello = self.with_joining(turn, |j| {
                let key = j.key.clone()?;
                Some(serde_json::to_string(&Message::hello(&j.me.public(), &key, &me)).unwrap_or_default())
            });
            if let Some(Some(hello)) = hello
                && let Err(why) = self.hello_once_open(turn, &*meet, &relay, &meeting, &hello)
            {
                self.with_joining(turn, |j| j.fail(why));
                return;
            }
        }
        loop {
            let Some((after, over)) = self.with_joining_quiet(turn, |j| (j.read, j.done || j.failed.is_some())) else { return };
            if over {
                return;
            }
            if airband_core::clock::now_secs() >= until {
                self.with_joining(turn, |j| j.fail(GONE));
                return;
            }
            match meet.listen(&relay, &meeting, after) {
                Ok(said) => {
                    for one in said {
                        self.heard(turn, &one);
                    }
                }
                // an invitation he left to send keeps waiting through a dropped connection (the app put away, a
                // plane's Wi-Fi): the meeting is kept at the relay until it runs out
                Err(_) if self.with_joining_quiet(turn, |j| j.waits()).unwrap_or(false) => thread::sleep(LISTEN_AGAIN),
                Err(why) => {
                    self.with_joining(turn, |j| j.fail(why));
                    return;
                }
            }
        }
    }

    /// Say hello in the meeting of a code scanned or pasted here. The side that shows a code opens its meeting
    /// once the code is up, and opening it is given a while, so a code used at once can come before its meeting:
    /// one not there yet is tried again for as long as opening is given, and only then has the code run out.
    fn hello_once_open(&self, turn: u64, meet: &dyn Meet, relay: &str, meeting: &str, hello: &str) -> Result<(), String> {
        let since = std::time::Instant::now();
        loop {
            match meet.speak(relay, meeting, hello) {
                Err(why) if why == GONE && since.elapsed() < OPENING && self.with_joining_quiet(turn, |j| !j.done && j.failed.is_none()).unwrap_or(false) => thread::sleep(HELLO_AGAIN),
                said => return said,
            }
        }
    }

    fn with_joining_quiet<R>(&self, turn: u64, f: impl FnOnce(&mut Joining) -> R) -> Option<R> {
        let mut j = self.shared.joining.lock().unwrap();
        j.as_mut().filter(|j| j.turn == turn).map(f)
    }

    /// One message of the meeting.
    fn heard(&self, turn: u64, said: &str) {
        let Ok(message) = serde_json::from_str::<Message>(said) else {
            self.with_joining_quiet(turn, |j| j.read += 1);
            return;
        };
        enum Then {
            Nothing,
            Say(Inner),
            SayTo(Vec<Key>, Inner),
            Ask,
            Keep,
        }
        let then = self.with_joining(turn, |j| {
            j.read += 1;
            // what this side said itself
            if message.side() == Some(j.side) {
                return Then::Nothing;
            }
            if let Some(key) = message.hello_key() {
                if j.side != Side::Shower {
                    return Then::Nothing;
                }
                let shown = j.me.public();
                // only the first hello counts: another, from anyone, ends it for both that said hello
                if j.their_key.is_some() {
                    j.fail("Someone else used this code. Show a new one.");
                    let keys = j.key.iter().cloned().chain(j.me.meet(&key, &shown, &key)).collect();
                    return Then::SayTo(keys, Inner::No { why: "another device used this code".into() });
                }
                let Some(shared) = j.me.meet(&key, &shown, &key) else {
                    j.fail("Someone else used this code. Show a new one.");
                    return Then::Nothing;
                };
                let Some(Inner::Hello { name, kind, device }) = message.open(&shared) else {
                    j.fail("Someone else used this code. Show a new one.");
                    return Then::Say(Inner::No { why: "the hello did not open".into() });
                };
                j.their_key = Some(key);
                j.key = Some(shared);
                j.other = Some(Other { name: name.chars().take(40).collect(), kind, device });
                return Then::Nothing;
            }
            let Some(inner) = j.key.as_ref().and_then(|k| message.open(k)) else { return Then::Nothing };
            match inner {
                Inner::Yes => {
                    j.yes_there = true;
                    if j.role == Role::Inviter && j.yes_here && j.checked() && !j.working {
                        j.working = true;
                        return Then::Ask;
                    }
                    Then::Nothing
                }
                Inner::No { .. } => {
                    j.fail(match j.role {
                        Role::Joiner => "It was canceled on the other device. Nothing was paired.",
                        Role::Inviter => "It was canceled on the new device. Nothing was paired.",
                    });
                    Then::Nothing
                }
                Inner::Pairings { pairings, missed, main, settings } if j.role == Role::Joiner => {
                    j.main = main;
                    j.carried = settings;
                    let mut computers = Vec::new();
                    for Sealed { computer, sealed } in pairings {
                        let link = airband_core::encode::unbase64_url(&sealed).and_then(|b| j.me.open(&computer, &b)).and_then(|b| String::from_utf8(b).ok());
                        // a link that does not open under its computer's name, or names another, is not kept
                        match link.filter(|l| airband_core::pairing::Pairing::computer(l).is_ok_and(|c| c == computer)) {
                            Some(link) => {
                                j.links.push(link);
                                computers.push(JoinComputer { name: computer, state: "Paired".into(), added: true });
                            }
                            None => computers.push(JoinComputer { name: computer, state: "Couldn\u{2019}t be read. Add this device again.".into(), added: false }),
                        }
                    }
                    computers.extend(missed.into_iter().map(|m| JoinComputer { name: m.computer, state: m.why, added: false }));
                    j.computers = computers;
                    if j.links.is_empty() {
                        j.fail("None of the computers could add this device.");
                        return Then::Nothing;
                    }
                    Then::Keep
                }
                Inner::Paired { computers } if j.role == Role::Inviter => {
                    for c in &mut j.computers {
                        if computers.contains(&c.name) {
                            c.state = "Added".into();
                            c.added = true;
                        }
                    }
                    j.done = true;
                    Then::Nothing
                }
                _ => Then::Nothing,
            }
        });
        match then {
            Some(Then::Say(inner)) => self.say(turn, &inner),
            Some(Then::SayTo(keys, inner)) => {
                let Some((relay, meeting, side)) = self.with_joining_quiet(turn, |j| (j.code.relay.clone(), j.code.meeting(), j.side)) else { return };
                for key in keys {
                    drop(self.meet().speak(&relay, &meeting, &serde_json::to_string(&Message::sealed(side, &key, &inner)).unwrap_or_default()));
                }
            }
            Some(Then::Ask) => self.ask_computers(turn),
            Some(Then::Keep) | Some(Then::Nothing) | None => {}
        }
    }

    /// Leave a sealed message at the meeting, from this side.
    fn say(&self, turn: u64, inner: &Inner) {
        // the demo's adding meets nobody
        if self.with_joining_quiet(turn, |j| j.demo).unwrap_or(true) {
            return;
        }
        let Some((relay, meeting, text)) = self.with_joining_quiet(turn, |j| j.key.as_ref().map(|k| (j.code.relay.clone(), j.code.meeting(), serde_json::to_string(&Message::sealed(j.side, k, inner)).unwrap_or_default()))).flatten() else { return };
        if let Err(why) = self.meet().speak(&relay, &meeting, &text) {
            self.with_joining(turn, |j| j.fail(why));
        }
    }

    /// The inviter asks each of his computers to make the joiner a pairing, and hands the joiner what they made.
    fn ask_computers(&self, turn: u64) {
        // the joiner as it said it is; in the join flow, as its code said
        let Some(Some(ask)) = self.with_joining(turn, |j| {
            let key = j.joiner_key()?;
            let other = j.other.clone().unwrap_or_else(|| Other { name: j.code.name.clone(), kind: j.code.kind, device: String::new() });
            Some(AddClient { key: airband_core::encode::base64_url(&key), name: other.name, kind: other.kind, device: other.device, until: j.code.until })
        }) else {
            return;
        };
        let computers = self.his_computers();
        self.with_joining(turn, |j| j.computers = computers.iter().map(|(name, _)| JoinComputer { name: name.clone(), state: "Adding\u{2026}".into(), added: false }).collect());
        let asked: Vec<_> = computers
            .into_iter()
            .map(|(name, radio)| {
                let ask = ask.clone();
                thread::spawn(move || (name, radio.add_client(&ask)))
            })
            .collect();
        let mut pairings = Vec::new();
        let mut missed = Vec::new();
        for one in asked {
            let Ok((name, got)) = one.join() else { continue };
            match got {
                Ok(added) => pairings.push(Sealed { computer: added.computer, sealed: added.sealed }),
                Err(crate::link::LinkError::Trouble(404)) => missed.push(Missed { computer: name.clone(), why: format!("Update airband on {name} to add devices from here.") }),
                Err(e) => missed.push(Missed { computer: name.clone(), why: RadioError::from(e).said() }),
            }
        }
        self.with_joining(turn, |j| {
            for c in &mut j.computers {
                if let Some(m) = missed.iter().find(|m| m.computer == c.name) {
                    c.state = m.why.clone();
                }
            }
            if pairings.is_empty() {
                j.fail("None of your computers could add it.");
            }
        });
        let nothing = pairings.is_empty();
        // the inviter's main computer, by name: the joiner takes it as its own
        let main = {
            let state = self.shared.state.lock().unwrap();
            state.main().map(|c| state.computer_name(&c.id()))
        };
        let settings = serde_json::to_value(self.carried()).ok();
        self.say(turn, &Inner::Pairings { pairings, missed, main, settings });
        if nothing {
            self.say(turn, &Inner::No { why: "no computer added it".into() });
        }
    }

    /// The view of an adding, as it stands.
    fn view_of(&self, j: &Joining) -> JoinView {
        let on = self.shared.chooser.kind();
        let this = on.this();
        let code = j.key.as_ref().map(Key::check_code);
        let joining = j.other.as_ref().map(|o| format!("{}, {}", o.name, o.kind.a())).or_else(|| (j.side == Side::Scanner).then(|| format!("{}, {}", j.code.name, j.code.kind.a())));
        let other_name = j.other.as_ref().map(|o| o.name.clone()).unwrap_or_else(|| j.code.name.clone());
        let base = JoinView { stage: JoinStage::Showing, title: String::new(), body: String::new(), qr: None, link: None, copy: None, code: code.clone(), joining, computers: j.computers.clone(), yes: None, no: "Cancel".into(), owner: false, keep: false, waits: j.waits() };
        if let Some(why) = &j.failed {
            return JoinView { stage: JoinStage::Failed, title: "Nothing was paired".into(), body: why.clone(), no: "Close".into(), code: None, ..base };
        }
        let names = self.names_for(j);
        match (j.role, j.side) {
            _ if j.done => {
                let added: Vec<String> = j.computers.iter().filter(|c| c.added).map(|c| c.name.clone()).collect();
                let title = match j.role {
                    Role::Joiner => format!("Paired with {}", listed(&added)),
                    Role::Inviter => format!("{other_name} was added"),
                };
                let body = match j.role {
                    Role::Joiner => format!("{} is ready.", capital(this)),
                    Role::Inviter => format!("It can now reach {}.", listed(&added)),
                };
                JoinView { stage: JoinStage::Done, title, body, no: "Done".into(), code: None, ..base }
            }
            (Role::Joiner, _) if !j.links.is_empty() => JoinView { stage: JoinStage::Working, title: "Pairing\u{2026}".into(), body: format!("Pairing {this} with {}.", listed(&j.links.iter().filter_map(|l| airband_core::pairing::Pairing::computer(l).ok()).collect::<Vec<_>>())), keep: !j.kept, ..base },
            (Role::Joiner, Side::Shower) if j.key.is_none() => {
                let link = j.code.link();
                JoinView {
                    stage: JoinStage::Showing,
                    title: "Scan this with your phone".into(),
                    body: "Open airband on your phone, then Settings \u{2192} Add a device \u{2192} Scan a code.".into(),
                    qr: qr_of(&link),
                    ..base
                }
            }
            (Role::Joiner, Side::Shower) if !j.yes_here => JoinView {
                stage: JoinStage::Asking,
                title: format!("Does your {} show this code?", match j.other.as_ref().map(|o| o.kind) { Some(ClientKind::Phone) => "phone", Some(ClientKind::Mac) => "Mac", Some(ClientKind::Pc) => "PC", _ => "other device" }),
                body: "Only say yes if it\u{2019}s the same on both. If it isn\u{2019}t, someone else scanned this code: cancel.".into(),
                yes: Some("It matches".into()),
                ..base
            },
            (Role::Joiner, Side::Scanner) if j.yes_there => JoinView { stage: JoinStage::Working, title: format!("Adding {this}\u{2026}"), body: format!("{other_name} is adding {this} to your computers."), ..base },
            (Role::Joiner, _) => JoinView { stage: JoinStage::Checking, title: format!("Add {this} on {other_name}"), body: format!("Check that {other_name} shows this code, and add {this} there."), ..base },
            (Role::Inviter, Side::Shower) if j.key.is_none() => {
                let link = j.code.link();
                JoinView {
                    stage: JoinStage::Showing,
                    title: "Scan this on the new device".into(),
                    body: format!("On the new phone, open airband and choose \u{201c}Already using airband?\u{201d}, then scan this code. It works for 10 minutes and adds the device to {}.", listed(&names)),
                    qr: qr_of(&link),
                    link: Some(link),
                    copy: Some("Copy invitation link".into()),
                    ..base
                }
            }
            (Role::Inviter, _) if !j.yes_here => {
                let check = match j.side {
                    Side::Shower => format!(" Add it only if it shows {}.", code.clone().unwrap_or_default()),
                    Side::Scanner => format!(" {other_name} will ask you to check the code {}.", code.clone().unwrap_or_default()),
                };
                JoinView {
                    stage: JoinStage::Asking,
                    title: format!("Add {other_name}?"),
                    body: format!("{}, will be paired with {}.{check} Only add a device in front of you.", j.other.as_ref().map(|o| format!("{}, {}", o.name, o.kind.a())).unwrap_or_else(|| format!("{}, {}", j.code.name, j.code.kind.a())), listed(&names)),
                    yes: Some("Add".into()),
                    owner: true,
                    ..base
                }
            }
            (Role::Inviter, _) if !j.working => JoinView { stage: JoinStage::Checking, title: format!("Check the code on {other_name}"), body: format!("On {other_name}, say whether it shows the same code."), ..base },
            (Role::Inviter, _) => JoinView { stage: JoinStage::Working, title: format!("Adding {other_name}\u{2026}"), body: String::new(), ..base },
        }
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn failed_view(why: &str) -> JoinView {
    JoinView { stage: JoinStage::Failed, title: "Nothing was paired".into(), body: why.into(), qr: None, link: None, copy: None, code: None, joining: None, computers: Vec::new(), yes: None, no: "Close".into(), owner: false, keep: false, waits: false }
}

/// What he is told when he pastes a code shown by a device to add: it is scanned, never pasted.
pub(crate) const SCAN_IT: &str = "Scan the code on the device you\u{2019}re adding. A code shown on it can\u{2019}t be pasted.";

impl Desk {
    /// He scanned (`by_camera`) or pasted a join code. A pasted code of a device to add is refused.
    pub(crate) fn join_code(&self, code: &str, by_camera: bool) -> Result<JoinView, String> {
        let now = airband_core::clock::now_secs();
        let code = Code::parse(code, now).map_err(|e| match e {
            NotACode::Expired => GONE.to_string(),
            e => capital(&e.to_string()) + ".",
        })?;
        if code.role == Role::Joiner && !by_camera {
            return Err(SCAN_IT.into());
        }
        let role = code.role.other();
        if role == Role::Inviter && self.his_computers().is_empty() {
            return Err("Pair a computer here first: there is nothing to add the device to.".into());
        }
        let me = OneTime::new();
        let mine = me.public();
        let key = me.meet(&code.key, &code.key, &mine).ok_or_else(|| "That code is not whole: scan it again.".to_string())?;
        let turn = self.next_turn();
        Ok(self.start(Joining { turn, role, side: Side::Scanner, me, code, key: Some(key), other: None, their_key: None, yes_here: false, yes_there: false, working: false, computers: Vec::new(), links: Vec::new(), main: None, carried: None, kept: false, done: false, failed: None, read: 0, demo: false }))
    }
}

#[uniffi::export]
impl Desk {
    /// Show a code: as the new device (`Joiner`), or as one already paired, inviting a new one (`Inviter`).
    pub fn join_show(&self, role: Role) -> JoinView {
        if role == Role::Inviter && self.his_computers().is_empty() {
            return failed_view("Pair a computer here first: there is nothing to add a device to.");
        }
        let on = self.shared.chooser.kind();
        let me = OneTime::new();
        let code = Code { role, key: me.public(), relay: self.relay_here(), name: name_of(on), kind: kind_of(on), until: airband_core::clock::now_secs() + airband_core::join::CODE_LIFE };
        let turn = self.next_turn();
        self.start(Joining { turn, role, side: Side::Shower, me, code, key: None, other: None, their_key: None, yes_here: false, yes_there: false, working: false, computers: Vec::new(), links: Vec::new(), main: None, carried: None, kept: false, done: false, failed: None, read: 0, demo: false })
    }

    /// He scanned a code with the camera. Only a camera calls this: a pasted code goes to [`Desk::pair`].
    pub fn join_scan(&self, code: String) -> JoinView {
        self.join_code(&code, true).unwrap_or_else(|why| failed_view(&why))
    }

    /// What to draw of an adding now; nothing when there is none.
    pub fn join_view(&self) -> Option<JoinView> {
        let j = self.shared.joining.lock().unwrap();
        j.as_ref().map(|j| self.view_of(j))
    }

    /// He said yes on the screen that asks: the check code matched, or add the device. Where `owner` was set the
    /// host checked the device's own unlock first.
    pub fn join_yes(&self) {
        let Some(turn) = self.shared.joining.lock().unwrap().as_ref().map(|j| j.turn) else { return };
        let ask = self.with_joining(turn, |j| {
            if j.yes_here || j.failed.is_some() || j.key.is_none() {
                return (false, false);
            }
            j.yes_here = true;
            // the side that showed the code compared it, so the other may go on; an inviter that scanned waits for it
            let tell = j.side == Side::Shower;
            let go = j.role == Role::Inviter && j.checked() && !j.working;
            if go {
                j.working = true;
            }
            (tell, go)
        });
        let Some((tell, go)) = ask else { return };
        if self.with_joining_quiet(turn, |j| j.demo).unwrap_or(false) {
            let desk = self.clone_handle();
            thread::spawn(move || desk.demo_play(turn));
            return;
        }
        if tell {
            self.say(turn, &Inner::Yes);
        }
        if go {
            let desk = self.clone_handle();
            thread::spawn(move || desk.ask_computers(turn));
        }
    }

    /// He cancelled, or closed it once over. The other side is told; nothing more is paired.
    pub fn join_cancel(&self) {
        let Some(j) = self.shared.joining.lock().unwrap().take() else { return };
        if !j.done && j.failed.is_none() && !j.demo
            && let Some(key) = &j.key
        {
            let desk = self.clone_handle();
            let (relay, meeting, text) = (j.code.relay.clone(), j.code.meeting(), serde_json::to_string(&Message::sealed(j.side, key, &Inner::No { why: "cancelled".into() })).unwrap_or_default());
            thread::spawn(move || drop(desk.meet().speak(&relay, &meeting, &text)));
        }
        self.shared.host.changed();
    }

    /// The joiner's new pairings, kept as after `pair`: the host keeps `keep` where it keeps the links. Once.
    pub fn join_keep(&self) -> LinksNow {
        let on = self.shared.chooser.kind();
        let Some((turn, links)) = self.shared.joining.lock().unwrap().as_mut().filter(|j| !j.kept && !j.links.is_empty()).map(|j| {
            j.kept = true;
            (j.turn, j.links.clone())
        }) else {
            return LinksNow { keep: None, told: None, not_kept: pairing::not_kept(on) };
        };
        // a computer this device is paired with already keeps its pairing
        let have: Vec<String> = {
            let state = self.shared.state.lock().unwrap();
            state.computers.iter().filter(|c| c.origin.link().is_some()).map(|c| state.computer_name(&c.id())).collect()
        };
        let mut now = LinksNow { keep: None, told: None, not_kept: pairing::not_kept(on) };
        let mut paired = Vec::new();
        for link in links {
            let computer = airband_core::pairing::Pairing::computer(&link).unwrap_or_default();
            if have.contains(&computer) {
                paired.push(computer);
                continue;
            }
            let got = self.pair(link);
            if got.keep.is_some() {
                now.keep = got.keep;
            }
            if got.told.is_some() {
                now.told = got.told;
            }
            paired.push(computer);
        }
        let (main, carried) = self.with_joining(turn, |j| {
            j.done = true;
            (j.main.clone(), j.carried.take())
        }).unzip();
        // what he chose on the device that added this one, where this one has chosen nothing
        if let Some(carried) = carried.flatten().and_then(|v| serde_json::from_value::<Carried>(v).ok()) {
            self.take_carried(carried);
        }
        // the main computer of the device that added this one, when this one has none of its own yet
        let main = {
            let state = self.shared.state.lock().unwrap();
            let named = main.flatten().and_then(|name| state.computers.iter().find(|c| c.origin.link().is_some() && state.computer_name(&c.id()) == name).map(|c| c.id()));
            named.filter(|_| state.read.marks.main.is_none())
        };
        if let Some(id) = main {
            self.set_main_computer(id.to_string());
        }
        self.say(turn, &Inner::Paired { computers: paired });
        now
    }
}

/// What a device he adds takes from the one that added it, besides the main computer: what he chose there that
/// is his rather than the device's own (what listens and what speaks are chosen on each). Read field by field:
/// one an older or newer inviter does not send is left as the joiner has it.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Carried {
    /// The coding tools he uses, the one he uses most first.
    #[serde(default)]
    tools: Vec<String>,
    /// The coding tool whose sign-in writes his summaries.
    #[serde(default)]
    summary_tool: Option<String>,
    /// What writes his summaries: picked by him, or following from the tool.
    #[serde(default)]
    reads: Option<crate::choices::ReadsWanted>,
    /// How his summaries are written, in his words; inside, nothing for the usual text.
    #[serde(default)]
    brief: Option<Option<String>>,
    /// Whether his agents can message each other, have one started on another computer, and take a session.
    #[serde(default)]
    peers: Option<bool>,
    #[serde(default)]
    peers_start: Option<bool>,
    #[serde(default)]
    peers_move: Option<bool>,
    /// His defaults for new agents.
    #[serde(default)]
    defaults: Option<airband_core::defaults::AgentDefaults>,
}

impl Desk {
    /// What this device, adding another, gives it of his choices ([`Carried`]).
    fn carried(&self) -> Carried {
        let (tools, summary_tool, reads) = self.choices_to_carry();
        let state = self.shared.state.lock().unwrap();
        let i = &state.intents.now;
        Carried {
            tools,
            summary_tool,
            reads,
            brief: i.brief.as_ref().map(|b| b.wanted.0.clone()),
            peers: i.peers.as_ref().map(|b| b.wanted),
            peers_start: i.peers_start.as_ref().map(|b| b.wanted),
            peers_move: i.peers_move.as_ref().map(|b| b.wanted),
            defaults: i.defaults.as_ref().map(|d| d.wanted.clone()),
        }
    }

    /// What the device that added this one gives it, each taken where this one has not chosen it already.
    pub(crate) fn take_carried(&self, c: Carried) {
        self.take_carried_choices(c.tools, c.summary_tool, c.reads);
        let unset = {
            let state = self.shared.state.lock().unwrap();
            let i = &state.intents.now;
            (i.brief.is_none(), i.peers.is_none(), i.peers_start.is_none(), i.peers_move.is_none(), i.defaults.is_none())
        };
        if let (Some(brief), true) = (c.brief, unset.0) {
            self.want(|i| i.want_brief(brief));
        }
        if let (Some(on), true) = (c.peers, unset.1) {
            self.want(|i| i.want_peers(on));
        }
        if let (Some(on), true) = (c.peers_start, unset.2) {
            self.want(|i| i.want_peers_start(on));
        }
        if let (Some(on), true) = (c.peers_move, unset.3) {
            self.want(|i| i.want_peers_move(on));
        }
        if let (Some(d), true) = (c.defaults, unset.4) {
            self.want(|i| {
                i.want_defaults(|now| {
                    *now = d;
                    true
                })
            });
        }
    }
}

/// The demo's pretend adding, for development builds and UI tests ([`Desk::demo_join`]): what the screens show at
/// each stage, with the words they show for a real one, and no meeting.
impl Desk {
    /// The names an adding lists: his computers', or the demo's for its pretend adding.
    fn names_for(&self, j: &Joining) -> Vec<String> {
        if j.demo { self.demo_names() } else { self.his_computers().into_iter().map(|(n, _)| n).collect() }
    }

    /// The demo's computers, by name.
    pub(super) fn demo_names(&self) -> Vec<String> {
        let state = self.shared.state.lock().unwrap();
        state.computers.iter().filter(|c| c.is_demo()).map(|c| state.computer_name(&c.id())).collect()
    }

    /// Start a pretend adding at a stage: `joiner-showing`, `joiner-asking`, `joiner-checking`, `inviter-showing`
    /// or `inviter-asking`. Whether it started.
    pub(super) fn demo_joining(&self, stage: &str) -> bool {
        let (role, side, hello) = match stage {
            "joiner-showing" => (Role::Joiner, Side::Shower, false),
            "joiner-asking" => (Role::Joiner, Side::Shower, true),
            "joiner-checking" => (Role::Joiner, Side::Scanner, false),
            "inviter-showing" => (Role::Inviter, Side::Shower, false),
            "inviter-asking" => (Role::Inviter, Side::Scanner, false),
            _ => return false,
        };
        let on = self.shared.chooser.kind();
        // the other device: a PC for a phone, a phone for a Mac or a PC
        let (other_name, other_kind) = if on == DeviceKind::Phone { ("PC".to_string(), ClientKind::Pc) } else { ("iPhone".to_string(), ClientKind::Phone) };
        let until = airband_core::clock::now_secs() + airband_core::join::CODE_LIFE;
        let me = OneTime::new();
        let (code, key, other, their_key) = match side {
            Side::Shower => {
                let code = Code { role, key: me.public(), relay: RELAY.into(), name: name_of(on), kind: kind_of(on), until };
                if hello {
                    let scanner = OneTime::new().public();
                    let key = me.meet(&scanner, &code.key, &scanner);
                    (code, key, Some(Other { name: other_name, kind: other_kind, device: String::new() }), Some(scanner))
                } else {
                    (code, None, None, None)
                }
            }
            Side::Scanner => {
                let code = Code { role: role.other(), key: OneTime::new().public(), relay: RELAY.into(), name: other_name, kind: other_kind, until };
                let key = me.meet(&code.key, &code.key, &me.public());
                (code, key, None, None)
            }
        };
        let turn = self.next_turn();
        *self.shared.joining.lock().unwrap() = Some(Joining { turn, role, side, me, code, key, other, their_key, yes_here: false, yes_there: false, working: false, computers: Vec::new(), links: Vec::new(), main: None, carried: None, kept: false, done: false, failed: None, read: 0, demo: true });
        self.shared.host.changed();
        true
    }

    /// The new device comes to the demo's pretend invitation (`inviter-showing`), as a real one's hello would.
    /// Whether one was waiting.
    pub(super) fn demo_arrives(&self) -> bool {
        let on = self.shared.chooser.kind();
        let (other_name, other_kind) = if on == DeviceKind::Phone { ("PC".to_string(), ClientKind::Pc) } else { ("iPhone".to_string(), ClientKind::Phone) };
        let came = {
            let mut j = self.shared.joining.lock().unwrap();
            j.as_mut().filter(|j| j.demo && j.waits() && j.failed.is_none()).map(|j| {
                let scanner = OneTime::new().public();
                j.key = j.me.meet(&scanner, &j.code.key, &scanner);
                j.their_key = Some(scanner);
                j.other = Some(Other { name: other_name, kind: other_kind, device: String::new() });
            })
        };
        self.shared.host.changed();
        came.is_some()
    }

    /// After his yes on a pretend adding: the other side says yes, and the demo's computers take it.
    fn demo_play(&self, turn: u64) {
        let names = self.demo_names();
        thread::sleep(Duration::from_millis(1200));
        self.with_joining(turn, |j| {
            j.yes_there = true;
            j.working = true;
            j.computers = names.iter().map(|n| JoinComputer { name: n.clone(), state: "Adding\u{2026}".into(), added: false }).collect();
        });
        thread::sleep(Duration::from_millis(1200));
        self.with_joining(turn, |j| {
            let state = match j.role {
                Role::Joiner => "Paired",
                Role::Inviter => "Added",
            };
            for c in &mut j.computers {
                c.state = state.into();
                c.added = true;
            }
            j.done = true;
        });
    }
}

#[cfg(test)]
impl Joining {
    /// The pairing links this side holds.
    pub(crate) fn links_held(&self) -> &[String] {
        &self.links
    }
    /// The code, as a camera would read it.
    pub(crate) fn code_link(&self) -> String {
        self.code.link()
    }
}

/// The words around adding a device and his list of clients that are not in a view: every host says the same.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct JoinWords {
    /// Under Continue on the first screen of the first run: skip the setup and show the code for his phone.
    pub already: String,
    /// Settings: his airband apps (phones, the Mac and PC apps), the heading over them.
    pub devices: String,
    /// Settings, under his apps: the row that opens the ways to add another, and that page's title.
    pub add: String,
    /// Settings, under his computers: the row that opens the ways to pair one `airband pair` was run on, and that
    /// page's title.
    pub add_computer: String,
    /// On either page, on a device with a camera: scan a code (`airband pair`'s, or a new device's).
    pub scan: String,
    /// Add a computer: pair from the link `airband pair` printed, copied here.
    pub paste: String,
    /// Add a device: join from an invitation another of his devices made, copied here.
    pub paste_invite: String,
    /// Settings, on a device with no camera: show a code for his phone to scan.
    pub show_code: String,
    pub show_code_note: String,
    /// The button on that row.
    pub show_code_button: String,
    /// Settings: invite a new device.
    pub pair_new: String,
    pub pair_new_note: String,
    /// The button on that row.
    pub pair_new_button: String,
    /// Settings: his list of clients, and the line under it.
    pub clients: String,
    pub clients_note: String,
    /// What the system's own unlock says it is asked for: adding, and disconnecting.
    pub owner_add: String,
    pub owner_disconnect: String,
    /// Copy's words once it copied.
    pub copied: String,
    /// While his computers are asked.
    pub asking: String,
}

/// The words around adding a device and his list of clients, for this kind of device.
#[uniffi::export]
pub fn join_words(on: DeviceKind) -> JoinWords {
    let this = on.this();
    JoinWords {
        already: match on {
            DeviceKind::Phone => "Already using airband?".into(),
            _ => "I already use airband on my phone".into(),
        },
        devices: "Devices".into(),
        add: "Add a device".into(),
        add_computer: "Add a computer".into(),
        scan: "Scan a code".into(),
        paste: "Paste a link".into(),
        paste_invite: "Paste an invitation".into(),
        show_code: "Show a code for your phone".into(),
        show_code_note: format!("Your phone adds {this} to every computer it\u{2019}s paired with: Settings \u{2192} Add a device \u{2192} Scan a code."),
        show_code_button: "Show code".into(),
        pair_new: "Invite a new device".into(),
        pair_new_button: "Invite".into(),
        pair_new_note: "Show an invitation for a new phone or computer, then add it to every computer here.".into(),
        clients: "Clients".into(),
        clients_note: "Every phone and app paired with your computers.".into(),
        owner_add: "Confirm it\u{2019}s you to add a device to your computers".into(),
        owner_disconnect: "Confirm it\u{2019}s you to disconnect a device from your computers".into(),
        copied: "Copied".into(),
        asking: "Asking your computers\u{2026}".into(),
    }
}
