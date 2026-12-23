mod common;

use common::{PASSWORD, Server};
use reqwest::{Method, header};
use serde_json::{Value, json};

#[tokio::test]
async fn setup_login_logout() {
    let s = Server::bare().await;
    let status = s.get("/system/status").await;
    assert_eq!((&status["initialized"], &status["server_name"]), (&json!(false), &json!("Bopfin")));
    assert_eq!(status["counts"]["tracks"], 0);

    // Nothing is created unless the whole request is valid.
    let request = |password: &str, path: &str| {
        json!({ "username": "daniele", "password": password, "server_name": "Home Cinema",
                "libraries": [{ "name": "Movies", "kind": "movies", "path": path }] })
    };
    s.fails(Method::POST, "/setup", Some(request("short", "/")), 400, "bad_request").await;
    s.fails(Method::POST, "/setup", Some(request(PASSWORD, "/does/not/exist")), 400, "bad_request").await;
    s.fails(Method::POST, "/setup", Some(request(PASSWORD, "relative")), 400, "bad_request").await;
    assert_eq!(s.get("/system/status").await["initialized"], false);

    std::fs::create_dir(s.media()).unwrap();
    let request = request(PASSWORD, s.media().to_str().unwrap());
    let response = s.request(Method::POST, "/setup").json(&request).send().await.unwrap();
    assert_eq!(response.status(), 201);
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap().to_owned();
    for part in ["bopfin_session=", "HttpOnly", "SameSite=Lax", "Path=/"] {
        assert!(cookie.contains(part), "{cookie}");
    }
    let body: Value = response.json().await.unwrap();
    assert_eq!((&body["user"]["username"], &body["user"]["role"]), (&json!("daniele"), &json!("admin")));
    assert!(body["user"]["id"].is_string() && body["user"]["created_at"].is_string());
    assert_eq!(body["token"].as_str().unwrap().len(), 64);
    let status = s.get("/system/status").await;
    assert_eq!((&status["initialized"], &status["server_name"]), (&json!(true), &json!("Home Cinema")));
    assert_eq!(status["counts"]["libraries"], 1);
    s.fails(Method::POST, "/setup", Some(request.clone()), 409, "already_initialized").await;

    // Both kinds of credentials work, for a token from a fresh login.
    let login = |user: &str, password: &str| json!({ "username": user, "password": password });
    s.fails(Method::POST, "/auth/login", Some(login("daniele", "wrong password")), 401, "invalid_credentials").await;
    s.fails(Method::POST, "/auth/login", Some(login("nobody", PASSWORD)), 401, "invalid_credentials").await;
    let token = s.post("/auth/login", login("Daniele", PASSWORD)).await["token"].as_str().unwrap().to_owned();
    let me = |name, value: String| s.request(Method::GET, "/auth/me").header(name, value).send();
    let cookie = me(header::COOKIE, format!("x=1; bopfin_session={token}")).await.unwrap();
    assert_eq!(cookie.json::<Value>().await.unwrap()["user"]["username"], "daniele");
    assert_eq!(me(header::AUTHORIZATION, format!("Bearer {token}")).await.unwrap().status(), 200);

    // Only a hash of the token is stored.
    let conn = s.app.db.conn().unwrap();
    let stored: i64 =
        conn.query_row("SELECT count(*) FROM sessions WHERE token_hash = ?1", [&token], |r| r.get(0)).unwrap();
    assert_eq!(stored, 0);
    let hash: String = conn.query_row("SELECT password_hash FROM users", [], |r| r.get(0)).unwrap();
    assert!(hash.starts_with("$argon2id$"));

    let logout = s.request(Method::POST, "/auth/logout").bearer_auth(&token).send().await.unwrap();
    assert_eq!(logout.status(), 204);
    assert!(logout.headers()[header::SET_COOKIE].to_str().unwrap().contains("Max-Age=0"));
    assert_eq!(me(header::AUTHORIZATION, format!("Bearer {token}")).await.unwrap().status(), 401);
}

#[tokio::test]
async fn concurrent_setup_has_one_winner() {
    let s = Server::bare().await;
    let attempts = (0..6).map(|i| {
        let body = json!({ "username": format!("user{i}"), "password": PASSWORD });
        s.call(Method::POST, "/setup", Some(body))
    });
    let results = futures_util::future::join_all(attempts).await;
    assert_eq!(results.iter().filter(|(status, _)| *status == 201).count(), 1);
    assert_eq!(results.iter().filter(|(status, _)| *status == 409).count(), 5);
}

