//! Search: the lines of every computer's chat that have his words in them, newest first, and opening one of
//! them. Each computer looks through everything it keeps, so what agents that have since gone said is found too;
//! a computer that cannot be asked (not answering, or an airband from before search) is looked through in what
//! the phone keeps of it. Only what he said and what agents said to him is found: not what one agent said to
//! another, of which there is far more.
use super::*;

/// How many found lines a search shows.
const FOUND_MOST: usize = 60;

/// One line a search found.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskFound {
    /// The line's id, and its computer's ([`DeskComputer::id`]): what [`Desk::open_found`] and
    /// [`Desk::found_lines`] take.
    pub id: String,
    pub computer: String,
    /// What that computer is called.
    pub computer_name: String,
    /// Its agent, by id: who said it, or the first agent he said it to. None for a line of no agent.
    pub agent: Option<String>,
    /// Who it is from, as the chat shows it; for his own words, who they went to.
    pub who: String,
    pub badge: String,
    pub colour: Option<u8>,
    /// He said it.
    pub his: bool,
    /// Milliseconds since 1970.
    pub at: u64,
    /// The line in three parts: before his words, his words as the line has them, and after. A client draws
    /// the middle one marked. `found` is empty when the words are in a part of the message the line does not show.
    pub before: String,
    pub found: String,
    pub after: String,
    /// Its agent is no longer on its computer: there is no chat to open, and [`Desk::found_lines`] gives what
    /// was said around it to read.
    pub ended: bool,
}

/// One line of what was said around a found line, to read where he searched.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskFoundLine {
    pub id: String,
    pub who: String,
    pub his: bool,
    pub at: u64,
    pub text: String,
    /// It is the line he found.
    pub found: bool,
}

/// A line cut at the first place his words are in it, in any case: what is before them, they as written there,
/// and what is after. All of it before, and nothing found, when they are not in it.
pub(crate) fn parts(text: &str, words: &str) -> (String, String, String) {
    let want: Vec<char> = words.trim().chars().flat_map(char::to_lowercase).collect();
    if want.is_empty() {
        return (text.into(), String::new(), String::new());
    }
    for (from, _) in text.char_indices() {
        // how far into the line the words reach from here, read letter by letter in lower case
        let mut left = want.iter();
        let mut next = left.next();
        let mut end = from;
        for (at, c) in text[from..].char_indices() {
            if next.is_none() {
                break;
            }
            let mut same = true;
            for low in c.to_lowercase() {
                same &= next == Some(&low);
                next = left.next();
            }
            if !same {
                end = from;
                next = Some(&' ');
                break;
            }
            end = from + at + c.len_utf8();
        }
        if next.is_none() && end > from {
            return (text[..from].into(), text[from..end].into(), text[end..].into());
        }
    }
    (text.into(), String::new(), String::new())
}

/// Who a line is from, as a found line says it: for his own words, who they went to.
fn who(m: &ChatMessage) -> String {
    if m.his && !m.to.is_empty() { format!("You → {}", m.to.join(", ")) } else { m.from.clone() }
}

/// He said it, or an agent said it to him: not a line between agents, nor one not worth his attention.
fn for_him(m: &ChatMessage) -> bool {
    m.his || (!m.fyi && m.peer.is_none() && m.to_agents.is_empty())
}

/// An agent with his words in a line of its chat that the phone keeps: found for the list of agents.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskAgentSaid {
    /// The agent, by id: who said the line, or the first agent he said it to.
    pub agent: String,
    /// The newest such line: when, in milliseconds since 1970, and its three parts as in [`DeskFound`].
    pub at: u64,
    pub before: String,
    pub found: String,
    pub after: String,
}

/// Of `lines` with his words in them, the newest of each agent in `live`, the newest first.
fn said(lines: impl Iterator<Item = ChatMessage>, live: &HashSet<String>, words: &str, into: &mut Vec<DeskAgentSaid>) {
    for m in lines.filter(for_him) {
        let Some(agent) = m.agent.clone().or_else(|| m.to_agents.first().cloned()).filter(|a| live.contains(a)) else { continue };
        match into.iter_mut().find(|s| s.agent == agent) {
            Some(have) if have.at >= m.at => {}
            have => {
                let (before, found, after) = parts(&m.text, words);
                let new = DeskAgentSaid { agent, at: m.at, before, found, after };
                match have {
                    Some(have) => *have = new,
                    None => into.push(new),
                }
            }
        }
    }
    into.sort_by_key(|s| std::cmp::Reverse(s.at));
}

