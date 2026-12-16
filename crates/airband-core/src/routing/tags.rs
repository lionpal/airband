//! Who a typed `@tag` means, and the controls a radio sends as what they are.
use super::*;

/// What a poke tells each agent it sets going again, and what the chat shows for it: the same words on the
/// phone and at the tower.
pub const KEEP_GOING: &str = "Keep going.";
/// What an agent is told when he hands its question back to it ([`crate::radio::Act::YourCall`]), and what the
/// chat shows for it: the same words on the phone and at the tower.
pub const YOUR_CALL: &str = "Do whatever you think is best.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    /// "say more": the fuller version of what was last said
    More,
    Repeat,
    /// who is waiting, who is working
    Status,
    /// no reply; move on
    Skip,
    /// stop sending transmissions until told to go ahead
    Hold,
    Resume,
    /// set going again every agent that has stopped without finishing
    Poke,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Parsed {
    /// Indexes into the callsigns given: everyone this was addressed to. Empty when nobody was named.
    pub to: Vec<usize>,
    /// The words meant for the agents, in his own wording.
    pub rest: String,
}

/// The tag for every agent: `@all`.
const EVERYONE: &str = "all";

/// Who a typed tag means: `@all`, a whole group (`@shop`), or one agent (`@shop2`, `@shop-two`).
fn tagged(tag: &str, live: &[Callsign]) -> Option<Vec<usize>> {
    let k = key(tag);
    if k == EVERYONE {
        return Some((0..live.len()).collect());
    }
    let hits: Vec<usize> = live
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            let project = c.project.replace(' ', "");
            let number = c.number.replace(' ', "");
            k == project || k == format!("{project}{number}") || k == format!("{project}{}", digits(&c.number)) || (c.named && k == number)
        })
        .map(|(i, _)| i)
        .collect();
    (!hits.is_empty()).then_some(hits)
}

/// What he typed that needs no reading: who the tags at the front name.
///
/// Tags: any number of leading ones, `@shop2 @backoffice leave it`, `@shop stop` (the whole group), `@all`.
/// A control is never text: a radio's button sends it as what it is ([`crate::radio::Act`]).
///
/// Nothing else is read here. Who his own words are for ("shop two, leave it", "everyone, stop") is for a
/// model to say, with the roster in front of it; his words reach the agent as he said them.
pub fn parse_utterance(text: &str, live: &[Callsign]) -> Parsed {
    let mut to: Vec<usize> = Vec::new();
    // what is left is a slice of what he wrote, never his words split and joined again: his line breaks,
    // indents and spacing reach the agent as they were
    let mut rest = from_its_line(text);
    loop {
        let at = rest.trim_start();
        let word = at.split(char::is_whitespace).next().unwrap_or_default();
        let Some(hit) = Some(word).filter(|w| w.starts_with('@')).and_then(|w| tagged(w, live)) else { break };
        hit.into_iter().for_each(|i| if !to.contains(&i) { to.push(i) });
        rest = from_its_line(&at[word.len()..]);
    }
    Parsed { to, rest: rest.trim_end().to_string() }
}

/// `text` from where his words start: the space before them on their own line goes, and blank lines before
/// them, but a line that starts after a line break keeps its indentation ("@shop2\n    fn x()" is "    fn x()").
fn from_its_line(text: &str) -> &str {
    let words = text.trim_start();
    match text[..text.len() - words.len()].rfind('\n') {
        Some(newline) => &text[newline + 1..],
        None => words,
    }
}

/// What a spoken leading address resolved to without calling a model.
#[derive(Debug, PartialEq, Eq)]
pub struct SpokenAddress {
    /// Indexes into `live` that matched the spoken name (longest match wins).
    pub to: Vec<usize>,
    /// True when the utterance named the agent(s) and carried no message body after it.
    pub only_name: bool,
}

const FILLERS: &[&str] = &["okay", "ok", "hey", "hi", "yo", "um", "uh", "well", "so", "please", "and", "actually", "also", "then"];
const CUES: &[&str] = &["to", "for", "tell", "ask", "message", "ping", "send", "reply", "back"];
const CUE_FILLERS: &[&str] = &["to", "the", "a", "my", "agent", "chat"];
const STOPWORDS: &[&str] = &["the", "and", "for", "that", "this", "with", "from", "have", "just", "like", "what", "when", "where", "your", "into", "about", "they", "them", "there", "been", "being", "will", "would", "could", "should", "dont", "cant", "not", "you", "are", "was", "were", "its", "did", "does", "doing", "said", "say", "still", "more", "some", "very", "also", "then", "than", "here", "make", "need", "want", "please", "okay"];

