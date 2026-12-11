//! Keys and tokens that turn up in what is said are not kept or shown: a code host's token pasted to an agent, an
//! API key in a log an agent quotes. What an agent is given is not touched; this is for the copy the chat
//! keeps, which is stored on the tower, sent to every paired radio and read by a model.
//!
//! A credential is known by its shape, which its issuer fixes: a prefix and a run of characters of a known
//! kind and length. That is not a judgement about meaning, so it is done here by rule and not by a model.
//! Something secret with no such shape (a password in a sentence) is not caught.

const DOTS: &str = "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";

/// One shape a credential comes in, as its issuer fixes it: a row of the catalogue (`catalog/secrets/`). Rows
/// are tried in order, so a longer prefix comes before a shorter one that starts it.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Default)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct SecretShape {
    pub id: String,
    pub prefix: String,
    /// How the body after the prefix is built.
    #[serde(default)]
    pub form: Form,
    /// The characters its body is made of besides letters and digits.
    #[serde(default)]
    pub extra: String,
    /// How many characters its body (each part, for a dotted one) has at least; for a block, how soon after
    /// the prefix its `head` must come.
    pub least: usize,
    /// For a block: what follows the prefix to make it one, kept as it is.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub head: String,
    /// For a block: the marks that end it, found in this order. Everything up to the last is masked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub end: Vec<String>,
}

/// How a credential's body is built.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    /// One run of letters, digits and `extra`, starting a word.
    #[default]
    Run,
    /// One run of hexadecimal digits, wherever it is.
    Hex,
    /// Three runs of letters, digits, `-` and `_` joined by dots, the prefix part of the first, starting a word.
    Dotted,
    /// Lines from the prefix to its end marks, wherever it is.
    Block,
}

/// `text` with every credential in it replaced by its prefix and a row of dots.
/// Whether `text` holds what looks like a secret: a credential of a shape its issuer fixes (as [`redact`] finds
/// them), or a value set for a name that says it is one (`password = "…"`, `API_KEY: …`, `Authorization:
/// Bearer …`) that is long enough to be real and is not a placeholder. Used to keep such a file out of what is
/// copied or published (memory, a backup of it); never to judge meaning.
pub fn holds_secret(text: &str) -> bool {
    redact(text) != text || text.lines().any(assigns_secret)
}

/// Words in a value that say it stands in for a secret and is not one.
const PLACEHOLDERS: [&str; 9] = ["<", "${", "{{", "xxx", "***", "your", "example", "changeme", "redacted"];

/// One line that sets a value for a name that says it is a secret, the value real-looking.
fn assigns_secret(line: &str) -> bool {
    const NAMES: [&str; 9] = ["password", "passwd", "secret", "api_key", "apikey", "api-key", "access_key", "private_key", "token"];
    let lower = line.to_lowercase();
    if let Some(at) = lower.find("bearer ") {
        let value = line[at + 7..].trim().trim_matches(|c| c == '"' || c == '\'');
        let value = value.split_whitespace().next().unwrap_or("");
        if value.len() >= 20 && !PLACEHOLDERS.iter().any(|p| value.to_lowercase().contains(p)) {
            return true;
        }
    }
    for name in NAMES {
        let mut from = 0;
        while let Some(found) = lower[from..].find(name) {
            let end = from + found + name.len();
            from = end;
            // the name ends a word made of letters, digits, _ and - (DB_PASSWORD, apiKey), then = or :
            let rest = lower[end..].trim_start_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '-');
            let rest = rest.trim_start_matches(|c: char| c == '"' || c == '\'' || c.is_whitespace());
            let Some(rest) = rest.strip_prefix('=').or_else(|| rest.strip_prefix(':')) else { continue };
            let start = line.len() - rest.len();
            let value = line[start..].trim().trim_start_matches(['"', '\'', '`']);
            let value: String = value.chars().take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '`' | ',' | ';')).collect();
            if real_looking(&value, name) {
                return true;
            }
        }
    }
    false
}

/// Whether a value set for a secret's name looks like a real one, leaning to yes: a missed secret is published
/// with memory, while a file wrongly held back is only said. Never a placeholder, nor where a secret is read from
/// (`process.env.X`, `os.environ[...]`, `$X`, `%X%`). Real-looking: letters and digits, 12 characters at least,
/// or 8 for a name that says password or secret; or 16 at least of mixed case or with symbols, with no digit.
fn real_looking(value: &str, name: &str) -> bool {
    const READ_FROM: [&str; 6] = ["process.env", "os.environ", "env.", "env[", "getenv", "$"];
    let low = value.to_lowercase();
    if PLACEHOLDERS.iter().any(|p| low.contains(p)) || READ_FROM.iter().any(|r| low.starts_with(r)) || (value.starts_with('%') && value.ends_with('%')) {
        return false;
    }
    let n = value.chars().count();
    let (digit, letter) = (value.chars().any(|c| c.is_ascii_digit()), value.chars().any(char::is_alphabetic));
    let mixed = value.chars().any(char::is_uppercase) && value.chars().any(char::is_lowercase);
    let symbol = value.chars().any(|c| c.is_ascii_punctuation());
    let least = if ["password", "passwd", "secret"].contains(&name) { 8 } else { 12 };
    (digit && letter && n >= least) || (letter && n >= 16 && (mixed || symbol))
}

