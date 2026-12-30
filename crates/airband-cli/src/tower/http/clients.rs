//! His clients, as this computer has them (docs/pairing-from-phone.md): a new one added at the request of one he
//! already has, every one listed, and one disconnected. Adding and removing are his acts on a client: they are
//! taken only sealed with a paired client's key, never with the tower's own token or a radio token on this
//! computer, which agents here can read. The tower never adds or removes one of its own accord.
use super::*;
use airband_core::join::{AddClient, Client, ClientAdded, ClientMe, Clients, RemoveClient, UNTIL_MOST, client_id, pairing_name, seal_to};

/// A request opened with a pairing's key, from the relay or the computer's own network: what adding or removing a
/// client takes. Put on the request where it is opened ([`super::super::relay_link`]), so nothing sent can say it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sealed;

/// The most clients added from other clients in a day, and the most pairings this computer keeps.
const ADDED_IN_A_DAY: usize = 10;
const PAIRINGS_MOST: usize = 32;
const DAY: u64 = 24 * 3600;

fn sealed_only(sealed: Option<axum::Extension<Sealed>>) -> Result<(), No> {
    sealed.map(|_| ()).ok_or(No(Shut::ClientsSealedOnly.refusal()))
}

/// The pairing a radio asks with, by its channel.
fn asker(cfg: &Config, radio: &str) -> Option<config::PairedRadio> {
    cfg.pairings.iter().find(|p| super::super::push::channel_of(p).as_deref() == Some(radio)).cloned()
}

fn key_hash(key: &[u8; 32]) -> String {
    use sha2::Digest;
    airband_core::encode::hex(&sha2::Sha256::digest(key)[..16])
}

/// Make a pairing for a new client, as `airband pair` would, and hand back its link sealed to the client's key.
pub(super) async fn client_add(State(app): State<Arc<App>>, RadioId(radio): RadioId, sealed: Option<axum::Extension<Sealed>>, Sent(ask): Sent<at::AddClient>) -> Answer<at::AddClient> {
    sealed_only(sealed)?;
    let AddClient { key, name, kind, device, until } = ask;
    let key: [u8; 32] = airband_core::encode::unbase64_url(&key).and_then(|k| k.try_into().ok()).ok_or_else(|| bad("the new client's key is 32 bytes, base64url"))?;
    let now = airband_core::clock::now_secs();
    if until <= now {
        return Err(no("The code ran out. Show a new one on the new device."));
    }
    if until > now + UNTIL_MOST {
        return Err(bad("a code is never good for that long"));
    }
    let cfg = app.cfg();
    let by = asker(&cfg, &radio).ok_or_else(|| No(Shut::NotAClient.refusal()))?;
    let hash = key_hash(&key);
    let made = app
        .settings
        .change(|cfg| {
            // asked again for the same key: the same pairing, not a second client
            if let Some((name, _)) = cfg.clients.iter().find(|(_, n)| n.key.as_deref() == Some(&hash))
                && let Some(p) = cfg.pairings.iter().find(|p| &p.name == name)
            {
                return Ok((p.name.clone(), p.secret.to_string(), false));
            }
            let lately = cfg.clients.values().filter(|n| n.added.is_some_and(|a| a + DAY > now)).count();
            if lately >= ADDED_IN_A_DAY {
                return Err(format!("{} clients were added to this computer in the last day. Try again tomorrow, or run airband pair on it.", ADDED_IN_A_DAY));
            }
            if cfg.pairings.len() >= PAIRINGS_MOST {
                return Err(format!("This computer has {PAIRINGS_MOST} pairings. Disconnect one you no longer use first."));
            }
            let taken: Vec<String> = cfg.pairings.iter().map(|p| p.name.clone()).collect();
            let name = pairing_name(&name, &taken);
            let secret = airband_core::relay::new_secret();
            cfg.pairings.push(config::PairedRadio { name: name.clone(), secret: secret.clone().into() });
            let device = Some(device.trim().chars().take(64).collect::<String>()).filter(|d| !d.is_empty());
            cfg.clients.insert(name.clone(), config::ClientNote { kind: Some(kind), device, added: Some(now), added_by: Some(by.name.clone()), key: Some(hash.clone()) });
            Ok((name, secret, true))
        })
        .map_err(no)?
        .map_err(no)?;
    let (name, secret, new) = made;
    let cfg = app.cfg();
    let computer = config::station(&cfg);
    let link = crate::commands::pairing_link(&cfg, secret).map_err(no)?;
    let sealed = seal_to(&key, &computer, link.as_bytes()).ok_or_else(|| bad("the new client's key makes nothing"))?;
    if new {
        log(format!("client \"{name}\" added at the request of \"{}\" ({})", by.name, super::super::radio_tag(&radio)));
    }
    Ok(Json(ClientAdded { name, computer, sealed: airband_core::encode::base64_url(&sealed) }))
}

