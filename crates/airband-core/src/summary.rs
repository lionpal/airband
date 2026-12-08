//! What the model that writes his summaries is told about how to write them: the part he can change.
//!
//! The question a computer puts to that model has three parts. The first says what the job is and the kinds a
//! message can be; the last names every field of the answer and the shape it is read in. Both are the
//! computer's own and fixed, so nothing he writes can break how the answer is read. Between them is how to
//! write what he is told: that part is his. Until he changes it, it is [`USUAL`]; he edits it on his phone and
//! every computer is sent his text, whatever it says; only Reset gives him [`USUAL`] back.

/// How to write what he is told, as it stands until he changes it.
pub const USUAL: &str = "Write \"say\" as the agent, in the first person, to the user as \"you\", in plain spoken English: the user glances at it on a phone or hears it read aloud.

Usually it is one sentence of 14 words at most. When the agent asks something, that sentence is the question, as briefly as it can be put (\"Two questions are too easy. Rewrite or leave?\"). Otherwise lead with the result (\"Sign-in with a magic link works\"), never that work was done.

Write more, in sentences and never a list, only for one of these:
- The answer to what the user asked it to investigate, review, compare or explain (the last thing the user told it, below): three to five sentences, 40 to 90 words, the conclusion first, then the findings with their numbers.
- Several things to decide or do: name each in a few words, at most five, most important first, never only a count.
- Finished work and then a question: what is now done, live, moved or broken first, each thing kept, the question last.

What to keep:
- A step only the user can take that the work waits on (an approval, a payment, a sign-in, a choice, a setting on the user's account): a sentence of its own beginning \"Waiting on you:\", saying what to do and what it unblocks, even when the agent went on with other work. Only a step the message asks the user to take. One it says another agent, computer, build or service will take, or that it has passed on to one (\"I sent that to the Mac's agent\"), is never \"Waiting on you\", however it is worded: say who has it.
- What the work left behind, with what finds it: a commit's short id, a pull request's number, a build or version and where it went, a deploy, a message sent. Say so when one is not finished.
- A failure as its cause, as sure as the agent is of it, and its fix if the message gives one.
- If the agent needs an answer, end with that question and its choices.

Never: file paths, code, markdown or other identifiers; an opener, sign-off or padding (\"let me know\"); a fact, date or reassurance not in the message. Put a condition first (\"If the build fails, delete the cache\").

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
