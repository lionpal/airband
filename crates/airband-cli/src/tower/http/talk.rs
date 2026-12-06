//! Talking: what to say next, what he heard and said. Each is one step of the call ([`calls`]) or of taking
//! what he said ([`route::take`]).
use super::*;

/// The next transmission for this radio ([`calls::next_line`]): none (`null`) when nothing came.
pub(super) async fn next(State(app): State<Arc<App>>, RadioId(radio): RadioId, Speaking(version): Speaking, Ask(q): Ask<at::Next>) -> Answer<at::Next> {
    Ok(Json(calls::next_line(&app, &radio, q).await.in_version(version)))
}

/// A radio was handed something to read out and no sound came of it ([`calls::not_heard`]).
pub(super) async fn unheard(State(app): State<Arc<App>>, RadioId(radio): RadioId, Sent(u): Sent<at::Unheard>) -> Answer<at::Unheard> {
    calls::not_heard(&app, &radio, u);
    done()
}

/// A radio says where it stands, when that changes and while it has nothing else to ask (he has the
/// microphone open on a call): so the tower does not take it for gone.
pub(super) async fn presence(State(app): State<Arc<App>>, RadioId(radio): RadioId, Sent(said): Sent<at::Presence>) -> Answer<at::Presence> {
    app.change().radio_says(&radio, said);
    app.kick.notify_one();
    done()
}

/// A radio read a line out to the end ([`calls::read_out`]).
pub(super) async fn heard(State(app): State<Arc<App>>, RadioId(radio): RadioId, Sent(h): Sent<at::Heard>) -> Answer<at::Heard> {
    calls::read_out(&app, &radio, &h.id);
    done()
}

/// A radio has these lines on screen in front of him ([`calls::on_screen`]).
pub(super) async fn seen(State(app): State<Arc<App>>, RadioId(radio): RadioId, Sent(s): Sent<at::Seen>) -> Answer<at::Seen> {
    calls::on_screen(&app, &radio, &s.ids.iter().map(|i| i.to_string()).collect::<Vec<_>>());
    done()
}

/// A radio is ready for the next line ([`calls::ready_for_more`]).
pub(super) async fn ready(State(app): State<Arc<App>>, RadioId(radio): RadioId) -> Answer<at::Ready> {
    Ok(Json(wire::ReadyAnswer { waiting: u32::try_from(calls::ready_for_more(&app, &radio)).unwrap_or(u32::MAX) }))
}

/// Something he said ([`route::take`]): answered at once, with what comes of it told in the feed.
pub(super) async fn utterance(State(app): State<Arc<App>>, RadioId(radio): RadioId, Speaking(version): Speaking, headers: HeaderMap, Sent(u): Sent<at::Utterance>) -> Answer<at::Utterance> {
    // how it came: through the relay, straight over his own network, kept by the relay while the tower was
    // away, or from this computer
    // as the tower's own link says it; one that says something else is said to be unknown
    let came = super::super::status::Via::of(headers.get(VIA_HEADER).map(|v| v.to_str().unwrap_or_default()));
    route::take(&app, radio, came, u).await.map(|outcome| Json(outcome.in_version(version))).map_err(No)
}
