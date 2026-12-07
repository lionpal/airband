//! Why an agent's turn failed, typed, and the line he is told it in. A tool names a failure by a code of its own
//! (Claude Code's `rate_limit`, Codex's `usageLimitExceeded`); its row in the catalogue (`failures`) says which
//! of these each code is, so a code it adds later is read once a later catalogue names it. The words are written
//! here once, for every tool, and a failure that is the account's (its usage limit, its sign-in, its bill) is
//! marked so, because switching to another account is what fixes it.
use serde::{Deserialize, Serialize};

/// Why a turn failed, as its tool's code says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Failure {
    /// The account has used all it may for now.
    UsageLimit,
    /// The account's sign-in is no longer good.
    SignIn,
    /// The account's organisation may not use the tool.
    OrgNotAllowed,
    /// The account is on hold.
    OnHold,
    /// The account's bill or credit stopped it.
    Billing,
    /// The model's service refused the request as it was made.
    BadRequest,
    /// The model it is set to is not there.
    NoModel,
    /// The model's service failed, or had too much to do.
    Service,
    /// Its answer ran past the most it may write.
    TooLong,
    /// It could not load the credentials of the cloud it reaches the model through.
    CloudCredentials,
    /// Its tool does not say which, or says it in a way this build does not know.
    #[serde(other)]
    Unknown,
}

/// A failure that is the account's: what switching to another account fixes. Carried on the line he is told
/// it in (`radio::Message::account`), so a client can put his accounts a tap away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
#[serde(rename_all = "kebab-case")]
pub enum AccountProblem {
    /// It hit its usage limit.
    UsageLimit,
    /// It needs signing in again, or to another account.
    SignIn,
    /// Its bill, its credit or a hold on it.
    Billing,
    /// One a later tower knows and this build does not: an account's problem all the same.
    #[serde(other)]
    Other,
}

impl Failure {
    /// What went wrong, in airband's words. The one place they are written.
    pub fn said(self) -> &'static str {
        match self {
            Failure::UsageLimit => "It hit its usage limit.",
            Failure::SignIn => "It needs signing in again.",
            Failure::OrgNotAllowed => "Its account's organisation may not use it: it needs another account.",
            Failure::OnHold => "Its account is on hold.",
            Failure::Billing => "Its account has a billing problem.",
            Failure::BadRequest => "The model's service refused its request.",
            Failure::NoModel => "The model it is set to was not found.",
            Failure::Service => "The model's service failed or is overloaded.",
            Failure::TooLong => "Its answer ran past the most it may write.",
            Failure::CloudCredentials => "It could not load its cloud credentials.",
            Failure::Unknown => UNSAID,
        }
    }

    /// Whether it is the account's, and which kind: nothing for a failure another account would not fix.
    pub fn account(self) -> Option<AccountProblem> {
        match self {
            Failure::UsageLimit => Some(AccountProblem::UsageLimit),
            Failure::SignIn | Failure::OrgNotAllowed => Some(AccountProblem::SignIn),
            Failure::Billing | Failure::OnHold => Some(AccountProblem::Billing),
            _ => None,
        }
    }
}

/// What a tool's code for a failure is, as its row says (`failures`). Nothing for a code the row does not name:
/// its own words for it are what he is told.
pub fn of(tool: &crate::catalog::Tool, code: &str) -> Option<Failure> {
    let named = tool.said(crate::catalog::ToolKey::Failures)?.get(code)?;
    serde_json::from_value(named.clone()).ok()
}

/// A failed turn with nothing to go on: no code that says which, and no words of its tool's.
pub const UNSAID: &str = "Its terminal says why.";

/// When an account's allowance comes back, as a tool's words for a failure say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resets {
    /// At a moment, in seconds since 1970 (Claude Code's `…usage limit reached|1765000000`).
    At(u64),
    /// As the tool put it ("3pm", "at 3:05 PM"), when it said it in words.
    Said(String),
}

/// When the allowance comes back, if a tool's words for its failure say: a moment after a `|` at their end, the
/// words after "resets", or after "try again" ("at 3:05 PM", "in 2 hours"). A note in brackets after it (the
/// time zone) is left out.
pub fn resets_in(words: &str) -> Option<Resets> {
    let words = words.trim();
    if let Some((_, tail)) = words.rsplit_once('|') {
        let digits = tail.trim();
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            let at: u64 = digits.parse().ok()?;
            // a moment written in milliseconds is a far larger number than one in seconds
            return Some(Resets::At(if at > 100_000_000_000 { at / 1000 } else { at }));
        }
    }
    // lowered letter for letter, so a place in it is the same place in the words
    let lower = words.to_ascii_lowercase();
    let after = |mark: &str, keep: bool| -> Option<String> {
        let start = lower.find(mark)? + mark.len();
        let rest = &words[start..];
        let end = rest.find(['(', '\n']).unwrap_or(rest.len());
        let said = rest[..end].trim().trim_end_matches(['.', ',', ';']).trim();
        (!said.is_empty()).then(|| if keep { said.to_string() } else { said.trim_start_matches("at ").to_string() })
    };
    after("resets ", false).or_else(|| after("try again ", true).filter(|s| s.starts_with("at ") || s.starts_with("in "))).map(Resets::Said)
}

