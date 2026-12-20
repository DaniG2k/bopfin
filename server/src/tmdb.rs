//! Optional metadata lookups on TMDB, used only when an administrator configured a key.

use std::{io::Read, time::Duration};

use anyhow::Context;
use serde::{Deserialize, de::DeserializeOwned};

const IMAGE_LIMIT: u64 = 16 * 1024 * 1024;

pub struct Tmdb {
    agent: ureq::Agent,
    api: String,
    images: String,
    key: String,
}

#[derive(Clone, Copy)]
pub enum Kind {
    Movie,
    Show,
}

impl Kind {
    fn path(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Show => "tv",
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Details {
    pub id: i64,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub vote_average: f64,
    #[serde(default)]
    pub genres: Vec<Genre>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    #[serde(alias = "first_air_date")]
    pub release_date: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Genre {
    pub name: String,
}

impl Details {
    pub fn year(&self) -> Option<i64> {
        self.release_date.as_deref()?.get(..4)?.parse().ok()
    }

    pub fn genre_names(&self) -> Vec<&str> {
        self.genres.iter().map(|g| g.name.as_str()).collect()
    }
}

#[derive(Deserialize)]
struct SearchPage {
    results: Vec<SearchHit>,
}

#[derive(Deserialize)]
struct SearchHit {
    id: i64,
}

impl Tmdb {
    pub fn new(api: &str, images: &str, key: &str) -> Self {
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build();
        Self { agent: config.into(), api: api.into(), images: images.into(), key: key.into() }
    }

    fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> anyhow::Result<T> {
        let mut request = self.agent.get(format!("{}{path}", self.api));
        for (name, value) in query {
            request = request.query(*name, *value);
        }
        // v4 read tokens are JWTs and go in a header; v3 keys are a query parameter.
        let request = if self.key.starts_with("eyJ") {
            request.header("Authorization", format!("Bearer {}", self.key))
        } else {
            request.query("api_key", &self.key)
        };
        // The URL contains the key, so transport errors are reported without it.
        let mut response =
            request.call().map_err(|e| anyhow::anyhow!("TMDB request {path} failed: {}", status_of(&e)))?;
        let body = response.body_mut().read_to_string().context("reading TMDB response")?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Looks an item up by id or, failing that, by title and year.
    pub fn find(&self, kind: Kind, id: Option<i64>, title: &str, year: Option<i64>) -> anyhow::Result<Option<Details>> {
        let id = match id {
            Some(id) => Some(id),
            None => {
                let year = year.map(|y| y.to_string());
                let mut query = vec![("query", title)];
                if let Some(year) = &year {
                    query.push((if matches!(kind, Kind::Movie) { "year" } else { "first_air_date_year" }, year));
                }
                let page: SearchPage = self.get(&format!("/search/{}", kind.path()), &query)?;
                page.results.first().map(|hit| hit.id)
            }
        };
        id.map(|id| self.get(&format!("/{}/{id}", kind.path()), &[])).transpose()
    }

    pub fn image(&self, size: &str, path: &str) -> anyhow::Result<Vec<u8>> {
        let mut response = self.agent.get(format!("{}/{size}{path}", self.images)).call()?;
        let mut data = Vec::new();
        response.body_mut().as_reader().take(IMAGE_LIMIT).read_to_end(&mut data)?;
        Ok(data)
    }
}

fn status_of(err: &ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(code) => format!("HTTP {code}"),
        ureq::Error::Timeout(_) => "timeout".into(),
        _ => "network error".into(),
    }
}
