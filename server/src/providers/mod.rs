//! Metadata and artwork that need no API key: TVMaze for shows and episodes, IMDb's public
//! suggestions for posters, Wikipedia for descriptions and AniList for anime. Pictures are only
//! ever downloaded over HTTPS from a short list of known image hosts.

pub mod anilist;
pub mod imdb;
pub mod text;
pub mod tvmaze;
pub mod wikipedia;

use std::{
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Duration,
};

use anyhow::{Context, anyhow, bail, ensure};
use serde::de::DeserializeOwned;
use ureq::http::Uri;

use crate::state::Config;

pub const TVMAZE_URL: &str = "https://api.tvmaze.com";
pub const IMDB_SUGGEST_URL: &str = "https://v3.sg.media-imdb.com/suggestion";
pub const WIKIPEDIA_URL: &str = "https://en.wikipedia.org";
pub const ANILIST_URL: &str = "https://graphql.anilist.co";
pub const TMDB_API_URL: &str = "https://api.themoviedb.org/3";
pub const TMDB_IMAGE_URL: &str = "https://image.tmdb.org/t/p";

/// The only hosts pictures are downloaded from, and only over HTTPS.
pub const IMAGE_HOSTS: [&str; 5] =
    ["image.tmdb.org", "static.tvmaze.com", "m.media-amazon.com", "s4.anilist.co", "upload.wikimedia.org"];
pub const USER_AGENT: &str = "Bopfin/0.1 (+https://bopfin.com)";
pub const IMAGE_LIMIT: u64 = 16 * 1024 * 1024;
const JSON_LIMIT: u64 = 8 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_REDIRECTS: usize = 3;
const MAX_RETRIES: u64 = 2;

/// Scheme, host and port of an address, with the port filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    scheme: String,
    host: String,
    port: u16,
}

impl Origin {
    pub fn parse(url: &str) -> anyhow::Result<Self> {
        let uri: Uri = url.parse().with_context(|| format!("{url} is not a valid address"))?;
        let scheme = uri.scheme_str().context("the address has no scheme")?.to_ascii_lowercase();
        let host = uri.host().context("the address has no host")?.to_ascii_lowercase();
        let port = match (uri.port_u16(), scheme.as_str()) {
            (Some(port), _) => port,
            (None, "https") => 443,
            (None, "http") => 80,
            _ => bail!("{scheme} addresses are not supported"),
        };
        Ok(Self { scheme, host, port })
    }
}

/// Raised once a source keeps answering "too many requests".
#[derive(Debug)]
pub struct RateLimited(pub String);

impl std::fmt::Display for RateLimited {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} is rate limiting requests", self.0)
    }
}

impl std::error::Error for RateLimited {}

#[derive(Clone, Copy)]
enum Method<'a> {
    Get(&'static str),
    Post(&'a str),
}

/// HTTP client that never follows a redirect it was not allowed to, never reads more than it
/// needs and only fetches pictures from [`IMAGE_HOSTS`].
pub struct Http {
    agent: ureq::Agent,
    /// Origins of addresses an administrator configured in place of the built-in ones, which
    /// are trusted for pictures as well, whatever their scheme.
    trusted: Vec<Origin>,
}

impl Http {
    pub fn new<'a>(trusted: impl IntoIterator<Item = &'a str>) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build()
            .into();
        Self { agent, trusted: trusted.into_iter().filter_map(|url| Origin::parse(url).ok()).collect() }
    }

    /// True for a picture address that may be downloaded.
    pub fn is_allowed_image(&self, origin: &Origin) -> bool {
        (origin.scheme == "https" && origin.port == 443 && IMAGE_HOSTS.contains(&origin.host.as_str()))
            || self.trusted.contains(origin)
    }

    /// Downloads a picture of at most [`IMAGE_LIMIT`] bytes.
    pub fn image(&self, url: &str) -> anyhow::Result<Vec<u8>> {
        let allowed = |origin: &Origin| self.is_allowed_image(origin);
        self.fetch(Method::Get("image/*"), url, &allowed, IMAGE_LIMIT)?.with_context(|| format!("{url} was not found"))
    }

    /// GETs JSON; `None` when the source has no such thing. Redirects may not leave the origin.
    pub fn json<T: DeserializeOwned>(&self, url: &str) -> anyhow::Result<Option<T>> {
        self.decode(url, Method::Get("application/json"))
    }

    /// POSTs a JSON body and reads JSON back.
    pub fn post_json<T: DeserializeOwned>(&self, url: &str, body: &serde_json::Value) -> anyhow::Result<Option<T>> {
        self.decode(url, Method::Post(&body.to_string()))
    }

    fn decode<T: DeserializeOwned>(&self, url: &str, method: Method) -> anyhow::Result<Option<T>> {
        let start = Origin::parse(url)?;
        let same_origin = |origin: &Origin| *origin == start;
        let Some(body) = self.fetch(method, url, &same_origin, JSON_LIMIT)? else { return Ok(None) };
        let value = serde_json::from_slice(&body).with_context(|| format!("unexpected answer from {}", start.host))?;
        Ok(Some(value))
    }

    fn fetch(
        &self,
        method: Method,
        url: &str,
        allowed: &dyn Fn(&Origin) -> bool,
        limit: u64,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        let mut url = url.to_owned();
        let (mut hops, mut retries) = (0, 0);
        loop {
            let origin = Origin::parse(&url)?;
            ensure!(allowed(&origin), "{}://{} is not an allowed host", origin.scheme, origin.host);
            let sent = match method {
                Method::Get(accept) => self.agent.get(&url).header("Accept", accept).call(),
                Method::Post(body) => self
                    .agent
                    .post(&url)
                    .header("Accept", "application/json")
                    .header("Content-Type", "application/json")
                    .send(body),
            };
            let mut response = sent.map_err(|err| anyhow!("{} request failed: {}", origin.host, describe(&err)))?;
            let status = response.status().as_u16();
            match status {
                200..=299 => {
                    let body = response.body_mut().with_config().limit(limit).read_to_vec();
                    return Ok(Some(body.map_err(|err| anyhow!("reading from {}: {}", origin.host, describe(&err)))?));
                }
                301 | 302 | 303 | 307 | 308 if matches!(method, Method::Get(_)) && hops < MAX_REDIRECTS => {
                    hops += 1;
                    let location = response.headers().get("location").and_then(|v| v.to_str().ok());
                    url = resolve(&url, location.context("a redirect without a location")?)?;
                }
                404 | 410 => return Ok(None),
                429 | 503 if retries < MAX_RETRIES => {
                    retries += 1;
                    std::thread::sleep(Duration::from_millis(750 * retries));
                }
                429 => return Err(RateLimited(origin.host).into()),
                _ => bail!("{} answered HTTP {status}", origin.host),
            }
        }
    }
}

