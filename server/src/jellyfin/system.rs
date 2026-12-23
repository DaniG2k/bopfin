//! Server information, branding, localization and display preferences.

use std::time::Duration;

use axum::{
    Json,
    body::{Body, Bytes},
    extract::{Path, State},
    http::{HeaderMap, Method, StatusCode, header, uri::Authority},
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use serde_json::{Value, json};

use super::{
    browse::{ItemPath, item_in},
    dto::empty_page,
    id::ItemId,
    query::Params,
};
use crate::{
    error::{ApiError, ApiResult},
    state::AppState,
};

/// The Jellyfin release whose API this follows. Clients refuse to talk to servers that seem
/// too old, so this cannot be Bopfin's own version. Jellyfin for Android TV has the highest
/// demands: at least 10.11.0.
const API_VERSION: &str = "10.11.11";
/// The official Android apps refuse servers that call themselves anything else. Bopfin's name
/// is the default for `ServerName`, and `PackageName` tells signed-in clients the truth.
const PRODUCT: &str = "Jellyfin Server";

/// Where the client reached this server, from its own point of view.
fn local_address(headers: &HeaderMap) -> Option<String> {
    let host: Authority = headers.get(header::HOST)?.to_str().ok()?.parse().ok()?;
    let https = headers.get("x-forwarded-proto").is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"https"));
    Some(format!("{}://{host}", if https { "https" } else { "http" }))
}

fn public(app: &AppState, headers: &HeaderMap) -> Value {
    json!({
        "LocalAddress": local_address(headers),
        "ServerName": app.settings.read().server_name,
        "Version": API_VERSION,
        "ProductName": PRODUCT,
        "OperatingSystem": "",
        "Id": app.jellyfin.server_id,
        "StartupWizardCompleted": true,
    })
}

pub async fn public_info(State(app): State<AppState>, headers: HeaderMap) -> Json<Value> {
    Json(public(&app, &headers))
}

/// Folders on the server are left out: they are of no use to a client.
pub async fn info(State(app): State<AppState>, headers: HeaderMap) -> Json<Value> {
    let mut info = public(&app, &headers);
    let more = json!({
        "PackageName": format!("Bopfin {}", crate::VERSION),
        "OperatingSystemDisplayName": "",
        "HasPendingRestart": false,
        "IsShuttingDown": false,
        "SupportsLibraryMonitor": false,
        "WebSocketPortNumber": app.config.bind.map_or(app.config.port, |bind| bind.port()),
        "CompletedInstallations": [],
        "CanSelfRestart": false,
        "CanLaunchWebBrowser": false,
        "HasUpdateAvailable": false,
        "CastReceiverApplications": [],
        "EncoderLocation": "System",
        "SystemArchitecture": "X64",
    });
    if let (Value::Object(info), Value::Object(more)) = (&mut info, more) {
        info.extend(more);
    }
    Json(info)
}

pub async fn ping() -> Json<&'static str> {
    Json(PRODUCT)
}

pub async fn branding() -> Json<Value> {
    Json(json!({ "LoginDisclaimer": "", "CustomCss": "", "SplashscreenEnabled": false }))
}

pub async fn branding_css() -> impl IntoResponse {
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")]
}

pub async fn quick_connect() -> Json<bool> {
    Json(false)
}

pub async fn cultures() -> Json<Value> {
    let cultures = [
        ("English", "en", "eng"),
        ("French", "fr", "fre"),
        ("German", "de", "ger"),
        ("Italian", "it", "ita"),
        ("Japanese", "ja", "jpn"),
        ("Portuguese", "pt", "por"),
        ("Spanish", "es", "spa"),
    ];
    let cultures = cultures.map(|(name, two, three)| {
        json!({
            "Name": name,
            "DisplayName": name,
            "TwoLetterISOLanguageName": two,
            "ThreeLetterISOLanguageName": three,
            "ThreeLetterISOLanguageNames": [three],
        })
    });
    Json(json!(cultures))
}

pub async fn countries() -> Json<Value> {
    Json(json!([{
        "Name": "US",
        "DisplayName": "United States",
        "TwoLetterISORegionName": "US",
        "ThreeLetterISORegionName": "USA",
    }]))
}

pub async fn localization_options() -> Json<Value> {
    Json(json!([{ "Name": "English", "Value": "en-US" }]))
}