#[tokio::test]
async fn login_is_rate_limited() {
    let s = Server::new().await;
    let wrong = || Some(json!({ "username": "admin", "password": "wrong password" }));
    for _ in 0..10 {
        s.fails(Method::POST, "/auth/login", wrong(), 401, "invalid_credentials").await;
    }
    // Even the right password is refused now.
    let right = json!({ "username": "admin", "password": PASSWORD });
    let response = s.request(Method::POST, "/auth/login").json(&right).send().await.unwrap();
    assert_eq!(response.status(), 429);
    assert!(response.headers().contains_key(header::RETRY_AFTER));
    // A different client behind the local reverse proxy is not affected.
    let other = s.request(Method::POST, "/auth/login").header("x-forwarded-for", "1.1.1.1, 10.0.0.9").json(&right);
    assert_eq!(other.send().await.unwrap().status(), 200);
}

#[tokio::test]
async fn member_logins_do_not_reset_the_limit_for_others() {
    let s = Server::new().await;
    let guest = s.member().await;
    let login = |username: &str, password: &str| {
        let body = json!({ "username": username, "password": password });
        s.call(Method::POST, "/auth/login", Some(body))
    };
    for guess in 1..=10 {
        assert_eq!(login("admin", "wrong password").await.0, 401, "{guess}");
        // Own sign-ins work, but are no way to get more guesses.
        let expected = if guess < 10 { 200 } else { 429 };
        assert_eq!(login("guest", PASSWORD).await.0, expected, "{guess}");
    }
    assert_eq!(login("admin", PASSWORD).await.0, 429);
    assert_eq!(guest.call(Method::GET, "/auth/me", None).await.0, 200);
}

#[tokio::test]
async fn guesses_from_many_addresses_lock_the_account() {
    let s = Server::new().await;
    s.member().await;
    let login = |username: &str, password: &str, client: usize| {
        let body = json!({ "username": username, "password": password });
        s.request(Method::POST, "/auth/login").header("x-forwarded-for", format!("10.0.0.{client}")).json(&body).send()
    };
    for client in 0..30 {
        let username = if client % 2 == 0 { "admin" } else { "ADMIN" };
        assert_eq!(login(username, "wrong password", client).await.unwrap().status(), 401);
    }
    assert_eq!(login("admin", PASSWORD, 200).await.unwrap().status(), 429);
    assert_eq!(login("guest", PASSWORD, 200).await.unwrap().status(), 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn administrators_deleting_each_other_do_not_reopen_setup() {
    let s = Server::new().await;
    let rival = json!({ "username": "rival", "password": PASSWORD, "role": "admin" });
    let rival_id = s.post("/users", rival.clone()).await["user"]["id"].as_str().unwrap().to_owned();
    let own_id = s.get("/auth/me").await["user"]["id"].as_str().unwrap().to_owned();
    let rival_token = s.post("/auth/login", rival).await["token"].as_str().unwrap().to_owned();
    let delete = |token: &str, id: &str| {
        let request = s.http.delete(format!("{}/api/v1/users/{id}", s.url)).bearer_auth(token).send();
        tokio::spawn(async move { request.await.unwrap().status().as_u16() })
    };

    // Both requests get past the permission check, and then have to wait for this.
    let conn = s.app.db.conn().unwrap();
    conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    let requests = [delete(&s.token, &rival_id), delete(&rival_token, &own_id)];
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    conn.execute_batch("COMMIT").unwrap();
    let [a, b] = requests;
    let mut results = [a.await.unwrap(), b.await.unwrap()];
    results.sort_unstable();
    assert_eq!(results, [204, 409]);
    let admins: i64 = conn.query_row("SELECT count(*) FROM users WHERE role = 'admin'", [], |r| r.get(0)).unwrap();
    assert_eq!(admins, 1);

    // Not even a server that has lost all of its users can be taken over.
    conn.execute("DELETE FROM users", []).unwrap();
    assert_eq!(s.get("/system/status").await["initialized"], true);
    let setup = json!({ "username": "intruder", "password": PASSWORD });
    s.fails(Method::POST, "/setup", Some(setup), 409, "already_initialized").await;
}

#[cfg(unix)]
#[tokio::test]
async fn data_is_only_readable_by_its_owner() {
    use std::os::unix::fs::PermissionsExt;

    use bopfin_server::state::{AppState, Config};
    use clap::Parser;

    let s = Server::new().await;
    let data = s.dir.path().join("data");
    let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&data), 0o700);
    for file in ["bopfin.db", "bopfin.db-wal", "bopfin.db-shm"] {
        assert_eq!(mode(&data.join(file)), 0o600, "{file}");
    }

    // A folder somebody has prepared stays the way it is.
    let shared = s.dir.path().join("shared");
    std::fs::create_dir(&shared).unwrap();
    std::fs::set_permissions(&shared, PermissionsExt::from_mode(0o755)).unwrap();
    let config = Config::parse_from(["bopfin", "--data-dir", shared.to_str().unwrap()]);
    AppState::new(config).unwrap();
    assert_eq!((mode(&shared), mode(&shared.join("bopfin.db"))), (0o755, 0o600));
}