fn words_of(text: &str) -> Vec<String> {
    norm(text).split_whitespace().map(number_word).collect()
}

/// Match a spoken leading address ("to interactive quick start guide...", "okay to the to interactive quick start
/// guide. ...", "hey planter, ...") deterministically against `live` callsigns.
///
/// Only matches on whole-word boundaries from the front of the utterance so ordinary prose is never hijacked.
pub fn spoken_address(text: &str, live: &[Callsign]) -> Option<SpokenAddress> {
    if live.is_empty() {
        return None;
    }
    let words = words_of(text);
    if words.is_empty() {
        return None;
    }
    let mut i = 0;
    while i < words.len() && FILLERS.contains(&words[i].as_str()) {
        i += 1;
    }
    let mut had_cue = false;
    while i < words.len() && CUES.contains(&words[i].as_str()) {
        had_cue = true;
        i += 1;
        while i < words.len() && CUE_FILLERS.contains(&words[i].as_str()) {
            i += 1;
        }
    }
    let tail = &words[i..];
    if tail.is_empty() {
        return None;
    }
    // Check whether the user paused with punctuation right after a candidate of `len` words (used when there was
    // no explicit "to"/"tell"/"ask" cue, so ordinary prose starting with a project word isn't false-matched).
    let punctuated_after = |word_count: usize| -> bool {
        let target_index = i + word_count;
        if target_index >= words.len() {
            return true;
        }
        // Walk the original string past `target_index` alphanumeric words and inspect the separator immediately after.
        let mut seen = 0usize;
        let mut in_word = false;
        let mut end = 0usize;
        for (byte_i, ch) in text.char_indices() {
            let alnum = ch.is_ascii_alphanumeric() || ch == '\'' || ch == '\u{2019}';
            if alnum && !in_word {
                in_word = true;
                seen += 1;
            } else if !alnum && in_word {
                in_word = false;
                if seen == target_index {
                    end = byte_i;
                    break;
                }
            }
        }
        if seen == target_index && in_word {
            return true;
        }
        text[end..].trim_start().starts_with([',', '.', ':', ';', '!', '?', '-', '\u{2014}', '\n'])
    };

    let mut best_len = 0usize;
    let mut best_hits: Vec<usize> = Vec::new();
    let mut consider = |len: usize, idx: usize| {
        if len > best_len {
            best_len = len;
            best_hits.clear();
            best_hits.push(idx);
        } else if len == best_len && !best_hits.contains(&idx) {
            best_hits.push(idx);
        }
    };

    for (idx, c) in live.iter().enumerate() {
        let full = words_of(&c.text());
        if !full.is_empty() && tail.starts_with(&full) && (had_cue || punctuated_after(full.len()) || full.len() >= 2) {
            consider(full.len(), idx);
        }
        // Named part ("interactive quick start guide", "planter"): allow exact prefix match when at least two
        // words or a distinctive single word (>= 4 chars, not a common stopword).
        if c.named {
            let name = words_of(&c.number);
            let distinctive = name.len() >= 2 || name.first().is_some_and(|w| w.len() >= 4 && !STOPWORDS.contains(&w.as_str()));
            if distinctive && tail.starts_with(&name) && (had_cue || punctuated_after(name.len())) {
                consider(name.len(), idx);
            }
        }
        // Team/project name ("to airband", "to shop"): only with an explicit address cue so "airband is broken"
        // is not forced onto every airband agent.
        if had_cue {
            let project = words_of(&c.project);
            if !project.is_empty() && tail.starts_with(&project) {
                consider(project.len(), idx);
            }
            // Also match the trailing distinctive word of a prefixed project name (e.g. "work desk airband" -> "airband").
            if project.len() >= 2
                && let Some(last) = project.last()
                && last.len() >= 4
                && !STOPWORDS.contains(&last.as_str())
                && tail.first() == Some(last)
            {
                consider(1, idx);
            }
        }
    }

    if best_hits.is_empty() {
        return None;
    }
    let only_name = tail.len() == best_len;
    Some(SpokenAddress { to: best_hits, only_name })
}

