//! How Jellyfin clients say who they are, and what they may ask for.
//!
//! None of this applies to `/api/v1`. In turn, the session cookie of the web interface means
//! nothing here: every credential below is one that a browser never attaches by itself, so
//! other websites cannot make it send requests on behalf of a user.

use std::{borrow::Cow, collections::HashMap};

use axum::{
    extract::{MatchedPath, RawPathParams, Request, State},
    http::{HeaderMap, HeaderValue, Method, Uri, header},
    middleware::Next,
    response::Response,
};

use super::{id::ItemId, query::Params};
use crate::{
    auth::{self, AuthUser, SignIn},
    error::{ApiError, ApiResult},
    models::User,
    state::AppState,
};

/// Query parameters that carry the token. Players and image loaders often cannot set headers.
const TOKEN_PARAMS: [&str; 3] = ["api_key", "apikey", "token"];
/// Query parameters that must not end up in logs, whether this server supports them or not.
const SECRET_PARAMS: [&str; 7] = ["api_key", "apikey", "token", "accesstoken", "x-emby-token", "pw", "password"];

/// The app and device behind a request, as far as it says.
#[derive(Clone, Debug, Default)]
pub struct Client {
    pub name: Option<String>,
    pub version: Option<String>,
    pub device: Option<String>,
    pub device_id: Option<String>,
}

impl Client {
    pub fn from_headers(headers: &HeaderMap) -> Self {
        let mut fields = authorization(headers).unwrap_or_default();
        // Names are for display only, there is no need to keep a novel.
        let mut take = |name| fields.remove(name).map(|v: String| v.chars().take(200).collect());
        Self { name: take("client"), version: take("version"), device: take("device"), device_id: take("deviceid") }
    }
}

/// What a request was authenticated with. Put into the request by [`require_auth`].
#[derive(Clone)]
pub struct Credentials {
    pub token: String,
    /// Whether the client could only put the token into the URL. Links that it is going to
    /// follow then need to contain it as well.
    pub in_query: bool,
}

/// The fields of `MediaBrowser Client="…", Device="…", DeviceId="…", Version="…", Token="…"`,
/// with lowercase names.
fn authorization(headers: &HeaderMap) -> Option<HashMap<String, String>> {
    [header::AUTHORIZATION.as_str(), "x-emby-authorization"].into_iter().find_map(|name| {
        // Device names may contain any character.
        let value = String::from_utf8_lossy(headers.get(name)?.as_bytes()).into_owned();
        let (scheme, fields) = value.trim().split_once(' ')?;
        let known = ["MediaBrowser", "Emby"].iter().any(|s| scheme.eq_ignore_ascii_case(s));
        known.then(|| parse_fields(fields))
    })
}

/// Values are usually quoted, and then may contain commas and escaped quotes.
fn parse_fields(mut rest: &str) -> HashMap<String, String> {
    let mut fields = HashMap::new();
    while let Some((name, after)) = rest.split_once('=') {
        let name = name.trim_matches([' ', ',']).to_ascii_lowercase();
        let value;
        if let Some(quoted) = after.trim_start().strip_prefix('"') {
            let mut text = String::new();
            let mut chars = quoted.char_indices();
            rest = "";
            while let Some((at, c)) = chars.next() {
                match c {
                    '"' => {
                        rest = &quoted[at + 1..];
                        break;
                    }
                    '\\' => text.extend(chars.next().map(|(_, c)| c)),
                    c => text.push(c),
                }
            }
            value = text;
        } else {
            let (text, after) = after.split_once(',').unwrap_or((after, ""));
            value = text.trim().to_owned();
            rest = after;
        }
        // The first one counts, so that nothing appended later can replace it.
        fields.entry(name).or_insert(value);
    }
    fields.retain(|_, value| !value.is_empty());
    fields
}

/// The one token that counts: headers come before the URL. A URL may be a link on another
/// website, so there it only counts for requests that do not change anything.
fn credentials(method: &Method, uri: &Uri, headers: &HeaderMap) -> Option<Credentials> {
    let plain = |name: &str| headers.get(name)?.to_str().ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let from_header = authorization(headers)
        .and_then(|mut fields| fields.remove("token"))
        .or_else(|| plain("x-emby-token"))
        .or_else(|| plain("x-mediabrowser-token"));
    if let Some(token) = from_header {
        return Some(Credentials { token, in_query: false });
    }
    if !matches!(*method, Method::GET | Method::HEAD) {
        return None;
    }
    let params = Params::from_uri(uri);
    let token = TOKEN_PARAMS.iter().find_map(|name| params.get(name))?.to_owned();
    Some(Credentials { token, in_query: true })
}

