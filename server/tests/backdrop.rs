mod common;

use common::{JPEG, PNG, Server, str};
use reqwest::{Method, Response, header};
use serde_json::{Value, json};

impl Server {
    /// Fetches a URL the API handed out as the signed-in administrator.
    async fn fetch_as_admin(&self, url: &str) -> Response {
        self.http.get(format!("{}{url}", self.url)).bearer_auth(&self.token).send().await.unwrap()
    }

    async fn upload(&self, data: &[u8]) -> (u16, Value) {
        let response = self.request(Method::PUT, "/settings/backdrop").body(data.to_vec()).send().await.unwrap();
        let status = response.status().as_u16();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    /// Fetches a URL the API handed out, which already starts with `/api/v1`.
    async fn fetch(&self, url: &str, etag: Option<&str>) -> Response {
        let request = self.http.get(format!("{}{url}", self.url));
        let request = if let Some(etag) = etag { request.header(header::IF_NONE_MATCH, etag) } else { request };
        request.send().await.unwrap()
    }

    /// The background as administrators see it in the settings, and everybody else in the status.
    async fn background(&self) -> (Value, Value) {
        let settings = self.get("/settings").await;
        let status = self.get("/system/status").await;
        let pick = |v: &Value| json!([v["background_preset"], v["background_url"]]);
        assert_eq!(pick(&settings), pick(&status), "settings and status disagree");
        (settings["background_preset"].clone(), settings["background_url"].clone())
    }
}

#[tokio::test]
async fn presets_are_persisted_and_public() {
    let s = Server::new().await;
    assert_eq!(s.background().await, (json!("default"), Value::Null));
    for preset in ["ridge", "afterglow", "signal", "dunes", "tides", "default", "afterglow"] {
        let body = s.call(Method::PATCH, "/settings", Some(json!({ "background_preset": preset }))).await.1;
        assert_eq!((&body["background_preset"], &body["background_url"]), (&json!(preset), &Value::Null));
        assert_eq!(s.background().await, (json!(preset), Value::Null));
    }
    let stored = bopfin_server::settings::Settings::load(&s.app.db.conn().unwrap()).unwrap();
    assert_eq!(stored.background_preset, bopfin_server::settings::BackgroundPreset::Afterglow);

    // Other settings leave the background alone, and unknown presets are refused.
    s.call(Method::PATCH, "/settings", Some(json!({ "server_name": "Den" }))).await;
    assert_eq!(s.background().await.0, "afterglow");
    for bad in ["sunset", "Ridge", ""] {
        s.fails(Method::PATCH, "/settings", Some(json!({ "background_preset": bad })), 400, "bad_request").await;
    }

    // The login page sees the background before anybody signed in.
    let status: Value =
        s.http.get(format!("{}/api/v1/system/status", s.url)).send().await.unwrap().json().await.unwrap();
    assert_eq!(status["background_preset"], "afterglow");
}

#[tokio::test]
async fn custom_preset_needs_an_uploaded_image() {
    let s = Server::new().await;
    let custom = json!({ "background_preset": "custom" });
    s.fails(Method::PATCH, "/settings", Some(custom.clone()), 400, "bad_request").await;
    assert_eq!(s.background().await, (json!("default"), Value::Null));
    assert_eq!(s.fetch("/api/v1/system/backdrop", None).await.status(), 404);

    // Once uploaded, the image survives switching to a preset and back.
    s.upload(PNG).await;
    s.call(Method::PATCH, "/settings", Some(json!({ "background_preset": "ridge" }))).await;
    assert_eq!(s.background().await, (json!("ridge"), Value::Null));
    assert_eq!(s.fetch("/api/v1/system/backdrop", None).await.status(), 404);
    let (status, body) = s.call(Method::PATCH, "/settings", Some(custom.clone())).await;
    assert_eq!((status.as_u16(), &body["background_preset"]), (200, &json!("custom")));
    assert!(str(&body["background_url"]).starts_with("/api/v1/system/backdrop?v="));

    // Deleting it falls back to the default, and custom is refused again.
    s.delete("/settings/backdrop").await;
    s.fails(Method::PATCH, "/settings", Some(custom), 400, "bad_request").await;
}

#[tokio::test]
async fn backdrops_are_uploaded_served_and_deleted() {
    let s = Server::new().await;
    let (status, body) = s.upload(PNG).await;
    assert_eq!(status, 200, "{body}");
    let url = str(&body["background_url"]).to_owned();
    let hash = url.strip_prefix("/api/v1/system/backdrop?v=").unwrap().to_owned();
    assert_eq!((hash.len(), &body["background_preset"]), (64, &json!("custom")));
    assert_eq!(s.background().await, (json!("custom"), json!(url)));
    assert!(s.app.artwork.path(&hash).is_file());

    // Anybody may load it, without signing in, and cache it for good.
    let response = s.fetch(&url, None).await;
    assert_eq!(response.status(), 200);
    let headers = response.headers().clone();
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert_eq!(headers["cross-origin-resource-policy"], "same-origin");
    assert_eq!(headers[header::CONTENT_SECURITY_POLICY], "sandbox; default-src 'none'");
    assert_eq!(headers[header::CONTENT_LENGTH], PNG.len().to_string().as_str());
    assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
    let etag = headers[header::ETAG].to_str().unwrap().to_owned();
    assert_eq!(etag, format!("\"{hash}\""));
    assert_eq!(response.bytes().await.unwrap(), PNG);
    assert_eq!(s.fetch(&url, Some(&etag)).await.status(), 304);
    // A URL without the current version must be checked again.
    let unversioned = s.fetch("/api/v1/system/backdrop?v=stale", None).await;
    assert_eq!(unversioned.headers()[header::CACHE_CONTROL], "no-cache");

    // A new upload replaces it under a new URL; uploading it again changes nothing.
    let (_, body) = s.upload(JPEG).await;
    let jpeg_url = str(&body["background_url"]).to_owned();
    assert_ne!(jpeg_url, url);
    assert_eq!(s.upload(JPEG).await.1["background_url"], json!(jpeg_url));
    let response = s.fetch(&jpeg_url, None).await;
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(response.bytes().await.unwrap(), JPEG);

    // A scan's garbage collection keeps the backdrop.
    let jpeg_hash = jpeg_url.rsplit('=').next().unwrap();
    assert!(!s.app.artwork.path(&hash).is_file(), "the replaced image is removed at once");
    let mut conn = s.app.db.conn().unwrap();
    s.app.artwork.collect_garbage(&mut conn).unwrap();
    assert!(s.app.artwork.path(jpeg_hash).is_file());

    let response = s.request(Method::DELETE, "/settings/backdrop").send().await.unwrap();
    assert_eq!(response.status(), 204);
    assert_eq!(s.background().await, (json!("default"), Value::Null));
    assert_eq!(s.fetch(&jpeg_url, None).await.status(), 404);
    assert!(!s.app.artwork.path(jpeg_hash).is_file(), "the deleted image is removed at once");
    // Deleting twice is harmless.
    assert_eq!(s.request(Method::DELETE, "/settings/backdrop").send().await.unwrap().status(), 204);
}

#[tokio::test]
async fn webp_is_accepted() {
    let s = Server::new().await;
    let webp = b"RIFF\x1a\0\0\0WEBPVP8L\x0d\0\0\0\x2f\0\0\0\x10\x07\x10\x11\x11\x88\x88\xfe\x07\0";
    let (status, body) = s.upload(webp).await;
    assert_eq!(status, 200, "{body}");
    let response = s.fetch(str(&body["background_url"]), None).await;
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/webp");
}

#[tokio::test]
async fn only_images_from_admins_are_accepted() {
    let s = Server::new().await;
    let member = s.member().await;
    let as_member = |method: Method| {
        s.http.request(method, format!("{}/api/v1/settings/backdrop", s.url)).bearer_auth(&member.token)
    };
    let response = as_member(Method::PUT).body(PNG.to_vec()).send().await.unwrap();
    assert_eq!(response.status(), 403);
    assert_eq!(as_member(Method::DELETE).send().await.unwrap().status(), 403);
    let anonymous = s.http.put(format!("{}/api/v1/settings/backdrop", s.url)).body(PNG.to_vec());
    assert_eq!(anonymous.send().await.unwrap().status(), 401);

    let payloads: [&[u8]; 6] = [
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"/>",
        b"<!doctype html><script>alert(1)</script>",
        b"",
        b"GIF89a\x01\0\x01\0",
        b"RIFF\0\0\0\0WAVEfmt ",
        &PNG[..4],
    ];
    for data in payloads {
        let (status, body) = s.upload(data).await;
        assert_eq!((status, body["error"]["code"].as_str()), (400, Some("invalid_image")), "{body}");
    }
    assert_eq!(s.background().await, (json!("default"), Value::Null));

    // Anything above 8 MiB is refused before it is looked at.
    let mut huge = PNG.to_vec();
    huge.resize(8 * 1024 * 1024 + 1, 0);
    let (status, body) = s.upload(&huge).await;
    assert_eq!((status, body["error"]["code"].as_str()), (413, Some("payload_too_large")), "{body}");
    huge.truncate(8 * 1024 * 1024);
    assert_eq!(s.upload(&huge).await.0, 200);
}

#[tokio::test]
async fn inactive_upload_stays_visible_to_admins() {
    let s = Server::new().await;
    let (_, body) = s.upload(PNG).await;
    let hash = str(&body["background_url"]).rsplit('=').next().unwrap().to_owned();
    let custom_url = format!("/api/v1/settings/backdrop?v={hash}");
    assert_eq!(body["custom_background_url"], json!(custom_url));

    s.call(Method::PATCH, "/settings", Some(json!({ "background_preset": "ridge" }))).await;
    let settings = s.get("/settings").await;
    assert_eq!((&settings["background_preset"], &settings["background_url"]), (&json!("ridge"), &Value::Null));
    assert_eq!(
        (&settings["has_custom_background"], &settings["custom_background_url"]),
        (&json!(true), &json!(custom_url))
    );

    // Administrators still see the upload, to pick it again...
    let response = s.fetch_as_admin(&custom_url).await;
    assert_eq!(response.status(), 200);
    let headers = response.headers().clone();
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(headers[header::CACHE_CONTROL], "private, max-age=31536000, immutable");
    assert_eq!(headers[header::ETAG], format!("\"{hash}\"").as_str());
    assert_eq!(headers["cross-origin-resource-policy"], "same-origin");
    assert_eq!(headers[header::CONTENT_SECURITY_POLICY], "sandbox; default-src 'none'");
    assert_eq!(response.bytes().await.unwrap(), PNG);
    let ranged = s.http.get(format!("{}{custom_url}", s.url)).bearer_auth(&s.token).header(header::RANGE, "bytes=2-4");
    let ranged = ranged.send().await.unwrap();
    assert_eq!(ranged.status(), 206);
    assert_eq!(ranged.bytes().await.unwrap(), &PNG[2..5]);
    let stale = s.fetch_as_admin("/api/v1/settings/backdrop?v=stale").await;
    assert_eq!(stale.headers()[header::CACHE_CONTROL], "private, no-cache");

    // ...but nobody else does, signed in or not, while it is not the chosen background.
    assert_eq!(s.fetch(&custom_url, None).await.status(), 401);
    let member = s.member().await;
    assert_eq!(member.call(Method::GET, "/settings/backdrop", None).await.0, 403);
    assert_eq!(s.fetch("/api/v1/system/backdrop", None).await.status(), 404);
    assert_eq!(s.fetch(&format!("/api/v1/system/backdrop?v={hash}"), None).await.status(), 404);
}

#[tokio::test]
async fn deleting_an_upload_only_resets_its_own_preset() {
    let s = Server::new().await;
    let hash_of = |body: &Value| str(&body["custom_background_url"]).rsplit('=').next().unwrap().to_owned();

    // An upload that is not the chosen background goes, and the chosen preset stays.
    let png = hash_of(&s.upload(PNG).await.1);
    s.call(Method::PATCH, "/settings", Some(json!({ "background_preset": "ridge" }))).await;
    assert_eq!(s.request(Method::DELETE, "/settings/backdrop").send().await.unwrap().status(), 204);
    let settings = s.get("/settings").await;
    assert_eq!(settings["background_preset"], "ridge");
    assert_eq!((&settings["has_custom_background"], &settings["custom_background_url"]), (&json!(false), &Value::Null));
    assert!(!s.app.artwork.path(&png).is_file(), "the deleted image is removed at once");
    assert_eq!(s.fetch_as_admin(&format!("/api/v1/settings/backdrop?v={png}")).await.status(), 404);
    let stored = bopfin_server::settings::Settings::load(&s.app.db.conn().unwrap()).unwrap();
    assert_eq!(
        (stored.background_preset, stored.background_hash),
        (bopfin_server::settings::BackgroundPreset::Ridge, None)
    );

    // The chosen upload falls back to the default.
    let jpeg = hash_of(&s.upload(JPEG).await.1);
    assert_eq!(s.background().await.0, "custom");
    assert_eq!(s.request(Method::DELETE, "/settings/backdrop").send().await.unwrap().status(), 204);
    assert_eq!(s.background().await, (json!("default"), Value::Null));
    assert!(!s.app.artwork.path(&jpeg).is_file());

    // The same image can be uploaded again after it was removed.
    assert_eq!(hash_of(&s.upload(PNG).await.1), png);
    assert!(s.app.artwork.path(&png).is_file());
    assert_eq!(s.fetch_as_admin(&format!("/api/v1/settings/backdrop?v={png}")).await.status(), 200);
}

#[tokio::test]
async fn concurrent_uploads_deletes_and_collections_never_lose_the_image() {
    let s = Server::new().await;
    for round in 0..20 {
        let collect = {
            let app = s.app.clone();
            tokio::task::spawn_blocking(move || app.artwork.collect_garbage(&mut app.db.conn().unwrap()).unwrap())
        };
        let (upload, delete, collected) =
            tokio::join!(s.upload(PNG), s.request(Method::DELETE, "/settings/backdrop").send(), collect);
        assert_eq!((upload.0, delete.unwrap().status().as_u16()), (200, 204), "round {round}");
        collected.unwrap();
        let settings = s.get("/settings").await;
        if let Some(url) = settings["custom_background_url"].as_str() {
            assert_eq!(s.fetch_as_admin(url).await.status(), 200, "round {round}");
        }
    }
}
