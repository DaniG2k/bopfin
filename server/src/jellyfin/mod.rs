//! The part of Jellyfin's API that its apps need to browse and play what is in Bopfin.
//!
//! It lives next to `/api/v1` and the web interface, on the paths where Jellyfin has it. Data,
//! sessions, streams and transcodes are the same: this only speaks another language. What is
//! different is how clients sign in, see [`auth`].

pub mod auth;
mod browse;
mod catalog;
mod dto;
mod hls;
pub mod id;
mod images;
mod items;
mod playback;
mod profile;
mod query;
mod system;
mod user_data;
mod users;

use axum::{
    Router,
    extract::Request,
    http::{Uri, uri::PathAndQuery},
    middleware,
    routing::{delete, get, post},
};
use rusqlite::Connection;
use tower_http::compression::CompressionLayer;

use crate::{error::ApiError, settings::persistent_random, state::AppState};

/// State that only this API needs.
pub struct Jellyfin {
    /// By which clients recognize the server, wherever they reach it.
    pub server_id: String,
    pub tags: images::TagKey,
    pub streams: hls::Streams,
}

impl Jellyfin {
    pub fn load(conn: &Connection) -> rusqlite::Result<Self> {
        Ok(Self {
            server_id: persistent_random::<16>(conn, "server_id")?,
            tags: images::TagKey(persistent_random::<32>(conn, "image_tag_key")?),
            streams: hls::Streams::default(),
        })
    }
}

/// Where Jellyfin's API lives, as the first segment of a path. Everything below these belongs
/// to it, so that clients get a proper 404 instead of the web interface.
const PREFIXES: [&str; 38] = [
    "albums",
    "artists",
    "audio",
    "branding",
    "channels",
    "clientlog",
    "collections",
    "devices",
    "displaypreferences",
    "genres",
    "items",
    "library",
    "livestreams",
    "livetv",
    "localization",
    "mediasegments",
    "musicgenres",
    "persons",
    "playback",
    "playingitems",
    "playlists",
    "plugins",
    "quickconnect",
    "scheduledtasks",
    "search",
    "sessions",
    "shows",
    "socket",
    "studios",
    "syncplay",
    "system",
    "trailers",
    "userfavoriteitems",
    "useritems",
    "userplayeditems",
    "users",
    "userviews",
    "videos",
];

/// The path of a request in the spelling of [`router`], if it is one for this API. ASP.NET
/// ignores case and empty segments, and clients of both servers may start with `/emby`.
fn canonical(path: &str) -> Option<String> {
    let path = path.to_ascii_lowercase();
    let mut segments = path.split('/').filter(|segment| !segment.is_empty()).peekable();
    let is_emby = segments.next_if_eq(&"emby").is_some();
    if !is_emby && !segments.peek().is_some_and(|first| PREFIXES.contains(first)) {
        return None;
    }
    Some(segments.fold(String::new(), |path, segment| path + "/" + segment)).filter(|path| !path.is_empty())
}

/// Points a request for this API to a route of [`router`]. `false` if it is for something else.
pub fn claim(request: &mut Request) -> bool {
    let Some(path) = canonical(request.uri().path()) else { return false };
    let path = match request.uri().query() {
        Some(query) => format!("{path}?{query}"),
        None => path,
    };
    // It was valid before, and there are only fewer characters now.
    let Ok(path) = path.parse::<PathAndQuery>() else { return false };
    *request.uri_mut() = Uri::from(path);
    true
}

