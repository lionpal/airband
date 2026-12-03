//! Reading the catalogue's rows from their files, and the document they make.
use super::*;

// The document as written. A row is the struct it is read into (`Offer`, `PhoneModel`, `Server`), so a file
// says only what is so and nothing is copied field by field. Rows are read one at a time: one this build
// cannot read is left out and said, and the rest are kept. `schema` is the document's shape ([`SPEAKS`]); `rev`
// counts what is in it.
#[derive(Deserialize)]
pub(super) struct Document {
    #[serde(default)]
    schema: Option<String>,
    rev: u64,
    #[serde(default)]
    hash: String,
    #[serde(default)]
    providers: Vec<Value>,
    #[serde(default)]
    models: Vec<Value>,
    #[serde(default)]
    tools: Vec<Value>,
    #[serde(default)]
    servers: Vec<Value>,
    #[serde(default)]
    links: Vec<Value>,
    #[serde(default)]
    secrets: Vec<Value>,
    #[serde(default)]
    terminals: Vec<Value>,
    #[serde(default)]
    frames: Vec<Value>,
    #[serde(default)]
    installers: Vec<Value>,
    #[serde(default)]
    contact: Vec<Value>,
    #[serde(default)]
    machines: Vec<Value>,
    #[serde(default)]
    phrases: Vec<Value>,
    #[serde(default)]
    retired: Vec<Value>,
}

/// A provider's row, but for its offers, which are read one at a time.
#[derive(Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub(super) struct ProviderHead {
    id: String,
    name: String,
    /// Present when it takes a key: what the key is called, and where keys are made.
    #[serde(default)]
    key: Option<KeyRow>,
    #[serde(default = "crate::yes")]
    offered: bool,
    #[serde(default)]
    offers: Vec<Value>,
}

#[derive(Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub(super) struct ToolRow {
    id: String,
    name: String,
    #[serde(default)]
    maker: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    first: String,
    /// Read one at a time, like a provider's offers: a launcher this build cannot read is left out and said,
    /// and the tool and its other launchers are kept.
    #[serde(default)]
    launchers: Vec<Value>,
    /// What every one of its launchers says unless it says otherwise (the models and efforts the tool takes,
    /// and how it is told them), written once.
    #[serde(default)]
    every_launcher: serde_json::Map<String, Value>,
    #[serde(default)]
    with: BTreeMap<String, Value>,
    #[serde(default)]
    commands: crate::commands::Terms,
    #[serde(default)]
    model_names: BTreeMap<String, String>,
    #[serde(default)]
    not_models: Vec<String>,
    #[serde(default)]
    settings: Vec<crate::settings::RowSetting>,
}

#[derive(Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub(super) struct KeyRow {
    name: String,
    #[serde(default)]
    at: String,
    /// How the key is tested when he gives it (`providers::Check`).
    check: crate::providers::Check,
}

/// What the rows of a document hash to (`build.rs` writes it into the document; see `catalog_hash.rs`).
pub(crate) fn hash_of(document: &str) -> Result<String, String> {
    serde_json::from_str::<Value>(document).map(|doc| content_hash(&doc)).map_err(|e| e.to_string())
}
include!("../catalog_hash.rs");