pub fn redact(text: &str) -> String {
    let shapes = &crate::catalog::built().secrets;
    // nothing that could start one: the usual case, and no copy is made for it beyond the return
    if !shapes.iter().any(|s| text.contains(s.prefix.as_str())) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    'scan: while !rest.is_empty() {
        // only at the start of a word: "task-force" holds no key
        let at_word = out.chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
        for shape in shapes {
            if let Some((kept, skip)) = matched(shape, rest, at_word) {
                out.push_str(&rest[..kept]);
                out.push_str(DOTS);
                rest = &rest[skip..];
                continue 'scan;
            }
        }
        let c = rest.chars().next().unwrap();
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Where `rest` starts a credential of this shape: how much of it is kept as it is, and how much the
/// credential takes.
fn matched(shape: &SecretShape, rest: &str, at_word: bool) -> Option<(usize, usize)> {
    let body = rest.strip_prefix(shape.prefix.as_str())?;
    let p = shape.prefix.len();
    let run = |s: &str, also: &[u8]| s.bytes().take_while(|b| b.is_ascii_alphanumeric() || also.contains(b)).count();
    match shape.form {
        Form::Run if at_word => Some(run(body, shape.extra.as_bytes())).filter(|n| *n >= shape.least).map(|n| (p, p + n)),
        Form::Hex => Some(body.bytes().take_while(u8::is_ascii_hexdigit).count()).filter(|n| *n >= shape.least).map(|n| (p, p + n)),
        Form::Dotted if at_word => {
            let a = p + run(body, b"-_");
            let b = a + 1 + run(rest.get(a + 1..)?, b"-_");
            let c = b + 1 + run(rest.get(b + 1..)?, b"-_");
            let long = |from: usize, to: usize| to.saturating_sub(from) >= shape.least;
            (long(0, a) && rest[a..].starts_with('.') && long(a + 1, b) && rest[b..].starts_with('.') && long(b + 1, c)).then_some((p, c))
        }
        Form::Block => {
            let head = body.find(shape.head.as_str()).filter(|i| *i < shape.least)?;
            let mut at = p + head + shape.head.len();
            let kept = at;
            for mark in &shape.end {
                at = match rest[at..].find(mark.as_str()) {
                    Some(i) => at + i + mark.len(),
                    None => return Some((kept, rest.len())),
                };
            }
            Some((kept, at))
        }
        _ => None,
    }
}

/// A secret in a debug form: whether there is one, never what it is.
pub struct Shown<'a>(pub &'a str);

impl std::fmt::Debug for Shown<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_empty() { "(none)" } else { "(set, not shown)" })
    }
}

/// His words, or an agent's, in a debug form: how long they are, never what they say.
pub struct Withheld<'a>(pub &'a str);

