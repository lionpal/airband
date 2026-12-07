//! Reading what a newer tower sends without failing on what this build does not know (docs/compatibility.md).
//!
//! A tower updates itself; a phone is updated when its owner chooses. So a phone reads answers from towers newer
//! than itself, and one thing it cannot read must not cost it the whole answer. Every list a tower can grow is
//! read one item at a time ([`list`]), and an item this build cannot read is left out. Every optional part is
//! read as nothing when this build cannot read it ([`or_none`]). An enum that has a value meaning "not known" or
//! "nothing in particular" reads a value it does not know as that one (`#[serde(other)]` on it).
//!
//! Only reading is changed: what this build writes is exactly what it wrote before. A tower still never sends a
//! client a value its version does not have ([`super::InVersion`]): this is what saves the client when that rule
//! is broken, not the rule.

use serde::de::{Deserialize, DeserializeOwned, Deserializer};

/// A list, each item read on its own: one this build cannot read is left out, and the others are kept in order.
pub fn list<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    let items = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(items.into_iter().filter_map(|item| serde_json::from_value(item).ok()).collect())
}

/// Something optional, read as nothing when this build cannot read it: as a tower that never sent it.
pub fn or_none<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Option<T>, D::Error> {
    let said = Option::<serde_json::Value>::deserialize(d)?;
    Ok(said.and_then(|v| serde_json::from_value(v).ok()))
}

#[cfg(test)]
mod tests;
