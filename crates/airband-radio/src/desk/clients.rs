//! His clients (Settings, Clients): every phone and desktop app paired with any of his computers, one row each,
//! and Disconnect, which unpairs one from every computer this client can reach (docs/pairing-from-phone.md). A
//! row puts one client's pairings on his computers together by the device id each said (`clients/me`), else by
//! name: a label, never who it is. Disconnect acts on the very pairings its row was made of, each by its own
//! computer's id.
use super::*;
use airband_core::join::{Client, ClientKind, ClientMe};

/// One client, as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ClientRow {
    /// The row's own id, for [`Desk::disconnect_client`].
    pub id: String,
    pub name: String,
    /// Which picture: "phone", "mac", "pc", or "other".
    pub icon: String,
    /// What it is, in words: "Phone", "Mac", "PC".
    pub kind: String,
    /// The computers it is paired with: "studio and linux".
    pub computers: String,
    /// When it was last heard from: "Seen 5 minutes ago". Empty when no computer has heard from it since it started.
    pub seen: String,
    /// It is this device.
    pub you: bool,
    /// How to disconnect it; nothing for this device.
    pub disconnect: Option<Disconnect>,
}

/// The words of a Disconnect, and of the question before it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Disconnect {
    pub button: String,
    pub title: String,
    pub message: String,
    pub confirm: String,
    /// His answer needs the device's own unlock first (Face ID, Windows Hello).
    pub owner: bool,
}

/// The list of his clients.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ClientsView {
    pub title: String,
    pub rows: Vec<ClientRow>,
    /// Said under the list: computers that could not be asked, or that are too old to say.
    pub note: Option<String>,
    /// Said when there are no rows.
    pub empty: String,
}

/// One row as it was made: what it is made of, kept so Disconnect acts on exactly those pairings.
#[derive(Clone, Default)]
pub(crate) struct Made {
    /// Each pairing: its computer, the computer's name, and its id there.
    pairings: Vec<(StationId, String, String)>,
    name: String,
    kind: Option<ClientKind>,
    you: bool,
    /// One of the demo's pretend clients ([`Desk::demo_join`]).
    demo: bool,
}

/// The demo's pretend clients on its computer: this device, and two others, less those disconnected.
fn demo_clients(on: DeviceKind, gone: &[String]) -> Vec<Client> {
    let now = airband_core::clock::now_secs();
    let others: [(&str, ClientKind); 2] = match on {
        DeviceKind::Phone => [("PC", ClientKind::Pc), ("Mac", ClientKind::Mac)],
        DeviceKind::Mac => [("iPhone", ClientKind::Phone), ("PC", ClientKind::Pc)],
        DeviceKind::Pc => [("iPhone", ClientKind::Phone), ("Mac", ClientKind::Mac)],
    };
    let me = match on {
        DeviceKind::Phone => ("iPhone", ClientKind::Phone),
        DeviceKind::Mac => ("Mac", ClientKind::Mac),
        DeviceKind::Pc => ("PC", ClientKind::Pc),
    };
    std::iter::once((me, true, now))
        .chain(others.into_iter().zip([now - 300, now - 86_400]).map(|(o, seen)| (o, false, seen)))
        .filter(|((name, _), you, _)| *you || !gone.iter().any(|g| g == name))
        .enumerate()
        .map(|(n, ((name, kind), you, seen))| Client { id: format!("demo-{n}"), name: name.into(), kind: Some(kind), device: Some(format!("demo-{n}")), seen: Some(seen), you, ..Client::default() })
        .collect()
}

fn kind_words(kind: Option<ClientKind>) -> (&'static str, &'static str) {
    match kind {
        Some(ClientKind::Phone) => ("phone", "Phone"),
        Some(ClientKind::Mac) => ("mac", "Mac"),
        Some(ClientKind::Pc) => ("pc", "PC"),
        Some(ClientKind::Other) => ("other", "Device"),
        // paired before devices said what they are: each was a phone or a desktop app, and which is not known
        None => ("other", "Phone or app"),
    }
}

/// What a client that never said its kind most likely is, by its name: one paired before clients said what they
/// are was named by hand at `airband pair <name>`, and a phone's name mostly says so.
fn guessed(name: &str) -> Option<ClientKind> {
    let name = name.to_lowercase();
    ["phone", "pixel", "android", "galaxy", "pad"].iter().any(|w| name.contains(w)).then_some(ClientKind::Phone)
}

