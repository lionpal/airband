//! The settings file, `~/.airband/config.json`: where it is, read, held while it is changed, and written. The
//! one way to it; the settings themselves are in `config.rs`.
use super::*;

pub(crate) use airband_io::files::write_private;

/// How a hook or a report reaches the tower here: its port and its own token, read from the file alone. The keys
/// are not opened for this (every hook would otherwise read the keychain to send one event).
pub(crate) struct Reach {
    pub(crate) port: u16,
    pub(crate) token: String,
}

/// The tower's port and token as the settings file has them. None when there is no file or it holds no token.
pub(crate) fn reach() -> Result<Option<Reach>, String> {
    #[derive(Deserialize)]
    struct Plain {
        #[serde(default = "default_port")]
        port: u16,
        #[serde(default)]
        token: String,
    }
    let path = file();
    let Some(text) = airband_io::files::read_text(&path).map_err(|e| format!("{} cannot be read: {e}", path.display()))? else { return Ok(None) };
    let plain: Plain = document(&text).and_then(|doc| serde_json::from_value(doc).map_err(|e| e.to_string())).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
    Ok((!plain.token.is_empty()).then_some(Reach { port: plain.port, token: plain.token }))
}

/// His name, when he has asked for agents to write for his phone (`Config::for_phone`); nothing when he has
/// not, or there are no settings to say. Read from the file alone, as [`reach`] is: a hook asks it as every
/// session starts.
pub(crate) fn for_phone() -> Option<String> {
    #[derive(Deserialize)]
    struct Plain {
        #[serde(default)]
        for_phone: bool,
        #[serde(default)]
        name: String,
    }
    let text = airband_io::files::read_text(&file()).ok()??;
    let plain: Plain = serde_json::from_value(document(&text).ok()?).ok()?;
    plain.for_phone.then_some(plain.name)
}

/// Where the settings are kept.
pub(crate) fn file() -> PathBuf {
    dir().join("config.json")
}

/// The settings in this file: None when there is none, and why when it cannot be read.
pub(crate) fn read_from(path: &Path) -> Result<Option<Config>, String> {
    match airband_io::files::read_text(path).map_err(|e| e.to_string())? {
        None => Ok(None),
        Some(text) => parse(&text, path).map(Some),
    }
}

/// When this file was last changed, or None when there is none.
pub(crate) fn stamp_of(path: &Path) -> Option<std::time::SystemTime> {
    airband_io::files::metadata(path).and_then(|m| m.modified()).ok()
}

/// What the keychain holds for the tower, read once for each version of the file: every program that changes
/// the keys also writes the file, so a file that has not changed means keys that have not.
pub(super) fn kept(path: &Path) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    type Last = Option<(PathBuf, std::time::SystemTime, serde_json::Map<String, serde_json::Value>)>;
    static LAST: std::sync::Mutex<Last> = std::sync::Mutex::new(None);
    let stamp = stamp_of(path);
    let mut last = crate::lock::held(&LAST);
    if let (Some(stamp), Some((of, at, map))) = (stamp, last.as_ref())
        && of == path && *at == stamp {
            return Ok(map.clone());
        }
    let map = crate::vault::get()?;
    if let Some(stamp) = stamp {
        *last = Some((path.to_path_buf(), stamp, map.clone()));
    }
    Ok(map)
}

/// The settings from the file's text, with any secret that is kept in the keychain put back in its place.
/// Where the keychain cannot be read (a shell over SSH) the settings still come back, with marks where the
/// keys are and [`Config::keyless`] saying why: a command that needs no key goes on working.
pub(super) fn parse(text: &str, path: &Path) -> Result<Config, String> {
    let mut doc = document(text)?;
    // a launcher in the file under a name airband uses is not read at all: that name is airband's own
    if let Some(his) = doc.get_mut("launchers").and_then(|l| l.as_object_mut()) {
        his.retain(|name, _| !built_in().any(|b| b.name == *name));
    }
    // read first without the keys: whether any secret is kept in the vault is known by reading the settings
    let opened = secret::open::<Config>(doc.clone(), None)?;
    let mut cfg = opened.value;
    let mut missing = None;
    if opened.needs_keys {
        match kept(path) {
            Ok(kept) => cfg = secret::open::<Config>(doc, Some(&kept))?.value,
            Err(e) => missing = Some(e),
        }
    }
    cfg.launchers = with_built_in(std::mem::take(&mut cfg.launchers));
    // the summarizer's key is its provider's kept key
    if cfg.summarizer.key.is_empty()
        && let Some(key) = cfg.key_of(&cfg.summarizer.kind)
    {
        cfg.summarizer.key = key;
    }
    cfg.keyless = missing;
    Ok(cfg)
}