const ENDPOINTS: &[(&str, &str)] = &[
    ("POST", "/auth/logout"),
    ("GET", "/auth/me"),
    ("GET", "/users"),
    ("POST", "/users"),
    ("DELETE", "/users/1"),
    ("GET", "/libraries"),
    ("POST", "/libraries"),
    ("DELETE", "/libraries/1"),
    ("POST", "/libraries/scan"),
    ("GET", "/libraries/scan/status"),
    ("GET", "/settings"),
    ("PATCH", "/settings"),
    ("GET", "/settings/backdrop"),
    ("PUT", "/settings/backdrop"),
    ("DELETE", "/settings/backdrop"),
    ("PUT", "/settings/supporter"),
    ("DELETE", "/settings/supporter"),
    ("GET", "/filesystem/browse?path=/"),
    ("GET", "/cinema/home"),
    ("GET", "/movies"),
    ("GET", "/shows"),
    ("GET", "/shows/s1"),
    ("GET", "/media/1"),
    ("PUT", "/media/1/progress"),
    ("POST", "/media/1/favorite"),
    ("DELETE", "/media/1/favorite"),
    ("GET", "/stream/video/1"),
    ("POST", "/stream/hls/1/start"),
    ("GET", "/stream/hls/x/index.m3u8"),
    ("GET", "/stream/hls/x/seg_00000.ts"),
    ("DELETE", "/stream/hls/x"),
    ("POST", "/stream/airplay"),
    ("DELETE", "/stream/airplay/x"),
    ("GET", "/stream/subtitles/1/0.vtt"),
    ("GET", "/stream/audio/1"),
    ("GET", "/music/stats"),
    ("GET", "/music/tracks"),
    ("GET", "/music/albums"),
    ("GET", "/music/albums/1"),
    ("GET", "/music/artists"),
    ("GET", "/music/artists/1"),
    ("POST", "/music/shuffle"),
    ("GET", "/music/shuffle/shuf_x"),
    ("POST", "/music/shuffle/shuf_x/reshuffle"),
    ("POST", "/music/tracks/1/scrobble"),
    ("POST", "/music/tracks/1/favorite"),
    ("DELETE", "/music/tracks/1/favorite"),
    ("GET", "/playlists"),
    ("POST", "/playlists"),
    ("GET", "/playlists/1"),
    ("PATCH", "/playlists/1"),
    ("DELETE", "/playlists/1"),
    ("POST", "/playlists/1/items"),
    ("DELETE", "/playlists/1/items/1"),
    ("GET", "/search?q=x"),
    ("GET", "/art/poster/1"),
];

const ADMIN_ONLY: &[&str] = &[
    "GET /users",
    "POST /users",
    "DELETE /users/1",
    "POST /libraries",
    "DELETE /libraries/1",
    "POST /libraries/scan",
    "GET /settings",
    "PATCH /settings",
    "GET /settings/backdrop",
    "PUT /settings/backdrop",
    "DELETE /settings/backdrop",
    "PUT /settings/supporter",
    "DELETE /settings/supporter",
    "GET /filesystem/browse?path=/",
];