/// Deterministic match for a short spoken answer to "Who is that for?" (e.g. "interactive quick start guide",
/// "the second one", "all of them", "planter") before falling back to a model.
pub fn spoken_pick(text: &str, live: &[Callsign], offered: &[usize]) -> Option<Vec<usize>> {
    let words = words_of(text);
    if words.is_empty() || words.len() > 8 {
        return None;
    }
    let joined = words.join(" ");
    if matches!(joined.as_str(), "all" | "all of them" | "everyone" | "both" | "both of them") && !offered.is_empty() {
        return Some(offered.to_vec());
    }
    let ordinal = match joined.as_str() {
        "first" | "the first" | "first one" | "the first one" | "one" => Some(0),
        "second" | "the second" | "second one" | "the second one" | "two" => Some(1),
        "third" | "the third" | "third one" | "the third one" | "three" => Some(2),
        "fourth" | "the fourth" | "fourth one" | "the fourth one" | "four" => Some(3),
        _ => None,
    };
    if let Some(pos) = ordinal
        && let Some(&idx) = offered.get(pos)
    {
        return Some(vec![idx]);
    }
    if let Some(hit) = spoken_address(text, live)
        && hit.only_name
    {
        return Some(hit.to);
    }
    // Fallback for short replies like "the quick start guide" or "guide" when uniquely matching one agent's words.
    let meaningful: Vec<&str> = words.iter().map(String::as_str).filter(|w| w.len() >= 3 && !FILLERS.contains(w) && !CUES.contains(w) && !CUE_FILLERS.contains(w) && !STOPWORDS.contains(w)).collect();
    if meaningful.is_empty() {
        return None;
    }
    let matches: Vec<usize> = live
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            let cw = words_of(&c.text());
            meaningful.iter().all(|w| cw.iter().any(|x| x == w))
        })
        .map(|(i, _)| i)
        .collect();
    (!matches.is_empty()).then_some(matches)
}

/// How many distinctive words from `text` overlap with `callsign`: used to rank candidates in "Who is that for?"
/// when no model answered, so agents the user actually named appear first instead of arbitrary roster order.
pub fn word_overlap_score(text: &str, callsign: &Callsign) -> usize {
    let spoken = words_of(text);
    let mut cw = words_of(&callsign.text());
    cw.sort();
    cw.dedup();
    cw.into_iter().filter(|w| w.len() >= 3 && !STOPWORDS.contains(&w.as_str()) && spoken.iter().any(|s| s == w)).count()
}

#[cfg(test)]
mod spoken_tests {
    use super::*;

    fn cs(project: &str, number: &str, named: bool) -> Callsign {
        Callsign { project: project.into(), number: number.into(), named, with_team: false }
    }

    #[test]
    fn spoken_address_matches_leading_to_and_stuttered_callouts_without_false_positives() {
        let live = vec![
            cs("desk shop", "video maker", true),
            cs("garden", "planter", true),
            cs("desk catalog", "interactive quick start guide", true),
            cs("desk catalog", "voice model size", true),
        ];
        assert_eq!(
            spoken_address("Okay, to the to interactive quick start guide. Even worse, my message disappeared.", &live),
            Some(SpokenAddress { to: vec![2], only_name: false })
        );
        assert_eq!(
            spoken_address("to interactive quick start guide", &live),
            Some(SpokenAddress { to: vec![2], only_name: true })
        );
        assert_eq!(
            spoken_address("Hey planter, stop what you are doing", &live),
            Some(SpokenAddress { to: vec![1], only_name: false })
        );
        assert_eq!(
            spoken_address("To Catalog. Speaker is not narrating anything.", &live),
            Some(SpokenAddress { to: vec![2, 3], only_name: false })
        );
        assert_eq!(spoken_address("I think the guide page is broken", &live), None);
    }

    #[test]
    fn spoken_pick_resolves_names_and_ordinals_deterministically() {
        let live = vec![
            cs("garden", "planter", true),
            cs("desk catalog", "interactive quick start guide", true),
        ];
        assert_eq!(spoken_pick("interactive quick start guide", &live, &[0, 1]), Some(vec![1]));
        assert_eq!(spoken_pick("the second one", &live, &[0, 1]), Some(vec![1]));
        assert_eq!(spoken_pick("all of them", &live, &[0, 1]), Some(vec![0, 1]));
        assert_eq!(spoken_pick("quick start guide", &live, &[0, 1]), Some(vec![1]));
        assert_eq!(spoken_pick("this is a much longer brand new message with many words in it", &live, &[0, 1]), None);
    }
}
