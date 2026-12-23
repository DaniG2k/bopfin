//! Passwords, sessions, login throttling and the middleware guarding the API.

use std::{
    collections::HashMap,
    hash::Hash,
    net::{IpAddr, SocketAddr},
    time::{Duration, Instant},
};

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    extract::{ConnectInfo, FromRequestParts, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::Next,
    response::Response,
};
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension};
use sable_core_ext::network::SubnetMatcher;
use sha2::{Digest, Sha256};

use crate::{
    db,
    error::{ApiError, ApiResult},
    models::{Id, User},
    state::AppState,
};

pub const COOKIE: &str = "bopfin_session";
/// The cookie's name before the rename. Still accepted, never set.
pub const LEGACY_COOKIE: &str = "sable_session";
const SESSION_DAYS: i64 = 90;
const PASSWORD_LENGTH: std::ops::RangeInclusive<usize> = 8..=1024;

// --- Passwords ----------------------------------------------------------------------

pub fn validate_credentials(username: &str, password: &str) -> ApiResult<String> {
    let username = username.trim();
    if username.is_empty() || username.chars().count() > 64 || username.chars().any(char::is_control) {
        return Err(ApiError::bad_request("username must be between 1 and 64 characters"));
    }
    if !PASSWORD_LENGTH.contains(&password.len()) {
        return Err(ApiError::bad_request("password must be at least 8 characters long"));
    }
    Ok(username.to_owned())
}

/// Argon2id with a random salt, as a PHC string.
pub async fn hash_password(app: &AppState, password: String) -> ApiResult<String> {
    let slot = app.password_slots.clone().acquire_owned().await?;
    // The slot moves along: a request that is cancelled meanwhile must not free it while
    // the hash is still being computed.
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
            .map_err(|err| anyhow::anyhow!("hashing password: {err}").into())
    })
    .await?
}

const DUMMY: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2FibGUtZHVtbXktc2FsdA$RdescudvJCsgt3ub+b7dWRWJTmaaJObGuTdVXN7vFYk";

/// Checks a password. For unknown users the same amount of work is done against a dummy
/// hash, so that response times do not reveal which usernames exist.
pub async fn verify_password(app: &AppState, password: String, hash: Option<String>) -> ApiResult<bool> {
    if password.len() > *PASSWORD_LENGTH.end() {
        return Ok(false);
    }
    let slot = app.password_slots.clone().acquire_owned().await?;
    Ok(tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let known = hash.is_some();
        let hash = hash.unwrap_or_else(|| DUMMY.to_owned());
        let matches = PasswordHash::new(&hash)
            .is_ok_and(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok());
        matches && known
    })
    .await?)
}

// --- Sessions -----------------------------------------------------------------------

/// Only the hash is stored, so a leaked database contains no usable tokens.
fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token))
}

/// Creates a session and returns its token.
pub fn create_session(conn: &Connection, user_id: i64) -> rusqlite::Result<String> {
    let token = hex::encode(rand::random::<[u8; 32]>());
    let now = chrono::Utc::now();
    conn.execute("DELETE FROM sessions WHERE expires_at < ?1", [now.timestamp()])?;
    conn.execute(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
        (token_hash(&token), user_id, db::timestamp(now), (now + chrono::Duration::days(SESSION_DAYS)).timestamp()),
    )?;
    Ok(token)
}

pub fn delete_session(conn: &Connection, token: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM sessions WHERE token_hash = ?1", [token_hash(token)])?;
    Ok(())
}

pub fn user_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<User> {
    Ok(User { id: row.get(0)?, username: row.get(1)?, role: row.get(2)?, created_at: row.get(3)? })
}

/// Identifies a session on the server without being of any use to a client: the hash of its
/// token. Put into the request by [`require_auth`].
#[derive(Clone, Debug)]
pub struct SignIn(pub String);

impl SignIn {
    pub fn of_token(token: &str) -> Self {
        Self(token_hash(token))
    }
}