/// The settings file's text as a document of the version this build writes, its `schema` taken out (`CONFIG`):
/// one from before versions is read as it is, made the way it is written now (`vault::from_before`). One a newer
/// build wrote is not read at all, and so never written over: why is said.
fn document(text: &str) -> Result<serde_json::Value, String> {
    let mut doc: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let said = doc.as_object_mut().and_then(|fields| fields.remove("schema"));
    match said {
        None => {}
        Some(serde_json::Value::String(said)) => match CONFIG.read(&said) {
            Said::Speaks(_) => {}
            Said::Newer(version) => return Err(format!("they were written by a newer airband (version {version} of the settings; this one reads up to {}), so this one leaves them as they are. Run the newer airband, or update this one", CONFIG.newest)),
            Said::Older(_) | Said::Other => return Err(format!("they say they are \"{said}\", not {CONFIG}")),
        },
        Some(_) => return Err("their schema is not a name".into()),
    }
    crate::vault::from_before(&mut doc);
    Ok(doc)
}
use airband_core::schema::Said;

/// Do these settings keep a secret in the vault? Read as settings, never by looking at the text: a secret of
/// theirs, or one marked in settings this build does not know. Text that is not settings keeps none.
fn keeps_secrets(text: &str) -> bool {
    document(text).and_then(|doc| secret::open::<Config>(doc, None)).is_ok_and(|opened| opened.needs_keys || !secret::marks(&serde_json::Value::Object(opened.value.others)).is_empty())
}