/// A moment as a person says when it comes, in a time zone `offset` seconds east of UTC, `now` being the moment
/// it is said: "at 3pm", "at 3:30pm", "tomorrow at 9am", "on Tuesday at 3pm"; a moment a week or more off has its
/// date ("on 14 Dec at 3pm").
pub fn when(at: u64, now: u64, offset: i64) -> String {
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let local = |t: u64| t as i64 + offset;
    let (day, now_day) = (local(at).div_euclid(86_400), local(now).div_euclid(86_400));
    let secs = local(at).rem_euclid(86_400);
    let (hour, minute) = (secs / 3600, secs / 60 % 60);
    let (twelve, half) = (if hour % 12 == 0 { 12 } else { hour % 12 }, if hour < 12 { "am" } else { "pm" });
    let time = if minute == 0 { format!("{twelve}{half}") } else { format!("{twelve}:{minute:02}{half}") };
    match day - now_day {
        ..=0 => format!("at {time}"),
        1 => format!("tomorrow at {time}"),
        2..=6 => format!("on {} at {time}", DAYS[(day + 4).rem_euclid(7) as usize]),
        _ => {
            let (month, date) = crate::clock::month_day((day * 86_400_000) as u64);
            format!("on {date} {} at {time}", MONTHS[(month - 1) as usize])
        }
    }
}

