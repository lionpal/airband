//! A desktop app's notifications, as the phone's are: nothing wakes a desktop app, so while it runs it tells him
//! itself what the tower would have woken his phone for (`airband-cli`'s `tower::push`). A line that is news (an
//! agent's question to him, a request for leave, a report), from an agent he has not put away, while he is not
//! looking at the app. One line, one notification, kept under the line's tag for as long as the line is news:
//! the moment it stops being news (he read it, answered it, the question is over) it is taken down. Newer words
//! for a line already shown (its summary came) take its place quietly. A report is not told while he is on a
//! call, where it is read out; something that needs him is, as the tower does.
//!
//! [`Desk::notices`] is the older, smaller rule (a new question only), which the Mac still uses.
use super::*;
use super::desktop::needs_you;

/// One notification, ready to show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskAlert {
    /// What the system keeps it under ([`notice_tag`]): the same for every notification of this line, so a newer
    /// one takes its place and [`DeskAlerts::withdraw`] takes it down.
    pub tag: String,
    /// The line, by its message id.
    pub message: String,
    pub agent: String,
    /// The agent's team, by its room id.
    pub room: String,
    /// Who it is from ("Shop 2"), or, for a question, that it needs him ("Shop 2 needs you").
    pub title: String,
    /// The computer's name, when he has more than one; else empty.
    pub subtitle: String,
    /// The line's words, without marks.
    pub body: String,
    /// The same for every notification of this agent: what the system groups them under.
    pub thread: String,
    /// How hard it breaks in on him.
    pub level: NoticeLevel,
    /// Newer words for one already shown under `tag`: it takes that one's place with no sound and no banner, and
    /// the host shows nothing when that one is gone (he put it away).
    pub replacing: bool,
    /// The agent's two characters and its team's colour (a place in [`DeskColours::teams`]): drawn as the
    /// sender's picture.
    pub badge: String,
    pub colour: Option<u8>,
    /// What it carries, and its buttons and reply box ([`Desk::toast`]).
    pub toast: DeskToast,
}

/// What to do with the notifications since the last time: show these, and take down those under these tags.
#[derive(Debug, Clone, PartialEq, Eq, Default, uniffi::Record)]
pub struct DeskAlerts {
    pub show: Vec<DeskAlert>,
    pub withdraw: Vec<String>,
}

/// What the desk remembers of its notifications between one [`Desk::alerts`] and the next.
#[derive(Default)]
pub(crate) struct Alerted {
    /// Every line that was news last time, by message id, with the words it had: nothing before the first time.
    known: Option<HashMap<String, String>>,
    /// The lines among them shown as a notification, which are taken down when they stop being news.
    shown: HashSet<String>,
}

/// The most a tag may be: Windows keeps 64 characters.
const TAG_MOST: usize = 64;

/// The tag a notification about `id` (a message, or what the app says of an answer to one) is kept under: the
/// same each time, short enough for any system. An id's end is the part that tells it apart.
#[uniffi::export]
pub fn notice_tag(id: String) -> String {
    let n = id.chars().count();
    if n <= TAG_MOST { id } else { id.chars().skip(n - TAG_MOST).collect() }
}

/// A line that is news now, before it is made ready to show.
struct News {
    message: String,
    agent: String,
    room: String,
    title: String,
    subtitle: String,
    body: String,
    badge: String,
    colour: Option<u8>,
    /// An agent is held waiting on his answer to it.
    holding: bool,
}

