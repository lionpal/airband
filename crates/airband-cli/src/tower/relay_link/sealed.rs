//! The one route a radio uses to reach the tower without the relay: the sealed request it would have given the
//! relay, answered with the sealed answer. Whoever sends it needs the pairing key to make a request the tower
//! will open, and to read what comes back.
//!
//! What each address serves: this computer's own (127.0.0.1) serves every route, opened by a token, and this
//! one; every address a phone reaches it at over a network, his local network's and his private network's alike,
//! serves this one alone, and refuses anything else as not allowed, saying why ([`crate::tower::Shut::SealedOnlyHere`]). A token never opens anything there.
use super::super::App;
use axum::Router;
use axum::extract::State;
use std::sync::Arc;

/// What this computer's own address serves: every route of `router`, and the sealed one.
pub(crate) fn at_this_computer(app: Arc<App>, router: Router) -> Router {
    router.merge(sealed_router(app))
}

/// What an address on a network serves: the sealed route alone. Anything else, a request with a token
/// included, is refused, and says so.
pub(crate) fn on_a_network(app: Arc<App>) -> Router {
    sealed_router(app).fallback(|| async { crate::tower::http::refused(crate::tower::Shut::SealedOnlyHere.refusal()) })
}

fn sealed_router(app: Arc<App>) -> Router {
    Router::new().route(airband_core::relay::SEALED, axum::routing::post(sealed)).with_state(app)
}

async fn sealed(State(app): State<Arc<App>>, axum::extract::Path(channel): axum::extract::Path<String>, body: axum::body::Bytes) -> axum::response::Response {
    use axum::response::IntoResponse;
    let serve = app.served.get(&channel);
    let Some(serve) = serve else { return axum::http::StatusCode::NOT_FOUND.into_response() };
    match serve.answer_here(&body).await {
        Some(sealed) => sealed.into_response(),
        None => axum::http::StatusCode::BAD_REQUEST.into_response(),
    }
}
