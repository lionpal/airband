//! The docs say what the code is. Every file or folder a doc names in code (`tower/route/understand.rs`,
//! `catalog/tools/`) is in the repository, every route under `/v1/radio/` or `/v1/agent/` a doc names is one the
//! core has, every route the radio and agent protocols have is named in docs/protocols.md, and every protocol version a
//! doc names is one the build has spoken. Run by `cargo test`, so by scripts/check.sh and CI.
use airband_io::files;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The docs held to it: the repository's own pages, and the site's guide page.
const DOCS: &[&str] = &["README.md", "ARCHITECTURE.md", "docs/protocols.md", "docs/compatibility.md", "docs/state.md", "docs/what-tools-record.md", "site/guide.html"];

/// Names written like paths that are not the repository's: files airband keeps on his computer, or another tool's.
// and the names of other tools' protocol methods, written with a slash (Codex's app-server, ACP)
const NOT_OURS: &[&str] = &["claude-code/logins.sealed", "dist/", "lionpal/homebrew-airband", "item/tool/requestUserInput", "elicitation/create"];

/// Folders no doc points into: what builds and tools leave.
const SKIPPED: &[&str] = &["target", ".git", ".build", "node_modules", "DerivedData", ".claude"];

/// Extensions a name ends with when it is code or a page of the repository's. A bare name with another (`config.json`,
/// `trail.json`) is a file a program keeps, and is held to the repository only when written with its folder.
const EXTENSIONS: &[&str] = &[".rs", ".py", ".swift", ".sh", ".md", ".yml", ".mjs", ".html", ".toml", ".ps1"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    files::read_text(&root().join(path)).expect("readable").unwrap_or_else(|| panic!("{path} is not there"))
}

/// Every path in the repository, from its root, with `/` between names; a folder ends in `/`.
fn tree() -> Vec<String> {
    fn walk(dir: &Path, under: &str, out: &mut Vec<String>) {
        for path in files::entries(dir).expect("listable") {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if SKIPPED.contains(&name.as_str()) {
                continue;
            }
            if path.is_dir() {
                let here = format!("{under}{name}/");
                out.push(here.clone());
                walk(&path, &here, out);
            } else {
                out.push(format!("{under}{name}"));
            }
        }
    }
    let mut out = Vec::new();
    walk(&root(), "", &mut out);
    out
}

/// The text in code spans, `like this` in a page and <code>like this</code> in the site's, leaving out fenced
/// blocks (examples, not names).
fn spans(text: &str, html: bool) -> Vec<String> {
    let mut out = Vec::new();
    if html {
        for part in text.split("<code>").skip(1) {
            if let Some((inside, _)) = part.split_once("</code>") {
                out.push(inside.to_string());
            }
        }
        return out;
    }
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let mut parts = line.split('`');
        parts.next();
        while let (Some(inside), Some(_)) = (parts.next(), parts.next()) {
            out.push(inside.to_string());
        }
    }
    out
}

/// A span that names a file or folder of the repository: a plain relative path, with no placeholder in it.
fn is_path(span: &str) -> bool {
    let plain = !span.is_empty() && span.chars().all(|c| c.is_ascii_alphanumeric() || "_./-".contains(c));
    plain
        && !span.starts_with('/')
        && !span.starts_with("airband.")
        && !span.starts_with("..")
        && (span.contains('/') || EXTENSIONS.iter().any(|e| span.ends_with(e)))
        && !NOT_OURS.contains(&span)
}

/// Whether a path a doc names is there: from the repository's root, or as the end of a path that is
/// (`desk/slash.rs`, `judge/models.rs`, `hold.rs`); a folder with or without its last `/`.
fn found(span: &str, tree: &[String]) -> bool {
    let span = span.trim_start_matches("./");
    let folder = format!("{}/", span.trim_end_matches('/'));
    tree.iter().any(|t| [span, folder.as_str()].iter().any(|s| t == s || t.ends_with(&format!("/{s}"))))
}

#[test]
fn every_path_a_doc_names_is_there() {
    let tree = tree();
    let mut missing = Vec::new();
    for doc in DOCS {
        for span in spans(&read(doc), doc.ends_with(".html")) {
            if is_path(&span) && !found(&span, &tree) {
                missing.push(format!("{doc}: `{span}`"));
            }
        }
    }
    assert!(missing.is_empty(), "named in a doc and not in the repository:\n{}", missing.join("\n"));
}

/// A route as the core writes it, with each `{name}` made one placeholder.
fn shape(path: &str) -> String {
    path.split('/').map(|p| if p.starts_with('{') || p.starts_with('<') { "{}" } else { p }).collect::<Vec<_>>().join("/")
}