/// The file's text for these settings, and the keys to keep once it is written. The keys are never in it: they
/// are kept encrypted (`vault`) and the text has a mark in each of their places, from the first time the file
/// is written. Until the file is written the keys it has now are kept too, beside the new ones: a write that
/// fails leaves no mark in it pointing at a key that is gone.
pub(super) fn render(cfg: &Config, path: &Path) -> Result<(String, Option<serde_json::Map<String, serde_json::Value>>), String> {
    cfg.keys_read().map_err(|why| format!("the settings cannot be changed from here: {why}"))?;
    // a file that is there and cannot be read is never taken as one without keys: that would write over it
    let existing = airband_io::files::read_text(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    // nor is one a newer build wrote ever written over
    if let Some(text) = &existing {
        document(text).map_err(|why| format!("{} cannot be read: {why}", path.display()))?;
    }
    let existing = existing.unwrap_or_default();
    // a provider has one key here: the summarizer's is kept as its provider's
    let mut cfg = cfg.clone();
    if !cfg.summarizer.key.is_empty() && cfg.key_of(&cfg.summarizer.kind).as_deref() != Some(cfg.summarizer.key.as_str()) {
        let (kind, key) = (cfg.summarizer.kind.clone(), cfg.summarizer.key.clone());
        cfg.keep_key(&kind, key);
    }
    let (doc, mut now) = secret::seal(&cfg)?;
    let before = if keeps_secrets(&existing) { kept(path)? } else { Default::default() };
    // a secret of a setting this build does not know is kept as it was
    for name in secret::marks(&serde_json::Value::Object(cfg.others.clone())) {
        if let Some(value) = before.get(&name) {
            now.insert(name, value.clone());
        }
    }
    let mut both = before.clone();
    both.extend(now.clone());
    // written as the version this build writes, first
    let mut fields = serde_json::Map::new();
    fields.insert("schema".into(), CONFIG.schema().into());
    fields.extend(doc.as_object().cloned().ok_or("the settings are not written as an object")?);
    let doc = serde_json::Value::Object(fields);
    if both != before {
        crate::vault::put(&both)?;
    }
    Ok((format!("{}\n", serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?), (now != both).then_some(now)))
}

/// Once the file is written: only the keys it marks are kept.
pub(super) fn keep_only(keys: Option<serde_json::Map<String, serde_json::Value>>) -> Result<(), String> {
    keys.map_or(Ok(()), |keys| crate::vault::put(&keys))
}

/// Hold the settings file at `path` while it is read, changed and written, by every airband process: a change
/// made from another one in between is never written over.
pub(crate) fn hold_at(path: &Path) -> Result<crate::lock::Held, String> {
    crate::lock::take(&path.with_extension("lock"))
}

/// Change the settings as the file has them now: held, read, changed by `f` and written in one go, so a change
/// another airband process made since this one read them is kept. A file that cannot be read, or settings
/// whose keys cannot be read, are never written: nothing changes and he is told why.
pub(crate) fn change<R>(f: impl FnOnce(&mut Config) -> Result<R, String>) -> Result<R, String> {
    change_at(&file(), f)
}
pub(super) fn change_at<R>(path: &Path, f: impl FnOnce(&mut Config) -> Result<R, String>) -> Result<R, String> {
    let held = hold_at(path)?;
    let mut cfg = match existing(path)? {
        Some((_, cfg)) => cfg,
        None => parse("{}", path)?,
    };
    cfg.keys_read().map_err(|why| format!("the settings cannot be changed from here: {why}"))?;
    let made = f(&mut cfg)?;
    save_at(&cfg, path, &held)?;
    Ok(made)
}

/// Write the settings to the file at `path`, which the caller holds. The keys never go in the file: they are
/// kept encrypted (`vault`), from the first save.
pub(crate) fn save_at(cfg: &Config, path: &Path, _: &crate::lock::Held) -> Result<(), String> {
    let (text, keys) = render(cfg, path)?;
    write_private(path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    keep_only(keys)
}

/// What is in the settings file: `None` when there is no file yet. A file that is there and cannot be read or
/// parsed is an error, never "no file": it holds the token, the pairings and the keys, and is never replaced.
pub(super) fn existing(path: &std::path::Path) -> Result<Option<(String, Config)>, String> {
    let unread = |e: String| format!("{} cannot be read: {e}.\nNothing was changed. Fix it, or move the file aside to start again with a new one (which unpairs every radio).", path.display());
    match airband_io::files::read_text(path) {
        Ok(None) => Ok(None),
        Ok(Some(text)) => parse(&text, path).map(|cfg| Some((text, cfg))).map_err(unread),
        Err(e) => Err(unread(e.to_string())),
    }
}

/// Read the settings. Reading writes nothing, so a command of an older build never takes away what a newer one
/// set, with three exceptions, none of which can lose a setting: the file is made (with a fresh token) on first
/// use; one with no token, which each read would otherwise make up anew, has it written once; and a secret
/// written in the clear (by hand, or before secrets were kept) is kept in the vault at once. A file of a newer
/// version is not read (`document`). What keeps it from being read, or from being written when it must be, is
/// said to whoever asked: nothing here ends the program.
pub(crate) fn load() -> Result<Config, String> {
    load_at(&file())
}

pub(super) fn load_at(path: &Path) -> Result<Config, String> {
    let folder = path.parent().ok_or_else(|| format!("{} is in no folder", path.display()))?;
    airband_io::files::make_folder(folder).map_err(|e| format!("cannot make {}: {e}", folder.display()))?;
    // read and, when it must be, written while no other airband process is changing it
    let _held = hold_at(path)?;
    let (must_write, cfg) = match existing(path)? {
        Some((text, cfg)) => (made_up(&text), cfg),
        None => (true, parse("{}", path)?),
    };
    if !must_write {
        return Ok(cfg);
    }
    // without the keys nothing is written: the file is left exactly as it is
    let (text, keys) = match render(&cfg, path) {
        Ok(rendered) => rendered,
        Err(_) if cfg.keyless.is_some() => return Ok(cfg),
        Err(e) => return Err(e),
    };
    write_private(path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    // the keys it no longer marks are let go; one that cannot be is harmless, and kept until the next save
    keep_only(keys).ok();
    Ok(cfg)
}

/// Whether reading these settings made up something that must be the same every time (a token), or found a
/// secret in the clear: then they are written once as read.
fn made_up(text: &str) -> bool {
    #[derive(Deserialize)]
    struct Made {
        token: Option<serde_json::Value>,
        radio_token: Option<serde_json::Value>,
    }
    let Ok(doc) = document(text) else { return false };
    let in_clear = secret::open::<Config>(doc.clone(), None).is_ok_and(|opened| opened.in_clear);
    serde_json::from_value::<Made>(doc).is_ok_and(|made| made.token.is_none() || made.radio_token.is_none()) || in_clear
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_that_cannot_be_read_are_said_to_whoever_asked_and_left_as_they_are() {
        let dir = std::env::temp_dir().join(format!("airband-load-{}", random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, "{ not settings").unwrap();
        // an error to the command that asked, which says so and ends as it ends; never the process stopped here
        assert!(load_at(&path).unwrap_err().contains("cannot be read"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not settings");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("airband-{name}-{}", random_hex(4)));
        std::fs::create_dir_all(dir.join("vault")).unwrap();
        crate::vault::tests_folder::set(dir.join("vault"));
        dir
    }

    #[test]
    fn reading_the_settings_writes_nothing_and_a_change_keeps_what_this_build_does_not_know() {
        let dir = folder("load-reads");
        let path = dir.join("config.json");
        // from before versions, with a setting a newer build added
        let before = r#"{"port":7400,"token":"own","radio_token":"radio","lan":false,"newer_setting":{"on":true}}"#;
        std::fs::write(&path, before).unwrap();
        let cfg = load_at(&path).unwrap();
        assert_eq!((cfg.port, cfg.lan), (7400, false));
        // a secret in the clear is the one thing reading writes: kept in the vault, and the rest as it was
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("radio\""), "the secret went to the vault");
        // whole, from before versions and written another way: read, and left exactly as it is
        let doc: serde_json::Value = serde_json::from_str(&written).unwrap();
        let mut fields = doc.as_object().unwrap().clone();
        fields.remove("schema");
        let again = serde_json::Value::Object(fields).to_string();
        std::fs::write(&path, &again).unwrap();
        assert_eq!(load_at(&path).unwrap().port, 7400);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), again, "reading writes nothing");
        // a change keeps the setting it does not know, and says its version
        change_at(&path, |c| {
            c.port = 7401;
            Ok(())
        })
        .unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!((doc["schema"].as_str(), doc["port"].as_u64(), &doc["newer_setting"]), (Some(CONFIG.schema().as_str()), Some(7401), &serde_json::json!({"on": true})));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_secret_of_a_setting_this_build_does_not_know_stays_kept() {
        let dir = folder("load-unknown-secret");
        let path = dir.join("config.json");
        change_at(&path, |c| {
            c.relay_admission = Some("SECRET-ONE".into());
            Ok(())
        })
        .unwrap();
        // a newer build's setting, whose secret it kept in the vault under its own name
        let mut keys = crate::vault::get().unwrap();
        keys.insert("newer:one".into(), "SECRET-TWO".into());
        crate::vault::put(&keys).unwrap();
        let mut doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        doc["newer_key"] = serde_json::json!({ "kept": "newer:one" });
        std::fs::write(&path, doc.to_string()).unwrap();
        change_at(&path, |c| {
            c.relay_admission = None;
            Ok(())
        })
        .unwrap();
        assert_eq!(crate::vault::get().unwrap().get("newer:one").and_then(|v| v.as_str()), Some("SECRET-TWO"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_a_newer_build_wrote_are_never_written_over() {
        let dir = folder("load-newer");
        let path = dir.join("config.json");
        let newer = format!(r#"{{"schema":"airband.kept.config/{}","port":7400,"token":"own","radio_token":{{"kept":"radio_token"}}}}"#, CONFIG.newest + 1);
        std::fs::write(&path, &newer).unwrap();
        assert!(load_at(&path).is_err());
        assert!(change_at(&path, |c| {
            c.port = 1;
            Ok(())
        })
        .is_err());
        let mut cfg = parse("{}", &path).unwrap();
        cfg.port = 2;
        assert!(save_at(&cfg, &path, &hold_at(&path).unwrap()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);
        let _ = std::fs::remove_dir_all(&dir);
    }
}