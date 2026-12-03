//! What the tower knows about the things at the web addresses in the chat: a pull request, a published page
//! (`airband_core::links`: a thing is a kind only when the tool that made it said so).
//!
//! Kept with the tower's other tables in its database, written by the saver after the state is let go:
//! - each thing a tool said it made, by its address: its kind and what it is called ([`Event::Made`]);
//! - which messages a thing goes with when the agent did not write its address out.
//!
//! An address in a message is a card only when it is exactly the address of such a thing. Any other is a
//! plain link. Nothing is asked of anyone about an address, and nothing is read from how one is spelled.
use super::*;
use airband_core::links::{Link, LinkKind};
use std::collections::BTreeMap;

/// How many of the newest messages keep what their agent's tool made: only the newest few hundred are ever shown.
const MESSAGES_KEPT: usize = 400;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
struct Known {
    /// The kind it is, by the id of that kind's row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    /// When it was last said, in seconds.
    #[serde(default)]
    at: u64,
}

#[derive(Serialize, Deserialize, Default)]
pub(super) struct Book {
    #[serde(default)]
    known: BTreeMap<String, Known>,
    /// By message: the things that go with it whose addresses are not in its words.
    #[serde(default)]
    with: BTreeMap<String, Vec<String>>,
    /// By agent: what its tool has made since it last spoke.
    #[serde(skip)]
    pending: HashMap<String, Vec<String>>,
}

impl Book {
    /// The book kept in the database, with what has not been said for a month let go.
    pub(super) fn settled(mut book: Book) -> Book {
        let oldest = airband_core::clock::now_secs().saturating_sub(super::KEPT_FOR.as_secs());
        book.known.retain(|_, k| k.at >= oldest);
        book
    }
    /// An agent's tool made something. It goes with the next thing that agent says, the first time only: Claude
    /// Code writes its record of a pull request again each time a command touches it (a look at its checks, a
    /// merge), and each of those is not something made, so the card would follow every message after.
    pub(super) fn made(&mut self, agent: &str, address: &str, title: Option<String>, kind: Option<String>) {
        let first = !self.known.contains_key(address);
        let known = self.known.entry(address.to_string()).or_default();
        known.at = airband_core::clock::now_secs();
        if kind.is_some() {
            known.kind = kind;
        }
        if title.is_some() {
            known.title = title;
        }
        if !first {
            return;
        }
        let pending = self.pending.entry(agent.to_string()).or_default();
        pending.retain(|a| a != address);
        pending.push(address.to_string());
    }
    /// The agent said something: what its tool made since it last spoke goes with this message, unless its
    /// words already have the address.
    pub(super) fn said(&mut self, agent: &str, message: &str, words: &str) {
        let Some(made) = self.pending.remove(agent) else { return };
        let written = airband_core::prose::links(words);
        let rest: Vec<String> = made.into_iter().filter(|a| !written.contains(a)).collect();
        if !rest.is_empty() {
            self.with.insert(message.to_string(), rest);
            while self.with.len() > MESSAGES_KEPT {
                self.with.pop_first();
            }
        }
    }
    /// The addresses that go with a message: the ones in its words, then what its agent's tool made.
    fn addresses(&self, message: &str, words: &str) -> Vec<String> {
        let mut all = airband_core::prose::links(words);
        for a in self.with.get(message).into_iter().flatten() {
            if !all.contains(a) {
                all.push(a.clone());
            }
        }
        all
    }
    /// The cards for a message.
    pub(super) fn links(&self, kinds: &[LinkKind], message: &str, words: &str) -> Vec<Link> {
        self.addresses(message, words).iter().map(|address| self.link(kinds, address)).collect()
    }
    fn link(&self, kinds: &[LinkKind], address: &str) -> Link {
        // exactly this address, as the tool gave it: nothing is read from how it is spelled
        let known = self.known.get(address);
        airband_core::links::link(kinds, address, known.and_then(|k| k.kind.as_deref()), known.and_then(|k| k.title.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_tool_made_is_written_with_the_other_tables() {
        let mut inner = Inner::default();
        let before = inner.changes();
        assert!(before.tables.iter().any(|(k, _)| *k == "links"), "the book is one of the kept tables");
        inner.links.made("a1", "https://example.com/pr/1", Some("PR 1".into()), Some("pull-request".into()));
        let after = inner.changes();
        let (_, text) = after.tables.iter().find(|(k, _)| *k == "links").expect("a thing made changes the book's table");
        assert!(text.contains("https://example.com/pr/1"));
        assert!(inner.changes().tables.iter().all(|(k, _)| *k != "links"), "nothing new, nothing written");
    }

    fn kinds() -> Vec<LinkKind> {
        airband_core::catalog::built().links.clone()
    }

    #[test]
    fn what_a_tool_made_goes_with_the_next_thing_its_agent_says() {
        let mut book = Book::default();
        book.made("a1", "https://claude.ai/artifact/abc", Some("Plan".into()), Some("claude-artifact".into()));
        book.made("a1", "https://github.com/a/shop/pull/12", Some("a/shop #12".into()), Some("pull-request".into()));
        book.said("a1", "m1", "The fix is at https://github.com/a/shop/pull/12 and the plan is published.");
        // they went with that message, and do not go with the next
        book.said("a1", "m2", "Done.");
        assert!(book.links(&kinds(), "m2", "Done.").is_empty());
        let cards = book.links(&kinds(), "m1", "The fix is at https://github.com/a/shop/pull/12 and the plan is published.");
        assert_eq!(cards.iter().map(|l| (l.name.as_str(), l.title.as_deref())).collect::<Vec<_>>(), [("Pull request", Some("a/shop #12")), ("Artifact", Some("Plan"))]);
    }

    #[test]
    fn a_thing_said_to_be_made_again_goes_with_no_later_message() {
        let mut book = Book::default();
        let pr = "https://github.com/a/shop/pull/12";
        book.made("a1", pr, Some("a/shop #12".into()), Some("pull-request".into()));
        book.said("a1", "m1", "Opened it.");
        // its checks looked at, then merged: the same record again each time
        book.made("a1", pr, Some("a/shop #12".into()), Some("pull-request".into()));
        book.said("a1", "m2", "Checks are running.");
        book.made("a1", pr, None, Some("pull-request".into()));
        book.said("a1", "m3", "Merged.");
        assert_eq!(book.links(&kinds(), "m1", "Opened it.").len(), 1);
        assert!(book.links(&kinds(), "m2", "Checks are running.").is_empty());
        assert!(book.links(&kinds(), "m3", "Merged.").is_empty());
        // written out, it is still a card
        assert_eq!(book.links(&kinds(), "m4", &format!("See {pr}"))[0].name, "Pull request");
    }

    #[test]
    fn an_address_no_tool_said_anything_about_is_a_plain_link_however_it_reads() {
        let mut book = Book::default();
        book.made("a1", "https://github.com/a/shop/pull/12", None, Some("pull-request".into()));
        let cards = book.links(&kinds(), "m9", "See https://github.com/a/shop/pull/13 and https://github.com/a/shop/pull/12/files and https://github.com/a/shop/pull/12.");
        assert_eq!(cards.iter().map(|l| (l.name.as_str(), l.host.as_str())).collect::<Vec<_>>(), [("", "github.com"), ("", "github.com"), ("Pull request", "github.com")]);
    }
}