/// The user a session belongs to, unless it has ended.
pub fn find_session(conn: &Connection, SignIn(hash): &SignIn) -> rusqlite::Result<Option<User>> {
    conn.prepare_cached(
        "SELECT u.id, u.username, u.role, u.created_at FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ?1 AND s.expires_at > ?2",
    )?
    .query_row((hash, chrono::Utc::now().timestamp()), user_from_row)
    .optional()
}

/// Checks a username and password within the limits for `client`, and starts a session.
pub async fn sign_in(app: &AppState, client: IpAddr, username: &str, password: String) -> ApiResult<(User, String)> {
    app.login_limiter.attempt(client, username)?;
    let name = username.trim().to_owned();
    let found = app
        .db
        .call(move |conn| {
            Ok(conn
                .query_row(
                    "SELECT id, username, role, created_at, password_hash FROM users WHERE username = ?1",
                    [name],
                    |r| Ok((user_from_row(r)?, r.get::<_, String>(4)?)),
                )
                .optional()?)
        })
        .await?;
    let (user, hash) = found.unzip();
    let valid = verify_password(app, password, hash).await?;
    let Some(user) = user.filter(|_| valid) else {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "invalid_credentials", "Wrong username or password"));
    };
    app.login_limiter.succeeded(client, username);
    let id = user.id.0;
    let token = app.db.call(move |conn| Ok(create_session(conn, id)?)).await?;
    Ok((user, token))
}

/// The first of the tokens that belongs to a session, as the user and what identifies it.
pub async fn authenticate(app: &AppState, tokens: Vec<String>) -> ApiResult<Option<(User, SignIn)>> {
    if tokens.is_empty() {
        return Ok(None);
    }
    app.db
        .call(move |conn| {
            for token in &tokens {
                let sign_in = SignIn::of_token(token);
                if let Some(user) = find_session(conn, &sign_in)? {
                    return Ok(Some((user, sign_in)));
                }
            }
            Ok(None)
        })
        .await
}

/// Headers that put the session into the browser, or remove it when `token` is empty. A
/// cookie with the old name is removed either way, so that it cannot outlive the new one.
pub fn session_cookies(token: &str, request: &HeaderMap) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.append(header::SET_COOKIE, session_cookie(COOKIE, token, request));
    if cookies(request, LEGACY_COOKIE).next().is_some() {
        headers.append(header::SET_COOKIE, session_cookie(LEGACY_COOKIE, "", request));
    }
    headers
}

/// `Secure` is added when a reverse proxy says the browser is talking HTTPS.
fn session_cookie(name: &str, token: &str, request: &HeaderMap) -> HeaderValue {
    let max_age = if token.is_empty() { 0 } else { SESSION_DAYS * 86_400 };
    let https = request.get("x-forwarded-proto").is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"https"));
    let secure = if https { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{name}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}{secure}"))
        .expect("tokens are hexadecimal")
}

fn cookies<'a>(headers: &'a HeaderMap, name: &str) -> impl Iterator<Item = &'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter_map(move |(key, value)| (key == name).then_some(value))
}

/// Tokens the request carries, best first. A bearer token is the only one that counts if
/// there is one; a stale cookie must not hide a valid one with the other name.
pub fn tokens_from_headers(headers: &HeaderMap) -> Vec<String> {
    let tokens = match bearer_token(headers) {
        Some(token) => vec![token],
        None => [COOKIE, LEGACY_COOKIE].iter().filter_map(|name| cookies(headers, name).next()).collect(),
    };
    tokens.into_iter().filter(|token| !token.is_empty()).map(str::to_owned).collect()
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION).and_then(|value| {
        let (scheme, token) = value.to_str().ok()?.split_once(' ')?;
        scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
    })
}

// --- Request guards -----------------------------------------------------------------

/// The signed-in user, put into the request by [`require_auth`].
#[derive(Clone, Debug)]
pub struct AuthUser(pub User);

impl AuthUser {
    pub fn id(&self) -> i64 {
        self.0.id.0
    }
}

/// Proof that the signed-in user is an administrator.
pub struct Admin(pub User);