/// Every client paired with this computer, the one asking marked.
pub(super) async fn clients_list(State(app): State<Arc<App>>, RadioId(radio): RadioId) -> Answer<at::Clients> {
    let cfg = app.cfg();
    let clients = cfg
        .pairings
        .iter()
        .filter_map(|p| {
            let channel = super::super::push::channel_of(p)?;
            let note = cfg.clients.get(&p.name).cloned().unwrap_or_default();
            Some(Client { id: client_id(&channel), name: p.name.clone(), kind: note.kind, device: note.device, added: note.added, added_by: note.added_by, seen: app.reached.seen_at(&channel), you: channel == radio })
        })
        .collect();
    Ok(Json(Clients { clients }))
}

/// The asking client says which device it is: a label that puts its pairings on his computers in one row.
pub(super) async fn client_me(State(app): State<Arc<App>>, RadioId(radio): RadioId, Sent(me): Sent<at::ClientMe>) -> Answer<at::ClientMe> {
    let ClientMe { device, kind, .. } = me;
    let device: String = device.trim().chars().take(64).collect();
    let cfg = app.cfg();
    let Some(p) = asker(&cfg, &radio) else { return done() };
    let note = cfg.clients.get(&p.name).cloned().unwrap_or_default();
    if note.device.as_deref() == Some(device.as_str()) && note.kind == Some(kind) || device.is_empty() {
        return done();
    }
    app.settings
        .change(|cfg| note_client(cfg, &p, device, kind))
        .map_err(no)?;
    done()
}

/// Keep what a client says it is beside its pairing. It may have been disconnected since it asked: its note went
/// with its pairing, and is not made again.
fn note_client(cfg: &mut Config, p: &config::PairedRadio, device: String, kind: airband_core::join::ClientKind) {
    if !cfg.pairings.iter().any(|now| now.secret == p.secret) {
        return;
    }
    let note = cfg.clients.entry(p.name.clone()).or_default();
    note.device = Some(device);
    note.kind = Some(kind);
}

