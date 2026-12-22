//! Callsigns: what an agent is called on the radio, read and written. Team names are in `team`, typed tags in `tags`.

mod project;
mod tags;
mod team;
pub use project::TeamKey;
pub use tags::*;
pub use team::*;

/// The most letters a name he gives an agent has, after its team's name.
pub const AGENT_NAME_MOST: usize = 32;

const WORDS: [&str; 13] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

/// An agent's name on the radio: its team's name plus a number word ("shop two"), or plus the name he gave the
/// agent ("warehouse removals"). `project` is the team's name as the callsign writes it (the team itself is
/// known by its id, never by this); `number` holds whichever follows it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Callsign {
    pub project: String,
    pub number: String,
    /// What follows the project's name is a name he gave the session, not a number the tower handed out. Set
    /// where the callsign is made; never worked out from how it reads.
    #[serde(default)]
    pub named: bool,
    /// He gave the name with its team's name in front ("ff pc" in ff), and it is shown so, whole: never by what
    /// follows the team's name alone ("pc"). `number` still holds only what follows, so the callsign reads
    /// "ff pc" once. Set where the name he typed is read ([`Callsign::given`]); never worked out from how it
    /// reads. New within `airband.radio/9`, left out while false: a reader without it sees a name of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub with_team: bool,
}

/// Two callsigns are the same when they read the same: no two agents are called alike, however each came by
/// its name.
impl PartialEq for Callsign {
    fn eq(&self, other: &Self) -> bool {
        self.project == other.project && self.number == other.number
    }
}
impl Eq for Callsign {}

