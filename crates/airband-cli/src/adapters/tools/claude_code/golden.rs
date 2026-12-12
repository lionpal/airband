//! What this adapter makes of Claude Code's real-shaped notifications, transcript and records, as it made it when written down, held to
//! (`adapters/golden.rs`): a change to code it shares with other tools changes nothing it reports.
use super::HARNESS;
use crate::adapters::golden::*;
use crate::adapters::{agent_with, harness, put_away};

use serde_json::{Value, json};

fn set_written(path: &std::path::Path, secs: u64) {
    std::fs::File::options().write(true).open(path).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
}

#[test]
fn what_claude_code_reports_is_what_it_reported_before() {
    let (s, reported) = begin(HARNESS, include_str!("fixtures/hooks.json"));
    // his own hook is in the file already, and stays
    s.step(&json!({ "file": { "path": "home/.claude/settings.json", "json": { "model": "x", "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "afplay ding.aiff" }] }] } } } }));
    // a Claude Code that knows every hook airband puts there
    crate::adapters::test_env::set(super::TEST_VERSION, "2.1.335 (Claude Code)");
    let installed = hooks_put(HARNESS);
    let adapter = harness(HARNESS).unwrap();
    let record = adapter.record.unwrap();
    let glance = adapter.glance.unwrap();
    let transcript = s.path("home/.claude/projects/-x-shop/s1.jsonl");
    let agent = airband_core::agent::Agent { meta: serde_json::Map::from_iter([("transcript".to_string(), Value::String(transcript.display().to_string()))]), ..agent_with("s1", HARNESS) };
    let (told, at) = crate::adapters::told(&agent, 0);
    let (again, at_again) = crate::adapters::told(&agent, at);
    let told: Vec<Value> = told.iter().map(|t| json!({ "id": t.id, "at": t.at, "text": t.text, "images": t.images, "his": t.his })).collect();
    let looked = json!({
        "glance": seen(&glance(&agent)),
        "touched": (record.touched)(&agent),
        "steps": (record.steps)(&agent, 0),
        "steps_since": (record.steps)(&agent, 1_795_109_940_000),
        "told": told, "at": at, "told_again": again.len(), "at_again": at_again,
        "no_transcript": seen(&glance(&agent_with("s2", HARNESS))),
    });
    // where it has worked: the newest transcript of each project that says where it was
    let line = |cwd: &str| json!({ "type": "user", "cwd": cwd }).to_string();
    for (file, text, at) in [
        ("home/.claude/projects/-x-garden/c.jsonl", format!("{}\n{}\n", json!({ "type": "queue-operation" }), line("/x/garden")), 1_000),
        ("home/.claude/projects/-x-shop/old.jsonl", format!("{}\n", line("/x/old-shop")), 500),
        ("home/.claude/projects/-x-barn/new.jsonl", format!("{}\n", json!({ "type": "summary" })), 3_000),
        ("home/.claude/projects/-x-barn/old.jsonl", format!("{}\n", line("/x/barn")), 1_500),
        ("home/.claude/projects/-x-far/a.jsonl", format!("{}{}\n", format!("{}\n", json!({ "type": "x" })).repeat(40), line("/x/far")), 1_200),
    ] {
        s.step(&json!({ "file": { "path": file, "text": text } }));
        set_written(&s.path(file), at);
    }
    std::fs::create_dir_all(s.path("home/.claude/projects/-x-empty")).unwrap();
    set_written(&transcript, 2_000);
    let made = json!({
        "reported": reported,
        "installed": installed,
        "looked": looked,
        "worked": folders((adapter.sessions.unwrap().worked)()),
        "accounts": crate::adapters::logins::shape(adapter.name).is_some(),
        "puts_away": crate::adapters::puts_away(HARNESS),
        "deliver": crate::adapters::deliver(HARNESS, "s1", "hello"),
        "put_away": put_away(HARNESS, "s1"),
    });
    #[cfg(windows)]
    let made = replies_as_on_unix(made);
    s.hold(HARNESS, &made, include_str!("fixtures/golden.json"));
}

/// A session on Windows says what came of a message to its folder of records; on unix, to the folder beside its
/// socket: held to the same golden file.
#[cfg(windows)]
fn replies_as_on_unix(mut v: Value) -> Value {
    fn walk(v: &mut Value) {
        match v {
            Value::Object(o) => {
                if let (Some(Value::String(path)), Some(Value::String(_))) = (o.get("path"), o.get("replies"))
                    && let Some((folder, _)) = path.rsplit_once('/')
                {
                    let folder = folder.to_string();
                    o.insert("replies".into(), Value::String(folder));
                }
                o.values_mut().for_each(walk);
            }
            Value::Array(a) => a.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut v);
    v
}
