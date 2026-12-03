//! A secret in the settings: a token, a key, a pairing's secret. It is a type of its own so that no secret can be
//! written in the clear. Written outside the vault's sealing (`vault::seal`) it refuses to be written at all;
//! written inside it, it is written as the name it is kept under, `{"kept": "<name>"}`, and the secret itself
//! goes to the vault. A new secret in the settings is a field of this type: there is no list of them to keep.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use std::cell::RefCell;

/// A secret, and the name it is kept under. Two are the same secret when they hold the same value.
#[derive(Clone)]
pub(crate) struct Secret {
    /// The name it is kept under in the vault: made when the secret is, and kept with every copy of it.
    name: String,
    /// The secret itself. Nothing when the settings were read without their keys (`Config::keyless`), which
    /// are never used for what needs one, nor saved.
    value: Option<String>,
}

impl Secret {
    /// A new secret, under a name of its own.
    pub(crate) fn new(value: String) -> Secret {
        Secret { name: crate::config::random_hex(8), value: Some(value) }
    }
    /// The secret itself, where it is read: nothing for one the settings were read without.
    #[cfg(test)]
    pub(crate) fn read(&self) -> Option<&str> {
        self.value.as_deref()
    }
}

/// The secret as text, for what is written with it (a header, a link, a key derived from it). Settings read
/// without their keys give none here, and are never used for what needs one (`Config::keys_read`).
impl std::ops::Deref for Secret {
    type Target = str;
    fn deref(&self) -> &str {
        self.value.as_deref().unwrap_or_default()
    }
}
impl From<String> for Secret {
    fn from(value: String) -> Secret {
        Secret::new(value)
    }
}
impl From<&str> for Secret {
    fn from(value: &str) -> Secret {
        Secret::new(value.to_string())
    }
}
impl PartialEq for Secret {
    fn eq(&self, other: &Secret) -> bool {
        self.value == other.value
    }
}
impl Eq for Secret {}
impl std::hash::Hash for Secret {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}
impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// How a kept secret is written in the settings file.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    kept: String,
}

thread_local! {
    /// While settings are sealed on this thread: the secrets written so far, by the names they are kept under.
    static SEALING: RefCell<Option<Map<String, Value>>> = const { RefCell::new(None) };
    /// While settings are opened on this thread: the secrets kept, when they could be read, and whether a secret
    /// kept elsewhere was met.
    static OPENING: RefCell<Option<Opening>> = const { RefCell::new(None) };
}

struct Opening {
    kept: Option<Map<String, Value>>,
    met: bool,
}

impl Serialize for Secret {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let written = SEALING.with(|sealing| match sealing.borrow_mut().as_mut() {
            None => Err("a secret is written only sealed, by the vault"),
            Some(_) if self.value.is_none() => Err("a secret these settings were read without cannot be written"),
            Some(kept) => {
                kept.insert(self.name.clone(), Value::String(self.value.clone().unwrap_or_default()));
                Ok(())
            }
        });
        written.map_err(serde::ser::Error::custom)?;
        Kept { kept: self.name.clone() }.serialize(to)
    }
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Secret, D::Error> {
        /// A secret as the file has it: kept in the vault, or (written before secrets were kept, or by hand) the
        /// secret itself, which is kept from the next time the settings are written.
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Kept(Kept),
            Plain(String),
        }
        match Written::deserialize(from)? {
            Written::Plain(value) => Ok(Secret::new(value)),
            Written::Kept(Kept { kept: name }) => {
                let value = OPENING.with(|opening| match opening.borrow_mut().as_mut() {
                    Some(Opening { kept: Some(kept), .. }) => kept.get(&name).and_then(Value::as_str).map(|v| Some(v.to_string())).ok_or_else(|| format!("the keys kept have no \"{name}\"")),
                    Some(o) => {
                        o.met = true;
                        Ok(None)
                    }
                    None => Ok(None),
                });
                Ok(Secret { name, value: value.map_err(serde::de::Error::custom)? })
            }
        }
    }
}

/// Write `what` with each secret in it as the name it is kept under: the text to write, and the secrets to keep.
pub(crate) fn seal<T: Serialize>(what: &T) -> Result<(Value, Map<String, Value>), String> {
    SEALING.with(|s| *s.borrow_mut() = Some(Map::new()));
    let doc = serde_json::to_value(what).map_err(|e| e.to_string());
    let kept = SEALING.with(|s| s.borrow_mut().take()).unwrap_or_default();
    Ok((doc?, kept))
}

/// Read `doc` with each kept secret taken from `kept`; with none, each is read as not had here. Also says
/// whether a secret kept elsewhere was met: then the settings need the keys to be whole.
pub(crate) fn open<T: serde::de::DeserializeOwned>(doc: Value, kept: Option<&Map<String, Value>>) -> Result<(T, bool), String> {
    OPENING.with(|o| *o.borrow_mut() = Some(Opening { kept: kept.cloned(), met: false }));
    let read = serde_json::from_value::<T>(doc).map_err(|e| e.to_string());
    let met = OPENING.with(|o| o.borrow_mut().take()).is_some_and(|o| o.met);
    Ok((read?, met))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Holds {
        plain: String,
        secret: Secret,
    }

    #[test]
    fn a_secret_is_never_written_but_sealed_and_comes_back_whole() {
        let holds = Holds { plain: "seen".into(), secret: "SECRET-ONE".into() };
        // written any other way, it is not written at all
        assert!(serde_json::to_string(&holds).is_err());
        let (doc, kept) = seal(&holds).unwrap();
        assert!(!doc.to_string().contains("SECRET-ONE") && doc["plain"] == "seen");
        assert_eq!(kept.len(), 1);
        let (back, met) = open::<Holds>(doc.clone(), Some(&kept)).unwrap();
        assert_eq!((back, met), (holds, false));
        // read without the keys: the settings come back, and say they need them
        let (without, met) = open::<Holds>(doc.clone(), None).unwrap();
        assert!(met && without.secret.read().is_none());
        assert!(seal(&without).is_err(), "settings read without their keys are never written");
        // a kept secret the keys do not have is said by its name
        assert!(open::<Holds>(doc, Some(&Map::new())).unwrap_err().contains("have no"));
        // a secret written in the clear (by hand, or before secrets were kept) is read, and kept from the next write
        let (by_hand, met) = open::<Holds>(json!({ "plain": "p", "secret": "SECRET-TWO" }), None).unwrap();
        assert!(!met && &*by_hand.secret == "SECRET-TWO");
    }
}
