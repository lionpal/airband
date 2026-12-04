//! The protocols' fixed facts as one table of data: every schema, header, route, key label and sealing
//! parameter, each read from the constant the code itself uses. `airband wire` prints it, and the end-to-end
//! suites (tools/wire.py) read it there, so none of them carries a copy.
use serde::Serialize;
use std::collections::BTreeMap;

/// The table.
#[derive(Debug, Serialize)]
pub struct Facts {
    pub radio: Radio,
    pub agent: Agent,
    pub relay: Relay,
    pub peer: Peer,
}

/// Tower to tower ([`crate::peer`]).
#[derive(Debug, Serialize)]
pub struct Peer {
    pub schema: &'static str,
    pub a2a_version: &'static str,
    pub teammate: &'static str,
    pub hop_most: u8,
    pub thread_most: u32,
    pub hour_most: u32,
    /// The label each one-way secret of a pair is made with, by side ([`crate::peer::Side::label`]).
    pub sides: BTreeMap<&'static str, &'static str>,
    /// Every route a peer key opens, by its name in [`crate::peer::at`].
    pub routes: BTreeMap<&'static str, RadioRoute>,
}

#[derive(Debug, Serialize)]
pub struct Radio {
    pub schema: &'static str,
    pub headers: RadioHeaders,
    /// Every route, by its name in [`crate::radio::wire::at`].
    pub routes: BTreeMap<&'static str, RadioRoute>,
}

#[derive(Debug, Serialize)]
pub struct RadioHeaders {
    pub schema: &'static str,
    pub radio: &'static str,
    pub presence: &'static str,
    pub via: &'static str,
}

#[derive(Debug, Serialize)]
pub struct RadioRoute {
    pub method: &'static str,
    pub path: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Agent {
    pub schema: &'static str,
    /// Every route, by its name in [`crate::agent::at`].
    pub routes: BTreeMap<&'static str, RadioRoute>,
}

#[derive(Debug, Serialize)]
pub struct Relay {
    pub schema: &'static str,
    /// How long the nonce in front of a sealed message is, in bytes.
    pub nonce: usize,
    pub labels: Labels,
    pub headers: RelayHeaders,
    /// Every relay route for a channel, as its router writes it.
    pub routes: BTreeMap<&'static str, &'static str>,
    /// The route a tower serves on his own network.
    pub sealed: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Labels {
    pub channel: &'static str,
    pub pull: &'static str,
    pub radio: &'static str,
    pub to_tower: &'static str,
    pub to_radio: &'static str,
    pub push: &'static str,
    pub notice_tag: &'static str,
    pub notice: &'static str,
}

#[derive(Debug, Serialize)]
pub struct RelayHeaders {
    pub id: &'static str,
    pub request: &'static str,
    pub kept: &'static str,
}

/// The table, from the constants themselves.
pub fn table() -> Facts {
    use crate::relay::{self, Route, label};
    let route_name = |route: &Route| match route {
        Route::Channel => "channel",
        Route::Pull => "pull",
        Route::Reply(_) => "reply",
        Route::Call => "call",
        Route::Queue => "queue",
        Route::Push => "push",
    };
    Facts {
        radio: Radio {
            schema: crate::radio::SCHEMA,
            headers: RadioHeaders { schema: crate::radio::SCHEMA_HEADER, radio: crate::radio::RADIO_HEADER, presence: crate::radio::PRESENCE_HEADER, via: crate::radio::VIA_HEADER },
            routes: crate::radio::wire::at::ALL.iter().map(|(name, method, path)| (*name, RadioRoute { method: method.as_str(), path })).collect(),
        },
        agent: Agent { schema: crate::agent::SCHEMA, routes: crate::agent::at::ALL.iter().map(|(name, method, path)| (*name, RadioRoute { method: method.as_str(), path })).collect() },
        relay: Relay {
            schema: relay::SCHEMA,
            nonce: relay::NONCE,
            labels: Labels { channel: label::CHANNEL, pull: label::PULL, radio: label::RADIO, to_tower: label::TO_TOWER, to_radio: label::TO_RADIO, push: label::PUSH, notice_tag: label::NOTICE_TAG, notice: label::NOTICE },
            headers: RelayHeaders { id: relay::ID_HEADER, request: relay::REQUEST_HEADER, kept: relay::KEPT_HEADER },
            routes: Route::PATTERNS.iter().map(|(pattern, route)| (route_name(route), *pattern)).collect(),
            sealed: relay::SEALED,
        },
        peer: Peer {
            schema: crate::peer::SCHEMA,
            a2a_version: crate::peer::A2A_VERSION,
            teammate: crate::peer::TEAMMATE,
            hop_most: crate::peer::HOP_MOST,
            thread_most: crate::peer::THREAD_MOST,
            hour_most: crate::peer::HOUR_MOST,
            sides: [("a", crate::peer::Side::A.label()), ("b", crate::peer::Side::B.label())].into_iter().collect(),
            routes: crate::peer::at::ALL.iter().map(|(name, method, path)| (*name, RadioRoute { method: method.as_str(), path })).collect(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_route_and_label_the_code_uses_is_in_the_table() {
        let t = table();
        assert_eq!(t.radio.routes["Utterance"].path, <crate::radio::wire::at::Utterance as crate::radio::wire::Endpoint>::PATH);
        assert_eq!(t.radio.routes.len(), crate::radio::wire::at::ALL.len());
        assert_eq!(t.agent.routes["Events"].path, <crate::agent::at::Events as crate::wire::Endpoint>::PATH);
        assert_eq!(t.agent.routes.len(), crate::agent::at::ALL.len());
        assert_eq!(t.relay.routes.len(), crate::relay::Route::PATTERNS.len());
        // the keys a pairing makes, derived from the labels in the table, are the ones the code makes
        let secret = crate::relay::new_secret();
        let keys = crate::relay::Keys::derive(&secret).unwrap();
        let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(t.relay.schema.as_bytes()), &crate::encode::unhex(&secret).unwrap());
        let mut out = [0u8; 32];
        hk.expand(t.relay.labels.channel.as_bytes(), &mut out).unwrap();
        assert_eq!(crate::encode::hex(&out[..16]), keys.channel);
        hk.expand(t.relay.labels.radio.as_bytes(), &mut out).unwrap();
        assert_eq!(crate::encode::hex(&out), keys.radio_token);
    }
}