pub async fn parental_ratings() -> Json<Value> {
    Json(json!([]))
}

/// Preferences are not stored. Clients fall back to their own defaults.
pub async fn display_preferences(Path(id): Path<String>, params: Params) -> Json<Value> {
    Json(json!({
        "Id": id,
        "SortBy": "SortName",
        "SortOrder": "Ascending",
        "RememberIndexing": false,
        "RememberSorting": false,
        "PrimaryImageHeight": 250,
        "PrimaryImageWidth": 250,
        "CustomPrefs": {},
        "ScrollDirection": "Horizontal",
        "ShowBackdrop": true,
        "ShowSidebar": false,
        "Client": params.get("client").unwrap_or("emby"),
    }))
}

/// For requests that report something Bopfin has no use for.
pub async fn accepted() -> StatusCode {
    StatusCode::NO_CONTENT
}

/// For lists of things that Bopfin does not have.
pub async fn nothing() -> Json<Value> {
    Json(empty_page())
}

pub async fn empty_list() -> Json<Value> {
    Json(json!([]))
}

fn no_themes(owner: ItemId) -> Value {
    let mut page = empty_page();
    page["OwnerId"] = json!(owner);
    page
}

/// Songs or videos to play while looking at an item. The same empty page, except that clients
/// insist on being told whose they are.
pub async fn theme_items(path: ItemPath) -> ApiResult<Json<Value>> {
    item_in(&path).map(no_themes).map(Json)
}

pub async fn theme_media(path: ItemPath) -> ApiResult<Json<Value>> {
    let none = no_themes(item_in(&path)?);
    Ok(Json(json!({ "ThemeVideosResult": none, "ThemeSongsResult": none, "SoundtrackSongsResult": none })))
}

const MAX_TEST_BYTES: usize = 100_000_000;

/// Swiftfin and others download this to find out how fast the connection is.
pub async fn bitrate_test(method: Method, params: Params) -> ApiResult<Response> {
    let size = params.number("size")?.unwrap_or(102_400);
    if !(1..=MAX_TEST_BYTES).contains(&size) {
        return Err(ApiError::bad_request(format!("size must be between 1 and {MAX_TEST_BYTES}")));
    }
    let headers =
        [(header::CONTENT_TYPE, "application/octet-stream".to_owned()), (header::CONTENT_LENGTH, size.to_string())];
    if method == Method::HEAD {
        return Ok(headers.into_response());
    }
    // Random, so that nothing on the way can compress it.
    let mut chunk = vec![0; 64 * 1024];
    rand::fill(&mut chunk[..]);
    let chunk = Bytes::from(chunk);
    let chunks = (0..size).step_by(chunk.len()).map(move |at| chunk.slice(..chunk.len().min(size - at)));
    let body = Body::from_stream(futures_util::stream::iter(chunks).map(Ok::<_, std::convert::Infallible>));
    Ok((headers, body).into_response())
}

/// Jellyfin counts time in units of 100 nanoseconds.
const TICKS_PER_SEC: f64 = 10_000_000.0;

pub fn ticks(secs: f64) -> i64 {
    (secs * TICKS_PER_SEC).round() as i64
}

pub fn secs(ticks: f64) -> f64 {
    ticks / TICKS_PER_SEC
}

pub fn duration(ticks: u64) -> Duration {
    Duration::from_nanos(ticks.saturating_mul(100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_are_tenths_of_microseconds() {
        assert_eq!((ticks(1.5), secs(15_000_000.0)), (15_000_000, 1.5));
        assert_eq!(duration(25_000_000), Duration::from_millis(2500));
        assert_eq!(ticks(f64::NAN), 0);
    }

    #[test]
    fn addresses_are_what_the_client_used() {
        let headers = |pairs: &[(&'static str, &'static str)]| -> HeaderMap {
            pairs.iter().map(|(k, v)| (header::HeaderName::from_static(k), v.parse().unwrap())).collect()
        };
        let address = |pairs: &[(&'static str, &'static str)]| local_address(&headers(pairs));
        assert_eq!(address(&[("host", "tv.local:8096")]).as_deref(), Some("http://tv.local:8096"));
        assert_eq!(address(&[("host", "a.b"), ("x-forwarded-proto", "https")]).as_deref(), Some("https://a.b"));
        assert_eq!(address(&[("host", "a b/c")]), None);
        assert_eq!(address(&[]), None);
    }
}
