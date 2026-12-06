//! Whether a catalogue is well formed: names that are safe where they are used, files that stay in their
//! folders and come over a secure connection. Every copy is checked this way before it is taken.
use super::*;

/// A name that is safe as a setting, a folder and a part of an address: lower-case letters, digits, `.`, `-`
/// and `_`, starting with a letter or a digit.
pub(super) fn plain(name: &str) -> bool {
    name.bytes().next().is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.' | b'_'))
}

/// Why a catalogue is not well formed, with the row it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Malformed {
    NoProviders,
    /// This cannot be a provider's id.
    ProviderId(String),
    ProviderTwice(String),
    /// An offer's id that cannot be one, or is there twice.
    OfferId { provider: String, offer: String },
    Interface { provider: String, interface: String },
    /// An offer's way of handing a key (`auth`) that is not a header and what stands before it.
    Auth { provider: String, offer: String },
    /// A setting's name that cannot be one, or is there twice.
    Setting { provider: String, field: String },
    /// A provider with a voice that has no name.
    UnnamedVoice(String),
    /// An offer or a model with voices names no usual voice of its own.
    NoUsualVoice(Voiced),
    /// More than one preferred offer writes summaries with this sign-in.
    TwoPreferred(String),
    /// Another model for this one's job is marked usual too.
    TwoUsual(String),
    /// A model's name or version that cannot be part of a folder, or is there twice.
    ModelName(String),
    /// A model with a file outside its own folder, or one with no size or hash.
    ModelFiles(String),
    /// A model whose files are not fetched over https.
    NotHttps(String),
    /// No one to write to, more than one, or a number a text cannot go to.
    Contact,
    /// A kind of link that cannot be shown: why.
    Links(String),
    Machines(NotMachines),
    /// A server program that cannot be fetched safely.
    Server(String),
    /// A tool's settings: a role there twice, or a widest value that is not one of the setting's own.
    ToolSettings(String),
}

/// What has voices: an offer of a provider's, or a model on the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Voiced {
    Offer { provider: String, offer: String },
    Model(String),
}

impl std::fmt::Display for Malformed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Malformed::NoProviders => f.write_str("the catalog has no providers in it"),
            Malformed::ProviderId(id) => write!(f, "\"{id}\" cannot be a provider's id"),
            Malformed::ProviderTwice(id) => write!(f, "{id} is listed twice"),
            Malformed::OfferId { provider, offer } => write!(f, "{provider}: \"{offer}\" cannot be an offer's id, or is there twice"),
            Malformed::Interface { provider, interface } => write!(f, "{provider}: \"{interface}\" cannot be an interface's name"),
            Malformed::Auth { provider, offer } => write!(f, "{provider}/{offer}: how it is handed a key is not a header and what stands before it"),
            Malformed::Setting { provider, field } => write!(f, "{provider}: \"{field}\" cannot be a setting's name, or is there twice"),
            Malformed::UnnamedVoice(provider) => write!(f, "{provider}: a voice with no name"),
            Malformed::NoUsualVoice(Voiced::Offer { provider, offer }) => write!(f, "{provider} {offer}: names no usual voice of its own"),
            Malformed::NoUsualVoice(Voiced::Model(kind)) => write!(f, "{kind}: names no usual voice of its own"),
            Malformed::TwoPreferred(login) => write!(f, "{login}: more than one preferred offer writes summaries with this sign-in"),
            Malformed::TwoUsual(kind) => write!(f, "{kind}: another model for its job is marked usual too"),
            Malformed::ModelName(kind) => write!(f, "\"{kind}\" cannot be a model's name, or is there twice"),
            Malformed::ModelFiles(kind) => write!(f, "{kind}: a file outside its own folder, or one with no size or hash"),
            Malformed::NotHttps(kind) => write!(f, "{kind}: its files are not fetched over https"),
            Malformed::Contact => f.write_str("the catalog names no one to write to, more than one, or a number a message cannot go to"),
            Malformed::Links(why) => f.write_str(why),
            Malformed::Machines(why) => write!(f, "{why}"),
            Malformed::Server(id) => write!(f, "{id}: not a program that can be fetched safely"),
            Malformed::ToolSettings(id) => write!(f, "{id}: a setting's role is there twice, or a widest value is not one of its own"),
        }
    }
}

