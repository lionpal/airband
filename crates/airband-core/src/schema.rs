//! Versions of what long-lived processes say to each other and keep on disk. Each protocol and each kept
//! file has a name and a number, written `<name>/<number>` ("airband.radio/9", "airband.kept.choices/1").
//! A build speaks a range of numbers for each ([`Speaks`]): the newest it writes and the oldest it still
//! reads. What another build said is read by [`Speaks::read`] into one of four answers, so every reader
//! decides the same way: in range, older than it reads, newer than it reads, or not this protocol at all.
//! docs/protocols.md, "Compatibility", says what each side does with each.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The versions of one protocol or kept file a build reads, and the one it writes (`newest`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Speaks {
    /// The protocol's or the file's name, with no number: "airband.radio".
    pub name: &'static str,
    /// The oldest version this build still reads and answers in.
    pub oldest: u32,
    /// The version this build writes.
    pub newest: u32,
}

/// What a version someone else said comes to, for this build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// One this build reads: the number.
    Speaks(u32),
    /// This protocol, older than this build still reads: the other side is to be updated.
    Older(u32),
    /// This protocol, newer than this build reads: this side is to be updated.
    Newer(u32),
    /// Not a version of this protocol, or nothing at all.
    Other,
}

impl Speaks {
    /// `<name>/<newest>`: what this build writes.
    pub fn schema(&self) -> String {
        self.at(self.newest)
    }
    /// `<name>/<version>`.
    pub fn at(&self, version: u32) -> String {
        format!("{}/{version}", self.name)
    }
    /// Whether this build reads `version`.
    pub fn reads(&self, version: u32) -> bool {
        (self.oldest..=self.newest).contains(&version)
    }
    /// What `said` (`<name>/<number>`) comes to.
    pub fn read(&self, said: &str) -> Said {
        match said.rsplit_once('/') {
            Some((name, n)) if name == self.name => match n.parse::<u32>() {
                Ok(v) if v < self.oldest => Said::Older(v),
                Ok(v) if v > self.newest => Said::Newer(v),
                Ok(v) => Said::Speaks(v),
                Err(_) => Said::Other,
            },
            _ => Said::Other,
        }
    }
    /// The newest version both this build and one that reads `theirs` speak, if any.
    pub fn common(&self, theirs: Range) -> Option<u32> {
        let (low, high) = (self.oldest.max(theirs.oldest), self.newest.min(theirs.newest));
        (low <= high).then_some(high)
    }
    /// The numbers alone, to say on the wire or in a release's data.
    pub fn range(&self) -> Range {
        Range { oldest: self.oldest, newest: self.newest }
    }
}

/// The versions one side reads, as numbers: what a refusal says, and what a release says it speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub oldest: u32,
    pub newest: u32,
}

impl Range {
    /// Whether `version` is in it.
    pub fn reads(&self, version: u32) -> bool {
        (self.oldest..=self.newest).contains(&version)
    }
}

/// Which side of a conversation is to be updated, when the two speak no version in common.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Older {
    /// The one that asked (a radio, a holder's client, a reporter).
    Asker,
    /// The one that answers (the tower, a holder).
    Answerer,
}

impl Speaks {
    /// Which side is older, for one that said `said`; `None` when this build reads it.
    pub fn older(&self, said: &Said) -> Option<Older> {
        match said {
            Said::Speaks(_) => None,
            Said::Older(_) | Said::Other => Some(Older::Asker),
            Said::Newer(_) => Some(Older::Answerer),
        }
    }
}

impl fmt::Display for Speaks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.oldest == self.newest { write!(f, "{}/{}", self.name, self.newest) } else { write!(f, "{}/{} to {}", self.name, self.oldest, self.newest) }
    }
}

/// A protocol or kept file, for [`Schema`]: its name and the versions this build reads.
pub trait Versioned {
    const SPEAKS: Speaks;
}

/// The `schema` field of a document of protocol `P`: `<name>/<number>`, read only when this build reads that
/// number. Anything else is refused as it is read, so no caller has to check the string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schema<P: Versioned> {
    version: u32,
    of: std::marker::PhantomData<P>,
}

impl<P: Versioned> Schema<P> {
    /// The newest version, as this build writes it.
    pub fn newest() -> Self {
        Schema { version: P::SPEAKS.newest, of: std::marker::PhantomData }
    }
    /// The version, when this build reads it.
    pub fn at(version: u32) -> Option<Self> {
        P::SPEAKS.reads(version).then_some(Schema { version, of: std::marker::PhantomData })
    }
    pub fn version(&self) -> u32 {
        self.version
    }
}

impl<P: Versioned> Default for Schema<P> {
    fn default() -> Self {
        Self::newest()
    }
}

impl<P: Versioned> fmt::Display for Schema<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&P::SPEAKS.at(self.version))
    }
}

impl<P: Versioned> Serialize for Schema<P> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de, P: Versioned> Deserialize<'de> for Schema<P> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let said = String::deserialize(d)?;
        match P::SPEAKS.read(&said) {
            Said::Speaks(version) => Ok(Schema { version, of: std::marker::PhantomData }),
            Said::Older(_) => Err(serde::de::Error::custom(format!("{said} is older than this build reads ({})", P::SPEAKS))),
            Said::Newer(_) => Err(serde::de::Error::custom(format!("{said} is newer than this build reads ({})", P::SPEAKS))),
            Said::Other => Err(serde::de::Error::custom(format!("\"{said}\" is not {}", P::SPEAKS))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIO: Speaks = Speaks { name: "airband.radio", oldest: 8, newest: 9 };
    struct Radio;
    impl Versioned for Radio {
        const SPEAKS: Speaks = RADIO;
    }

    #[test]
    fn a_version_is_read_as_in_range_older_newer_or_another_protocol() {
        assert_eq!(RADIO.read("airband.radio/8"), Said::Speaks(8));
        assert_eq!(RADIO.read("airband.radio/9"), Said::Speaks(9));
        assert_eq!(RADIO.read("airband.radio/7"), Said::Older(7));
        assert_eq!(RADIO.read("airband.radio/10"), Said::Newer(10));
        for other in ["", "airband.agent/1", "airband.radio", "airband.radio/x", "airband.radio/-1"] {
            assert_eq!(RADIO.read(other), Said::Other, "{other}");
        }
        assert_eq!(RADIO.older(&Said::Newer(10)), Some(Older::Answerer));
        assert_eq!(RADIO.older(&Said::Older(7)), Some(Older::Asker));
        assert_eq!(RADIO.older(&Said::Speaks(8)), None);
    }

    #[test]
    fn two_builds_speak_the_newest_version_both_read() {
        assert_eq!(RADIO.common(Range { oldest: 8, newest: 8 }), Some(8));
        assert_eq!(RADIO.common(Range { oldest: 9, newest: 12 }), Some(9));
        assert_eq!(RADIO.common(Range { oldest: 10, newest: 12 }), None);
        assert_eq!(RADIO.common(Range { oldest: 1, newest: 7 }), None);
    }

    #[test]
    fn a_schema_field_refuses_any_version_this_build_does_not_read() {
        let read = |s: &str| serde_json::from_str::<Schema<Radio>>(s);
        assert_eq!(read("\"airband.radio/8\"").unwrap().version(), 8);
        assert!(read("\"airband.radio/7\"").is_err());
        assert!(read("\"airband.radio/10\"").is_err());
        assert!(read("\"airband.agent/1\"").is_err());
        assert_eq!(serde_json::to_string(&Schema::<Radio>::newest()).unwrap(), "\"airband.radio/9\"");
    }
}
