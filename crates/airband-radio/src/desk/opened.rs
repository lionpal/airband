//! What an address the app was opened with asks for (`airband://talk`, `airband://answer?agent=…`, a pairing
//! link), and the few small words a desktop's window draws round its logo and its counts. Decided here so the Mac
//! and Windows read an address, and write a count, the same way.

/// What an address the app was opened with asks for.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum OpenedWith {
    /// Open the microphone, for whoever his words turn out to be for.
    Talk,
    /// Open the microphone to answer one agent, by its id; with none, whoever is waiting.
    Answer { agent: Option<String> },
    /// Anything else: a pairing link, which the desk's `pair` takes or says what is wrong with.
    Pair,
}

/// The address the app was opened with (from a browser, a mail, the Talk tile, a banner): what it asks for.
/// Only an airband address can ask to talk or answer; every other one is tried as a pairing link, so what is
/// wrong with it is said in the pairing's own words.
#[uniffi::export]
pub fn opened_with(address: String) -> OpenedWith {
    let Ok(url) = url::Url::parse(address.trim()) else { return OpenedWith::Pair };
    if url.scheme() != "airband" {
        return OpenedWith::Pair;
    }
    match url.host_str() {
        Some("talk") => OpenedWith::Talk,
        Some("answer") => OpenedWith::Answer { agent: url.query_pairs().find(|(k, _)| k == "agent").map(|(_, v)| v.into_owned()).filter(|v| !v.is_empty()) },
        _ => OpenedWith::Pair,
    }
}

/// The highest count written out in full; past it, it is written with a plus.
const MOST_WRITTEN: u32 = 99;

/// How many things have been said somewhere he is not looking, as its small mark writes it: "7", "99+".
/// Empty when there are none, and nothing is drawn.
#[uniffi::export]
pub fn unread_count_words(count: u32) -> String {
    match count {
        0 => String::new(),
        n if n > MOST_WRITTEN => format!("{MOST_WRITTEN}+"),
        n => n.to_string(),
    }
}

/// The pictures he sent with a message still on its way, read as one thing: "Picture", "3 pictures".
#[uniffi::export]
pub fn pictures_words(count: u32) -> String {
    if count == 1 { "Picture".into() } else { format!("{count} pictures") }
}

/// The logo while he talks straight to his computer, on the same network: what the house in its place says.
#[uniffi::export]
pub fn home_network_words() -> String {
    "On your home network".into()
}