/// Address of a redirect target, which may be relative to where it came from.
fn resolve(base: &str, location: &str) -> anyhow::Result<String> {
    if location.starts_with("https://") || location.starts_with("http://") {
        return Ok(location.to_owned());
    }
    let uri: Uri = base.parse()?;
    let scheme = uri.scheme_str().context("no scheme")?;
    let authority = uri.authority().context("no host")?;
    Ok(if let Some(rest) = location.strip_prefix("//") {
        format!("{scheme}://{rest}")
    } else if location.starts_with('/') {
        format!("{scheme}://{authority}{location}")
    } else {
        let dir = uri.path().rsplit_once('/').map_or("", |(dir, _)| dir);
        format!("{scheme}://{authority}{dir}/{location}")
    })
}

fn describe(err: &ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(code) => format!("HTTP {code}"),
        ureq::Error::Timeout(_) => "timeout".into(),
        ureq::Error::BodyExceedsLimit(limit) => format!("larger than {limit} bytes"),
        _ => "network error".into(),
    }
}

/// The keyless sources, with the addresses they are reached at.
pub struct Providers {
    pub http: Http,
    tvmaze: String,
    imdb: String,
    wikipedia: String,
    anilist: String,
    /// Optional sources stop being asked for the rest of a scan once they fail to answer.
    wikipedia_down: AtomicBool,
    anilist_down: AtomicBool,
}

impl Providers {
    pub fn new(config: &Config) -> Self {
        let trim = |url: &str| url.trim_end_matches('/').to_owned();
        let configured = [
            (config.tvmaze_api_url.as_str(), TVMAZE_URL),
            (&config.imdb_suggest_url, IMDB_SUGGEST_URL),
            (&config.wikipedia_api_url, WIKIPEDIA_URL),
            (&config.anilist_api_url, ANILIST_URL),
            (&config.tmdb_api_url, TMDB_API_URL),
            (&config.tmdb_image_url, TMDB_IMAGE_URL),
        ];
        let custom = configured.into_iter().filter(|(url, default)| url != default).map(|(url, _)| url);
        Self {
            http: Http::new(custom),
            tvmaze: trim(&config.tvmaze_api_url),
            imdb: trim(&config.imdb_suggest_url),
            wikipedia: trim(&config.wikipedia_api_url),
            anilist: trim(&config.anilist_api_url),
            wikipedia_down: AtomicBool::new(false),
            anilist_down: AtomicBool::new(false),
        }
    }

    /// Asks an optional source. Its failures never fail the item; they only make the rest of
    /// the scan go without it, so that one slow or unreachable site does not slow down all.
    fn optional<T>(&self, down: &AtomicBool, ask: impl FnOnce() -> anyhow::Result<Option<T>>) -> Option<T> {
        if down.load(Relaxed) {
            return None;
        }
        ask().unwrap_or_else(|err| {
            tracing::warn!("{err:#}; skipping it for the rest of this scan");
            down.store(true, Relaxed);
            None
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_image_hosts_are_allowed() {
        let http = Http::new(["http://127.0.0.1:4000/api"]);
        let allowed = |url: &str| http.is_allowed_image(&Origin::parse(url).unwrap());
        for url in [
            "https://static.tvmaze.com/uploads/images/original_untouched/1/2.jpg",
            "https://m.media-amazon.com/images/M/x._V1_.jpg",
            "https://IMAGE.tmdb.org/t/p/w780/a.jpg",
            "http://127.0.0.1:4000/elsewhere.jpg",
        ] {
            assert!(allowed(url), "{url}");
        }
        for url in [
            "http://static.tvmaze.com/a.jpg",
            "https://static.tvmaze.com:8443/a.jpg",
            "https://evil.example.com/a.jpg",
            "https://static.tvmaze.com.evil.example.com/a.jpg",
            "http://127.0.0.1:4001/a.jpg",
            "http://169.254.169.254/latest/meta-data",
        ] {
            assert!(!allowed(url), "{url}");
        }
        assert!(Origin::parse("file:///etc/passwd").is_err());
    }

    #[test]
    fn resolves_redirects() {
        let base = "https://en.wikipedia.org/api/rest_v1/page/summary/Heat_1995";
        assert_eq!(
            resolve(base, "Heat_(1995_film)").unwrap(),
            "https://en.wikipedia.org/api/rest_v1/page/summary/Heat_(1995_film)"
        );
        assert_eq!(resolve(base, "/x").unwrap(), "https://en.wikipedia.org/x");
        assert_eq!(resolve(base, "//evil.example.com/x").unwrap(), "https://evil.example.com/x");
        assert_eq!(resolve(base, "http://a/b").unwrap(), "http://a/b");
    }
}