impl Callsign {
    pub fn text(&self) -> String {
        format!("{} {}", self.project, self.number)
    }
    /// Capitalised, to start a sentence.
    pub fn spoken(&self) -> String {
        crate::prose::capital(&self.text())
    }
    /// The callsign a session's own name asks for, in this team: "shop 2" → shop two, "removals" or
    /// "warehouse removals" → warehouse removals. Nothing when the name says nothing beyond the project.
    pub fn titled(team: &str, folder: &str, title: &str) -> Option<Callsign> {
        let project = team.to_string();
        let title = norm(title);
        // his name for it usually starts with the team's or its folder's ("shop 2", "back office fixes"): that part
        // is not said twice
        let words: Vec<&str> = title.split(' ').filter(|w| !w.is_empty()).collect();
        let leads: Vec<String> = std::iter::once(project.clone()).chain(team_names(folder).into_iter().map(TeamName::into_string)).map(|l| l.replace(' ', "")).collect();
        let lead = (1..=words.len()).rev().find(|&n| leads.contains(&words[..n].concat())).unwrap_or(0);
        let rest: Vec<String> = words[lead..].iter().take(4).map(|w| number_word(w)).collect();
        (!rest.is_empty()).then(|| Callsign { project, number: rest.join(" "), named: true, with_team: false })
    }
    /// The callsign a name he typed for an agent gives it, in its team: what follows the team's name. Typed with
    /// the team's name in front ("shop refunds" in shop) or without ("refunds"), it is shop refunds; the team's
    /// name alone names it that ("shop", shown once). With the team's name in front it is shown as he typed it,
    /// whole ([`Callsign::with_team`]); without, by his name alone where that tells it apart. A number alone is a
    /// number ("4" is shop four). The one check every name he types for an agent goes through; `Err` says what a
    /// name must be.
    pub fn given(team: &str, typed: &str) -> Result<Callsign, String> {
        let typed = norm(typed);
        let words: Vec<&str> = typed.split(' ').filter(|w| !w.is_empty()).collect();
        let lead = team.replace(' ', "");
        let skip = (1..words.len()).rev().find(|&n| words[..n].concat() == lead).unwrap_or(0);
        let number = words[skip..].iter().map(|w| number_word(w)).collect::<Vec<_>>().join(" ");
        if number.is_empty() || number.chars().count() > AGENT_NAME_MOST {
            return Err(format!("An agent\u{2019}s name is letters and numbers, {AGENT_NAME_MOST} at most."));
        }
        let named = figure(&number).is_none();
        Ok(Callsign { project: team.to_string(), number, named, with_team: named && skip > 0 })
    }
    /// As a screen shows it: a number as a figure ("shop 3"), a name he gave as he gave it ("warehouse
    /// removals").
    pub fn shown(&self) -> String {
        let rest = self.shown_rest();
        if rest.is_empty() { self.project.clone() } else { format!("{} {rest}", self.project) }
    }
    /// The part after the team, as a screen shows it: "3", or "removals".
    pub fn shown_rest(&self) -> String {
        match figure(&self.number).filter(|_| !self.named) {
            Some(n) => n.to_string(),
            None => self.number.clone(),
        }
    }
    /// Two characters to stand for it where its whole callsign is shown ([`Callsign::shown`]): the initial of
    /// the team's name and then its number, or the initial of the name he gave it. "shop three" is S3,
    /// "catalog part page" is CP, "companies airband airband" is CA.
    pub fn badge(&self) -> String {
        let second = match figure(&self.number).filter(|_| !self.named) {
            Some(n) => n.to_string(),
            None => initial(self.number.split_whitespace().next().unwrap_or("")),
        };
        format!("{}{second}", initial(&self.project))
    }
    /// This callsign as it is called in full: shown and said whole, with the badge of the whole name.
    fn whole(&self) -> Called {
        Called { shown: self.shown(), said: self.text(), badge: self.badge() }
    }
    /// Is this one of the names the tower hands out by number ("shop two"), and not one he gave?
    pub fn numbered(&self) -> bool {
        !self.named
    }
    /// This callsign in another team. A name he gave it goes with it ("warehouse removals" → "shop removals"); a
    /// number was only its place in the team it leaves, so it takes the next free one in the new team. Nothing
    /// when the team's name says nothing.
    pub fn moved_to(&self, team: &str, live: &[Callsign]) -> Option<Callsign> {
        let project = norm(team);
        if project.is_empty() {
            return None;
        }
        let named = Callsign { project: project.clone(), number: self.number.clone(), named: true, with_team: self.with_team };
        Some(if self.named && !live.contains(&named) { named } else { Callsign::next_in(&project, live) })
    }
    /// The next free callsign in this team: its name plus the lowest unused number.
    pub fn next_in(team: &str, live: &[Callsign]) -> Callsign {
        let project = team.to_string();
        let mut n = 1;
        loop {
            let number = number_name(n);
            if !live.iter().any(|c| c.project == project && c.number == number) {
                return Callsign { project, number, named: false, with_team: false };
            }
            n += 1;
        }
    }
}

/// What an agent is called where he sees it and where he hears it, short: as [`short_names`] works it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Called {
    /// As a screen shows it: "airband", "shop 3".
    pub shown: String,
    /// As it is said: "airband", "shop three".
    pub said: String,
    /// Two characters to stand for it, worked out from the name as shown: "A" for "airband", "S3" for
    /// "shop 3", "WR" for "warehouse removals".
    pub badge: String,
}

/// The first letter or figure of a word, as a capital.
fn initial(w: &str) -> String {
    w.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_default()
}

/// The badge of a name of its own, shown without its team's: the initials of its first two words, or of its one
/// word. The same rule as a whole callsign's ([`Callsign::badge`]), where the team's name is the first word.
fn badge_of(shown: &str) -> String {
    shown.split_whitespace().take(2).map(initial).collect()
}

