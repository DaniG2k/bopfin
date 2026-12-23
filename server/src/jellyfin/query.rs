//! Lenient parsing. ASP.NET matches the names of query parameters and JSON properties
//! regardless of case, and clients rely on it.

use std::str::FromStr;

use axum::{
    body::Bytes,
    extract::{FromRequest, FromRequestParts, Request},
    http::{Uri, request::Parts},
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::id::ItemId;
use crate::error::{ApiError, ApiResult};

/// Query parameters with lowercase names. A name may occur more than once.
#[derive(Clone, Debug, Default)]
pub struct Params(Vec<(String, String)>);

impl Params {
    pub fn from_uri(uri: &Uri) -> Self {
        let query = uri.query().unwrap_or_default().as_bytes();
        let pairs = form_urlencoded::parse(query);
        Self(pairs.map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned())).collect())
    }

    /// Every value of a parameter that is not blank.
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.0.iter().filter(move |(key, value)| key == name && !value.is_empty()).map(|(_, value)| value.as_str())
    }

    pub fn get<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        self.all(name).next()
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        match self.get(name)? {
            value if value.eq_ignore_ascii_case("true") || value == "1" => Some(true),
            value if value.eq_ignore_ascii_case("false") || value == "0" => Some(false),
            _ => None,
        }
    }

    pub fn number<T: FromStr>(&self, name: &str) -> ApiResult<Option<T>> {
        let invalid = |_| ApiError::bad_request(format!("{name} is not a valid number"));
        self.get(name).map(|value| value.parse().map_err(invalid)).transpose()
    }

    /// A list, either as one value with separators or as repeated parameters.
    pub fn list<'a>(&'a self, name: &'a str, separator: char) -> impl Iterator<Item = &'a str> {
        self.all(name).flat_map(move |value| value.split(separator)).map(str::trim).filter(|value| !value.is_empty())
    }

    /// `None` when there is no such parameter. Ids that Bopfin did not hand out are skipped, so
    /// that asking for nothing but those finds nothing.
    pub fn ids(&self, name: &str) -> Option<Vec<ItemId>> {
        self.get(name).map(|_| self.list(name, ',').filter_map(|id| id.parse().ok()).collect())
    }

    pub fn id(&self, name: &str) -> ApiResult<Option<ItemId>> {
        self.get(name).map(|id| id.parse().map_err(|_| ApiError::not_found("Item"))).transpose()
    }

    /// Whether a list contains a value, in any case.
    pub fn includes(&self, name: &str, wanted: &str) -> bool {
        self.list(name, ',').any(|value| value.eq_ignore_ascii_case(wanted))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Params {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::from_uri(&parts.uri))
    }
}

/// A JSON body, whatever its content type and the case of its property names, which are lower
/// case by the time they are deserialized. Those that are `null` count as missing, and an empty
/// body is the default value.
pub struct Body<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned + Default> FromRequest<S> for Body<T> {
    type Rejection = ApiError;
    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        let bytes = Bytes::from_request(request, state)
            .await
            .map_err(|err| ApiError::new(err.status(), "bad_request", err.body_text()))?;
        parse_body(&bytes).map(Self)
    }
}

fn parse_body<T: DeserializeOwned + Default>(bytes: &[u8]) -> ApiResult<T> {
    if bytes.trim_ascii().is_empty() {
        return Ok(T::default());
    }
    let invalid = |err: serde_json::Error| ApiError::bad_request(err.to_string());
    serde_json::from_slice(bytes).and_then(|value| serde_json::from_value(lowercase_names(value))).map_err(invalid)
}

fn lowercase_names(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let given = map.into_iter().filter(|(_, value)| !value.is_null());
            Value::Object(given.map(|(name, v)| (name.to_ascii_lowercase(), lowercase_names(v))).collect())
        }
        Value::Array(list) => Value::Array(list.into_iter().map(lowercase_names).collect()),
        value => value,
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    fn params(query: &str) -> Params {
        Params::from_uri(&format!("/items?{query}").parse().unwrap())
    }

    #[test]
    fn names_have_no_case_and_lists_two_spellings() {
        let params = params("IncludeItemTypes=Movie,Series&includeitemtypes=Audio&Genres=Rock%20%26%20Roll|Pop&Limit=");
        assert_eq!(params.list("includeitemtypes", ',').collect::<Vec<_>>(), ["Movie", "Series", "Audio"]);
        assert_eq!(params.list("genres", '|').collect::<Vec<_>>(), ["Rock & Roll", "Pop"]);
        assert!(params.includes("includeitemtypes", "audio"));
        assert_eq!((params.get("limit"), params.number::<usize>("limit").unwrap()), (None, None));
    }

    #[test]
    fn numbers_and_flags() {
        let params = params("a=5&b=x&c=True&d=0&e=maybe&f=-1");
        assert_eq!(params.number("a").unwrap(), Some(5usize));
        assert!(params.number::<usize>("b").is_err() && params.number::<usize>("f").is_err());
        assert_eq!(["c", "d", "e", "z"].map(|name| params.flag(name)), [Some(true), Some(false), None, None]);
    }

    #[test]
    fn unknown_ids_are_not_the_same_as_no_ids() {
        let movie = ItemId::Movie(1);
        assert_eq!(params("").ids("ids"), None);
        assert_eq!(params("ids=nonsense").ids("ids"), Some(vec![]));
        assert_eq!(params(&format!("Ids=x,{movie}")).ids("ids"), Some(vec![movie]));
        assert!(params("parentId=x").id("parentid").is_err());
    }

    #[test]
    fn bodies_have_no_case() {
        #[derive(Default, Deserialize, PartialEq, Debug)]
        #[serde(default)]
        struct Login {
            username: String,
            pw: String,
        }
        let want = Login { username: "a".into(), pw: "B".into() };
        for body in [r#"{"Username":"a","Pw":"B"}"#, r#"{"username":"a","pw":"B","App":{"X":[]}}"#] {
            assert_eq!(parse_body::<Login>(body.as_bytes()).unwrap(), want);
        }
        assert_eq!(parse_body::<Login>(b" ").unwrap(), Login::default());
        assert_eq!(parse_body::<Login>(b"{").unwrap_err().status, 400);
        assert_eq!(parse_body::<Login>(br#"{"Username":1}"#).unwrap_err().status, 400);
    }
}
