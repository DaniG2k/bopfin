//! Extractors that report problems in the API's error format, and lenient query parsing.

use std::{fmt::Display, str::FromStr};

use axum::{
    Json, RequestPartsExt,
    body::Bytes,
    extract::{FromRequest, FromRequestParts, Path, Query, Request},
    http::{StatusCode, request::Parts},
};
use serde::{Deserialize, Deserializer, de::DeserializeOwned, de::Error as _};

use crate::{error::ApiError, models::Id};

/// JSON request body.
pub struct Body<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Body<T> {
    type Rejection = ApiError;
    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        match Json::<T>::from_request(request, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(err) if err.status() == StatusCode::UNPROCESSABLE_ENTITY => Err(ApiError::bad_request(err.body_text())),
            Err(err) => Err(ApiError::new(err.status(), "bad_request", err.body_text())),
        }
    }
}

/// The request body as it is, within the route's `DefaultBodyLimit`.
pub struct RawBody(pub Bytes);

impl<S: Send + Sync> FromRequest<S> for RawBody {
    type Rejection = ApiError;
    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        match Bytes::from_request(request, state).await {
            Ok(bytes) => Ok(Self(bytes)),
            Err(err) if err.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                Err(ApiError::new(err.status(), "payload_too_large", err.body_text()))
            }
            Err(err) => Err(ApiError::new(err.status(), "bad_request", err.body_text())),
        }
    }
}

/// JSON body that may be left out entirely.
pub struct OptionalBody<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned + Default> FromRequest<S> for OptionalBody<T> {
    type Rejection = ApiError;
    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        let RawBody(bytes) = RawBody::from_request(request, state).await?;
        if bytes.trim_ascii().is_empty() {
            return Ok(Self(T::default()));
        }
        serde_json::from_slice(&bytes).map(Self).map_err(|err| ApiError::bad_request(err.to_string()))
    }
}

/// Query string parameters.
pub struct Params<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned + 'static> FromRequestParts<S> for Params<T> {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        let Query(value) = parts.extract::<Query<T>>().await.map_err(|err| ApiError::bad_request(err.body_text()))?;
        Ok(Self(value))
    }
}

/// The `{id}` in a path. Anything that is not an id cannot exist, hence a 404.
pub struct PathId<T = Id>(pub T);

impl<S: Send + Sync, T: FromStr + Send> FromRequestParts<S> for PathId<T> {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        let missing = || ApiError::not_found("Item");
        let Path(params) = parts.extract::<Path<Vec<(String, String)>>>().await.map_err(|_| missing())?;
        let (_, id) = params.iter().find(|(name, _)| name == "id").ok_or_else(missing)?;
        id.parse().map(Self).map_err(|_| missing())
    }
}

/// `?year=` means the same as leaving `year` out.
pub fn blank<'de, D: Deserializer<'de>, T: FromStr<Err: Display>>(d: D) -> Result<Option<T>, D::Error> {
    match Option::<String>::deserialize(d)?.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(text) => text.parse().map(Some).map_err(D::Error::custom),
    }
}

/// `true`/`1`; everything else, including a missing value, is `false`.
pub fn flag<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(matches!(Option::<String>::deserialize(d)?.as_deref(), Some("true" | "1")))
}

pub const MAX_PAGE: usize = 500;

/// Page size and offset, both within sane limits.
pub fn range(limit: Option<usize>, offset: Option<usize>, default: usize) -> (usize, usize) {
    (limit.unwrap_or(default).clamp(1, MAX_PAGE), offset.unwrap_or(0).min(u32::MAX as usize))
}