/// The line he is told a failed turn in, after airband's own note that it failed (`radio::Note::TurnFailed`):
/// - one that is the account's, in airband's words for it, with when its allowance comes back if the tool's
///   words say (`when` says a moment in his time);
/// - any other, in the tool's own words when it has any (a moment at their end said in his time), or else in
///   airband's words for its code;
/// - with neither, [`UNSAID`].
pub fn line(failure: Option<Failure>, words: Option<&str>, when: impl Fn(u64) -> String) -> String {
    let words = words.map(str::trim).filter(|w| !w.is_empty());
    let resets = words.and_then(resets_in).map(|r| match r {
        Resets::At(at) => when(at),
        Resets::Said(said) => said,
    });
    match (failure, words) {
        (Some(f), _) if f.account().is_some() => match resets.filter(|_| f == Failure::UsageLimit) {
            Some(resets) => format!("{} It resets {resets}.", f.said()),
            None => f.said().to_string(),
        },
        (_, Some(words)) => match (words.rsplit_once('|'), resets_in(words)) {
            (Some((said, _)), Some(Resets::At(at))) => format!("{}; it resets {}.", said.trim().trim_end_matches('.'), when(at)),
            _ => words.to_string(),
        },
        (Some(f), None) => f.said().to_string(),
        (None, None) => UNSAID.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-06 at 12:00 UTC, a Sunday.
    const NOON: u64 = 1_796_558_400;

    fn at(t: u64) -> String {
        when(t, NOON, 0)
    }

    #[test]
    fn a_failure_that_is_the_accounts_is_marked_and_any_other_is_not() {
        assert_eq!(Failure::UsageLimit.account(), Some(AccountProblem::UsageLimit));
        assert_eq!(Failure::SignIn.account(), Some(AccountProblem::SignIn));
        assert_eq!(Failure::OrgNotAllowed.account(), Some(AccountProblem::SignIn));
        assert_eq!(Failure::Billing.account(), Some(AccountProblem::Billing));
        assert_eq!(Failure::OnHold.account(), Some(AccountProblem::Billing));
        for f in [Failure::BadRequest, Failure::NoModel, Failure::Service, Failure::TooLong, Failure::CloudCredentials, Failure::Unknown] {
            assert_eq!(f.account(), None, "{f:?}");
        }
        // a kind a later tower sends is still an account's problem; a code a later tool sends is unknown
        assert_eq!(serde_json::from_str::<AccountProblem>("\"quota\"").unwrap(), AccountProblem::Other);
        assert_eq!(serde_json::from_str::<Failure>("\"something-new\"").unwrap(), Failure::Unknown);
        assert_eq!(serde_json::to_string(&AccountProblem::UsageLimit).unwrap(), "\"usage-limit\"");
    }

    #[test]
    fn every_code_a_tools_row_names_is_a_kind_of_failure_this_build_knows() {
        for tool in &crate::catalog::built().tools {
            let Some(named) = tool.said(crate::catalog::ToolKey::Failures) else { continue };
            for (code, kind) in named.as_object().expect("code to kind") {
                let failure: Failure = serde_json::from_value(kind.clone()).unwrap();
                assert!(failure != Failure::Unknown || kind == "unknown", "{}: {code} is {kind}, which is no kind", tool.id);
            }
        }
        let claude = crate::catalog::built().tools.iter().find(|t| t.id == "claude-code").unwrap();
        assert_eq!(of(claude, "rate_limit"), Some(Failure::UsageLimit));
        assert_eq!(of(claude, "authentication_failed"), Some(Failure::SignIn));
        assert_eq!(of(claude, "billing_error"), Some(Failure::Billing));
        assert_eq!(of(claude, "something_new"), None);
    }

    #[test]
    fn when_it_resets_is_read_from_the_tools_words() {
        assert_eq!(resets_in("Claude AI usage limit reached|1796572800"), Some(Resets::At(1_796_572_800)));
        assert_eq!(resets_in("Claude AI usage limit reached|1796572800000"), Some(Resets::At(1_796_572_800)), "in milliseconds");
        assert_eq!(resets_in("You've hit your limit · resets 3pm (Europe/London)"), Some(Resets::Said("3pm".into())));
        assert_eq!(resets_in("5-hour limit reached ∙ resets at 4am"), Some(Resets::Said("4am".into())));
        assert_eq!(resets_in("You've hit your usage limit. Try again at 3:05 PM."), Some(Resets::Said("at 3:05 PM".into())));
        assert_eq!(resets_in("Rate limited. Try again in 2 hours."), Some(Resets::Said("in 2 hours".into())));
        assert_eq!(resets_in("API Error: Rate limit reached"), None);
        assert_eq!(resets_in("a | b"), None);
        assert_eq!(resets_in("Try again later."), None);
    }

    #[test]
    fn a_moment_is_said_as_a_person_says_when_it_comes() {
        assert_eq!(at(NOON + 3 * 3600), "at 3pm");
        assert_eq!(at(NOON + 3 * 3600 + 30 * 60), "at 3:30pm");
        assert_eq!(at(NOON - 12 * 3600), "at 12am");
        assert_eq!(at(NOON + 21 * 3600), "tomorrow at 9am");
        assert_eq!(at(NOON + 2 * 86_400 + 3 * 3600), "on Tuesday at 3pm");
        assert_eq!(at(NOON + 8 * 86_400 + 3 * 3600), "on 14 Dec at 3pm");
        // in his time zone: an hour east, the same moment is an hour later
        assert_eq!(when(NOON + 3 * 3600, NOON, 3600), "at 4pm");
        assert_eq!(when(NOON + 11 * 3600 + 30 * 60, NOON, 3600), "tomorrow at 12:30am");
    }

    #[test]
    fn the_account_is_told_in_airbands_words_with_when_it_resets() {
        let line = |f, w| line(f, w, at);
        assert_eq!(line(Some(Failure::UsageLimit), None), "It hit its usage limit.");
        assert_eq!(line(Some(Failure::UsageLimit), Some("Claude AI usage limit reached|1796569200")), "It hit its usage limit. It resets at 3pm.");
        assert_eq!(line(Some(Failure::UsageLimit), Some("You've hit your limit · resets 3pm (Europe/London)")), "It hit its usage limit. It resets 3pm.");
        assert_eq!(line(Some(Failure::UsageLimit), Some("Too many requests.")), "It hit its usage limit.");
        assert_eq!(line(Some(Failure::SignIn), Some("401 Unauthorized")), "It needs signing in again.");
        assert_eq!(line(Some(Failure::Billing), None), "Its account has a billing problem.");
    }

    #[test]
    fn any_other_failure_is_told_in_the_tools_words_or_else_airbands() {
        let line = |f, w| line(f, w, at);
        assert_eq!(line(Some(Failure::Service), Some("API Error: 529 Overloaded")), "API Error: 529 Overloaded");
        assert_eq!(line(Some(Failure::Service), None), "The model's service failed or is overloaded.");
        // the tool's words with no code: as they are, a moment at their end in his time
        assert_eq!(line(None, Some("Claude AI usage limit reached|1796569200")), "Claude AI usage limit reached; it resets at 3pm.");
        assert_eq!(line(None, Some("  The model could not be reached. ")), "The model could not be reached.");
        // nothing to go on
        assert_eq!(line(None, None), UNSAID);
        assert_eq!(line(Some(Failure::Unknown), Some("  ")), UNSAID);
    }
}