pub async fn require_auth(State(app): State<AppState>, mut request: Request, next: Next) -> Result<Response, ApiError> {
    let tokens = tokens_from_headers(request.headers());
    if !tokens.is_empty() && bearer_token(request.headers()).is_none() {
        refuse_cross_site_change(&request)?;
    }
    let found = authenticate(&app, tokens).await?;
    let (user, sign_in) = found.ok_or_else(|| ApiError::unauthorized("Please sign in"))?;
    request.extensions_mut().insert(AuthUser(user));
    request.extensions_mut().insert(sign_in);
    Ok(next.run(request).await)
}

pub fn refuse_cross_site_change(request: &Request) -> ApiResult<()> {
    if is_cross_site_change(request) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "csrf_rejected",
            "This request came from another website and was refused",
        ));
    }
    Ok(())
}

/// Browsers attach the session cookie to requests that other websites make them send.
/// Changes are only accepted if the browser says that they come from this very site, or,
/// for browsers that do not send `Sec-Fetch-Site`, if their `Origin` is this server. A
/// bearer token is never attached by the browser on its own, so it needs no such check.
fn is_cross_site_change(request: &Request) -> bool {
    if !matches!(*request.method(), Method::POST | Method::PUT | Method::PATCH | Method::DELETE) {
        return false;
    }
    let headers = request.headers();
    if let Some(site) = headers.get("sec-fetch-site") {
        // `none` is the user's own doing, such as a bookmark.
        return !matches!(site.as_bytes(), b"same-origin" | b"none");
    }
    let Some(origin) = headers.get(header::ORIGIN) else { return false };
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let host = host.or_else(|| request.uri().authority().map(|a| a.as_str()));
    // `scheme://host[:port]`; anything else, such as `null`, is no match.
    let origin = origin.to_str().ok().and_then(|o| o.split_once("://")).map(|(_, authority)| authority);
    !matches!((origin, host), (Some(origin), Some(host)) if origin.eq_ignore_ascii_case(host))
}

impl<S: Send + Sync> FromRequestParts<S> for AuthUser {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        parts.extensions.get::<Self>().cloned().ok_or_else(|| ApiError::unauthorized("Please sign in"))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Admin {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let AuthUser(user) = AuthUser::from_request_parts(parts, state).await?;
        if user.role == "admin" { Ok(Self(user)) } else { Err(ApiError::forbidden("Administrator access required")) }
    }
}

// --- Login throttling ---------------------------------------------------------------

const MAX_PER_CLIENT: u32 = 10;
/// Guards an account against guesses from many addresses. Higher than the limit per client,
/// so that a single one of them cannot lock somebody else out.
const MAX_PER_USERNAME: u32 = 30;
const WINDOW: Duration = Duration::from_secs(5 * 60);
/// Clients and usernames remembered, each.
const MAX_TRACKED: usize = 10_000;

/// Attempts in a fixed window that starts with the first of them.
struct Counter<K>(HashMap<K, (u32, Instant)>);

impl<K> Default for Counter<K> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<K: Clone + Eq + Hash> Counter<K> {
    fn check(&self, key: &K, max: u32, now: Instant) -> ApiResult<()> {
        match self.0.get(key).map(|(count, since)| (*count, now.duration_since(*since))) {
            Some((count, age)) if count >= max && age < WINDOW => {
                Err(ApiError::rate_limited((WINDOW - age).as_secs() + 1))
            }
            _ => Ok(()),
        }
    }

    fn add(&mut self, key: K, now: Instant) {
        if self.0.len() >= MAX_TRACKED && !self.0.contains_key(&key) {
            self.0.retain(|_, (_, since)| now.duration_since(*since) < WINDOW);
            if self.0.len() >= MAX_TRACKED
                && let Some(oldest) = self.0.iter().min_by_key(|(_, (_, since))| *since).map(|(key, _)| key.clone())
            {
                self.0.remove(&oldest);
            }
        }
        let (count, since) = self.0.entry(key).or_insert((0, now));
        if now.duration_since(*since) >= WINDOW {
            (*count, *since) = (0, now);
        }
        *count += 1;
    }
}

/// Limits failed sign-ins per client address and per username.
#[derive(Default)]
pub struct LoginLimiter {
    attempts: Mutex<(Counter<IpAddr>, Counter<String>)>,
}