/// What each of these agents (every agent he can see, on every computer) is called, in the same order. An agent
/// with a name of its own goes by that name alone ("airband" for "companies airband airband"), unless he gave it
/// with its team's name in front ("ff pc": shown so, [`Callsign::with_team`]), and by its whole
/// callsign only when the name alone would not tell it apart: another agent has the same name of its own, or the
/// name is another team's whole name. One whose name is its team's name says it once ("mcat", never "mcat mcat").
/// A numbered agent keeps its team's name: a number alone is no name. Worked out from the callsigns alone; the
/// whole callsign is still what a tag or his words may name it by.
pub fn short_names(all: &[Callsign]) -> Vec<Called> {
    all.iter()
        .enumerate()
        .map(|(i, c)| {
            let whole = c.whole();
            // a number is no name of its own, even one its tool gave it ("orders two")
            if !c.named || figure(&c.number).is_some() {
                return whole;
            }
            // he gave it with its team's name in front: as he gave it
            if c.with_team {
                return whole;
            }
            let own = Called { shown: c.number.clone(), said: c.number.clone(), badge: badge_of(&c.number) };
            if c.number == c.project {
                return own;
            }
            let others = || all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, d)| d);
            let alike = others().any(|d| d.named && d.number == c.number);
            let a_team = others().any(|d| d.project == c.number);
            if alike || a_team { whole } else { own }
        })
        .collect()
}

/// [`short_names`] for one roster, worked out once and kept with the callsigns it was worked out from: asked
/// again with the same ones, it answers from what it has.
#[derive(Debug, Clone, Default)]
pub struct Names {
    of: Vec<(Callsign, Called)>,
}

impl Names {
    pub fn new(all: &[Callsign]) -> Names {
        Names { of: all.iter().cloned().zip(short_names(all)).collect() }
    }
    /// Were these the callsigns it was worked out from, in this order? Their names of their own too.
    pub fn of_these(&self, all: &[Callsign]) -> bool {
        self.of.len() == all.len() && self.of.iter().zip(all).all(|((c, _), d)| c == d && c.named == d.named && c.with_team == d.with_team)
    }
    /// What this one is called; its whole callsign when it is not one of them.
    pub fn called(&self, c: &Callsign) -> Called {
        self.of.iter().find(|(have, _)| have == c).map(|(_, called)| called.clone()).unwrap_or_else(|| c.whole())
    }

    /// The names in the same order as the callsigns supplied to `new`.
    pub fn in_order(&self) -> impl Iterator<Item = &Called> + Clone {
        self.of.iter().map(|(_, called)| called)
    }
}

fn norm(t: &str) -> String {
    let lowered = t.to_lowercase().replace(['’', '\''], "");
    lowered.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
fn key(word: &str) -> String {
    norm(word).replace(' ', "")
}
fn number_word(w: &str) -> String {
    match w.parse::<usize>() {
        Ok(n) if n < WORDS.len() => WORDS[n].to_string(),
        _ => w.to_string(),
    }
}
fn digits(number: &str) -> String {
    figure(number).map(|n| n.to_string()).unwrap_or_else(|| number.to_string())
}
/// The word a tower numbers an agent with: "one", "two", and figures past twelve.
pub(crate) fn number_name(n: usize) -> String {
    WORDS.get(n).map(|w| w.to_string()).unwrap_or_else(|| n.to_string())
}


/// A number the tower handed out, as a figure: "three" is "3". The tower writes numbers as its own words up
/// to twelve and as figures past that.
fn figure(number: &str) -> Option<u32> {
    WORDS.iter().position(|w| *w == number).map(|n| n as u32).or_else(|| number.parse().ok())
}

/// What a name he typed finds among the agents on the radio: the one it names, nobody, or several that answer to
/// it alike, which are never told apart by which comes first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found<T> {
    One(T),
    Nobody,
    Several,
}

/// An agent on the radio, as a name finds it: its id, its team's id, its callsign as shown, and its callsign.
#[derive(Debug, Clone)]
pub struct Listed {
    pub id: String,
    pub team: String,
    pub shown: String,
    pub callsign: Callsign,
}