#[uniffi::export]
impl Desk {
    /// After the view changed (`rooms` is the view's): the notifications to show and to take down. None the first
    /// time (what was news when the app opened he finds in the app), and none while he is looking at the app
    /// ([`DeskHost::watching`]): what is news then counts as told. What stopped being news is taken down whenever.
    pub fn alerts(&self, rooms: Vec<DeskRoom>) -> DeskAlerts {
        let watching = self.shared.host.watching();
        let news = self.news(&rooms);
        let mut show: Vec<(News, bool)> = Vec::new();
        let mut withdraw: Vec<String> = Vec::new();
        {
            let mut alerted = self.shared.alerted.lock().unwrap_or_else(|e| e.into_inner());
            let now: HashMap<String, String> = news.iter().map(|n| (n.message.clone(), n.body.clone())).collect();
            withdraw.extend(alerted.shown.iter().filter(|id| !now.contains_key(*id)).cloned());
            alerted.shown.retain(|id| now.contains_key(id));
            let Some(known) = alerted.known.replace(now) else { return DeskAlerts::default() };
            for n in news.into_iter().filter(|_| !watching) {
                match known.get(&n.message) {
                    None => {
                        alerted.shown.insert(n.message.clone());
                        show.push((n, false));
                    }
                    // the same line in newer words, while what was shown for it is still up
                    Some(was) if *was != n.body && alerted.shown.contains(&n.message) => show.push((n, true)),
                    Some(_) => {}
                }
            }
        }
        withdraw.sort();
        // made ready with the desk's lock free: the toast takes it
        DeskAlerts { show: show.into_iter().map(|(n, replacing)| self.alert(n, replacing)).collect(), withdraw: withdraw.into_iter().map(notice_tag).collect() }
    }
}

impl Desk {
    /// Every line that is news to him now, oldest first: each agent's question waiting on him, and each line of
    /// an agent's the tower says is news that he has not read, but for a report while he is on a call. Only from
    /// agents in `rooms`: one he put away tells him nothing.
    fn news(&self, rooms: &[DeskRoom]) -> Vec<News> {
        let state = self.shared.state.lock().unwrap();
        let all = state.merged();
        let member = |agent: &str| rooms.iter().find_map(|r| r.members.iter().find(|m| m.id == agent).map(|m| (r, m)));
        let mut news: Vec<News> = Vec::new();
        let mut add = |m: &ChatMessage, room: &DeskRoom, member: &DeskMember, question: bool| {
            if news.iter().any(|n| n.message == m.id) {
                return;
            }
            let holding = question && (m.permission || (member.state == AgentState::Asking && member.question_id == m.id));
            news.push(News {
                message: m.id.clone(),
                agent: member.id.clone(),
                room: room.id.clone(),
                title: if question { needs_you(&member.callsign) } else { member.callsign.clone() },
                subtitle: m.computer_name.clone().unwrap_or_default(),
                body: crate::tile::words(&m.text),
                badge: member.badge.clone(),
                colour: room.colour,
                holding,
            });
        };
        for m in all.iter().filter(|m| !m.his) {
            let Some((room, who)) = m.agent.as_deref().and_then(member) else { continue };
            // the question it waits on him with, open or not as the tower last said
            let asking = who.question_id == m.id;
            let news_now = m.news && state.read.unread(m) && (m.needs_you || !state.calling);
            if asking || news_now {
                add(m, room, who, asking || m.needs_you || m.permission);
            }
        }
        // a question the chat here does not have yet: told in the words the list has of it
        for r in rooms {
            for who in r.members.iter().filter(|w| !w.question_id.is_empty() && !all.iter().any(|m| m.id == w.question_id)) {
                news.push(News { message: who.question_id.clone(), agent: who.id.clone(), room: r.id.clone(), title: needs_you(&who.callsign), subtitle: String::new(), body: crate::tile::words(&who.question), badge: who.badge.clone(), colour: r.colour, holding: who.state == AgentState::Asking });
            }
        }
        news
    }

    /// A line made ready to show.
    fn alert(&self, n: News, replacing: bool) -> DeskAlert {
        let toast = self.toast(DeskNotice { question: n.message.clone(), agent: n.agent.clone(), room: n.room.clone(), title: n.title.clone(), body: n.body.clone() });
        let level = if replacing {
            NoticeLevel::Passive
        } else if n.holding {
            NoticeLevel::TimeSensitive
        } else {
            NoticeLevel::Active
        };
        DeskAlert { tag: notice_tag(n.message.clone()), thread: n.agent.clone(), message: n.message, agent: n.agent, room: n.room, title: n.title, subtitle: n.subtitle, body: n.body, level, replacing, badge: n.badge, colour: n.colour, toast }
    }
}
