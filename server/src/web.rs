//! Serves the web interface: embedded in the binary, or from `--web-dir`.

use std::path::Path;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};

use crate::{
    error::{ApiError, ApiResult},
    paths,
    state::AppState,
    streaming,
};

mod assets {
    include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));
}

const INDEX: &str = "index.html";
/// Vite puts a content hash into every file name below `assets/`.
pub const IMMUTABLE: &str = "public, max-age=31536000, immutable";

pub fn is_fallback() -> bool {
    assets::IS_FALLBACK
}

fn embedded(path: &str) -> Option<&'static [u8]> {
    assets::ASSETS.binary_search_by(|(name, _)| (*name).cmp(path)).ok().map(|i| assets::ASSETS[i].1)
}

fn mime(path: &str) -> &'static str {
    match path.rsplit_once('.').map_or("", |(_, ext)| ext) {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

pub async fn serve(State(app): State<AppState>, uri: Uri, headers: HeaderMap) -> ApiResult<Response> {
    let path = uri.path().trim_start_matches('/');
    if path == "api" || path.starts_with("api/") {
        return Err(ApiError::not_found("Endpoint"));
    }
    let wanted = if path.is_empty() { INDEX } else { path };
    if let Some(response) = asset(&app, wanted, &headers).await? {
        return Ok(response);
    }
    // Client-side routes get the application shell, missing files a real 404.
    if wanted.rsplit('/').next().is_some_and(|name| name.contains('.')) {
        return Err(ApiError::not_found("File"));
    }
    asset(&app, INDEX, &headers).await?.ok_or_else(|| ApiError::not_found("Web interface"))
}

async fn asset(app: &AppState, path: &str, headers: &HeaderMap) -> ApiResult<Option<Response>> {
    let cache = if path.starts_with("assets/") { IMMUTABLE } else { "no-cache" };
    if let Some(dir) = &app.config.web_dir {
        return match paths::resolve_in_root(dir, Path::new(path)) {
            Ok(file) if file.is_file() => streaming::serve_file(&file, mime(path), cache, headers).await.map(Some),
            _ => Ok(None),
        };
    }
    Ok(embedded(path).map(|bytes| {
        (StatusCode::OK, [(header::CONTENT_TYPE, mime(path)), (header::CACHE_CONTROL, cache)], bytes).into_response()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_asset_can_be_found() {
        assert!(embedded(INDEX).is_some());
        for (name, bytes) in assets::ASSETS {
            assert_eq!(embedded(name).map(<[u8]>::len), Some(bytes.len()), "{name}");
        }
    }
}
