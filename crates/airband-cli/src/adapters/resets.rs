//! When an account's allowance comes back, read out of a tool's own words for a failed turn by what its row says
//! of them (`failure_words`), so what the tower is handed is already typed (`airband_core::failure::Resets`). No
//! code here or past here knows how any one tool writes them: a tool that words it another way, or a tool that
//! comes later, is read once its row says how.
use airband_core::failure::Resets;
use serde::Deserialize;

/// What a row says of where its words for a failed turn say when the allowance comes back.
#[derive(Debug, Default, Deserialize)]
struct Words {
    /// A mark its words end with a moment after, in seconds (or milliseconds) since 1970: taken out of them.
    #[serde(default)]
    moment_after: Option<String>,
    /// Words of its own a phrase saying when comes after, tried in turn: left in them.
    #[serde(default)]
    resets: Vec<Phrase>,
}

/// Words a phrase saying when comes after (`after`, in any case). The phrase ends at a bracket (a note such as
/// the time zone) or the line's end. `starts`, when given, are what it must start with to be one; `drop` is left
/// off its start.
#[derive(Debug, Deserialize)]
struct Phrase {
    after: String,
    #[serde(default)]
    drop: Option<String>,
    #[serde(default)]
    starts: Vec<String>,
}

/// A tool's words for a failed turn, with any moment taken out of them, and when the allowance comes back if
/// they say, read by its row. Words that are only white space are none.
pub(crate) fn read(tool: &str, words: Option<String>) -> (Option<String>, Option<Resets>) {
    // the catalogue in use, so a later copy can teach it a tool's new way of saying it
    let row = airband_core::catalog::current().tools.iter().find(|t| t.id == tool).and_then(|t| t.said(airband_core::catalog::ToolKey::FailureWords).cloned());
    let row: Words = row.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    match words.map(|w| w.trim().to_string()).filter(|w| !w.is_empty()) {
        Some(words) => {
            let (words, resets) = read_in(&row, words);
            (Some(words), resets)
        }
        None => (None, None),
    }
}

fn read_in(row: &Words, words: String) -> (String, Option<Resets>) {
    if let Some((said, tail)) = row.moment_after.as_deref().and_then(|mark| words.rsplit_once(mark)) {
        let digits = tail.trim();
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
            && let Ok(at) = digits.parse::<u64>()
        {
            // a moment written in milliseconds is a far larger number than one in seconds
            let at = if at > 100_000_000_000 { at / 1000 } else { at };
            return (said.trim().to_string(), Some(Resets::At(at)));
        }
    }
    // lowered letter for letter, so a place in it is the same place in the words
    let lower = words.to_ascii_lowercase();
    let said = row.resets.iter().find_map(|p| {
        let start = lower.find(&p.after.to_ascii_lowercase())? + p.after.len();
        let rest = &words[start..];
        let end = rest.find(['(', '\n']).unwrap_or(rest.len());
        let said = rest[..end].trim().trim_end_matches(['.', ',', ';']).trim();
        let starts = p.starts.is_empty() || p.starts.iter().any(|s| said.to_ascii_lowercase().starts_with(&s.to_ascii_lowercase()));
        let said = p.drop.as_deref().map_or(said, |d| said.strip_prefix(d).unwrap_or(said));
        (starts && !said.is_empty()).then(|| said.to_string())
    });
    (words, said.map(Resets::Said))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read by each tool's row in the catalogue: the same cases its own words give.
    fn read_by(tool: &str, words: &str) -> (Option<String>, Option<Resets>) {
        read(tool, Some(words.to_string()))
    }

    #[test]
    fn claude_codes_words_say_a_moment_after_a_bar_or_a_time_after_resets() {
        let read = |w| read_by("claude-code", w);
        assert_eq!(read("Claude AI usage limit reached|1796572800"), (Some("Claude AI usage limit reached".into()), Some(Resets::At(1_796_572_800))));
        assert_eq!(read("Claude AI usage limit reached|1796572800000").1, Some(Resets::At(1_796_572_800)), "in milliseconds");
        assert_eq!(read("You've hit your limit · resets 3pm (Europe/London)"), (Some("You've hit your limit · resets 3pm (Europe/London)".into()), Some(Resets::Said("3pm".into()))));
        assert_eq!(read("5-hour limit reached ∙ resets at 4am").1, Some(Resets::Said("4am".into())));
        assert_eq!(read("API Error: Rate limit reached"), (Some("API Error: Rate limit reached".into()), None));
        assert_eq!(read("a | b"), (Some("a | b".into()), None));
    }

    #[test]
    fn codexs_words_say_when_after_try_again() {
        let read = |w| read_by("codex", w);
        assert_eq!(read("You've hit your usage limit. Try again at 3:05 PM.").1, Some(Resets::Said("at 3:05 PM".into())));
        assert_eq!(read("Rate limited. Try again in 2 hours.").1, Some(Resets::Said("in 2 hours".into())));
        assert_eq!(read("Try again later."), (Some("Try again later.".into()), None));
        // a bar is nothing to Codex
        assert_eq!(read("limit|1796572800").1, None);
    }

    #[test]
    fn words_a_row_says_nothing_of_are_left_as_they_are() {
        assert_eq!(read_by("opencode", "  resets 3pm|1796572800 "), (Some("resets 3pm|1796572800".into()), None));
        assert_eq!(read_by("claude-code", "   "), (None, None));
        assert_eq!(read("no such tool", Some("resets 3pm".into())), (Some("resets 3pm".into()), None));
    }
}