#[tokio::test]
async fn every_endpoint_checks_permissions() {
    let mut s = Server::new().await;
    let member = s.member().await.token;
    let admin = std::mem::take(&mut s.token);
    for (method, path) in ENDPOINTS {
        let method = Method::from_bytes(method.as_bytes()).unwrap();
        s.fails(method.clone(), path, None, 401, "unauthorized").await;
        s.token = "0".repeat(64);
        s.fails(method, path, None, 401, "unauthorized").await;
        s.token.clear();
    }
    s.token = member;
    for (method, path) in ENDPOINTS.iter().filter(|(_, path)| *path != "/auth/logout") {
        let (status, body) = s.call(Method::from_bytes(method.as_bytes()).unwrap(), path, None).await;
        let admin_only = ADMIN_ONLY.contains(&format!("{method} {path}").as_str());
        assert_eq!(status == 403, admin_only, "{method} {path}: {status} {body}");
        // The route exists: a wrong method or path would be 405 or "Endpoint not found".
        assert!(status != 405 && body["error"]["message"] != "Endpoint not found", "{method} {path}");
    }
    s.token = admin;
    s.fails(Method::GET, "/nope", None, 404, "not_found").await;
}

#[tokio::test]
async fn cross_site_requests_cannot_use_the_session_cookie() {
    let s = Server::new().await;
    let cookie = format!("bopfin_session={}", s.token);
    let with_cookie = |method: Method, path: &str, headers: &[(&str, &str)]| {
        let request = s.http.request(method, format!("{}/api/v1{path}", s.url)).header(header::COOKIE, &cookie);
        headers.iter().fold(request, |request, (name, value)| request.header(*name, *value))
    };
    let rename = json!({ "server_name": "Taken over" });
    let host = s.url.strip_prefix("http://").unwrap();
    let foreign: [&[(&str, &str)]; 4] = [
        &[("sec-fetch-site", "cross-site")],
        &[("sec-fetch-site", "same-site")],
        // A browser that sends `Origin`, but not `Sec-Fetch-Site`.
        &[("origin", "https://evil.example")],
        &[("origin", "null")],
    ];
    for headers in foreign {
        let response = with_cookie(Method::PATCH, "/settings", headers).json(&rename).send().await.unwrap();
        assert_eq!(response.status(), 403, "{headers:?}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["code"], "csrf_rejected", "{headers:?}");
        let logout = with_cookie(Method::POST, "/auth/logout", headers).send().await.unwrap();
        assert_eq!(logout.status(), 403, "{headers:?}");
        let upload = with_cookie(Method::PUT, "/settings/backdrop", headers).body(common::PNG.to_vec());
        assert_eq!(upload.send().await.unwrap().status(), 403, "{headers:?}");
        // Reading is harmless: what another site makes the browser load, it cannot read.
        let read = with_cookie(Method::GET, "/settings", headers).send().await.unwrap();
        assert_eq!(read.status(), 200, "{headers:?}");
    }
    assert_eq!(s.get("/settings").await["server_name"], "Test");
    assert_eq!(s.get("/settings").await["has_custom_background"], false);

    // The web interface itself, and clients other than browsers.
    let origin = format!("http://{host}");
    let own: [&[(&str, &str)]; 4] =
        [&[("sec-fetch-site", "same-origin")], &[("sec-fetch-site", "none")], &[("origin", &origin)], &[]];
    for headers in own {
        let response = with_cookie(Method::PATCH, "/settings", headers).json(&rename).send().await.unwrap();
        assert_eq!(response.status(), 200, "{headers:?}");
    }
    // A bearer token is never attached by the browser on its own.
    let bearer = s.request(Method::PATCH, "/settings").header("sec-fetch-site", "cross-site");
    assert_eq!(bearer.json(&json!({ "server_name": "Den" })).send().await.unwrap().status(), 200);
    assert_eq!(s.get("/settings").await["server_name"], "Den");
}

#[tokio::test]
async fn users_are_managed_by_admins() {
    let s = Server::new().await;
    let member = s.member().await;
    let users = s.get("/users").await;
    let id = users["users"][1]["id"].as_str().unwrap();
    assert_eq!(users["users"][1]["role"], "member");
    assert!(!users.to_string().contains("argon2"));
    let duplicate = json!({ "username": "GUEST", "password": PASSWORD, "role": "admin" });
    s.fails(Method::POST, "/users", Some(duplicate), 409, "username_taken").await;
    let bad_role = json!({ "username": "x", "password": PASSWORD, "role": "root" });
    s.fails(Method::POST, "/users", Some(bad_role), 400, "bad_request").await;

    let own_id = users["users"][0]["id"].as_str().unwrap();
    s.fails(Method::DELETE, &format!("/users/{own_id}"), None, 409, "cannot_delete_self").await;
    assert_eq!(member.call(Method::GET, "/auth/me", None).await.0, 200);
    s.delete(&format!("/users/{id}")).await;
    assert_eq!(member.call(Method::GET, "/auth/me", None).await.0, 401);
    s.fails(Method::DELETE, &format!("/users/{id}"), None, 404, "not_found").await;
}

#[tokio::test]
async fn settings_are_validated_and_persisted() {
    let s = Server::new().await;
    let settings = s.get("/settings").await;
    assert_eq!(
        settings,
        json!({ "server_name": "Test", "tmdb_api_key_set": false, "transcode_hw_accel": "auto", "max_transcode_jobs": 3,
                "background_preset": "default", "background_url": null,
                "has_custom_background": false, "custom_background_url": null, "online_metadata": true,
                "supporter": null })
    );
    let patch = json!({ "server_name": "Den", "tmdb_api_key": "secret", "transcode_hw_accel": "vaapi", "max_transcode_jobs": 5,
                        "online_metadata": false });
    let (status, body) = s.call(Method::PATCH, "/settings", Some(patch)).await;
    let want = json!({ "server_name": "Den", "tmdb_api_key_set": true, "transcode_hw_accel": "vaapi", "max_transcode_jobs": 5,
                       "background_preset": "default", "background_url": null,
                       "has_custom_background": false, "custom_background_url": null, "online_metadata": false,
                       "supporter": null });
    assert_eq!((status.as_u16(), &body), (200, &want));
    assert_eq!(s.get("/settings").await, want);
    for bad in
        [json!({ "max_transcode_jobs": 0 }), json!({ "transcode_hw_accel": "gpu" }), json!({ "server_name": " " })]
    {
        s.fails(Method::PATCH, "/settings", Some(bad), 400, "bad_request").await;
    }
    let stored = bopfin_server::settings::Settings::load(&s.app.db.conn().unwrap()).unwrap();
    assert_eq!((stored.server_name.as_str(), stored.tmdb_api_key.as_deref()), ("Den", Some("secret")));
    assert!(!stored.online_metadata);
    let (_, body) = s.call(Method::PATCH, "/settings", Some(json!({ "tmdb_api_key": "" }))).await;
    assert_eq!((&body["tmdb_api_key_set"], &body["server_name"]), (&json!(false), &json!("Den")));
}

#[tokio::test]
async fn web_interface_and_headers() {
    let s = Server::bare().await;
    let get = |path: &str| s.http.get(format!("{}{path}", s.url)).send();
    for path in ["/", "/movies/12", "/login"] {
        let page = get(path).await.unwrap();
        assert_eq!(page.status(), 200, "{path}");
        assert_eq!(page.headers()[header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert_eq!(page.headers()["x-content-type-options"], "nosniff");
        assert_eq!(page.headers()["x-frame-options"], "DENY");
        assert!(page.headers().contains_key("content-security-policy"));
        assert!(page.text().await.unwrap().contains("<title>"));
    }
    assert_eq!(get("/assets/missing.js").await.unwrap().status(), 404);
    let missing = get("/api/v2/x").await.unwrap();
    assert_eq!(missing.status(), 404);
    assert_eq!(missing.json::<Value>().await.unwrap()["error"]["code"], "not_found");
}

#[tokio::test]
async fn web_dir_replaces_the_embedded_interface() {
    let web = tempfile::tempdir().unwrap();
    std::fs::create_dir(web.path().join("dist")).unwrap();
    std::fs::write(web.path().join("dist/index.html"), "<title>custom</title>").unwrap();
    std::fs::write(web.path().join("secret.txt"), "secret").unwrap();
    let s = Server::with_args(&["--web-dir", web.path().join("dist").to_str().unwrap()]).await;
    let get = |path: &str| s.http.get(format!("{}{path}", s.url)).send();
    assert_eq!(get("/some/route").await.unwrap().text().await.unwrap(), "<title>custom</title>");
    assert_eq!(get("/..%2fsecret.txt").await.unwrap().status(), 404);
}
