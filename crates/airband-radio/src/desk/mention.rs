//! The box he types in, when the word he is typing starts with `@`: the agents whose names hold what follows it.
//! Picking one puts its tag in the box in place of what he typed, and leaves him where he is: the tag is what
//! sends his words to it, as one he typed in full would.
use super::slash::AgentPick;
use super::*;

/// The agents the box offers while he types an `@` word.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MentionsView {
    pub items: Vec<MentionOffer>,
}

/// One agent he can pick, and what the box holds once he has.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MentionOffer {
    pub agent: AgentPick,
    /// What its team is called.
    pub team: String,
    /// The box without the `@` word.
    pub rest: String,
    /// The box with the `@` word made that agent's whole tag, and a space after it for what he says to it.
    pub insert: String,
}

/// The word at the end of the box, when it starts with `@` (at the start of the box or after a space): where it
/// starts, and what follows the `@`.
fn mentioning(text: &str) -> Option<(usize, &str)> {
    let start = text.char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(i, c)| i + c.len_utf8());
    text[start..].strip_prefix('@').map(|name| (start, name))
}

/// A name as it is matched: in lower case, without spaces.
fn squeezed(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

/// The tag that names this agent and no other, as the tower reads tags: its team and its own name, without
/// spaces.
fn tag(c: &Callsign) -> String {
    format!("{}{}", c.project, c.number).chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

/// The agents the box offers now; nothing while the word he is typing is not an `@` word, or no agent's name
/// holds it. Those whose name starts with it come first.
pub(super) fn view(state: &State) -> Option<MentionsView> {
    let text = &state.slash.text;
    let (start, name) = mentioning(text)?;
    let name = squeezed(name);
    let before = text[..start].trim_end();
    let rest = if before.is_empty() { String::new() } else { format!("{before} ") };
    let mut found: Vec<(bool, &ChatAgent)> = state
        .everyone()
        .into_iter()
        .filter_map(|a| {
            let (callsign, team) = (squeezed(&a.callsign), squeezed(&a.group));
            (callsign.contains(&name) || team.contains(&name)).then(|| (!callsign.starts_with(&name), a))
        })
        .collect();
    found.sort_by(|(a_later, a), (b_later, b)| a_later.cmp(b_later).then_with(|| a.callsign.cmp(&b.callsign)));
    let items: Vec<MentionOffer> = found.into_iter().map(|(_, a)| MentionOffer { agent: AgentPick::of(state, a), team: a.group.clone(), insert: format!("{rest}@{} ", tag(&a.parts())), rest: rest.clone() }).collect();
    (!items.is_empty()).then_some(MentionsView { items })
}

#[cfg(test)]
mod tests {
    use super::{mentioning, tag};
    use airband_core::routing::{Callsign, parse_utterance};

    /// The tag a pick puts in the box is read by the tower as that agent alone.
    #[test]
    fn the_tag_a_pick_puts_in_the_box_names_that_agent_and_no_other() {
        let live = [
            Callsign { project: "shop".into(), number: "1".into(), named: false, with_team: false },
            Callsign { project: "shop".into(), number: "refunds".into(), named: true, with_team: false },
            Callsign { project: "companies airband".into(), number: "airband".into(), named: true, with_team: false },
        ];
        for (i, c) in live.iter().enumerate() {
            assert_eq!(parse_utterance(&format!("@{} ship it", tag(c)), &live).to, vec![i], "{}", tag(c));
        }
    }

    #[test]
    fn an_at_word_is_the_one_he_is_typing_at_the_start_or_after_a_space() {
        assert_eq!(mentioning("@"), Some((0, "")));
        assert_eq!(mentioning("@sho"), Some((0, "sho")));
        assert_eq!(mentioning("fix it @shop"), Some((7, "shop")));
        assert_eq!(mentioning("fix it\u{a0}@é"), Some((8, "é")));
        assert_eq!(mentioning("mail me@home"), None, "inside a word: not one");
        assert_eq!(mentioning("@shop fix it"), None, "past it: closed");
        assert_eq!(mentioning(""), None);
    }
}
