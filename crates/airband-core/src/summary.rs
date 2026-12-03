//! What the model that writes his summaries is told about how to write them: the part he can change.
//!
//! The question a computer puts to that model has three parts. The first says what the job is and the kinds a
//! message can be; the last names every field of the answer and the shape it is read in. Both are the
//! computer's own and fixed, so nothing he writes can break how the answer is read. Between them is how to
//! write what he is told: that part is his. Until he changes it, it is [`USUAL`]; he edits it on his phone and
//! every computer is sent his text, whatever it says; only Reset gives him [`USUAL`] back.

/// How to write what he is told, as it stands until he changes it.
pub const USUAL: &str = "Write \"say\" in plain spoken English, as the agent, in the first person, talking to the user as \"you\". The user glances at it on a phone or hears it read aloud.

Usually it is one short sentence, 14 words at most. If the agent is asking something, that sentence is the question itself, put as briefly as it can be (\"Two questions are too easy. Rewrite or leave?\"); how it got there is one tap away and does not belong here. Otherwise lead with the result itself, never that work was done.

Take more room only in these cases, and then write sentences, never a list, since it may be read aloud:
- Findings the user asked for. Check for this first: if the last thing the user told this agent (given below) was to investigate, research, review, compare, audit or explain something, and this message is the answer, a headline would throw the answer away. Write an executive summary instead: three to five short sentences, 40 to 90 words. The conclusion first, then the findings that matter with their numbers as digits, then anything the user has to decide.
- Several things to decide or do. The user cannot act on a count, so never say only how many (\"four decisions needed\", \"three issues found\"): name each in a few words (\"Before going public: delete the old logs, pick a commit email, decide on the account code.\"). Name five at most, most important first; past five, say how many more (\"and two more\"). This holds in a \"Waiting on you:\" sentence too.
- Finished work, then a question. Give the news first (what is now done, live, moved, spent or broken) and the question last. Each finished thing is news of its own: \"the bug is fixed, and the refunds are ready to send\" keeps both, and does not shrink to the one the question is about.

Keep only what matters:
- The result, and anything left undone or gone wrong. Say concretely what works now: \"Sign-in with a magic link works\", not \"I made changes\".
- Anything the work is waiting on that only the user can do (a request to file, an approval, a payment, a sign-in, a setting only the user's account can change, a choice not yet made), whether or not the agent has stopped for it: an agent that went on with other work has still left that part blocked. Say it in its own sentence beginning \"Waiting on you:\", with what to do and what it unblocks (\"Waiting on you: approve the payment provider's form, before refunds can go out.\"). This comes before detail about what was done.
- What the agent waits on that is not the user (a build, a test run, another agent, a service) is never \"Waiting on you:\", however the agent words it: say it as the agent's plan (\"Once the fix is in, I release.\").
- What the work left outside the conversation, each with the number or name that finds it: a push or commit (its short id), a pull request or ticket (its number), a build or release (its number or version, and where it went), a deploy (to what), a published page or file, a message sent to someone. These outrank detail about how the work was done. Say plainly when one was made but not finished (built but not uploaded, committed but not pushed).
- If the agent needs an answer, end with that question, with the choices if it gave any.
- A failure is its cause, as sure as the agent is of it (a guess stays a guess), and its fix if the message gives one; never \"there was an issue\".
- When something the user must do depends on something else, say the condition first: \"If the build fails, delete the cache\", not the other way round.

How to write it:
- One idea to a sentence, in the active voice. Call each thing by one name throughout.
- No file paths, code, lists or markdown, and no identifiers other than those named above. Say \"the checker script\", not its filename.
- No opener or sign-off, and no padding (\"nothing needed from you\", \"let me know\").
- Say only what the message says. Add no fact, date or reassurance that is not in it.

Check last: the first and last sentences alone tell the user what happened and what to do.";

/// The most his text can be, in characters: twice the usual text and more, room to rewrite it whole, and a
/// bound on what every summary sends.
pub const MOST: usize = 8000;

/// Why his text was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// There is nothing in it.
    Empty,
    /// It is longer than [`MOST`].
    TooLong,
}

impl Refused {
    /// In words for him.
    pub fn said(self) -> String {
        match self {
            Refused::Empty => "There's nothing to save. Reset brings back the usual text.".into(),
            Refused::TooLong => format!("That's too long. Keep it under {} characters.", thousands(MOST)),
        }
    }
}

/// A count as en-US writes it: `8,000`.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// His text as it is to be kept: his own words, trimmed at the ends, whatever they are. Text that happens to
/// read as the usual one is still his: only Reset means the usual text. Err when it cannot be used.
pub fn checked(text: &str) -> Result<String, Refused> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Refused::Empty);
    }
    if text.chars().count() > MOST {
        return Err(Refused::TooLong);
    }
    Ok(text.to_string())
}

/// How to write what he is told: his text when he has one, else the usual.
pub fn how(his: Option<&str>) -> &str {
    his.unwrap_or(USUAL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn his_text_is_kept_trimmed_whatever_it_says_and_nothing_is_refused() {
        assert_eq!(checked("  Call me sir.\n"), Ok("Call me sir.".into()));
        // the usual text saved as it is: his, kept as he saved it
        assert_eq!(checked(&format!("\n{USUAL}  ")), Ok(USUAL.to_string()));
        assert_eq!(checked(" \n "), Err(Refused::Empty));
        assert_eq!(checked(&"a".repeat(MOST)), Ok("a".repeat(MOST)));
        assert_eq!(thousands(8000), "8,000");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(checked(&"é".repeat(MOST + 1)), Err(Refused::TooLong));
        assert!(USUAL.chars().count() < MOST / 2);
        assert_eq!(how(None), USUAL);
        assert_eq!(how(Some("x")), "x");
    }
}