impl std::fmt::Debug for Withheld<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({} characters, not shown)", self.0.chars().count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_set_by_name_or_of_a_known_shape_is_found_and_words_about_one_are_not() {
        // made here, so no key-shaped text sits in the source
        let (gh, stripe) = (format!("GITHUB_TOKEN=gh{}_0123456789abcdefghijABCDEFGHIJ012345", "p"), format!("STRIPE_API_KEY: sk_{}_51Habcdefghijklmnop0123456789", "live"));
        for secret in [
            gh.as_str(),
            "db password = \"hunter2-Correct-Horse-42\"",
            stripe.as_str(),
            "aws_secret_access_key = wJalrXUtnFEMI/K7MDENG/bPxRfiCYzQ8Rkt42Lw",
            "curl -H 'Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abc123def456'",
            "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ\n-----END OPENSSH PRIVATE KEY-----",
            // a short password, and a long one of letters alone
            "password: s3cretPw",
            "API_KEY=CorrectHorseBatteryStaple",
        ] {
            assert!(holds_secret(secret), "{secret}");
        }
        for fine in [
            "The password is in 1Password, item \"shop admin\".",
            "API_KEY=<your key here>",
            "token: ${GITHUB_TOKEN}",
            "secret: changeme123456",
            "Set password = to something strong.",
            "the token budget is 4096 a run",
            "passwords: rotate them every 90 days",
            // where a secret is read from is no secret
            "api_key: process.env.STRIPE_KEY",
            "token = os.environ[\"GH_TOKEN\"]",
            "password: %DB_PASSWORD%",
            "password: required",
        ] {
            assert!(!holds_secret(fine), "{fine}");
        }
    }

    #[test]
    fn nothing_that_holds_a_secret_or_his_words_writes_them_in_its_debug_form() {
        use crate::agent::Deliver;
        let shown = [
            format!("{:?}", crate::providers::Use { kind: "fixture-provider".into(), key: "sk-live-1".into(), set: [("url".to_string(), serde_json::Value::String("sk-live-2".into()))].into(), ..Default::default() }),
            format!("{:?}", crate::radio::SetReads { kind: "fixture-provider".into(), offer: "o".into(), key: "sk-live-1".into(), set: [("x".to_string(), "sk-live-2".to_string())].into() }),
            format!("{:?}", crate::pairing::Pairing::Relay { relay: "https://r".into(), secret: "sk-live-1".into() }),
            format!("{:?}", crate::pairing::Pairing::Direct { url: "http://h".into(), token: "sk-live-1".into() }),
            format!("{:?}", crate::pairing::Pairing::Near { at: vec!["http://h".into()], secret: "sk-live-1".into() }),
            format!("{:?}", Deliver::Socket { path: "/s".into(), token: Some("sk-live-1".into()), replies: None }),
        ];
        for line in &shown {
            assert!(!line.contains("sk-live"), "{line}");
        }
        assert!(shown[0].contains("(set, not shown)") && shown[0].contains("url"), "{}", shown[0]);
    }

    #[test]
    fn his_words_and_his_email_are_never_in_a_debug_form() {
        // derived debug forms printed what he said, the task he gave, what an agent wrote and his email
        let words = "ship the payments fix";
        let launch = crate::radio::Launch { team: crate::ids::TeamId::new("t1"), tool: None, model: None, effort: None, task: words.into(), settings: Default::default(), account: None };
        let shown = [
            format!("{:?}", crate::radio::Utterance { text: words.into(), id: "u1".into(), label: Some(words.into()), act: Some(crate::radio::Act::Launch(launch.clone())), ..Default::default() }),
            format!("{launch:?}"),
            format!("{:?}", crate::relay::Call { t: 1, id: "c1".into(), method: crate::radio::wire::Method::Post, path: "/v1/radio/utterance".into(), body: serde_json::Value::String(words.into()), schema: crate::radio::SCHEMA.into(), presence: Default::default() }),
            format!("{:?}", crate::agent::Event::Said { text: words.into(), kind: None, turn: None }),
            format!("{:?}", crate::agent::Event::Notice { text: words.into(), leave: false }),
            format!("{:?}", crate::radio::Account { id: "a".into(), harness: "h".into(), label: "him@example.com".into(), ..Default::default() }),
        ];
        for line in &shown {
            assert!(!line.contains("payments") && !line.contains("him@"), "{line}");
        }
        // what is not his is still there to read
        assert!(shown[0].contains("\"u1\"") && shown[0].contains("(21 characters, not shown)"), "{}", shown[0]);
        assert!(shown[2].contains("/v1/radio/utterance") && shown[5].contains("(set, not shown)"));
        assert_eq!(format!("{:?}", crate::agent::Event::Working), r#"{"type":"working"}"#);
    }

    #[test]
    fn credentials_are_masked_and_nothing_else_is() {
        let token = format!("ghp_{}", "a1B2".repeat(9));
        assert_eq!(redact(&format!("use {token} for the push")), format!("use ghp_{DOTS} for the push"));
        assert_eq!(redact(&format!("key=\"AKIA{}\"", "ABCD1234EFGH5678")), format!("key=\"AKIA{DOTS}\""));
        assert_eq!(redact(&format!("sk_live_{} and sk-ant-{}", "x".repeat(24), "y-z_".repeat(8))), format!("sk_live_{DOTS} and sk-ant-{DOTS}"));
        let pem = "-----BEGIN PRIVATE KEY-----\nMIGTAgEAMBMGByqGSM49\nAgEGCCqGSM49\n-----END PRIVATE KEY-----\nafter";
        assert_eq!(redact(pem), format!("-----BEGIN PRIVATE KEY-----{DOTS}\nafter"));
        assert_eq!(redact(&format!("airband://pair?relay=x&secret={}", "ab".repeat(32))), format!("airband://pair?relay=x&secret={DOTS}"));
        assert_eq!(redact(&format!("eyJ{}.{}.{} ok", "a".repeat(20), "b".repeat(30), "c".repeat(40))), format!("eyJ{DOTS} ok"));
        // ordinary words that only look a little like one
        for plain in ["the task-force sk-8 skis", "ghp_ is how GitHub tokens start", "risk-free and mask_test_ok", "an AKIA prefix alone", "Run the payments tests", "passé: café ghp_short"] {
            assert_eq!(redact(plain), plain);
        }
    }
}