/// Is this catalogue well formed? Run on every copy before it is taken, on the one built in by the tests,
/// and on a document about to be published (`airband catalog check`).
pub fn check(c: &Catalog) -> Result<(), Malformed> {
    if c.providers.is_empty() {
        return Err(Malformed::NoProviders);
    }
    for p in &c.providers {
        if !plain(&p.id) || crate::providers::Use::reserved(&p.id) {
            return Err(Malformed::ProviderId(p.id.clone()));
        }
        if c.providers.iter().filter(|o| o.id == p.id).count() != 1 {
            return Err(Malformed::ProviderTwice(p.id.clone()));
        }
        for o in &p.offers {
            // an offer's id sits beside the provider's where a choice is written down
            if !plain(&o.id) || crate::providers::Use::reserved(&o.id) || p.offers.iter().filter(|x| x.id == o.id).count() != 1 {
                return Err(Malformed::OfferId { provider: p.id.clone(), offer: o.id.clone() });
            }
            if !plain(&o.by.interface) {
                return Err(Malformed::Interface { provider: p.id.clone(), interface: o.by.interface.clone() });
            }
            if o.by.said(crate::catalog::ByKey::Auth).is_some() && o.by.auth().is_none() {
                return Err(Malformed::Auth { provider: p.id.clone(), offer: o.id.clone() });
            }
            for a in &o.asks {
                // a setting sits beside `kind`, `offer` and `key` where it is written down
                if !plain(&a.field) || crate::providers::Use::reserved(&a.field) || o.asks.iter().filter(|x| x.field == a.field).count() != 1 {
                    return Err(Malformed::Setting { provider: p.id.clone(), field: a.field.clone() });
                }
            }
            if o.voices.iter().any(|v| v.id.is_empty() || v.name.is_empty()) {
                return Err(Malformed::UnnamedVoice(p.id.clone()));
            }
            // an offer with voices says which one is used until he chooses, and it is one of its own
            if !o.voices.is_empty() && !o.usual("voice").is_some_and(|usual| o.voices.iter().any(|v| v.id == usual)) {
                return Err(Malformed::NoUsualVoice(Voiced::Offer { provider: p.id.clone(), offer: o.id.clone() }));
            }
        }
    }
    // a coding tool's sign-in writes summaries one way: the one offer its row prefers is what a first run
    // starts him on, so there is never more than one to pick from
    for p in &c.providers {
        for o in p.offers.iter().filter(|o| !o.login.is_empty() && o.preferred && o.job == crate::providers::Job::Summary) {
            if c.providers.iter().flat_map(|q| q.offers.iter()).filter(|x| x.login == o.login && x.preferred && x.job == o.job).count() != 1 {
                return Err(Malformed::TwoPreferred(o.login.clone()));
            }
        }
    }
    // a tool's setting of each role is one, and its widest values are its own (or the tool's, when it lists them)
    for t in &c.tools {
        let twice = t.settings.iter().any(|s| t.settings.iter().filter(|o| o.role == s.role).count() != 1);
        let stray = t.settings.iter().any(|s| s.widest.iter().any(|w| !s.choices.iter().any(|c| c.id == *w) && !(s.role == crate::settings::Role::Access && s.acp.is_some())));
        if twice || stray {
            return Err(Malformed::ToolSettings(t.id.clone()));
        }
    }
    // a job has one model to start with at most
    for m in c.models.iter().filter(|m| m.usual()) {
        if c.models.iter().filter(|o| o.job == m.job && o.usual()).count() != 1 {
            return Err(Malformed::TwoUsual(m.kind.clone()));
        }
    }
    // a model's name, its version and its files' paths are parts of a folder on the device: none may lead
    // out of it
    let part = |name: &str| !name.is_empty() && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'));
    for m in &c.models {
        if m.job == crate::providers::Job::Voice && !m.voices.iter().any(|v| v.name == m.usual_voice) {
            return Err(Malformed::NoUsualVoice(Voiced::Model(m.kind.clone())));
        }
        if !plain(&m.kind) || !(m.version.is_empty() || plain(&m.version)) || c.models.iter().filter(|o| o.kind == m.kind).count() != 1 {
            return Err(Malformed::ModelName(m.kind.clone()));
        }
        let bad = |ModelFile { path, size, sha256: sha }: &ModelFile| path.split('/').any(|p| !part(p)) || *size == 0 || !crate::encode::is_hex(sha, 64..=64);
        if m.files.is_empty() || m.files.iter().any(bad) {
            return Err(Malformed::ModelFiles(m.kind.clone()));
        }
        // a set only some devices fetch: for systems it names, by chips named as names are, each file one no
        // other file of the model has the path of on a device that fetches it
        if let Some(b) = &m.by_arch {
            let named = !b.min_os.is_empty() && b.min_os.keys().all(|os| plain(os)) && b.arch.keys().all(|a| plain(a));
            let apart = b.sets().all(|(_, set)| set.iter().all(|f| !m.files.iter().any(|o| o.path == f.path) && set.iter().filter(|o| o.path == f.path).count() == 1));
            if !named || !apart || b.sets().any(|(_, set)| set.iter().any(bad)) {
                return Err(Malformed::ModelFiles(m.kind.clone()));
            }
        }
        if !crate::links::secure(&m.base) {
            return Err(Malformed::NotHttps(m.kind.clone()));
        }
    }
    // one person to write to, by a name and a number a text message can go to, and maybe one WhatsApp can
    let number = |n: &str| n.strip_prefix('+').is_some_and(|d| (8..=15).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()));
    match c.contact.as_slice() {
        [one] if !one.name.trim().is_empty() && number(&one.sms) && one.whatsapp.as_deref().is_none_or(number) => {}
        _ => return Err(Malformed::Contact),
    }
    crate::links::check(&c.links).map_err(Malformed::Links)?;
    check_machines(&c.machines).map_err(Malformed::Machines)?;
    for s in &c.servers {
        if !plain(&s.id) || !crate::links::secure(&s.base) || s.archives.iter().any(|a| !part(&a.file) || !crate::encode::is_hex(&a.sha256, 64..=64) || (!a.into.is_empty() && a.into.split('/').any(|p| !part(p))) || (!a.program.is_empty() && a.program.split('/').any(|p| !part(p)))) || s.program.split('/').any(|p| !part(p)) {
            return Err(Malformed::Server(s.id.clone()));
        }
    }
    Ok(())
}
