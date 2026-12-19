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

/// Whether a line is an attribute that builds what follows for tests only: `#[cfg(test)]`, `#[cfg(all(test, …))]`.
fn tests_only(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("#[cfg(") && line.contains("test") && !line.contains("not(test")
}

/// The module a line declares, if it does: `mod name;` or `pub(crate) mod name {`, its name and whether its body
/// is in another file.
fn declared(line: &str) -> Option<(&str, bool)> {
    let line = line.trim();
    let rest = line.split_once("mod ").filter(|(before, _)| before.is_empty() || before.trim_end().starts_with("pub")).map(|(_, rest)| rest)?;
    let name = rest.split(|c: char| !(c.is_alphanumeric() || c == '_')).next()?;
    Some((name, rest.trim_end().ends_with(';')))
}

/// The source with each item built for tests only taken out: a `mod name;` line, or a body to the closing brace at
/// the indent it opened at.
fn without_tests(source: &str) -> String {
    let mut kept = String::new();
    let mut lines = source.lines();
    while let Some(line) = lines.next() {
        if !tests_only(line) {
            kept.push_str(line);
            kept.push('\n');
            continue;
        }
        // its other attributes, then the item: one line, or to its closing brace
        let Some(item) = lines.by_ref().find(|l| !l.trim_start().starts_with("#[")) else { break };
        if item.trim_end().ends_with(';') || !item.trim_end().ends_with('{') {
            continue;
        }
        let close = format!("{}}}", &item[..item.len() - item.trim_start().len()]);
        lines.by_ref().find(|l| l.trim_end() == close);
    }
    kept
}

/// The files that put together what a model is asked, or what an agent is told on the user's behalf.
const SOURCES: &[(&str, &str)] = &[
    ("tower/judge.rs", include_str!("../judge.rs")),
    ("tower/judge/asked.rs", include_str!("asked.rs")),
    ("tower/judge/batch.rs", include_str!("batch.rs")),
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

/// Every Rust file of the workspace's crates that is built outside tests: a module declared only under
/// `#[cfg(test)]`, with everything under it, is left out.
fn workspace_files() -> Vec<(std::path::PathBuf, String)> {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    let mut left_out: Vec<std::path::PathBuf> = Vec::new();
    let mut folders: Vec<std::path::PathBuf> = ["airband-cli", "airband-core", "airband-io", "airband-radio", "airband-relay"].iter().map(|c| crates.join(c).join("src")).collect();
    while let Some(folder) = folders.pop() {
        let mut entries: Vec<std::path::PathBuf> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                // where this file's own modules live
                let stem = path.file_stem().unwrap().to_string_lossy().to_string();
                let home = if ["mod", "lib", "main"].contains(&stem.as_str()) { path.parent().unwrap().to_path_buf() } else { path.with_extension("") };
                let mut lines = text.lines();
                while let Some(line) = lines.next() {
                    if !tests_only(line) {
                        continue;
                    }
                    if let Some((name, true)) = lines.by_ref().find(|l| !l.trim_start().starts_with("#[")).and_then(declared) {
                        left_out.push(home.join(format!("{name}.rs")));
                        left_out.push(home.join(name));
                    }
                }
                files.push((path, text));
            }
        }
    }
    files.retain(|(path, _)| !left_out.iter().any(|out| path.starts_with(out)));
    files
}

/// Words the user may read: on the phone, in the terminal, in an error or a refusal. Every string literal of a
/// sentence or more (one with a space in it: a lone word is a name in code) in the workspace's crates, outside
/// comments, tests and log lines.
#[test]
fn nothing_the_user_reads_assumes_their_gender() {
    let files = workspace_files();
    assert!(files.len() > 100 && files.iter().all(|(path, _)| !path.ends_with("judge/neutral.rs") && !path.ends_with("judge/eval.rs")), "the walk found {} files", files.len());
    let mut found = Vec::new();
    for (path, source) in &files {
        for text in literals(source).iter().filter(|t| t.trim().contains(' ')) {
            found.extend(gendered(text).into_iter().map(|g| format!("{}: {g}", path.display())));
        }
    }
    assert!(found.is_empty(), "say \"you\" or \"the user\":\n{}", found.join("\n"));
}

#[tokio::test]
async fn every_prompt_as_sent_assumes_nobodys_gender() {
    let cfg = crate::tower::http::tests::app("neutral").cfg().as_ref().clone();
    let item = Item { attachments: Default::default(), notice: false, full: "I fixed the bug and pushed 4f2a1c. Should I deploy it?".into(), kind: None, say: Some("Bug fixed. Deploy?".into()), asked: Some("Fix the login bug.".into()), answers: false, peer: None };
    let unasked = Item { attachments: Default::default(), notice: false, full: item.full.clone(), kind: None, say: item.say.clone(), asked: None, answers: false, peer: None };
    let mut sent = vec![reading(&cfg, &item), reading(&cfg, &unasked)];
    let model = FakeModel::answers(Ok(r#"{"tell":false,"say":"","verdict":"allow"}"#));
    progress(&model, &["git push".into()]).await;
    consent(&model, "yes, go ahead").await;
    let _ = detail(&model, &item).await;
    sent.extend(crate::lock::held(&model.heard).iter().cloned());
    sent.push(Followup { before: "Before.".into(), choices: vec!["one".into()], said: "one", which: "which", names: "one", new_message: "asks", even: "", form: "{}", fields: "" }.question());
    // what an agent reads as its session starts, and the instructions shown in Settings
    sent.extend([crate::tower::deliver::FROM_PHONE.to_string(), airband_core::summary::USUAL.to_string(), BRIEF.to_string()]);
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