impl LoginLimiter {
    /// Registers an attempt *before* the password is checked, so that parallel requests
    /// cannot slip through.
    pub fn attempt(&self, client: IpAddr, username: &str) -> ApiResult<()> {
        let (client, username) = (network(client), account(username));
        let mut attempts = self.attempts.lock();
        let (clients, usernames) = &mut *attempts;
        let now = Instant::now();
        // Refused attempts are not counted, or a blocked client could keep an account locked.
        clients.check(&client, MAX_PER_CLIENT, now)?;
        usernames.check(&username, MAX_PER_USERNAME, now)?;
        clients.add(client, now);
        usernames.add(username, now);
        Ok(())
    }

    /// Takes back the attempt of a successful sign-in. Earlier failures of the same client
    /// still count: otherwise anyone with an account of their own could reset the limit
    /// while guessing somebody else's password.
    pub fn succeeded(&self, client: IpAddr, username: &str) {
        let mut attempts = self.attempts.lock();
        let (clients, usernames) = &mut *attempts;
        if let Some((count, _)) = clients.0.get_mut(&network(client)) {
            *count = count.saturating_sub(1);
        }
        usernames.0.remove(&account(username));
    }
}

/// Usernames that mean the same account share a counter. No username is longer than 64
/// characters, so there is no need to remember more of one.
fn account(username: &str) -> String {
    username.trim().chars().take(65).map(|c| c.to_ascii_lowercase()).collect()
}

/// A single IPv6 customer usually controls a whole /64, so that counts as one client.
fn network(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => IpAddr::from((u128::from(v6) & !u128::from(u64::MAX)).to_be_bytes()),
    }
}

/// Address of the client. `X-Forwarded-For` can be set to anything by anyone, so it only
/// counts when the connection comes from one of the trusted proxies (`--trusted-proxies`),
/// and then only the entries those proxies appended.
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, Self::Rejection> {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map_or(IpAddr::from([0, 0, 0, 0]), |info| info.0.ip().to_canonical());
        Ok(Self(client_ip(peer, &parts.headers, &app.config.trusted_proxies)))
    }
}

/// Each proxy appends the address it got the request from to `X-Forwarded-For`. Read from
/// the end, the client is the first address that is not a trusted proxy itself; anything
/// before it may have been made up by that client.
fn client_ip(peer: IpAddr, headers: &HeaderMap, trusted: &SubnetMatcher) -> IpAddr {
    if !trusted.matches(peer) {
        return peer;
    }
    let hops = headers.get_all("x-forwarded-for").iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(','));
    let mut client = peer;
    for hop in hops.rev() {
        let Ok(ip) = hop.trim().parse::<IpAddr>() else { break };
        client = ip.to_canonical();
        if !trusted.matches(client) {
            break;
        }
    }
    client
}

/// Parses `--trusted-proxies`: comma-separated addresses and CIDR networks.
pub fn parse_trusted_proxies(spec: &str) -> Result<SubnetMatcher, String> {
    let (matcher, warnings) = SubnetMatcher::parse_delimited(spec);
    match warnings.first() {
        Some(warning) => Err(format!("{}: {}", warning.entry, warning.error)),
        None => Ok(matcher),
    }
}

// --- Response headers ---------------------------------------------------------------

const CSP: &str = "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; \
    worker-src 'self' blob:; style-src 'self' 'unsafe-inline'; font-src 'self' data:; connect-src 'self'; \
    object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

pub async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::REFERRER_POLICY, "same-origin"),
        (header::CONTENT_SECURITY_POLICY, CSP),
    ] {
        // A handler may know better, such as for images that must never run as a document.
        headers.entry(name).or_insert(HeaderValue::from_static(value));
    }
    response
}