/// Who sent a request, if it carries the token of a session.
pub async fn identify(
    app: &AppState,
    method: &Method,
    uri: &Uri,
    headers: &HeaderMap,
) -> ApiResult<Option<(User, SignIn, Credentials)>> {
    let Some(credentials) = credentials(method, uri, headers) else { return Ok(None) };
    let found = auth::authenticate(app, vec![credentials.token.clone()]).await?;
    Ok(found.map(|(user, sign_in)| (user, sign_in, credentials)))
}

/// For signing in, the one change that takes no credentials. Any content type will do, so
/// browsers let other websites send such requests, which would use up a visitor's attempts.
pub async fn same_site(request: Request, next: Next) -> ApiResult<Response> {
    auth::refuse_cross_site_change(&request)?;
    Ok(next.run(request).await)
}

/// The one route that shows a user instead of what belongs to a user. Its handler decides.
pub const USER_ROUTE: &str = "/users/{userid}";

/// Lets signed-in users through, and only to what is their own: whichever route it is, a user
/// id in its path or query has to be that of the caller. Administrators are no exception, as
/// everything behind those ids is personal: history, favorites and playlists.
pub async fn require_auth(
    State(app): State<AppState>,
    path: RawPathParams,
    mut request: Request,
    next: Next,
) -> ApiResult<Response> {
    let found = identify(&app, request.method(), request.uri(), request.headers()).await?;
    let (user, sign_in, credentials) = found.ok_or_else(|| ApiError::unauthorized("Please sign in"))?;
    let shows_user = request.extensions().get::<MatchedPath>().is_some_and(|route| route.as_str() == USER_ROUTE);
    let in_path = path.iter().find(|(name, _)| *name == "userid" && !shows_user).map(|(_, id)| id);
    let params = Params::from_uri(request.uri());
    if !in_path.into_iter().chain(params.all("userid")).all(|id| is_user(id, &user)) {
        return Err(other_user());
    }
    let client = Client::from_headers(request.headers());
    let extensions = request.extensions_mut();
    extensions.insert(AuthUser(user));
    extensions.insert(sign_in);
    extensions.insert(credentials);
    extensions.insert(client);
    Ok(next.run(request).await)
}

pub fn is_user(id: &str, user: &User) -> bool {
    id.parse() == Ok(ItemId::User(user.id.0))
}

pub fn other_user() -> ApiError {
    ApiError::forbidden("This belongs to another user")
}

/// Responses are personal and may contain tokens, unless a handler says otherwise.
pub async fn no_store(mut response: Response) -> Response {
    response.headers_mut().entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    response
}

