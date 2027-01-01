//! HTTP handlers for `/api/v1`, one module per section of the API contract.

pub(crate) mod cinema;
mod extract;
mod libraries;
pub(crate) mod music;
mod playlists;
pub(crate) mod stream;
mod system;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    middleware,
    routing::{delete, get, post, put},
};
use tower_http::compression::CompressionLayer;

use crate::{auth::require_auth, state::AppState};

pub fn router(app: &AppState) -> Router<AppState> {
    let public = Router::new()
        .route("/system/status", get(system::status))
        .route("/system/backdrop", get(system::backdrop))
        .route("/setup", post(system::setup))
        .route("/auth/login", post(system::login))
        // The link is the credential: receivers have no cookies.
        .route("/stream/airplay/{token}/{file}", get(stream::airplay_file));

    let json = Router::new()
        .route("/auth/logout", post(system::logout))
        .route("/auth/me", get(system::me))
        .route("/users", get(system::list_users).post(system::create_user))
        .route("/users/{id}", delete(system::delete_user))
        .route("/settings", get(system::get_settings).patch(system::update_settings))
        .route(
            "/settings/backdrop",
            get(system::custom_backdrop)
                .put(system::upload_backdrop)
                .delete(system::delete_backdrop)
                .layer(DefaultBodyLimit::max(system::MAX_BACKDROP_BYTES)),
        )
        .route("/settings/supporter", put(system::activate_supporter).delete(system::remove_supporter))
        .route("/libraries", get(libraries::list).post(libraries::create))
        .route("/libraries/{id}", delete(libraries::remove))
        .route("/libraries/scan", post(libraries::scan))
        .route("/libraries/scan/status", get(libraries::scan_status))
        .route("/filesystem/browse", get(libraries::browse))
        .route("/cinema/home", get(cinema::home))
        .route("/movies", get(cinema::movies))
        .route("/shows", get(cinema::shows))
        .route("/shows/{id}", get(cinema::show))
        .route("/media/{id}", get(cinema::media))
        .route("/media/{id}/progress", put(cinema::set_progress))
        .route("/media/{id}/favorite", post(cinema::add_favorite).delete(cinema::remove_favorite))
        .route("/music/stats", get(music::stats))
        .route("/music/tracks", get(music::tracks))
        .route("/music/tracks/{id}", delete(music::delete_track))
        .route("/music/tracks/{id}/scrobble", post(music::scrobble))
        .route("/music/tracks/{id}/favorite", post(music::add_favorite).delete(music::remove_favorite))
        .route("/music/albums", get(music::albums))
        .route("/music/albums/{id}", get(music::album))
        .route("/music/artists", get(music::artists))
        .route("/music/artists/{id}", get(music::artist))
        .route("/music/shuffle", post(music::shuffle))
        .route("/music/shuffle/{id}", get(music::shuffle_page))
        .route("/music/shuffle/{id}/reshuffle", post(music::reshuffle))
        .route("/playlists", get(playlists::list).post(playlists::create))
        .route("/playlists/{id}", get(playlists::get).patch(playlists::update).delete(playlists::remove))
        .route("/playlists/{id}/items", post(playlists::add_items))
        .route("/playlists/{id}/items/{track_id}", delete(playlists::remove_item))
        .route("/search", get(music::search))
        .layer(CompressionLayer::new());

    // Already compressed, and compressing would break byte ranges.
    let binary = Router::new()
        .route("/stream/video/{id}", get(stream::video))
        .route("/stream/audio/{id}", get(stream::audio))
        .route("/stream/hls/{id}", delete(stream::hls_stop))
        .route("/stream/hls/{id}/start", post(stream::hls_start))
        .route("/stream/hls/{id}/index.m3u8", get(stream::hls_playlist))
        .route("/stream/hls/{id}/{segment}", get(stream::hls_segment))
        .route("/stream/airplay", post(stream::airplay_create))
        .route("/stream/airplay/{token}", delete(stream::airplay_remove))
        .route("/stream/subtitles/{id}/{track}", get(stream::subtitles))
        .route("/art/{kind}/{id}", get(stream::artwork));

    // Everything that is not listed as public above requires a session.
    let private = json.merge(binary).route_layer(middleware::from_fn_with_state(app.clone(), require_auth));
    public.merge(private)
}