/// The id of the one team whose agents are called by exactly `named`. Two teams whose agents' callsigns begin
/// with the same word (folders that end alike) are several.
pub fn team_called(agents: &[Listed], named: &str) -> Found<String> {
    let mut teams: Vec<&str> = agents.iter().filter(|a| a.callsign.project == named).map(|a| a.team.as_str()).collect();
    teams.sort_unstable();
    teams.dedup();
    match teams.as_slice() {
        [] => Found::Nobody,
        [one] => Found::One((*one).to_string()),
        _ => Found::Several,
    }
}

/// The id of the one agent called exactly `named`, as shown or as its callsign reads.
pub fn agent_called(agents: &[Listed], named: &str) -> Found<String> {
    match agents.iter().filter(|a| a.shown == named || a.callsign.text() == named).collect::<Vec<_>>().as_slice() {
        [] => Found::Nobody,
        [one] => Found::One(one.id.clone()),
        _ => Found::Several,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_name_he_types_for_an_agent_is_what_follows_its_team_however_he_types_it() {
        let given = |team: &str, typed: &str| Callsign::given(team, typed).map(|c| (c.text(), c.named));
        assert_eq!(given("shop", "Refunds"), Ok(("shop refunds".into(), true)));
        // with the team in front, or spaced out, or with stray marks: the same
        assert_eq!(given("shop", "  shop  refunds! "), Ok(("shop refunds".into(), true)));
        assert_eq!(given("companies airband", "companies airband login fix"), Ok(("companies airband login fix".into(), true)));
        // the team's name alone names it that
        assert_eq!(given("shop", "shop"), Ok(("shop shop".into(), true)));
        // a number alone is a number, as the tower writes it
        assert_eq!(given("shop", "4"), Ok(("shop four".into(), false)));
        assert_eq!(given("shop", "shop 13"), Ok(("shop 13".into(), false)));
        // nothing, or too long, is refused with what a name must be
        assert_eq!(given("shop", " !! "), Err("An agent\u{2019}s name is letters and numbers, 32 at most.".into()));
        assert!(given("shop", &"a".repeat(AGENT_NAME_MOST + 1)).is_err());
        assert!(given("shop", &"a".repeat(AGENT_NAME_MOST)).is_ok());
    }

    /// He named an agent in team ff "ff pc" and saw it everywhere as "pc", badge P: a name he typed with its
    /// team's in front is shown as he typed it.
    #[test]
    fn a_name_he_gives_with_its_team_in_front_is_shown_as_he_gave_it() {
        let called = |all: &[Callsign]| short_names(all).into_iter().map(|n| (n.shown, n.said, n.badge)).collect::<Vec<_>>();
        let three = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        let pc = Callsign::given("ff", "FF PC").unwrap();
        assert!(pc.named && pc.with_team);
        // the whole callsign says the team once
        assert_eq!((pc.text(), pc.shown(), pc.badge()), ("ff pc".to_string(), "ff pc".to_string(), "FP".to_string()));
        assert_eq!(called(&[pc.clone(), Callsign::next_in("ff", std::slice::from_ref(&pc))]), [three("ff pc", "ff pc", "FP"), three("ff 1", "ff one", "F1")]);
        // typed without the team's name: his name alone, as before
        let removals = Callsign::given("warehouse", "removals").unwrap();
        assert!(!removals.with_team);
        assert_eq!(called(std::slice::from_ref(&removals)), [three("removals", "removals", "R")]);
        // typed with it: whole
        let whole = Callsign::given("warehouse", "warehouse removals").unwrap();
        assert!(whole.with_team && whole == removals);
        assert_eq!(called(std::slice::from_ref(&whole)), [three("warehouse removals", "warehouse removals", "WR")]);
        assert_eq!(Callsign::given("companies airband", "companies airband login fix").map(|c| c.with_team), Ok(true));
        // a number typed with the team's name is a number, and a tool's title is shortened as before
        assert_eq!(Callsign::given("shop", "shop 4").map(|c| (c.named, c.with_team)), Ok((false, false)));
        let titled = Callsign::titled("companies airband", "/c/companies/airband", "companies airband airband").unwrap();
        assert!(!titled.with_team);
        assert_eq!(called(&[titled])[0].0, "airband");
        // kept apart by the roster's memory: the same callsign shown short and shown whole are not one roster
        let names = Names::new(std::slice::from_ref(&whole));
        assert!(!names.of_these(std::slice::from_ref(&removals)) && names.of_these(std::slice::from_ref(&whole)));
        // it goes with the name to another team
        assert!(pc.moved_to("gg", &[]).is_some_and(|c| c.with_team && c.shown() == "gg pc"));
        // on the wire: left out while false, and a record from before it is a name of its own, shown short
        assert!(!serde_json::to_string(&removals).unwrap().contains("with_team"));
        assert!(serde_json::to_string(&pc).unwrap().contains(r#""with_team":true"#));
        let old: Callsign = serde_json::from_str(r#"{"project":"ff","number":"pc","named":true}"#).unwrap();
        assert!(!old.with_team);
        assert_eq!(called(&[old]), [three("pc", "pc", "P")]);
    }

    #[test]
    fn a_name_he_gave_with_its_team_in_front_is_found_by_it_whole_and_by_his_name() {
        let pc = Callsign::given("ff", "ff pc").unwrap();
        let live = [pc.clone(), Callsign::next_in("ff", std::slice::from_ref(&pc)), Callsign::given("shop", "1").unwrap()];
        assert_eq!(parse_utterance("@ffpc stop", &live).to, vec![0]);
        assert_eq!(parse_utterance("@ff-pc stop", &live).to, vec![0]);
        assert_eq!(parse_utterance("@pc stop", &live).to, vec![0]);
        assert_eq!(parse_utterance("@ff stop", &live).to, vec![0, 1]);
        let shown = short_names(&live);
        let listed: Vec<Listed> = live.iter().zip(&shown).enumerate().map(|(i, (c, n))| Listed { id: i.to_string(), team: c.project.clone(), shown: n.shown.clone(), callsign: c.clone() }).collect();
        assert_eq!(agent_called(&listed, "ff pc"), Found::One("0".to_string()));
        assert_eq!(agent_called(&listed, "ff 1"), Found::One("1".to_string()));
    }

    #[test]
    fn an_agent_goes_by_its_own_name_alone_unless_that_would_not_tell_it_apart() {
        let c = |project: &str, number: &str, named: bool| Callsign { project: project.into(), number: number.into(), named, with_team: false };
        let shown = |all: &[Callsign]| short_names(all).into_iter().map(|n| n.shown).collect::<Vec<_>>();
        // a name of its own nobody else has: that alone
        assert_eq!(shown(&[c("companies airband", "airband", true), c("companies airband", "two", false)]), ["airband", "companies airband 2"]);
        // and said so, while a number is said as a word
        assert_eq!(short_names(&[c("shop", "three", false), c("warehouse", "removals", true)]).into_iter().map(|n| n.said).collect::<Vec<_>>(), ["shop three", "removals"]);
        // two with the same name of their own: both whole
        assert_eq!(shown(&[c("shop", "fixes", true), c("site", "fixes", true)]), ["shop fixes", "site fixes"]);
        // a name of its own that is another team's whole name: whole
        assert_eq!(shown(&[c("work", "shop", true), c("shop", "one", false)]), ["work shop", "shop 1"]);
        // a name that is its own team's: said once
        assert_eq!(shown(&[c("mcat", "mcat", true), c("mcat", "two", false)]), ["mcat", "mcat 2"]);
        // a numbered agent keeps its team's name, even alone
        assert_eq!(shown(&[c("shop", "one", false)]), ["shop 1"]);
        // and so does one its tool called by a number
        assert_eq!(shown(&[c("orders", "two", true), c("orders", "refunds", true)]), ["orders two", "refunds"]);
        // kept for its roster, and asked about one that is not in it, the whole callsign
        let all = [c("companies airband", "airband", true), c("shop", "one", false)];
        let names = Names::new(&all);
        assert!(names.of_these(&all) && !names.of_these(&all[..1]));
        assert_eq!(names.called(&all[0]).said, "airband");
        assert_eq!(names.called(&c("site", "two", false)).shown, "site 2");
    }

    #[test]
    fn a_team_is_named_by_the_last_part_of_a_folder_and_a_callsign_is_shown_with_a_figure() {
        let names = |folder: &str| team_names(folder).into_iter().map(TeamName::into_string).collect::<Vec<_>>();
        let tn = |t: &str| TeamName::new(t).unwrap();
        assert_eq!(names("/work/Shop Front/").first().map(String::as_str), Some("shop front"));
        assert_eq!(team_name("garden").as_deref(), Some("garden"));
        // a name he typed is never read as a path
        assert_eq!(team_name("shop/front").as_deref(), Some("shop front"));
        // nothing a team could be called
        assert_eq!((team_name("/"), team_name("  "), team_name("!!")), (None, None, None));
        assert!(TeamName::new("!!").is_err() && TeamName::new("a name far longer than any team may have").is_err());
        assert_eq!(names("/a/Work/shop/"), ["shop", "work shop", "a work shop"]);
        assert_eq!(names("/"), Vec::<String>::new());
        assert_eq!(team_on("Sam's Laptop", &tn("shop")), "sams laptop shop");
        // N22: a folder's names and a computer's in front keep to the length he may name a team, so the tower
        // never gives a team a name it would refuse him
        let long = team_names("/work/an extremely long client project name/the actual repository");
        assert!(!long.is_empty() && long.iter().all(|n| TeamName::new(n.as_str()).as_ref() == Ok(n)), "{long:?}");
        assert_eq!(long[0], "the actual repository");
        assert_eq!(names("/x/abcdefghijklmnopqrstuvwxyz0123"), ["abcdefghijklmnopqrstuvwx"]);
        let on = team_on("Samantha's MacBook Pro", &long[0]);
        assert!(TeamName::new(on.as_str()).as_ref() == Ok(&on), "{on}");
        assert_eq!(team_on("Samantha's MacBook Pro", &tn("shop")), "samanthas macbook shop");
        let c = |project: &str, number: &str, named: bool| Callsign { project: project.into(), number: number.into(), named, with_team: false };
        assert_eq!((c("shop", "three", false).shown(), c("warehouse", "removals", true).shown(), c("shop", "13", false).shown()), ("shop 3".to_string(), "warehouse removals".to_string(), "shop 13".to_string()));
    }

    #[test]
    fn a_session_takes_the_name_he_gave_it() {
        let c = |p: &str, n: &str| Callsign { project: p.into(), number: n.into(), named: !WORDS.contains(&n), with_team: false };
        // a name he gave is one whatever it reads like: "shop 2" is his name for it, not the tower's number
        let t = |p: &str, n: &str| Callsign { project: p.into(), number: n.into(), named: true, with_team: false };
        assert_eq!(Callsign::titled("shop", "/x/shop", "shop 2"), Some(t("shop", "two")));
        assert_eq!(Callsign::titled("warehouse", "/x/warehouse", "warehouse removals"), Some(t("warehouse", "removals")));
        assert_eq!(Callsign::titled("backoffice", "/x/backoffice", "Back Office: login fix"), Some(t("backoffice", "login fix")));
        assert_eq!(Callsign::titled("shop", "/x/shop", "curriculum"), Some(t("shop", "curriculum")));
        assert_eq!(Callsign::titled("shop", "/x/shop", "shop"), None);
        // in a team other than its folder's: neither name is said twice
        assert_eq!(Callsign::titled("returns", "/x/orders", "orders hooks"), Some(t("returns", "hooks")));
        assert_eq!(Callsign::titled("work shop", "/b/work/shop", "shop labels"), Some(t("work shop", "labels")));
        let live = [c("warehouse", "removals"), c("warehouse", "one"), c("backoffice", "login fix")];
        // only a tag addresses: his own words are not read here
        assert!(parse_utterance("warehouse removals, stop", &live).to.is_empty());
        assert!(parse_utterance("@one stop", &live).to.is_empty());
        assert_eq!(parse_utterance("@removals stop", &live).to, vec![0]);
        assert_eq!(parse_utterance("@backofficeloginfix ship", &live).to, vec![2]);
        assert_eq!(parse_utterance("@warehouse stop", &live).to, vec![0, 1]);
    }

    use super::*;

    fn live() -> Vec<Callsign> {
        [("shop", "one"), ("shop", "two"), ("backoffice", "one")].iter().map(|(p, n)| Callsign { project: p.to_string(), number: n.to_string(), named: false, with_team: false }).collect()
    }
    fn p(t: &str) -> (Option<usize>, String) {
        let u = parse_utterance(t, &live());
        // the one agent named, when exactly one was
        ((u.to.len() == 1).then(|| u.to[0]), u.rest)
    }

    #[test]
    fn his_own_words_address_nobody_here_and_are_never_an_order_to_the_tower() {
        // who these are for is a model's to say, and they reach the agent as he said them. A word behind a
        // slash is words too: a control comes from a button, as what it is.
        for said in ["Shop two, rewrite both questions.", "shop 2 leave them", "back office, ship it", "Everyone, wrap up for the night", "Tower, status", "yes go ahead and fix it", "skip", "/more", "/launch shop fix it", "/poke"] {
            assert_eq!(p(said), (None, said.to_string()), "{said}");
        }
    }
    #[test]
    fn a_tag_alone() {
        assert_eq!(p("@shop1"), (Some(0), String::new()));
    }
    #[test]
    fn typed_tags_reach_one_a_group_or_everyone() {
        let to = |t: &str| parse_utterance(t, &live()).to;
        assert_eq!(to("@shop2 leave them"), vec![1]);
        assert_eq!(to("@shop-two leave them"), vec![1]);
        assert_eq!(to("@shop stop and commit"), vec![0, 1]);
        assert_eq!(to("@shop1 @backoffice status report please"), vec![0, 2]);
        assert_eq!(to("@all stop"), vec![0, 1, 2]);
        assert_eq!(parse_utterance("@shop2 @backoffice ship it", &live()).rest, "ship it");
        // a tag for nobody is part of the message, not addressing
        assert_eq!(parse_utterance("@nobody hello", &live()).rest, "@nobody hello");
    }
    #[test]
    fn his_line_breaks_and_indents_reach_the_agent_as_he_wrote_them() {
        // M2: the words were split on whitespace and joined with one space, so a pasted trace arrived flat
        let pasted = "this fails:\n\n  at main (a.rs:3)\n\tat run (b.rs:9)\n- one  two";
        assert_eq!(p(pasted), (None, pasted.to_string()));
        assert_eq!(p(&format!("@shop2\n{pasted}\n")), (Some(1), pasted.to_string()));
        assert_eq!(parse_utterance(&format!("  @shop1  @backoffice   {pasted}"), &live()), Parsed { to: vec![0, 2], rest: pasted.to_string() });
        // a tag in the middle of his words is his words
        assert_eq!(p("ship it\n@shop1 too").1, "ship it\n@shop1 too");
        // the first line's indentation, after a tag on a line of its own, is his too
        assert_eq!(p("@shop2\n    fn x()\n        y()"), (Some(1), "    fn x()\n        y()".to_string()));
        assert_eq!(p("@shop2\n\n\tfn x()"), (Some(1), "\tfn x()".to_string()));
        assert_eq!(p("@shop2   leave it"), (Some(1), "leave it".to_string()));
        assert_eq!(p("@shop2\n@shop1\n  both").1, "  both");
    }

    /// The badge is worked out from the name as shown, by one rule for a short name and a whole one.
    #[test]
    fn the_badge_follows_the_name_as_shown() {
        let c = |project: &str, number: &str, named: bool| Callsign { project: project.into(), number: number.into(), named, with_team: false };
        let badges = |all: &[Callsign]| short_names(all).into_iter().map(|n| (n.shown, n.badge)).collect::<Vec<_>>();
        let pair = |shown: &str, badge: &str| (shown.to_string(), badge.to_string());
        // shown by its own name: the badge of that name, never of the whole callsign
        assert_eq!(badges(&[c("companies airband", "airband", true), c("shop", "three", false)]), [pair("airband", "A"), pair("shop 3", "S3")]);
        assert_eq!(badges(&[c("work", "warehouse removals", true)]), [pair("warehouse removals", "WR")]);
        // two alike, shown whole: the badge of the whole name
        assert_eq!(badges(&[c("shop", "fixes", true), c("site", "fixes", true)]), [pair("shop fixes", "SF"), pair("site fixes", "SF")]);
        assert_eq!(badges(&[c("companies airband", "airband", true), c("other", "airband", true)])[0], pair("companies airband airband", "CA"));
        // one not in the roster it was worked out for is called whole, with the whole name's badge
        assert_eq!(Names::new(&[]).called(&c("shop", "twelve", false)).badge, "S12");
        // its team renamed while he looks: the badge follows the name shown now, worked out again
        let before = [c("companies airband", "airband", true), c("companies airband", "two", true)];
        let after = [c("airband", "airband", true), c("airband", "two", true)];
        let names = Names::new(&before);
        assert!(!names.of_these(&after), "a renamed team is not seen as a change");
        assert_eq!(badges(&after), [pair("airband", "A"), pair("airband two", "AT")]);
    }
    #[test]
    fn next_callsign() {
        assert_eq!(Callsign::next_in("shop", &live()).text(), "shop three");
        assert_eq!(Callsign::next_in("my app", &live()).text(), "my app one");
        assert_eq!(live()[0].spoken(), "Shop one");
    }


    #[test]
    fn a_badge_is_the_team_and_the_number_or_name() {
        let c = |project: &str, number: &str, named: bool| Callsign { project: project.into(), number: number.into(), named, with_team: false };
        assert_eq!(c("shop", "three", false).badge(), "S3");
        assert_eq!(c("catalog", "part page", true).badge(), "CP");
        assert_eq!(c("backoffice", "f1", true).badge(), "BF");
        assert_eq!(c("shop", "twelve", false).badge(), "S12");
        assert_eq!(c("orders", "", false).badge(), "O");
        // a name he gave that reads like a number is still a name
        assert_eq!((c("shop", "one", true).shown(), c("shop", "one", true).badge()), ("shop one".to_string(), "SO".to_string()));
    }

    #[test]
    fn a_name_finds_one_team_or_agent_by_its_id_and_never_picks_between_two_called_alike() {
        let listed = |id: &str, team: &str, project: &str, number: &str| {
            let callsign = Callsign { project: project.into(), number: number.into(), named: false, with_team: false };
            Listed { id: id.into(), team: team.into(), shown: callsign.shown(), callsign }
        };
        let agents = [listed("a", "/w/shop", "shop", "one"), listed("b", "/w/garden", "garden", "one"), listed("c", "/w/garden", "garden", "two")];
        assert_eq!(team_called(&agents, "garden"), Found::One("/w/garden".into()));
        assert_eq!(team_called(&agents, "orchard"), Found::Nobody);
        assert_eq!(agent_called(&agents, "garden two"), Found::One("c".into()));
        assert_eq!(agent_called(&agents, "garden three"), Found::Nobody);
        let twins = [listed("a", "/w/shop", "shop", "one"), listed("b", "/v/shop", "shop", "one")];
        assert_eq!(agent_called(&twins, "shop one"), Found::Several);
        assert_eq!(team_called(&twins, "shop"), Found::Several);
    }
}