/// Tell one computer which device this is, once per connection.
pub(super) fn tell_me(shared: &Arc<Shared>, radio: &Arc<Radio>, station: &StationId, epoch: u64) {
    let Some(device) = shared.device_id.get().cloned() else { return };
    if !shared.told_me.lock().unwrap().insert((station.clone(), epoch)) {
        return;
    }
    let on = shared.chooser.kind();
    let kind = match on {
        DeviceKind::Phone => ClientKind::Phone,
        DeviceKind::Mac => ClientKind::Mac,
        DeviceKind::Pc => ClientKind::Pc,
    };
    if radio.client_me(&ClientMe { device, kind, name: on.word().into() }).is_err() {
        // not taken (a computer too old for it, or away): said again on its next connection
        shared.told_me.lock().unwrap().remove(&(station.clone(), epoch));
    }
}

#[uniffi::export]
impl Desk {
    /// Every client paired with his computers, asked of each now. Blocks: call it off the main thread.
    pub fn clients(&self) -> ClientsView {
        // the demo's pretend clients, when they are asked for and none of his computers is paired
        let demo = self.shared.demo_clients.lock().unwrap().clone().filter(|_| !self.shared.state.lock().unwrap().computers.iter().any(|c| c.origin.link().is_some()));
        let computers: Vec<(StationId, String, Arc<Radio>)> = {
            let state = self.shared.state.lock().unwrap();
            state.computers.iter().filter(|c| if demo.is_some() { c.is_demo() } else { c.origin.link().is_some() }).map(|c| (c.id(), state.computer_name(&c.id()), c.radio.clone())).collect()
        };
        let on = self.shared.chooser.kind();
        let asked: Vec<_> = computers
            .into_iter()
            .map(|(id, name, radio)| {
                let pretend = demo.as_ref().map(|gone| demo_clients(on, gone));
                thread::spawn(move || (id, name, pretend.map_or_else(|| radio.clients(), |clients| Ok(airband_core::join::Clients { clients }))))
            })
            .collect();
        let mut rows: Vec<(String, Made, Option<u64>)> = Vec::new();
        let mut unasked = Vec::new();
        let mut old = Vec::new();
        for one in asked {
            let Ok((station, computer, got)) = one.join() else { continue };
            let clients = match got {
                Ok(c) => c.clients,
                Err(crate::link::LinkError::Trouble(404)) => {
                    old.push(computer);
                    continue;
                }
                Err(_) => {
                    unasked.push(computer);
                    continue;
                }
            };
            for Client { id, name, kind, device, seen, you, .. } in clients {
                // a device id groups; one that said none goes by its name
                let key = device.filter(|d| !d.is_empty()).map_or_else(|| format!("n:{}", name.to_lowercase()), |d| format!("d:{d}"));
                let at = match rows.iter().position(|(k, _, _)| *k == key) {
                    Some(at) => at,
                    None => {
                        rows.push((key, Made { name: name.clone(), kind, demo: demo.is_some(), ..Made::default() }, None));
                        rows.len() - 1
                    }
                };
                let (_, made, last) = &mut rows[at];
                made.pairings.push((station.clone(), computer.clone(), id));
                made.you |= you;
                made.kind = made.kind.or(kind);
                *last = (*last).max(seen);
            }
        }
        for (_, made, _) in rows.iter_mut() {
            made.kind = made.kind.or_else(|| guessed(&made.name));
        }
        let phones = rows.iter().filter(|(_, m, _)| m.kind == Some(ClientKind::Phone)).count();
        let mine: Vec<StationId> = rows.iter().filter(|(_, m, _)| m.you).flat_map(|(_, m, _)| m.pairings.iter().map(|(s, _, _)| s.clone())).collect();
        let this = self.shared.chooser.kind().this();
        // this device first, then by name
        rows.sort_by(|a, b| b.1.you.cmp(&a.1.you).then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase())));
        let mut kept = std::collections::HashMap::new();
        let shown: Vec<ClientRow> = rows
            .into_iter()
            .enumerate()
            .map(|(n, (_, made, seen))| {
                let id = format!("client-{n}");
                let names: Vec<String> = made.pairings.iter().map(|(_, c, _)| c.clone()).collect();
                let (icon, kind) = kind_words(made.kind);
                let seen = seen.map(|s| format!("Seen {}", super::computer_move::ago(live::now_ms().saturating_sub(s * 1000)))).unwrap_or_default();
                let disconnect = (!made.you).then(|| {
                    let mut message = format!("It can no longer reach {}. To use it again, pair it again.", super::joining::listed(&names));
                    if made.kind == Some(ClientKind::Phone) && phones == 1 {
                        message.push_str(" You won\u{2019}t get notifications on a phone until you pair one.");
                    }
                    let elsewhere: Vec<String> = made.pairings.iter().filter(|(s, _, _)| !mine.contains(s)).map(|(_, c, _)| c.clone()).collect();
                    if !elsewhere.is_empty() {
                        message.push_str(&format!(" It stays paired with {}: {this} isn\u{2019}t paired with it.", super::joining::listed(&elsewhere)));
                    }
                    Disconnect { button: "Disconnect".into(), title: format!("Disconnect {}?", made.name), message, confirm: "Disconnect".into(), owner: true }
                });
                let name = if made.you { format!("{} ({this})", made.name) } else { made.name.clone() };
                let row = ClientRow { id: id.clone(), name, icon: icon.into(), kind: kind.into(), computers: super::joining::listed(&names), seen, you: made.you, disconnect };
                kept.insert(id, made);
                row
            })
            .collect();
        *self.shared.clients_made.lock().unwrap() = kept;
        let mut note = Vec::new();
        if !unasked.is_empty() {
            note.push(format!("Couldn\u{2019}t reach {}.", super::joining::listed(&unasked)));
        }
        if !old.is_empty() {
            note.push(format!("Update airband on {} to see its clients.", super::joining::listed(&old)));
        }
        ClientsView { title: "Clients".into(), rows: shown, note: (!note.is_empty()).then(|| note.join(" ")), empty: "No clients to show.".into() }
    }

    /// Disconnect a client from every computer this one reaches, by its row's id from [`Desk::clients`]. Where
    /// `owner` was set the host checked the device's own unlock first. What came of it, in words. Blocks.
    pub fn disconnect_client(&self, id: String) -> String {
        let Some(made) = self.shared.clients_made.lock().unwrap().get(&id).cloned() else {
            return "That list is out of date. Open it again.".into();
        };
        if made.you {
            return format!("To disconnect {}, forget its computers here.", self.shared.chooser.kind().this());
        }
        if made.demo {
            if let Some(gone) = self.shared.demo_clients.lock().unwrap().as_mut() {
                gone.push(made.name.clone());
            }
            self.shared.clients_made.lock().unwrap().remove(&id);
            let names: Vec<String> = made.pairings.iter().map(|(_, c, _)| c.clone()).collect();
            return format!("{} was disconnected from {}.", made.name, super::joining::listed(&names));
        }
        let radios: Vec<(String, String, Option<Arc<Radio>>)> = {
            let state = self.shared.state.lock().unwrap();
            made.pairings.iter().map(|(s, name, pid)| (name.clone(), pid.clone(), state.computer(s).map(|c| c.radio.clone()))).collect()
        };
        let done: Vec<_> = radios
            .into_iter()
            .map(|(name, pid, radio)| thread::spawn(move || (name, radio.map(|r| r.remove_client(&pid)))))
            .collect();
        let mut gone = Vec::new();
        let mut not = Vec::new();
        for one in done {
            let Ok((name, got)) = one.join() else { continue };
            match got {
                Some(Ok(())) | Some(Err(crate::link::LinkError::Refused(airband_core::radio::wire::Refusal::Gone))) => gone.push(name),
                _ => not.push(name),
            }
        }
        self.shared.clients_made.lock().unwrap().remove(&id);
        match (gone.is_empty(), not.is_empty()) {
            (false, true) => format!("{} was disconnected from {}.", made.name, super::joining::listed(&gone)),
            (false, false) => format!("{} was disconnected from {}. {} couldn\u{2019}t be reached: try again.", made.name, super::joining::listed(&gone), super::joining::listed(&not)),
            _ => format!("Couldn\u{2019}t reach {}. Nothing was disconnected.", super::joining::listed(&not)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_that_never_said_its_kind_is_a_phone_when_its_name_says_so_and_else_a_phone_or_app() {
        for name in ["phone", "Charles's iPhone", "pixel 9", "iPad"] {
            assert_eq!(guessed(name), Some(ClientKind::Phone), "{name}");
        }
        for name in ["work", "PC", "studio mac"] {
            assert_eq!(guessed(name), None, "{name}");
        }
        assert_eq!(kind_words(None).1, "Phone or app");
        assert_eq!(kind_words(guessed("phone")), ("phone", "Phone"));
    }
}