/// Routes are all in lower case, see [`claim`].
pub fn router(app: &AppState) -> Router {
    let public = Router::new()
        .route("/system/info/public", get(system::public_info))
        .route("/system/ping", get(system::ping).post(system::ping))
        .route("/branding/configuration", get(system::branding))
        .route("/branding/css", get(system::branding_css))
        .route("/branding/css.css", get(system::branding_css))
        .route("/quickconnect/enabled", get(system::quick_connect))
        .route("/users/public", get(users::public_users))
        .route(
            "/users/authenticatebyname",
            post(users::authenticate_by_name).layer(middleware::from_fn(auth::same_site)),
        )
        // These also accept the tag of an image instead of a session.
        .route("/items/{id}/images/{type}", get(images::image))
        .route("/items/{id}/images/{type}/{index}", get(images::image));

    let json = Router::new()
        .route("/system/info", get(system::info))
        .route("/localization/options", get(system::localization_options))
        .route("/localization/cultures", get(system::cultures))
        .route("/localization/countries", get(system::countries))
        .route("/localization/parentalratings", get(system::parental_ratings))
        .route("/displaypreferences/{id}", get(system::display_preferences).post(system::accepted))
        // Users and sessions.
        .route("/users", get(users::list))
        .route("/users/me", get(users::me))
        .route(auth::USER_ROUTE, get(users::show))
        .route("/sessions", get(users::sessions))
        .route("/sessions/logout", post(users::logout))
        .route("/sessions/capabilities", post(system::accepted))
        .route("/sessions/capabilities/full", post(system::accepted))
        .route("/sessions/playing", post(user_data::progress))
        .route("/sessions/playing/progress", post(user_data::progress))
        .route("/sessions/playing/ping", post(system::accepted))
        .route("/sessions/playing/stopped", post(user_data::stopped))
        // Items.
        .route("/userviews", get(browse::views))
        .route("/users/{userid}/views", get(browse::views))
        .route("/items", get(browse::list))
        .route("/users/{userid}/items", get(browse::list))
        .route("/items/root", get(browse::root))
        .route("/users/{userid}/items/root", get(browse::root))
        .route("/items/latest", get(browse::latest))
        .route("/users/{userid}/items/latest", get(browse::latest))
        .route("/useritems/resume", get(browse::resume))
        .route("/users/{userid}/items/resume", get(browse::resume))
        .route("/items/counts", get(browse::counts))
        .route("/items/filters", get(browse::filter_values))
        .route("/items/filters2", get(browse::filter_items))
        .route("/items/suggestions", get(system::nothing))
        .route("/users/{userid}/suggestions", get(system::nothing))
        .route("/users/{userid}/groupingoptions", get(system::empty_list))
        .route("/items/{id}", get(browse::item))
        .route("/users/{userid}/items/{id}", get(browse::item))
        .route("/items/{id}/ancestors", get(browse::ancestors))
        .route("/items/{id}/similar", get(browse::similar))
        .route("/items/{id}/specialfeatures", get(system::empty_list))
        .route("/users/{userid}/items/{id}/specialfeatures", get(system::empty_list))
        .route("/items/{id}/localtrailers", get(system::empty_list))
        .route("/users/{userid}/items/{id}/localtrailers", get(system::empty_list))
        .route("/items/{id}/intros", get(browse::nothing_below))
        .route("/users/{userid}/items/{id}/intros", get(browse::nothing_below))
        .route("/items/{id}/thememedia", get(system::theme_media))
        .route("/items/{id}/themesongs", get(system::theme_items))
        .route("/items/{id}/themevideos", get(system::theme_items))
        .route("/items/{id}/playbackinfo", get(playback::info).post(playback::info))
        .route("/videos/{id}/additionalparts", get(browse::nothing_below))
        .route("/mediasegments/{id}", get(browse::nothing_below))
        .route("/search/hints", get(browse::search_hints))
        // Shows.
        .route("/shows/nextup", get(browse::next_up))
        .route("/shows/upcoming", get(system::nothing))
        .route("/shows/{id}/seasons", get(browse::seasons))
        .route("/shows/{id}/episodes", get(browse::episodes))
        .route("/shows/{id}/similar", get(browse::similar))
        // Music.
        .route("/artists", get(browse::artists))
        .route("/artists/albumartists", get(browse::album_artists))
        .route("/artists/{name}", get(browse::artist))
        .route("/artists/{id}/similar", get(browse::similar))
        .route("/albums/{id}/similar", get(browse::similar))
        .route("/genres", get(browse::genres))
        .route("/musicgenres", get(browse::music_genres))
        .route("/playlists/{id}/items", get(browse::playlist_items))
        // What Bopfin knows nothing about.
        .route("/persons", get(system::nothing))
        .route("/studios", get(system::nothing))
        .route("/trailers", get(system::nothing))
        .route("/channels", get(system::nothing))
        .route("/syncplay/list", get(system::empty_list))
        // State.
        .route("/useritems/{id}/userdata", get(user_data::show))
        .route("/users/{userid}/items/{id}/userdata", get(user_data::show))
        .route("/userplayeditems/{id}", post(user_data::set_played).delete(user_data::set_played))
        .route("/users/{userid}/playeditems/{id}", post(user_data::set_played).delete(user_data::set_played))
        .route("/userfavoriteitems/{id}", post(user_data::set_favorite).delete(user_data::set_favorite))
        .route("/users/{userid}/favoriteitems/{id}", post(user_data::set_favorite).delete(user_data::set_favorite))
        .layer(CompressionLayer::new());

    // Already compressed, and compressing would break byte ranges.
    let binary = Router::new()
        .route("/playback/bitratetest", get(system::bitrate_test))
        .route("/items/{id}/download", get(playback::download))
        .route("/items/{id}/file", get(playback::download))
        .route("/videos/activeencodings", delete(user_data::stop_encodings))
        .route("/videos/{id}/{file}", get(playback::video))
        .route("/videos/{id}/hls/{stream}/{file}", get(playback::segment))
        .route("/videos/{id}/{source}/subtitles/{index}/{file}", get(playback::subtitle))
        .route("/videos/{id}/{source}/subtitles/{index}/{start}/{file}", get(playback::subtitle))
        .route("/audio/{id}/{file}", get(playback::audio))
        .route("/audio/{id}/hls/{stream}/{file}", get(playback::segment));

    let private = json.merge(binary).route_layer(middleware::from_fn_with_state(app.clone(), auth::require_auth));
    public
        .merge(private)
        .fallback(async || ApiError::not_found("Endpoint"))
        .layer(middleware::map_response(auth::no_store))
        .with_state(app.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_jellyfins_paths_are_taken() {
        for (path, want) in [
            ("/System/Info/Public", Some("/system/info/public")),
            ("/USERS/authenticatebyname/", Some("/users/authenticatebyname")),
            ("//Items//abc", Some("/items/abc")),
            ("/emby/System/Ping", Some("/system/ping")),
            ("/emby/api/v1/users", Some("/api/v1/users")),
            ("/Artists/Bj%C3%B6rk", Some("/artists/bj%c3%b6rk")),
            ("/", None),
            ("/emby", None),
            ("/api/v1/system/status", None),
            ("/API/v1/users", None),
            ("/assets/users.js", None),
            ("/movies/12", None),
            ("/login", None),
            ("/usersandmore", None),
            ("/web/index.html", None),
        ] {
            assert_eq!(canonical(path).as_deref(), want, "{path}");
        }
    }

    #[test]
    fn every_route_can_be_reached() {
        let source = include_str!("mod.rs");
        let routes = source.split(concat!(".route(", "\"/")).skip(1).filter_map(|rest| rest.split(['/', '"']).next());
        let first: Vec<&str> = routes.collect();
        assert!(first.len() > 80, "{first:?}");
        for segment in first {
            assert!(PREFIXES.contains(&segment), "{segment}");
        }
    }

    #[test]
    fn queries_stay_as_they_are() {
        let request = |uri: &str| Request::builder().uri(uri).body(axum::body::Body::empty()).unwrap();
        let mut items = request("/Items/A?SearchTerm=ABC%20d&x");
        assert!(claim(&mut items));
        assert_eq!(items.uri(), "/items/a?SearchTerm=ABC%20d&x");
        let mut login = request("/Login?x=Y");
        assert!(!claim(&mut login));
        assert_eq!(login.uri(), "/Login?x=Y");
    }
}
