//! The chat as a radio reads it: the feed, one message whole, its pictures, and the computer's status.
use super::*;

/// The most of a message a radio that asks for all of it is given to read out, in characters.
const WHOLE_MOST: usize = 3000;

/// Chat mode: the log, each message cut to a line or two, as [`follow::page`] reads it for this radio, in the
/// version of the protocol it speaks.
pub(super) async fn feed(State(app): State<Arc<App>>, RadioId(radio): RadioId, Speaking(version): Speaking, limit: Option<axum::Extension<follow::PageBytes>>, Ask(q): Ask<at::Feed>) -> Answer<at::Feed> {
    Ok(Json(follow::page(&app, &radio, q, version, limit.map(|axum::Extension(bytes)| bytes)).await))
}

/// The chat lines that have his words in them, newest first, from everything this computer keeps: agents that have
/// gone are among them. A line whose short version does not show the words is given as the part of it that does.
pub(super) async fn search(State(app): State<Arc<App>>, Speaking(version): Speaking, Ask(q): Ask<at::Search>) -> Answer<at::Search> {
    let most = q.limit.unwrap_or(wire::SearchQuery::MOST).clamp(1, wire::SearchQuery::MOST);
    let store = app.store.clone();
    let words = q.q.clone();
    let found = tokio::task::spawn_blocking(move || store.search(&words, most)).await.unwrap_or_default();
    let inner = app.read();
    let messages = found
        .iter()
        .map(|e| {
            let mut m = inner.message(e);
            if let Some(part) = found_in(&m.text, &e.full, &q.q) {
                m.text = part;
            }
            m
        })
        .collect();
    Ok(Json(wire::Lines { messages }.in_version(version)))
}

/// What to show of a found line: nothing other than its short version when that has the words in it, else the
/// part of what was said in full around where they are.
fn found_in(short: &str, full: &str, words: &str) -> Option<String> {
    const BEFORE: usize = 60;
    const AFTER: usize = 140;
    let words = words.trim().to_lowercase();
    if words.is_empty() || short.to_lowercase().contains(&words) {
        return None;
    }
    let flat: String = full.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = flat.to_lowercase();
    // the place is found in the lowered text and taken from the written one, by characters: lowering a letter can
    // change how many bytes it takes
    let at = lower.find(&words).map(|byte| lower[..byte].chars().count())?;
    let from = at.saturating_sub(BEFORE);
    let part: String = flat.chars().skip(from).take(BEFORE + words.chars().count() + AFTER).collect();
    let more = flat.chars().count() > from + part.chars().count();
    Some(format!("{}{}{}", if from > 0 { "…" } else { "" }, part.trim(), if more { "…" } else { "" }))
}

/// An agent's lines on either side of one line, oldest first, from what this computer keeps: for opening its
/// chat at a line found long after it was said.
pub(super) async fn around(State(app): State<Arc<App>>, Speaking(version): Speaking, Ask(q): Ask<at::Around>) -> Answer<at::Around> {
    let store = app.store.clone();
    let lines = tokio::task::spawn_blocking(move || store.around(&q.id, wire::AroundQuery::EACH_SIDE)).await.unwrap_or_default();
    if lines.is_empty() {
        return Err(No(Refusal::Gone));
    }
    let inner = app.read();
    Ok(Json(wire::Lines { messages: lines.iter().map(|e| inner.message(e)).collect() }.in_version(version)))
}

/// Every message in one agent's chat that carries pictures, videos, or files, newest first.
pub(super) async fn media(State(app): State<Arc<App>>, Speaking(version): Speaking, Ask(q): Ask<at::Media>) -> Answer<at::Media> {
    let most = q.limit.unwrap_or(wire::MediaQuery::MOST).clamp(1, wire::MediaQuery::MOST);
    let store = app.store.clone();
    let agent = q.agent.clone();
    let lines = tokio::task::spawn_blocking(move || store.media_for(&agent, most)).await.unwrap_or_default();
    let inner = app.read();
    Ok(Json(wire::Lines { messages: lines.iter().map(|e| inner.message(e)).collect() }.in_version(version)))
}

/// One message: its whole words, as read aloud (`form=spoken`, or `part=asked` for its line as a call reads it),
/// as written (`form=full`), or in more detail than its short version.
pub(super) async fn message(State(app): State<Arc<App>>, Path(id): Path<String>, Ask(q): Ask<at::Message>) -> Answer<at::Message> {
    // a very long one is read as far as a few minutes go
    if q.form == Some(airband_core::radio::Form::Spoken) {
        // `part=asked` is the question as he would be asked it on a call, for a radio that reads it to him
        // before he answers: in the words a call reads it in, which are the chat's and its notification's
        let inner = app.read();
        let said = inner.entry(&id).map(|e| match q.part {
            Some(airband_core::radio::Part::Asked) => {
                let asked = super::super::pump::aloud_parts(&inner, e);
                wire::MessageText { text: airband_core::radio::rules::aloud(&asked.from, &asked.words), asked: Some(asked) }
            }
            // the whole of it, read from its blocks: no mark is said, a table goes row by row, code is passed over
            None => wire::MessageText { text: airband_core::prose::clip(&spoken(&e.full), WHOLE_MOST), asked: None },
        });
        return said.map(Json).ok_or(No(Refusal::Gone));
    }
    if q.form == Some(airband_core::radio::Form::Full) {
        return app.read().entry(&id).map(|e| Json(wire::MessageText { text: e.full.clone(), asked: None })).ok_or(No(Refusal::Gone));
    }
    detail_of(&app, &id).await.map(|text| Json(wire::MessageText { text, asked: None })).ok_or(No(Refusal::Gone))
}

