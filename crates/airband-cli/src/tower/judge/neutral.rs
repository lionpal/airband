//! Every word a model is sent, and every instruction he can read, names nobody and assumes nobody's gender: the
//! person is "the user" (or "you"), never "he" or "she". Checked two ways: the prompts as they are put together,
//! with every field that changes them filled; and every piece of text in the files that build prompts or speak to
//! an agent, so a sentence added to one later is checked as it is written.
use super::*;
use crate::tower::edges::models::FakeModel;

/// The words that say who the user is. Whole words only, case aside.
const GENDERED: [&str; 8] = ["he", "him", "his", "himself", "she", "her", "hers", "herself"];

/// The gendered words in `text`, each with a little of what is around it.
fn gendered(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut found = Vec::new();
    let mut at: usize = 0;
    for word in lower.split(|c: char| !c.is_alphanumeric() && c != '_') {
        if GENDERED.contains(&word) {
            let (from, to) = (at.saturating_sub(30), (at + word.len() + 30).min(lower.len()));
            let (from, to) = ((0..=from).rev().find(|i| lower.is_char_boundary(*i)).unwrap_or(0), (to..=lower.len()).find(|i| lower.is_char_boundary(*i)).unwrap_or(lower.len()));
            found.push(format!("\"{word}\" in …{}…", &lower[from..to]));
        }
        at += word.len() + lower[at + word.len()..].chars().next().map_or(0, char::len_utf8);
    }
    found
}

/// Whether the literal that starts at `at` is for this computer's own log or for a lint (`log(…)`,
/// `reason = …`): written for whoever reads the code, in its own style, and never sent anywhere.
fn not_sent(chars: &[char], at: usize) -> bool {
    let before: String = chars[at.saturating_sub(16)..at].iter().collect();
    let before = before.trim_end();
    ["log(", "log(format!(", "reason ="].iter().any(|b| before.ends_with(b))
}

