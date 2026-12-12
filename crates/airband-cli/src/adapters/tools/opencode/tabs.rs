//! The terminal plugin closes one session tab and acknowledges that it is gone.
use super::*;
use airband_io::files;
use std::path::{Path, PathBuf};

const PLUGIN: &str = include_str!("tabs.js");
const PACKAGE: &str = include_str!("package.json");
pub(super) const HAS_TAB: &str = "airband_session_tab";

fn plugin_dir() -> PathBuf {
    super::commands::config_folder().join("plugins").join("airband-session-control")
}

pub(super) fn install(on: bool) -> Result<(), String> {
    let dir = plugin_dir();
    let manifest = dir.join("package.json");
    let script = dir.join("tabs.js");
    if !on {
        if files::read_bytes(&manifest).ok().flatten().as_deref() == Some(PACKAGE.as_bytes()) {
            files::remove(&script).map_err(|e| e.to_string())?;
            files::remove(&manifest).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    if super::commands::mcp_folder().is_none() && crate::programs::found(NAME, &crate::programs::own_path()).is_none() { return Ok(()); }
    if super::advice().is_some() { return Ok(()); }
    let existing = files::read_bytes(&manifest).map_err(|e| e.to_string())?;
    if existing.as_deref().is_some_and(|bytes| bytes != PACKAGE.as_bytes()) || (existing.is_none() && script.exists()) {
        return Err("Another plugin already occupies the session control folder.".into());
    }
    for (file, body) in [(&script, PLUGIN), (&manifest, PACKAGE)] {
        if files::read_bytes(file).map_err(|e| e.to_string())?.as_deref() != Some(body.as_bytes()) {
            files::write_private(file, body).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn directory() -> PathBuf { crate::config::dir().join("session-tabs") }

/// Several terminals can show one conversation. Closing an arbitrary one would not release the session.
pub(super) fn registrations() -> Vec<(PathBuf, Vec<String>)> {
    let now = airband_core::clock::now_ms();
    files::entries(&directory()).unwrap_or_default().into_iter().filter_map(|p| {
        if p.extension().and_then(|s| s.to_str()) != Some("json") { return None; }
        let v = read(&p)?;
        let at = v["at"].as_u64()?;
        if at > now || now - at >= 12000 { return None; }
        let sessions = v["sessions"].as_array()?.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
        Some((p, sessions))
    }).collect()
}

pub(super) fn owners(id: &str) -> Vec<PathBuf> {
    registrations().into_iter().filter(|(_, sessions)| sessions.iter().any(|s| s == id)).take(2).map(|(p, _)| p).collect()
}

fn read(file: &Path) -> Option<Value> { serde_json::from_slice(&files::read_bytes(file).ok()??).ok() }

fn request(owner: &Path, session: &str, action: &str, receipt: &str) -> Result<String, String> {
    let _lock = files::lock(&owner.with_extension("control")).map_err(|e| e.to_string())?;
    let nonce = crate::config::random_hex(16);
    let expires = airband_core::clock::now_ms() + 4000;
    let body = serde_json::json!({ "nonce": nonce, "session": session, "action": action, "receipt": receipt, "expires": expires });
    files::write_private(&owner.with_extension("request"), body.to_string()).map_err(|e| e.to_string())?;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < until {
        if let Some(v) = read(&owner.with_extension("reply")) && v["nonce"] == nonce {
            return if v["ok"] == true { Ok(nonce) } else { Err("The terminal did not release this session tab.".into()) };
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err("The terminal did not confirm the change to this session tab.".into())
}

pub(super) fn handoff(id: &str) -> Result<crate::adapters::RestoreSession, String> {
    let owners = owners(id);
    let [dir] = owners.as_slice() else { return Err("The session needs one connected terminal tab for takeover.".into()); };
    let session = get(&format!("/api/session/{id}")).ok_or("The session could not be read.")?;
    let s = &session["data"];
    if s["id"] != id || super::put_away_already(s) || !super::idle(s) { return Err("The session is no longer open and idle.".into()); }
    close(id, dir)
}

pub(super) fn close(id: &str, owner: &Path) -> Result<crate::adapters::RestoreSession, String> {
    let dir = owner.to_owned();
    let receipt = request(&dir, id, "close", "")?;
    let id = id.to_string();
    Ok(Some(Box::new(move || request(&dir, &id, "restore", &receipt).map(|_| ()))))
}