pub(super) fn read(text: &str) -> Result<Catalog, NotTaken> {
    let doc: Document = serde_json::from_str(text).map_err(|e| NotTaken::Unreadable(e.to_string()))?;
    // a document with no shape said is from before shapes were, and reads as this one; one of a newer shape is
    // not read at all, so the copy in hand is kept and this is said
    if let Some(said) = &doc.schema {
        match SPEAKS.read(said) {
            crate::schema::Said::Speaks(_) => {}
            crate::schema::Said::Newer(_) => return Err(NotTaken::NewerShape(said.clone())),
            crate::schema::Said::Older(_) | crate::schema::Said::Other => return Err(NotTaken::NotACatalog(said.clone())),
        }
    }
    let mut left_out = Vec::new();
    let mut providers = Vec::new();
    for row in doc.providers {
        let named = row["id"].as_str().unwrap_or("a provider with no id").to_string();
        let head: ProviderHead = match serde_json::from_value(row) {
            Ok(head) => head,
            Err(e) => {
                left_out.push(LeftOut { row: named, why: Unused::Unread { part: Part::Row, said: e.to_string() } });
                continue;
            }
        };
        let mut offers = Vec::new();
        for o in head.offers {
            match serde_json::from_value::<Offer>(o) {
                Ok(o) => offers.push(Arc::new(o)),
                Err(e) => left_out.push(LeftOut { row: head.id.clone(), why: Unused::Unread { part: Part::Offer, said: e.to_string() } }),
            }
        }
        let (key, key_name, keys_at, check) = match head.key {
            Some(k) => (true, k.name, k.at, Some(k.check)),
            None => (false, String::new(), String::new(), None),
        };
        providers.push(Arc::new(Provider { id: head.id, name: head.name, key, key_name, keys_at, check, offered: head.offered, offers }));
    }
    let mut models = Vec::new();
    for row in doc.models {
        let named = row["kind"].as_str().unwrap_or("a model with no name").to_string();
        match serde_json::from_value::<PhoneModel>(row) {
            Ok(m) => models.push(Arc::new(m)),
            Err(e) => left_out.push(LeftOut { row: named, why: Unused::Unread { part: Part::Row, said: e.to_string() } }),
        }
    }
    // every kind of row the same way: one this build cannot read is left out and said, never dropped unseen
    fn each<T: serde::de::DeserializeOwned>(rows: Vec<Value>, kind: &str, left_out: &mut Vec<LeftOut>) -> Vec<T> {
        rows.into_iter()
            .filter_map(|row| {
                let named = row["id"].as_str().map_or_else(|| format!("a {kind} row with no id"), str::to_string);
                serde_json::from_value(row).map_err(|e| left_out.push(LeftOut { row: named, why: Unused::Unread { part: Part::Row, said: e.to_string() } })).ok()
            })
            .collect()
    }
    let servers = each::<Server>(doc.servers, "server", &mut left_out);
    let links = each::<crate::links::LinkKind>(doc.links, "link", &mut left_out);
    let terminals = each::<Terminal>(doc.terminals, "terminal", &mut left_out);
    let frames = each::<Frames>(doc.frames, "frames", &mut left_out);
    let installers = each::<Installer>(doc.installers, "installer", &mut left_out);
    let contact = each::<Contact>(doc.contact, "contact", &mut left_out);
    let machines = each::<Machines>(doc.machines, "machine", &mut left_out);
    // a secret's shape that would mask nothing, or every word, is no shape: it is left out and said
    let secrets = each::<crate::redact::SecretShape>(doc.secrets, "secret", &mut left_out)
        .into_iter()
        .filter(|s| {
            let usable = !s.prefix.is_empty() && s.least > 0;
            if !usable {
                left_out.push(LeftOut { row: s.id.clone(), why: Unused::NoSecretShape });
            }
            usable
        })
        .collect();
    let tools = each::<ToolRow>(doc.tools, "tool", &mut left_out)
        .into_iter()
        .map(|t| {
            // a launcher in a tool's row starts that tool
            let launchers = t
                .launchers
                .into_iter()
                .map(|l| match l {
                    Value::Object(own) => Value::Object(t.every_launcher.clone().into_iter().chain(own).collect()),
                    other => other,
                })
                .filter_map(|l| serde_json::from_value::<crate::tools::Launcher>(l).map_err(|e| left_out.push(LeftOut { row: t.id.clone(), why: Unused::Unread { part: Part::Launcher, said: e.to_string() } })).ok())
                .map(|l| crate::tools::Launcher { harness: t.id.clone(), ..l })
                .collect();
            Tool { id: t.id, name: t.name, maker: t.maker, first: t.first, launchers, with: t.with, commands: t.commands, model_names: t.model_names, not_models: t.not_models, settings: t.settings }
        })
        .collect();
    // a phrase or a retired id that is not text is left out and said, like any row; `rev` is what the copy is, so
    // a copy without a readable one is not read at all
    let phrases = each::<String>(doc.phrases, "phrase", &mut left_out);
    let retired = each::<Retired>(doc.retired, "retired", &mut left_out);
    Ok(Catalog { rev: doc.rev, hash: doc.hash, providers, tools, models, servers, links, secrets, terminals, frames, installers, contact, machines, phrases, retired, left_out })
}