/// A path with its query as it may appear in logs: without the values of parameters that
/// contain credentials, however their names are spelled.
pub fn redact(uri: &str) -> Cow<'_, str> {
    let Some((path, query)) = uri.split_once('?') else { return Cow::Borrowed(uri) };
    let is_secret = |pair: &str| {
        form_urlencoded::parse(pair.as_bytes())
            .any(|(name, _)| SECRET_PARAMS.iter().any(|secret| name.trim().eq_ignore_ascii_case(secret)))
    };
    if !query.split('&').any(is_secret) {
        return Cow::Borrowed(uri);
    }
    let pairs = query.split('&').map(|pair| match pair.split_once('=') {
        Some((name, _)) if is_secret(pair) => Cow::Owned(format!("{name}=[redacted]")),
        _ => Cow::Borrowed(pair),
    });
    Cow::Owned(format!("{path}?{}", pairs.collect::<Vec<_>>().join("&")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let pairs = pairs.iter().map(|(name, value)| {
            (header::HeaderName::from_static(name), HeaderValue::from_bytes(value.as_bytes()).unwrap())
        });
        pairs.collect()
    }

    fn token(method: Method, uri: &str, pairs: &[(&'static str, &str)]) -> Option<(String, bool)> {
        credentials(&method, &uri.parse().unwrap(), &headers(pairs)).map(|c| (c.token, c.in_query))
    }

    #[test]
    fn reads_the_authorization_header() {
        let value = r#"MediaBrowser Client="Swiftfin tvOS", Device="Dan’s \"big\" TV, upstairs", DeviceId="a=b", Version=1.2, Token="abc""#;
        for name in ["authorization", "x-emby-authorization"] {
            let headers = headers(&[(name, value)]);
            let client = Client::from_headers(&headers);
            assert_eq!(client.name.as_deref(), Some("Swiftfin tvOS"));
            assert_eq!(client.device.as_deref(), Some("Dan’s \"big\" TV, upstairs"));
            assert_eq!((client.device_id.as_deref(), client.version.as_deref()), (Some("a=b"), Some("1.2")));
            assert_eq!(authorization(&headers).unwrap()["token"], "abc");
        }
    }

    #[test]
    fn malformed_headers_are_harmless() {
        for value in
            ["", "MediaBrowser", "MediaBrowser ", "MediaBrowser Token", "MediaBrowser Token=\"", "Emby =,=\"\""]
        {
            assert_eq!(token(Method::GET, "/", &[("authorization", value)]), None, "{value}");
        }
        let unclosed = [("authorization", "emby Token=\"abc")];
        assert_eq!(token(Method::GET, "/", &unclosed), Some(("abc".into(), false)));
        // The first token wins.
        let two = [("authorization", "MediaBrowser Token=\"a\", Token=\"b\"")];
        assert_eq!(token(Method::GET, "/", &two), Some(("a".into(), false)));
    }

    #[test]
    fn tokens_come_from_headers_first() {
        let header = |t: &str| Some((t.to_owned(), false));
        let uri = "/items?ApiKey=url";
        assert_eq!(token(Method::GET, uri, &[("authorization", "MediaBrowser Token=\"a\"")]), header("a"));
        assert_eq!(token(Method::GET, uri, &[("x-emby-token", "b")]), header("b"));
        assert_eq!(token(Method::POST, uri, &[("x-mediabrowser-token", "c")]), header("c"));
        // A proxy's own credentials do not get in the way.
        assert_eq!(token(Method::GET, "/", &[("authorization", "Basic x"), ("x-emby-token", "b")]), header("b"));
        // Neither the web interface's cookie nor its bearer tokens count.
        assert_eq!(token(Method::GET, "/", &[("cookie", "bopfin_session=a")]), None);
        assert_eq!(token(Method::GET, "/", &[("authorization", "Bearer a")]), None);
    }

    #[test]
    fn tokens_in_urls_only_read() {
        for uri in ["/x?api_key=t", "/x?API_KEY=t", "/x?a=b&ApiKey=t", "/x?token=t", "/x?api%5Fkey=t"] {
            for method in [Method::GET, Method::HEAD] {
                assert_eq!(token(method, uri, &[]), Some(("t".into(), true)), "{uri}");
            }
            for method in [Method::POST, Method::DELETE, Method::PUT] {
                assert_eq!(token(method, uri, &[]), None, "{uri}");
            }
        }
        assert_eq!(token(Method::GET, "/x?api_key=", &[]), None);
    }

    #[test]
    fn credentials_stay_out_of_logs() {
        for (uri, want) in [
            ("/Items?api_key=abc", "/Items?api_key=[redacted]"),
            ("/Items?Limit=1&ApiKey=abc&x=y", "/Items?Limit=1&ApiKey=[redacted]&x=y"),
            ("/Items?token=a&TOKEN=b", "/Items?token=[redacted]&TOKEN=[redacted]"),
            // Whatever would be accepted as a token has to be recognised, too.
            ("/Items?api%5Fkey=abc", "/Items?api%5Fkey=[redacted]"),
            ("/Items?+ApiKey=abc", "/Items?+ApiKey=[redacted]"),
            ("/Items?api_key=a=b", "/Items?api_key=[redacted]"),
            ("/api/v1/movies?api_key=abc", "/api/v1/movies?api_key=[redacted]"),
            ("/Users/1/Authenticate?pw=abc", "/Users/1/Authenticate?pw=[redacted]"),
            ("/Items?api_key", "/Items?api_key"),
            ("/Items?Limit=1&tag=abc", "/Items?Limit=1&tag=abc"),
            ("/Items", "/Items"),
        ] {
            assert_eq!(redact(uri), want);
        }
    }
}