/// The next part of a picture's kept copy.
/// From where in its kept copy (`from`, from the beginning when it is not given).
pub(super) async fn picture_part(Path(id): Path<String>, Ask(wire::PartQuery { from }): Ask<at::Picture>) -> Answer<at::Picture> {
    match tokio::task::spawn_blocking(move || pictures::part(&id, from as usize)).await {
        Ok(part) => part.map(Json).map_err(No),
        Err(_) => Err(No(Refusal::NotNow { reason: Say::PictureUnread.said() })),
    }
}

/// The next part of a video he attached, for the phone to play.
pub(super) async fn video_part(State(app): State<Arc<App>>, Path(id): Path<String>, Ask(wire::PartQuery { from }): Ask<at::Video>) -> Answer<at::Video> {
    let kept = app.attachments.clone();
    match tokio::task::spawn_blocking(move || kept.video_part(&id, from as usize)).await {
        Ok(part) => part.map(Json).map_err(No),
        Err(_) => Err(No(Refusal::NotNow { reason: Say::VideoUnread.said() })),
    }
}

/// One part of a file an agent sent him.
pub(super) async fn file_part(State(app): State<Arc<App>>, Path(id): Path<String>, Ask(wire::PartQuery { from }): Ask<at::File>) -> Answer<at::File> {
    let kept = app.attachments.clone();
    match tokio::task::spawn_blocking(move || kept.file_part(&id, from as usize)).await {
        Ok(part) => part.map(Json).map_err(No),
        Err(_) => Err(No(Refusal::NotNow { reason: Say::FileUnread.said() })),
    }
}

/// What can read for this tower, and what does now: the tower's own list, for a radio that offers the choice.
pub(super) async fn reads_offered(State(app): State<Arc<App>>) -> Answer<at::ReadsOffered> {
    Ok(Json(judge::offered(&app.settings)))
}

/// A radio chooses what reads for this tower. Tried with a real call before it is kept.
pub(super) async fn reads(State(app): State<Arc<App>>, Sent(wanted): Sent<at::Reads>) -> Answer<at::Reads> {
    judge::set_reader(&app.settings, wanted).await.map(|reads| Json(wire::ReadsSet { reads })).map_err(no)
}

/// The tower is there: said only once its state can be held to change it and its database answers,
/// which everything it does waits on.
pub(super) async fn alive(State(app): State<Arc<App>>) -> Json<Alive> {
    app.change().unkept();
    app.db(|store| store.ping()).await.ok();
    Json(Alive { version: env!("CARGO_PKG_VERSION").into(), pid: std::process::id() })
}

pub(super) async fn status(State(app): State<Arc<App>>) -> Json<Status> {
    Json(Status::of(&app).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_found_line_shows_the_part_with_the_words_when_its_short_version_does_not() {
        assert_eq!(found_in("The deploy is done.", "anything", "Deploy"), None, "the short version shows them");
        let full = format!("{} the migration failed on table orders {}", "before ".repeat(30), "after ".repeat(60));
        let part = found_in("It went wrong.", &full, "Migration Failed").unwrap();
        assert!(part.starts_with('…') && part.ends_with('…') && part.contains("the migration failed on table orders"), "{part}");
        assert!(part.chars().count() < 240);
        assert_eq!(found_in("Short.", "all of it has the word here", "word").as_deref(), Some("all of it has the word here"));
        assert_eq!(found_in("Short.", "nothing", "absent"), None);
    }

    /// A question read to him before he answers it is read in the words a call reads it in: the chat's line
    /// with only who asks in front, and no answers or words of its own after.
    #[tokio::test]
    async fn a_question_read_before_he_answers_is_its_chat_line_as_a_call_reads_it() {
        let app = super::super::tests::app_with("asked", serde_json::json!({}));
        let line = {
            let mut inner = app.change();
            let _ = inner.check_in(&airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") });
            let s = inner.sessions[0].clone();
            inner.record(Entry { short: Some("Rewrite the two easy questions, or leave them?".into()), options: vec!["Rewrite".into(), "Leave them".into()], aloud: Aloud::Waiting, ..Entry::said("q".into(), &s, Some(Kind::NeedsYou), "long".into()) });
            let e = inner.log.last().unwrap().clone();
            (super::super::super::pump::transmission(&inner, &e, Kind::NeedsYou, 0).say, inner.message(&e).text, inner.sender_name(&e))
        };
        let query = wire::MessageQuery { form: Some(airband_core::radio::Form::Spoken), part: Some(airband_core::radio::Part::Asked) };
        let Ok(Json(asked)) = message(State(app.clone()), Path("q".into()), Ask(query)).await else { panic!("not read") };
        let (read, chat, from) = line;
        assert_eq!(asked.text, read, "what a call reads");
        assert_eq!(asked.text, format!("{}. {chat}", airband_core::prose::capital(&from)), "the chat's line, who asks in front");
        // and each part on its own, typed
        assert_eq!(asked.asked, Some(wire::Asked { from, words: chat }));
    }

    #[tokio::test]
    async fn alive_waits_for_the_database_to_answer() {
        let app = super::super::tests::app_with("alive-db", serde_json::json!({}));
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (free_tx, free_rx) = std::sync::mpsc::channel();
        let holder = app.clone();
        let thread = std::thread::spawn(move || {
            let _busy = holder.store.hold();
            held_tx.send(()).unwrap();
            free_rx.recv().ok();
        });
        held_rx.recv().unwrap();
        let task = tokio::spawn(alive(State(app.clone())));
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!task.is_finished(), "alive must block while the database lock is held");
        free_tx.send(()).unwrap();
        thread.join().unwrap();
        let Json(got) = tokio::time::timeout(Duration::from_secs(2), task).await.expect("answered once db freed").unwrap();
        assert_eq!(got.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(got.pid, std::process::id());
    }
}