/// Disconnect another client from this computer, as `airband unpair` does.
pub(super) async fn client_remove(State(app): State<Arc<App>>, RadioId(radio): RadioId, sealed: Option<axum::Extension<Sealed>>, Sent(RemoveClient { id }): Sent<at::RemoveClient>) -> Answer<at::RemoveClient> {
    sealed_only(sealed)?;
    let cfg = app.cfg();
    let by = asker(&cfg, &radio).ok_or_else(|| No(Shut::NotAClient.refusal()))?;
    let Some(gone) = cfg.pairings.iter().find(|p| super::super::push::channel_of(p).is_some_and(|c| client_id(&c) == id)).cloned() else {
        return Err(No(Refusal::Gone));
    };
    if gone.name == by.name {
        return Err(no("To disconnect this device, forget the computer on it."));
    }
    app.settings
        .change(|cfg| {
            cfg.pairings.retain(|p| p.name != gone.name);
            cfg.clients.remove(&gone.name);
        })
        .map_err(no)?;
    log(format!("client \"{}\" removed at the request of \"{}\" ({})", gone.name, by.name, super::super::radio_tag(&radio)));
    // the relay is told the channel is finished with; cut off all the same when it cannot be reached
    if let (Some(relay), Ok(keys)) = (cfg.relay.clone(), airband_core::relay::Keys::derive(&gone.secret)) {
        drop(tokio::task::spawn_blocking(move || super::super::close_channel(&relay, &keys)));
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::join::{ClientKind, OneTime};
    use airband_core::radio::wire::Endpoint;
    use ::tower::ServiceExt;

    const PHONE: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const PAD: &str = "2222222222222222222222222222222222222222222222222222222222222222";

    fn channel(secret: &str) -> String {
        airband_core::relay::Keys::derive(secret).unwrap().channel
    }

    fn tower(name: &str) -> Arc<App> {
        super::super::tests::app_with(name, serde_json::json!({ "station": "studio", "relay": "https://relay.example", "pairings": [{ "name": "phone", "secret": PHONE }, { "name": "pad", "secret": PAD }] }))
    }

    /// A request to `E` from the radio paired with `secret`, sealed with its key when `sealed`.
    async fn ask<E: Endpoint>(app: &Arc<App>, secret: &str, sealed: bool, body: serde_json::Value) -> (u16, serde_json::Value) {
        let mut req = axum::http::Request::builder()
            .method(E::METHOD.as_str())
            .uri(E::PATH)
            .header("authorization", "Bearer radio")
            .header(airband_core::radio::SCHEMA_HEADER, airband_core::radio::SCHEMA)
            .header("content-type", "application/json")
            .extension(RadioId(channel(secret)));
        if sealed {
            req = req.extension(Sealed);
        }
        let body = if body.is_null() { axum::body::Body::empty() } else { axum::body::Body::from(serde_json::to_vec(&body).unwrap()) };
        let res = router(app.clone()).oneshot(req.body(body).unwrap()).await.unwrap();
        let status = res.status().as_u16();
        let bytes = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    fn add(key: &[u8; 32], until: u64) -> serde_json::Value {
        serde_json::json!({ "key": airband_core::encode::base64_url(key), "name": "PC", "kind": "pc", "device": "dev-pc", "until": until })
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_client_is_added_only_sealed_and_its_pairing_opens_with_its_key_alone() {
        let app = tower("clients-add");
        let joiner = OneTime::new();
        let until = airband_core::clock::now_secs() + 300;
        // the tower's own token or a radio's on this computer, which an agent here can read: never
        assert_eq!(ask::<at::AddClient>(&app, PHONE, false, add(&joiner.public(), until)).await.0, 403);
        assert_eq!(app.cfg().pairings.len(), 2);
        let (status, said) = ask::<at::AddClient>(&app, PHONE, true, add(&joiner.public(), until)).await;
        assert_eq!(status, 200, "{said}");
        let added: ClientAdded = serde_json::from_value(said).unwrap();
        assert_eq!((added.name.as_str(), added.computer.as_str()), ("PC", "studio"));
        let link = String::from_utf8(joiner.open("studio", &airband_core::encode::unbase64_url(&added.sealed).unwrap()).unwrap()).unwrap();
        let pairing = airband_core::pairing::Pairing::parse(&link).unwrap();
        assert!(matches!(&pairing, airband_core::pairing::Pairing::Relay { relay, .. } if relay == "https://relay.example"));
        // an ordinary pairing of its own, with a note of what it is and who added it
        let cfg = app.cfg();
        let made = cfg.pairings.iter().find(|p| p.name == "PC").unwrap();
        assert!(link.contains(&*made.secret) && &*made.secret != PHONE);
        let note = &cfg.clients["PC"];
        assert_eq!((note.kind, note.device.as_deref(), note.added_by.as_deref()), (Some(ClientKind::Pc), Some("dev-pc"), Some("phone")));
        // asked again for the same key: the same pairing, not a second
        let (_, again) = ask::<at::AddClient>(&app, PHONE, true, add(&joiner.public(), until)).await;
        assert_eq!(again["name"], "PC");
        assert_eq!(app.cfg().pairings.len(), 3);
        // another device of the same name gets a name of its own
        let (_, other) = ask::<at::AddClient>(&app, PAD, true, add(&OneTime::new().public(), until)).await;
        assert_eq!(other["name"], "PC 2");
        // a code that ran out, or one good for longer than any is made for
        assert_eq!(ask::<at::AddClient>(&app, PHONE, true, add(&OneTime::new().public(), airband_core::clock::now_secs() - 1)).await.0, 409);
        assert_eq!(ask::<at::AddClient>(&app, PHONE, true, add(&OneTime::new().public(), airband_core::clock::now_secs() + UNTIL_MOST + 60)).await.0, 400);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn no_more_than_ten_clients_are_added_in_a_day() {
        let app = tower("clients-day");
        let until = airband_core::clock::now_secs() + 300;
        for _ in 0..ADDED_IN_A_DAY {
            assert_eq!(ask::<at::AddClient>(&app, PHONE, true, add(&OneTime::new().public(), until)).await.0, 200);
        }
        let (status, said) = ask::<at::AddClient>(&app, PHONE, true, add(&OneTime::new().public(), until)).await;
        assert_eq!(status, 409, "{said}");
        assert!(said["reason"].as_str().unwrap().contains("last day"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn every_client_is_listed_and_another_can_be_disconnected_sealed_but_not_itself() {
        let app = tower("clients-list");
        assert_eq!(ask::<at::ClientMe>(&app, PAD, false, serde_json::json!({ "device": "dev-pad", "kind": "phone", "name": "iPad" })).await.0, 200);
        let (status, said) = ask::<at::Clients>(&app, PHONE, false, serde_json::Value::Null).await;
        assert_eq!(status, 200);
        let list: Clients = serde_json::from_value(said).unwrap();
        let names: Vec<(&str, bool)> = list.clients.iter().map(|c| (c.name.as_str(), c.you)).collect();
        assert_eq!(names, [("phone", true), ("pad", false)]);
        let pad = list.clients.iter().find(|c| c.name == "pad").unwrap();
        assert_eq!((pad.device.as_deref(), pad.kind), (Some("dev-pad"), Some(ClientKind::Phone)));
        // never the channel, which with a token reaches the computer
        assert!(!serde_json::to_string(&list).unwrap().contains(&channel(PAD)));
        let me = list.clients.iter().find(|c| c.you).unwrap().id.clone();
        assert_eq!(ask::<at::RemoveClient>(&app, PHONE, false, serde_json::json!({ "id": pad.id })).await.0, 403);
        assert_eq!(ask::<at::RemoveClient>(&app, PHONE, true, serde_json::json!({ "id": me })).await.0, 409, "itself: it forgets the computer instead");
        assert_eq!(ask::<at::RemoveClient>(&app, PHONE, true, serde_json::json!({ "id": pad.id })).await.0, 200);
        assert_eq!(app.cfg().pairings.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["phone"]);
        assert!(!app.cfg().clients.contains_key("pad"));
        assert_eq!(ask::<at::RemoveClient>(&app, PHONE, true, serde_json::json!({ "id": pad.id })).await.0, Refusal::Gone.status());
    }

    #[test]
    fn a_client_disconnected_while_it_says_what_it_is_leaves_no_note() {
        let mut cfg = (*tower("clients-gone").cfg()).clone();
        let pad = asker(&cfg, &channel(PAD)).unwrap();
        note_client(&mut cfg, &pad, "dev-pad".into(), ClientKind::Phone);
        assert_eq!(cfg.clients["pad"].device.as_deref(), Some("dev-pad"));
        cfg.pairings.retain(|p| p.name != "pad");
        cfg.clients.remove("pad");
        note_client(&mut cfg, &pad, "dev-pad".into(), ClientKind::Phone);
        assert!(!cfg.clients.contains_key("pad"));
        // another client has the name since: what the one that left says is not put down as the new one's
        cfg.pairings.push(config::PairedRadio { name: "pad".into(), secret: "3333333333333333333333333333333333333333333333333333333333333333".to_string().into() });
        note_client(&mut cfg, &pad, "dev-pad".into(), ClientKind::Phone);
        assert!(!cfg.clients.contains_key("pad"));
    }
}