/// `agents` with the one last heard of first, by when each was (`at`); the rest after, as they were given.
fn by_newest(mut agents: Vec<String>, at: &std::collections::HashMap<String, u64>) -> Vec<String> {
    agents.sort_by_key(|a| std::cmp::Reverse(at.get(a).copied().unwrap_or(0)));
    agents
}

/// A computer to search: its id, what it is called, its radio, whether it answers now, and who is on it now.
type Asked = (String, String, Arc<Radio>, bool, HashSet<String>);

#[uniffi::export]
impl Desk {
    /// The lines that have `words` in them, from every computer's chat, newest first. Blocks while his computers
    /// answer: call it off the main thread. Nothing for no words.
    pub fn search(&self, words: String) -> Vec<DeskFound> {
        if words.trim().is_empty() {
            return Vec::new();
        }
        // each computer to ask, with what it is called and who is on it now
        let asked: Vec<Asked> = {
            let state = self.shared.state.lock().unwrap();
            state.computers.iter().map(|c| (c.id().as_str().to_string(), state.computer_name(&c.id()), c.radio.clone(), c.online, c.agents.iter().map(|a| a.id.clone()).collect())).collect()
        };
        let words = words.as_str();
        let mut found: Vec<DeskFound> = std::thread::scope(|all| {
            let asking: Vec<_> = asked
                .iter()
                .map(|(computer, name, radio, online, live)| {
                    all.spawn(move || {
                        // a computer that does not answer the search is looked through in what the phone keeps
                        let lines = online.then(|| radio.search(words).ok()).flatten().unwrap_or_else(|| radio.kept_with(words));
                        lines
                            .into_iter()
                            .map(crate::chat::chat)
                            // a computer whose airband is older sends the lines between agents too
                            .filter(for_him)
                            .map(|m| {
                                let agent = m.agent.clone().or_else(|| m.to_agents.first().cloned());
                                let (before, found, after) = parts(&m.text, words);
                                DeskFound {
                                    ended: agent.as_ref().is_some_and(|a| !live.contains(a)),
                                    who: who(&m),
                                    id: m.id,
                                    computer: computer.clone(),
                                    computer_name: name.clone(),
                                    agent,
                                    badge: m.badge,
                                    colour: m.colour,
                                    his: m.his,
                                    at: m.at,
                                    before,
                                    found,
                                    after,
                                }
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            asking.into_iter().flat_map(|a| a.join().unwrap_or_default()).collect()
        });
        // the newest first, whichever computer it is on
        found.sort_by_key(|f| std::cmp::Reverse(f.at));
        found.truncate(FOUND_MOST);
        found
    }

    /// The agents now on his computers with `words` in a line he said or they said to him, the one that said them
    /// last first. Looks only through what the phone keeps of each chat, so it asks no computer and is quick
    /// enough to call as he types, off the main thread. Nothing for no words.
    pub fn agents_saying(&self, words: String) -> Vec<DeskAgentSaid> {
        let mut found = Vec::new();
        if words.trim().is_empty() {
            return found;
        }
        let asked: Vec<(Arc<Radio>, HashSet<String>)> = self.shared.state.lock().unwrap().computers.iter().map(|c| (c.radio.clone(), c.agents.iter().filter(|a| !a.archived && !a.hidden).map(|a| a.id.clone()).collect())).collect();
        for (radio, live) in &asked {
            said(radio.kept_with(&words).into_iter().map(crate::chat::chat), live, &words, &mut found);
        }
        found
    }

    /// These agents, by id, the one whose chat last had a line first: for agents found by name. Goes by what the
    /// phone keeps, so it asks no computer. One with no line kept comes last, in the order given.
    pub fn newest_first(&self, agents: Vec<String>) -> Vec<String> {
        let radios: Vec<Arc<Radio>> = self.shared.state.lock().unwrap().computers.iter().map(|c| c.radio.clone()).collect();
        let mut at = std::collections::HashMap::new();
        for radio in &radios {
            radio.newest_of(&mut at);
        }
        by_newest(agents, &at)
    }

    /// What was said around a found line in its agent's chat, oldest first, the line among them: to read where
    /// he searched, for an agent that has gone. Blocks. Nothing when its computer cannot give it.
    pub fn found_lines(&self, id: String, computer: String) -> Vec<DeskFoundLine> {
        let Some(radio) = self.shared.state.lock().unwrap().computers.iter().find(|c| c.id().as_str() == computer).map(|c| c.radio.clone()) else { return Vec::new() };
        let lines = radio.lines_around(&id).unwrap_or_default();
        lines.into_iter().map(crate::chat::chat).map(|m| DeskFoundLine { found: m.id == id, who: who(&m), id: m.id, his: m.his, at: m.at, text: m.text }).collect()
    }

    /// Every message in `agent_id`'s chat that carries pictures, videos, or files, newest first. Asks the
    /// computer that runs the agent for its full stored history and merges with any local messages on the phone
    /// (falling back to local messages on older towers or when offline). Blocks: call off the main thread.
    pub fn agent_media(&self, agent_id: String) -> Vec<ChatMessage> {
        let found = {
            let state = self.shared.state.lock().unwrap();
            state.with_agent(&agent_id).map(|c| (c.id(), c.radio.clone()))
        };
        let Some((station, radio)) = found else { return Vec::new() };
        let remote = radio.agent_media(&agent_id).unwrap_or_default();
        let mut state = self.shared.state.lock().unwrap();
        let Some(computer) = state.computer(&station) else { return Vec::new() };
        let local_matches = |m: &ChatMessage| {
            (!m.pictures.is_empty() || !m.files.is_empty())
                && (m.agent.as_deref() == Some(agent_id.as_str()) || (m.his && m.to_agents.iter().any(|a| a == &agent_id)))
        };
        let mut by_id: HashMap<String, ChatMessage> = HashMap::new();
        for m in computer.messages.iter().filter(|m| local_matches(m)) {
            let mut m = m.clone();
            if let Some(looks) = super::uploads::looks_of(&state, &m.id, &m.pictures) {
                m.pictures = looks;
            } else if !m.pictures.is_empty() {
                m.pictures = super::uploads::videos_on_phone(&computer.radio, &m.pictures);
            }
            by_id.insert(m.id.clone(), m);
        }
        for raw in remote {
            let mut m = crate::chat::chat(raw);
            if m.pictures.is_empty() && m.files.is_empty() {
                continue;
            }
            if !by_id.contains_key(&m.id) {
                if let Some(looks) = super::uploads::looks_of(&state, &m.id, &m.pictures) {
                    m.pictures = looks;
                } else if !m.pictures.is_empty() {
                    m.pictures = super::uploads::videos_on_phone(&computer.radio, &m.pictures);
                }
                by_id.insert(m.id.clone(), m);
            }
        }
        for id in by_id.keys() {
            state.media_station.insert(id.clone(), station.clone());
        }
        let mut out: Vec<ChatMessage> = by_id.into_values().collect();
        out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.seq.cmp(&a.seq)));
        out
    }

    /// He picked a found line whose agent is still on its computer: he looks at that agent, with the line and
    /// what was said around it in its chat, and [`DeskView::opening`] names the line so the chat is brought to
    /// it. False when its agent has gone or its computer is not his any more: nothing is opened, and
    /// [`Desk::found_lines`] is what there is to read. Blocks while its computer is asked for the lines.
    pub fn open_found(&self, id: String, computer: String) -> bool {
        let Some(radio) = self.shared.state.lock().unwrap().computers.iter().find(|c| c.id().as_str() == computer).map(|c| c.radio.clone()) else { return false };
        // from its computer when it can give them; a line the phone has is opened without
        let around = radio.lines_around(&id).unwrap_or_default();
        let line = around.iter().find(|m| m.id.as_str() == id).cloned().map(crate::chat::chat).or_else(|| radio.history().into_iter().find(|m| m.id == id));
        let Some(line) = line else { return false };
        let Some(agent) = line.agent.clone().or_else(|| line.to_agents.first().cloned()) else { return false };
        if !self.shared.state.lock().unwrap().computers.iter().any(|c| c.id().as_str() == computer && c.agents.iter().any(|a| a.id == agent)) {
            return false;
        }
        radio.keep_found(&around);
        let station = {
            let mut state = self.shared.state.lock().unwrap();
            let Some(c) = state.computers.iter_mut().find(|c| c.id().as_str() == computer) else { return false };
            c.messages = radio.history();
            c.id()
        };
        self.look(None, Some(agent.clone()));
        self.shared.state.lock().unwrap().opening = Some(Opening::found(station, id, agent, line.at));
        self.shared.host.changed();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{for_him, parts, said};
    use std::collections::HashSet;
    use crate::desk::tests::msg;

    #[test]
    fn only_his_lines_and_what_agents_said_to_him_are_found() {
        let to_him = msg("m1", 1, "shop", "team", false);
        let his = crate::ChatMessage { his: true, to_agents: vec!["a".into()], ..to_him.clone() };
        let between = crate::ChatMessage { to_agents: vec!["b".into()], ..to_him.clone() };
        let aside = crate::ChatMessage { fyi: true, ..to_him.clone() };
        assert!(for_him(&his) && for_him(&to_him) && !for_him(&between) && !for_him(&aside));
    }

    #[test]
    fn each_live_agent_is_found_once_by_its_newest_line_the_newest_first() {
        let line = |id: &str, seq: u64, agent: &str, text: &str| crate::ChatMessage { agent: Some(agent.into()), text: text.into(), ..msg(id, seq, "shop", "team", false) };
        let live: HashSet<String> = ["a".to_string(), "b".to_string()].into();
        let lines = vec![
            line("m1", 1, "a", "the deploy began"),
            line("m2", 2, "b", "Deploy is slow"),
            line("m3", 3, "a", "deploy done"),
            // one that has gone is not in the list to go to
            line("m4", 4, "gone", "deploy"),
            // nor is a line between agents a reason to find one
            crate::ChatMessage { to_agents: vec!["b".into()], ..line("m5", 5, "a", "deploy") },
            // what he said finds the agent he said it to
            crate::ChatMessage { his: true, agent: None, to_agents: vec!["b".into()], ..line("m6", 6, "b", "redo the deploy") },
        ];
        let mut found = Vec::new();
        said(lines.into_iter(), &live, "deploy", &mut found);
        assert_eq!(found.iter().map(|s| (s.agent.as_str(), s.at, s.found.as_str())).collect::<Vec<_>>(), [("b", 6, "deploy"), ("a", 3, "deploy")]);
    }

    #[test]
    fn found_agents_come_newest_first_and_those_never_heard_of_last_as_given() {
        let at = [("a".to_string(), 5), ("b".to_string(), 9)].into();
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(super::by_newest(ids(&["x", "a", "y", "b"]), &at), ids(&["b", "a", "x", "y"]));
    }

    #[test]
    fn a_line_is_cut_where_his_words_are_in_any_case() {
        let cut = |text: &str, words: &str| {
            let (a, b, c) = parts(text, words);
            [a, b, c]
        };
        assert_eq!(cut("The Deploy finished", "deploy"), ["The ", "Deploy", " finished"]);
        assert_eq!(cut("deploy", "DEPLOY"), ["", "deploy", ""]);
        assert_eq!(cut("a café opened", "CAFÉ o"), ["a ", "café o", "pened"]);
        assert_eq!(cut("dede ploy deploy", "deploy"), ["dede ploy ", "deploy", ""]);
        // not in it, or nothing looked for: the line whole, nothing marked
        assert_eq!(cut("nothing here", "deploy"), ["nothing here", "", ""]);
        assert_eq!(cut("anything", "  "), ["anything", "", ""]);
        assert_eq!(cut("dep", "deploy"), ["dep", "", ""]);
    }
}