#[test]
fn every_route_a_doc_names_is_the_cores_and_the_radio_table_has_them_all() {
    let facts = airband_core::facts::table();
    let ours: BTreeSet<(String, String)> = facts.radio.routes.values().chain(facts.agent.routes.values()).map(|r| (r.method.to_string(), shape(r.path))).collect();
    let paths: BTreeSet<String> = ours.iter().map(|(_, p)| p.clone()).collect();
    let mut wrong = Vec::new();
    for doc in DOCS {
        let text = read(doc);
        for span in spans(&text, doc.ends_with(".html")) {
            // `GET /v1/radio/feed?since=<rev>`, `POST /v1/agent/permission`, `/v1/radio/`
            let (method, rest) = match span.split_once(' ') {
                Some((m, rest)) if m.chars().all(|c| c.is_ascii_uppercase()) => (Some(m), rest),
                _ => (None, span.as_str()),
            };
            let path = rest.split(['?', ' ']).next().unwrap_or("");
            if !(path.starts_with("/v1/radio/") || path.starts_with("/v1/agent/")) || path.ends_with('/') {
                continue;
            }
            let known = match method {
                Some(m) => ours.contains(&(m.to_string(), shape(path))),
                None => paths.contains(&shape(path)),
            };
            if !known {
                wrong.push(format!("{doc}: `{span}`"));
            }
        }
    }
    assert!(wrong.is_empty(), "routes a doc names that the core does not have:\n{}", wrong.join("\n"));
    let told: BTreeSet<(String, String)> = spans(&read("docs/protocols.md"), false)
        .iter()
        .filter_map(|call| call.split_once(' ').map(|(m, p)| (m.to_string(), shape(p.split(['?', ' ']).next().unwrap_or("")))))
        .collect();
    let untold: Vec<_> = ours.iter().filter(|r| !told.contains(*r)).map(|(m, p)| format!("{m} {p}")).collect();
    assert!(untold.is_empty(), "routes docs/protocols.md does not name:\n{}", untold.join("\n"));
}

#[test]
fn every_version_a_doc_names_is_one_spoken_and_the_newest_is_named() {
    use airband_core::schema::Speaks;
    let spoken: &[Speaks] = &[airband_core::radio::SPEAKS, airband_core::agent::SPEAKS, airband_core::catalog::SPEAKS, airband_core::pairing::SPEAKS];
    let mut wrong = Vec::new();
    for doc in DOCS {
        let text = read(doc);
        for speaks in spoken {
            let named = format!("{}/", speaks.name);
            for (at, _) in text.match_indices(&named) {
                let n: String = text[at + named.len()..].chars().take_while(char::is_ascii_digit).collect();
                if let Ok(n) = n.parse::<u32>()
                    && n > speaks.newest
                {
                    wrong.push(format!("{doc}: {}{n}, and this build's newest is {}", named, speaks.newest));
                }
            }
        }
        // the relay's has one version, part of how its keys are made
        for (at, _) in text.match_indices("airband.relay/") {
            let said: String = text[at..].chars().take_while(|c| c.is_ascii_alphanumeric() || "./".contains(*c)).collect();
            if said != airband_core::relay::SCHEMA {
                wrong.push(format!("{doc}: {said}, and the relay's is {}", airband_core::relay::SCHEMA));
            }
        }
    }
    assert!(wrong.is_empty(), "versions no build has spoken:\n{}", wrong.join("\n"));
    let protocols = read("docs/protocols.md");
    let pull = format!("`{}: {}`", airband_core::relay::PULL_HEADER, airband_core::relay::PULL_VERSION);
    assert!(protocols.contains(&pull), "docs/protocols.md names the pull's version as {pull}");
    assert!(protocols.contains(&format!("## `{}`", airband_core::relay::SCHEMA)), "docs/protocols.md has no heading for {}", airband_core::relay::SCHEMA);
    for speaks in [airband_core::radio::SPEAKS, airband_core::agent::SPEAKS] {
        let heading = format!("## `{}`", speaks.schema());
        assert!(protocols.contains(&heading), "docs/protocols.md has no heading for {}", speaks.schema());
    }
    let architecture = read("ARCHITECTURE.md");
    assert!(architecture.contains(&airband_core::radio::SPEAKS.schema()), "ARCHITECTURE.md's drawing names {}", airband_core::radio::SPEAKS.schema());
}

#[test]
fn play_manifest_has_no_android_auto_entry() {
    let forbidden = ["com.google.android.gms.car", "automotive_app_desc", "android.hardware.type.automotive", "androidx.car", "carappservice", "android.car."];
    for path in ["apps/android/app/src/play/AndroidManifest.xml", "apps/android/app/src/main/AndroidManifest.xml"] {
        let lower = read(path).to_ascii_lowercase();
        for marker in forbidden {
            assert!(!lower.contains(marker), "{path} must not declare Android Auto / car entry `{marker}`");
        }
    }
    assert!(!root().join("apps/android/app/src/play/res/xml/automotive_app_desc.xml").exists(), "automotive_app_desc.xml must stay removed");
}