/// Every string literal in Rust source that may be sent or shown, outside its comments and its test modules, as
/// the text it stands for (escapes and line continuations read as a space).
fn literals(source: &str) -> Vec<String> {
    let source = without_tests(source);
    let chars: Vec<char> = source.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < chars.len() {
        match chars[i] {
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'*') => {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i += 2;
            }
            // a char literal ('"', '\'', '{'); a lifetime has no closing quote two or three on
            '\'' if chars.get(i + 2) == Some(&'\'') => i += 3,
            '\'' if chars.get(i + 1) == Some(&'\\') => {
                i += 3;
                while i < chars.len() && chars[i] != '\'' {
                    i += 1;
                }
                i += 1;
            }
            'r' if matches!(chars.get(i + 1), Some('#') | Some('"')) && (i == 0 || !chars[i - 1].is_alphanumeric()) => {
                let hashes = chars[i + 1..].iter().take_while(|c| **c == '#').count();
                let start = i + 1 + hashes;
                if chars.get(start) != Some(&'"') {
                    i += 1;
                    continue;
                }
                let end = (start + 1..chars.len()).find(|&j| chars[j] == '"' && chars[j + 1..].iter().take(hashes).filter(|c| **c == '#').count() == hashes).unwrap_or(chars.len());
                if !not_sent(&chars, i) {
                    out.push(chars[start + 1..end].iter().collect());
                }
                i = end + 1 + hashes;
            }
            '"' => {
                let skip = not_sent(&chars, i);
                let mut text = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                        text.push(match chars.get(i) {
                            Some('"') => '"',
                            Some('\\') => '\\',
                            Some('\'') => '\'',
                            _ => ' ',
                        });
                    } else {
                        text.push(chars[i]);
                    }
                    i += 1;
                }
                if !skip {
                    out.push(text);
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// The source with each `#[cfg(test)]` item taken out: a `mod name;` line, or a `mod name { … }` to its end.
fn without_tests(source: &str) -> String {
    let mut kept = String::new();
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim() != "#[cfg(test)]" {
            kept.push_str(line);
            kept.push('\n');
            continue;
        }
        // its attributes, then the item itself
        let mut depth = 0i32;
        let mut opened = false;
        for item in lines.by_ref() {
            depth += item.matches('{').count() as i32 - item.matches('}').count() as i32;
            opened |= item.contains('{');
            if item.trim_start().starts_with("#[") {
                continue;
            }
            if (opened && depth <= 0) || (!opened && item.trim_end().ends_with(';')) {
                break;
            }
        }
    }
    kept
}

/// The files that put together what a model is asked, or what an agent is told on the user's behalf.
const SOURCES: &[(&str, &str)] = &[
    ("tower/judge.rs", include_str!("../judge.rs")),
    ("tower/judge/asked.rs", include_str!("asked.rs")),
    ("tower/judge/brief.rs", include_str!("brief.rs")),
    ("tower/judge/chosen.rs", include_str!("chosen.rs")),
    ("tower/judge/later.rs", include_str!("later.rs")),
    ("tower/judge/models.rs", include_str!("models.rs")),
    ("tower/place.rs", include_str!("../place.rs")),
    ("tower/route/command.rs", include_str!("../route/command.rs")),
    ("tower/route/start.rs", include_str!("../route/start.rs")),
    ("tower/route/understand.rs", include_str!("../route/understand.rs")),
    ("tower/route/utterance.rs", include_str!("../route/utterance.rs")),
    ("tower/route/utterance/handing.rs", include_str!("../route/utterance/handing.rs")),
    ("tower/deliver.rs", include_str!("../deliver.rs")),
    ("tower/held/back.rs", include_str!("../held/back.rs")),
    ("adapters/leave.rs", include_str!("../../adapters/leave.rs")),
    ("adapters/hooks.rs", include_str!("../../adapters/hooks.rs")),
    ("airband-core/src/summary.rs", include_str!("../../../../airband-core/src/summary.rs")),
];

/// What the summary eval's judge is told, which is in the public repo with the rest.
const EVAL: &[(&str, &str)] = &[("tools/evals/rubric.md", include_str!("../../../../../tools/evals/rubric.md")), ("tools/evals/cases.jsonl", include_str!("../../../../../tools/evals/cases.jsonl"))];

#[test]
fn the_text_of_every_file_that_speaks_to_a_model_assumes_nobodys_gender() {
    let mut found = Vec::new();
    for (file, source) in SOURCES {
        for text in literals(source) {
            found.extend(gendered(&text).into_iter().map(|g| format!("{file}: {g}")));
        }
    }
    for (file, text) in EVAL {
        found.extend(gendered(text).into_iter().map(|g| format!("{file}: {g}")));
    }
    let catalogue = airband_core::catalog::built_in(0);
    found.extend(gendered(&catalogue).into_iter().map(|g| format!("catalogue: {g}")));
    assert!(found.is_empty(), "say \"the user\" or \"you\":\n{}", found.join("\n"));
}

#[tokio::test]
async fn every_prompt_as_sent_assumes_nobodys_gender() {
    let cfg = crate::tower::http::tests::app("neutral").cfg().as_ref().clone();
    let item = Item { notice: false, full: "I fixed the bug and pushed 4f2a1c. Should I deploy it?".into(), kind: None, say: Some("Bug fixed. Deploy?".into()), asked: Some("Fix the login bug.".into()) };
    let unasked = Item { notice: false, full: item.full.clone(), kind: None, say: item.say.clone(), asked: None };
    let mut sent = vec![reading(&cfg, &item), reading(&cfg, &unasked)];
    let model = FakeModel::answers(Ok(r#"{"tell":false,"say":"","verdict":"allow"}"#));
    progress(&model, &["git push".into()]).await;
    consent(&model, "yes, go ahead").await;
    let _ = detail(&model, &item).await;
    sent.extend(crate::lock::held(&model.heard).iter().cloned());
    sent.push(Followup { before: "Before.".into(), choices: vec!["one".into()], said: "one", which: "which", names: "one", new_message: "asks", even: "", form: "{}", fields: "" }.question());
    // what an agent reads as its session starts, and the instructions shown in Settings
    sent.extend([crate::tower::deliver::FROM_PHONE.to_string(), crate::adapters::FOR_PHONE.to_string(), airband_core::summary::USUAL.to_string(), BRIEF.to_string()]);
    let found: Vec<String> = sent.iter().flat_map(|s| gendered(s)).collect();
    assert!(found.is_empty(), "say \"the user\" or \"you\":\n{}", found.join("\n"));
}

#[test]
fn the_check_finds_a_gendered_word_in_any_kind_of_literal_and_nowhere_else() {
    let found = gendered("Tell him. The user's theme, helper and shell.");
    assert!(found.len() == 1 && found[0].starts_with("\"him\""), "{found:?}");
    let source = "// his comment\nconst A: &str = \"plain\";\nfn l() { log(\"he left\"); log(format!(\"his {x}\")); }\nfn f<'a>(c: char) { let q = '\"'; g(\"tell \\\n  her\"); h(r#\"a \"x\" HE\"#); }\n#[cfg(test)]\nmod tests {\n    fn t() { s(\"his\"); }\n}\n";
    let found: Vec<String> = literals(source).iter().flat_map(|l| gendered(l)).collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("\"her\"") && found[1].starts_with("\"he\""));
}