pub fn insert_user(conn: &Connection, username: &str, password_hash: &str, role: &str) -> ApiResult<User> {
    let created_at = db::now();
    let inserted = conn.execute(
        "INSERT OR IGNORE INTO users (username, password_hash, role, created_at) VALUES (?1, ?2, ?3, ?4)",
        (username, password_hash, role, &created_at),
    )?;
    if inserted == 0 {
        return Err(ApiError::conflict("username_taken", "This username is already taken"));
    }
    Ok(User { id: Id(conn.last_insert_rowid()), username: username.into(), role: role.into(), created_at })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tokens_from_cookie_or_header() {
        let headers = |pairs: &[(header::HeaderName, &str)]| -> HeaderMap {
            pairs.iter().map(|(k, v)| (k.clone(), HeaderValue::from_str(v).unwrap())).collect()
        };
        let cookie = (header::COOKIE, "a=b; sable_session=old; bopfin_session=abc; bopfin_session_x=no");
        assert_eq!(tokens_from_headers(&headers(std::slice::from_ref(&cookie))), ["abc", "old"]);
        let both = headers(&[cookie, (header::AUTHORIZATION, "bearer xyz")]);
        assert_eq!(tokens_from_headers(&both), ["xyz"]);
        assert!(tokens_from_headers(&headers(&[(header::AUTHORIZATION, "Basic xyz")])).is_empty());
        assert!(tokens_from_headers(&headers(&[(header::COOKIE, "bopfin_session=")])).is_empty());
    }

    fn ip(number: u32) -> IpAddr {
        std::net::Ipv4Addr::from(number).into()
    }

    #[test]
    fn limits_attempts_per_client() {
        let limiter = LoginLimiter::default();
        let (a, b) = (IpAddr::from([10, 0, 0, 1]), IpAddr::from([10, 0, 0, 2]));
        for i in 0..MAX_PER_CLIENT {
            limiter.attempt(a, &format!("user{i}")).unwrap();
        }
        let err = limiter.attempt(a, "someone").unwrap_err();
        assert_eq!(err.status, 429);
        assert!(err.retry_after.is_some());
        limiter.attempt(b, "someone").unwrap();
    }

    #[test]
    fn limits_attempts_per_username_across_clients() {
        let limiter = LoginLimiter::default();
        for i in 0..MAX_PER_USERNAME {
            limiter.attempt(ip(i), if i % 2 == 0 { "admin" } else { " ADMIN" }).unwrap();
        }
        assert_eq!(limiter.attempt(ip(999), "Admin").unwrap_err().status, 429);
        limiter.attempt(ip(999), "guest").unwrap();
        limiter.succeeded(ip(0), "admin");
        limiter.attempt(ip(999), "admin").unwrap();
    }

    #[test]
    fn success_only_clears_the_own_username() {
        let limiter = LoginLimiter::default();
        let client = IpAddr::from([10, 0, 0, 1]);
        // A member signs in between guesses at the administrator's password.
        for _ in 0..MAX_PER_CLIENT {
            limiter.attempt(client, "admin").unwrap();
            if limiter.attempt(client, "guest").is_ok() {
                limiter.succeeded(client, "guest");
            }
        }
        assert_eq!(limiter.attempt(client, "admin").unwrap_err().status, 429);
        assert_eq!(limiter.attempt(client, "guest").unwrap_err().status, 429);

        // Signing in successfully does not use up any attempts.
        let other = IpAddr::from([10, 0, 0, 2]);
        for _ in 0..3 * MAX_PER_CLIENT {
            limiter.attempt(other, "guest").unwrap();
            limiter.succeeded(other, "guest");
        }
    }

    #[test]
    fn remembers_a_bounded_number_of_clients() {
        let limiter = LoginLimiter::default();
        for i in 0..MAX_TRACKED as u32 + 50 {
            limiter.attempt(ip(i), &format!("{i:05}{}", "x".repeat(100))).unwrap();
        }
        let attempts = limiter.attempts.lock();
        assert_eq!((attempts.0.0.len(), attempts.1.0.len()), (MAX_TRACKED, MAX_TRACKED));
        assert!(attempts.1.0.keys().all(|name| name.len() <= 65));
        // The latest ones are kept.
        assert!(attempts.0.0.contains_key(&ip(MAX_TRACKED as u32 + 49)));
    }

    #[test]
    fn dummy_hash_costs_as_much_as_a_real_one() {
        let dummy = PasswordHash::new(DUMMY).unwrap();
        let real = Argon2::default().hash_password(b"password").unwrap();
        assert_eq!((&dummy.algorithm, &dummy.params), (&real.algorithm, &real.params));
    }

    #[test]
    fn forwarded_for_counts_only_behind_trusted_proxies() {
        let trusted = parse_trusted_proxies("127.0.0.0/8,::1,172.16.0.0/12").unwrap();
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let forwarded = |values: &[&str]| -> HeaderMap {
            values
                .iter()
                .map(|v| (header::HeaderName::from_static("x-forwarded-for"), HeaderValue::from_str(v).unwrap()))
                .collect()
        };
        let spoofed = forwarded(&["6.6.6.6"]);
        // Somebody connecting directly cannot claim to be somebody else.
        assert_eq!(client_ip(ip("203.0.113.9"), &spoofed, &trusted), ip("203.0.113.9"));
        assert_eq!(client_ip(ip("127.0.0.1"), &spoofed, &trusted), ip("6.6.6.6"));
        assert_eq!(client_ip(ip("::1"), &HeaderMap::new(), &trusted), ip("::1"));
        // A chain of trusted proxies is followed back to the first address that is not one.
        let chain = forwarded(&["6.6.6.6, 198.51.100.7", "172.17.0.1"]);
        assert_eq!(client_ip(ip("172.18.0.2"), &chain, &trusted), ip("198.51.100.7"));
        assert_eq!(client_ip(ip("127.0.0.1"), &forwarded(&["garbage"]), &trusted), ip("127.0.0.1"));
        // Nobody is trusted when the list is empty.
        let none = parse_trusted_proxies("").unwrap();
        assert_eq!(client_ip(ip("127.0.0.1"), &spoofed, &none), ip("127.0.0.1"));
        assert!(parse_trusted_proxies("127.0.0.0/8,nonsense").is_err());
    }

    #[test]
    fn cross_site_changes_are_recognised() {
        let request = |method: Method, headers: &[(&str, &str)]| {
            let mut builder = axum::http::Request::builder().method(method).uri("/api/v1/settings");
            for (name, value) in headers {
                builder = builder.header(*name, *value);
            }
            builder.body(axum::body::Body::empty()).unwrap()
        };
        let site = |value| [("host", "media.example:8096"), ("sec-fetch-site", value)];
        for value in ["cross-site", "same-site", "bogus"] {
            assert!(is_cross_site_change(&request(Method::POST, &site(value))), "{value}");
            assert!(!is_cross_site_change(&request(Method::GET, &site(value))), "{value}");
        }
        for value in ["same-origin", "none"] {
            assert!(!is_cross_site_change(&request(Method::DELETE, &site(value))), "{value}");
        }
        let origin = |value| [("host", "media.example:8096"), ("origin", value)];
        assert!(!is_cross_site_change(&request(Method::PATCH, &origin("http://media.example:8096"))));
        assert!(!is_cross_site_change(&request(Method::PATCH, &origin("https://MEDIA.example:8096"))));
        for value in ["https://evil.example", "http://media.example", "null"] {
            assert!(is_cross_site_change(&request(Method::PUT, &origin(value))), "{value}");
        }
        // Clients other than browsers send neither.
        assert!(!is_cross_site_change(&request(Method::POST, &[("host", "media.example:8096")])));
    }

    #[test]
    fn cookie_attributes() {
        let mut headers = HeaderMap::new();
        let set = |token: &str, headers: &HeaderMap| -> Vec<String> {
            let set = session_cookies(token, headers);
            set.get_all(header::SET_COOKIE).iter().map(|v| v.to_str().unwrap().to_owned()).collect()
        };
        assert_eq!(set("abc", &headers), ["bopfin_session=abc; HttpOnly; SameSite=Lax; Path=/; Max-Age=7776000"]);
        headers.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        assert!(set("abc", &headers)[0].ends_with("; Secure"));
        assert!(set("", &headers)[0].contains("Max-Age=0"));
        headers.insert(header::COOKIE, HeaderValue::from_static("sable_session=old"));
        assert!(
            set("abc", &headers)[1].starts_with("sable_session=; ") && set("abc", &headers)[1].contains("Max-Age=0")
        );
    }
}
