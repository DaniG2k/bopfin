//! Scenarios from Jellyfin's HTTP suites (`Jellyfin.Server.Integration.Tests` and
//! `Jellyfin.Api.Tests`), replayed against a running server with Bopfin's own API.

mod common;

use common::{JPEG, Member, PASSWORD, PNG, Server, ffmpeg, find, has_ffmpeg, str, titles, wav};
use reqwest::{Method, header};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

const SRT: &str = "1\n00:00:01,000 --> 00:00:02,500\nBonjour\n";

/// Requests a path exactly as written: HTTP clients resolve `..` before sending anything.
async fn raw(s: &Server, path: &str) -> (u16, String) {
    let host = s.url.strip_prefix("http://").unwrap();
    let mut stream = TcpStream::connect(host).await.unwrap();
    let request = format!(
        "GET /api/v1{path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
        s.token
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await.unwrap();
    let response = String::from_utf8_lossy(&response).into_owned();
    (response.split(' ').nth(1).unwrap().parse().unwrap(), response)
}

async fn status(s: &Server, path: &str) -> u16 {
    s.send(path, &[]).await.status().as_u16()
}

async fn movie_titles(s: &Server) -> Vec<String> {
    let movies = s.get("/movies?sort=title").await;
    titles(&movies["items"]).into_iter().map(str::to_owned).collect()
}

async fn movie_id(s: &Server, title: &str) -> String {
    str(&find(&s.get("/movies").await["items"], title)["id"]).to_owned()
}

// --- StartupControllerTests -----------------------------------------------------------

#[tokio::test]
async fn setup_is_only_open_until_it_is_complete() {
    let mut s = Server::bare().await;
    assert_eq!(s.get("/system/status").await["initialized"], false);
    s.fails(Method::GET, "/movies", None, 401, "unauthorized").await;
    let setup = |name: &str| Some(json!({ "username": name, "password": PASSWORD }));
    for blank in ["", "   ", "\t"] {
        s.fails(Method::POST, "/setup", setup(blank), 400, "bad_request").await;
    }
    assert_eq!(s.get("/system/status").await["initialized"], false);

    let (created, body) = s.call(Method::POST, "/setup", setup("jellyfin")).await;
    assert_eq!((created.as_u16(), &body["user"]["role"]), (201, &json!("admin")));
    assert_eq!(s.get("/system/status").await["initialized"], true);

    // Neither a stranger nor the administrator can run it again.
    s.fails(Method::POST, "/setup", setup("intruder"), 409, "already_initialized").await;
    for path in ["/users", "/libraries", "/settings", "/movies", "/search?q=a", "/playlists", "/auth/me"] {
        s.fails(Method::GET, path, None, 401, "unauthorized").await;
    }
    s.token = str(&body["token"]).to_owned();
    s.fails(Method::POST, "/setup", setup("jellyfin"), 409, "already_initialized").await;
    assert_eq!(s.get("/users").await["users"].as_array().unwrap().len(), 1);
}

// --- UserControllerTests --------------------------------------------------------------

#[tokio::test]
async fn members_use_the_server_and_admins_run_it() {
    let s = Server::new().await;
    s.write("movies/Heat (1995).mkv", "x");
    let library = s.library("movies", "movies").await;
    let member = s.member().await;

    let path = s.media();
    let new_user = json!({ "username": "x", "password": PASSWORD, "role": "admin" });
    let users = s.get("/users").await;
    let admin_id = str(&find_user(&users, "admin")["id"]);
    for (method, path, body) in [
        (Method::POST, "/libraries".into(), Some(json!({ "name": "x", "kind": "movies", "path": path }))),
        (Method::DELETE, format!("/libraries/{library}"), None),
        (Method::POST, "/libraries/scan".into(), Some(json!({ "library_id": null }))),
        (Method::GET, "/settings".into(), None),
        (Method::PATCH, "/settings".into(), Some(json!({ "server_name": "Mine" }))),
        (Method::GET, "/users".into(), None),
        (Method::POST, "/users".into(), Some(new_user)),
        (Method::DELETE, format!("/users/{admin_id}"), None),
        (Method::GET, "/filesystem/browse?path=/".into(), None),
    ] {
        let (status, body) = member.call(method.clone(), &path, body).await;
        assert_eq!((status, &body["error"]["code"]), (403, &json!("forbidden")), "{method} {path}");
    }
    assert_eq!(s.get("/users").await, users);
    assert_eq!(s.get("/settings").await["server_name"], "Test");

    // Reading the list of libraries is part of the app everybody uses.
    for path in ["/libraries", "/movies", "/cinema/home", "/playlists", "/auth/me"] {
        assert_eq!(member.call(Method::GET, path, None).await.0, 200, "{path}");
    }
}

fn find_user<'a>(users: &'a Value, name: &str) -> &'a Value {
    users["users"].as_array().unwrap().iter().find(|u| u["username"] == name).unwrap()
}

#[tokio::test]
async fn users_are_created_signed_in_and_deleted() {
    let mut s = Server::new().await;
    let user = |name: &str| Some(json!({ "username": name, "password": PASSWORD, "role": "member" }));
    for invalid in ["", "  ", "a\u{0}b"] {
        s.fails(Method::POST, "/users", user(invalid), 400, "bad_request").await;
    }
    let (created, body) = s.call(Method::POST, "/users", user("Zoë Ranma")).await;
    assert_eq!(created, 201, "{body}");
    s.fails(Method::POST, "/users", user("zoë ranma"), 409, "username_taken").await;
    let users = s.get("/users").await;
    assert!(!users.to_string().to_lowercase().contains("password"), "{users}");

    // Names are case-insensitive, passwords are not.
    let login = |name: &str, password: &str| Some(json!({ "username": name, "password": password }));
    s.fails(Method::POST, "/auth/login", login("Zoë Ranma", &PASSWORD.to_uppercase()), 401, "invalid_credentials")
        .await;
    let session = s.post("/auth/login", login("zoë ranma", PASSWORD).unwrap()).await;
    assert_eq!(session["user"]["username"], "Zoë Ranma");

    let path = format!("/users/{}", str(&session["user"]["id"]));
    let admin = std::mem::take(&mut s.token);
    s.fails(Method::DELETE, &path, None, 401, "unauthorized").await;
    s.token = admin;
    for unknown in ["/users/4711", "/users/-1", "/users/abc", "/users/..%2f1"] {
        assert_eq!(s.call(Method::DELETE, unknown, None).await.0, 404, "{unknown}");
    }
    assert_eq!(s.call(Method::DELETE, &path, None).await.0, 204);
    s.token = str(&session["token"]).to_owned();
    s.fails(Method::GET, "/auth/me", None, 401, "unauthorized").await;
}

#[tokio::test]
async fn sessions_from_before_the_rename_stay_valid() {
    let s = Server::new().await;
    let me = |cookie: String| s.http.get(format!("{}/api/v1/auth/me", s.url)).header(header::COOKIE, cookie).send();
    let token = &s.token;
    for (cookie, status) in [
        (format!("bopfin_session={token}"), 200),
        (format!("sable_session={token}"), 200),
        // A stale cookie of either name does not hide the other one.
        (format!("bopfin_session=stale; sable_session={token}"), 200),
        (format!("sable_session=stale; bopfin_session={token}"), 200),
        (format!("other_session={token}"), 401),
        ("bopfin_session=; sable_session=".into(), 401),
    ] {
        assert_eq!(me(cookie.clone()).await.unwrap().status(), status, "{cookie}");
    }

    let post = |path: &str| {
        let request = s.http.post(format!("{}/api/v1{path}", s.url));
        request.header(header::COOKIE, format!("sable_session={token}"))
    };
    let set_cookies = |response: &reqwest::Response| -> Vec<String> {
        response.headers().get_all(header::SET_COOKIE).iter().map(|v| v.to_str().unwrap().to_owned()).collect()
    };
    let login = post("/auth/login").json(&json!({ "username": "admin", "password": PASSWORD })).send().await.unwrap();
    let set = set_cookies(&login);
    assert!(set[0].starts_with("bopfin_session=") && !set[0].starts_with("bopfin_session=;"), "{set:?}");
    assert!(set[1].starts_with("sable_session=;") && set[1].contains("Max-Age=0"), "{set:?}");

    let logout = post("/auth/logout").send().await.unwrap();
    assert_eq!(logout.status(), 204);
    assert!(set_cookies(&logout).iter().all(|cookie| cookie.contains("Max-Age=0")));
    assert_eq!(me(format!("sable_session={token}")).await.unwrap().status(), 401);
}

#[tokio::test]
async fn guessing_passwords_is_slowed_down() {
    let s = Server::new().await;
    let guess = |password: String| Some(json!({ "username": "admin", "password": password }));
    let attempts = (0..20).map(|i| s.call(Method::POST, "/auth/login", guess(format!("guess number {i}"))));
    // All at once, so that a limit checked after the password would let them through.
    let results = futures_util::future::join_all(attempts).await;
    let count = |status: u16| results.iter().filter(|(got, _)| got.as_u16() == status).count();
    assert_eq!((count(401), count(429)), (10, 10));
    s.fails(Method::POST, "/auth/login", guess(PASSWORD.into()), 429, "rate_limited").await;
    // Whoever is signed in already is not affected.
    assert_eq!(s.get("/auth/me").await["user"]["username"], "admin");
}

// --- LibraryStructureControllerTests --------------------------------------------------

#[tokio::test]
async fn invalid_libraries_are_rejected() {
    let s = Server::new().await;
    let file = s.write("file.mkv", "x");
    let media = s.media();
    let add = |name: &str, kind: &str, path: &str| Some(json!({ "name": name, "kind": kind, "path": path }));
    let media = media.to_str().unwrap();
    for body in [
        add("", "movies", media),
        add("  ", "movies", media),
        add("Movies", "books", media),
        add("Movies", "movies", ""),
        add("Movies", "movies", "/this/path/does/not/exist"),
        add("Movies", "movies", "../media"),
        add("Movies", "movies", file.to_str().unwrap()),
        Some(json!({})),
    ] {
        s.fails(Method::POST, "/libraries", body, 400, "bad_request").await;
    }
    assert_eq!(s.get("/libraries").await, json!({ "libraries": [] }));
    for unknown in ["/libraries/99", "/libraries/..", "/libraries/..%2f..%2fetc", "/libraries/%00"] {
        let (status, _) = s.call(Method::DELETE, unknown, None).await;
        assert!([404, 405].contains(&status.as_u16()), "{unknown}: {status}");
    }
}

#[tokio::test]
async fn unknown_items_are_not_found() {
    let s = Server::new().await;
    let progress = || Some(json!({ "position_sec": 1 }));
    for id in ["4711", "0", "-1", "00000000000000000000000000000000", "99999999999999999999", "s1", "%C2%BD"] {
        for (method, path, body) in [
            (Method::GET, format!("/media/{id}"), None),
            (Method::PUT, format!("/media/{id}/progress"), progress()),
            (Method::POST, format!("/media/{id}/favorite"), None),
            (Method::GET, format!("/shows/{id}"), None),
            (Method::GET, format!("/stream/video/{id}"), None),
            (Method::GET, format!("/stream/audio/{id}"), None),
            (Method::GET, format!("/stream/subtitles/{id}/0.vtt"), None),
            (Method::GET, format!("/art/poster/{id}"), None),
            (Method::GET, format!("/music/albums/{id}"), None),
            (Method::GET, format!("/music/artists/{id}"), None),
            (Method::GET, format!("/playlists/{id}"), None),
        ] {
            s.fails(method, &path, body, 404, "not_found").await;
        }
    }
}

// --- DotIgnoreLibraryRootTests --------------------------------------------------------

#[tokio::test]
async fn ignore_files_apply_from_the_library_root_down() {
    let s = Server::new().await;
    // Above the library: somebody else's business.
    s.write("nas/.ignore", "");
    s.write("nas/.nomedia", "");
    s.write("nas/movies/Heat (1995)/Heat (1995).mkv", "x");
    // An empty marker hides its folder with everything below.
    s.write("nas/movies/Hidden/.ignore", "");
    s.write("nas/movies/Hidden/Secret (2001).mkv", "x");
    s.write("nas/movies/Hidden/Deeper/Secret (2002).mkv", "x");
    s.write("nas/movies/Phone/.nomedia", "");
    s.write("nas/movies/Phone/Clip (2003).mp4", "x");
    // One with content is a list of patterns.
    s.write("nas/movies/Mixed/.ignore", "# unfinished\n*.draft.mkv\nRaw/\n");
    s.write("nas/movies/Mixed/Alien (1979).mkv", "x");
    s.write("nas/movies/Mixed/Aliens (1986).draft.mkv", "x");
    s.write("nas/movies/Mixed/Raw/Footage (2004).mkv", "x");
    s.library("movies", "nas/movies").await;
    assert_eq!(movie_titles(&s).await, ["Alien", "Heat"]);
    assert_eq!(s.get("/search?q=secret").await["movies"], json!([]));

    std::fs::remove_file(s.media().join("nas/movies/Phone/.nomedia")).unwrap();
    s.write("nas/movies/Heat (1995)/.ignore", "");
    s.rescan().await;
    assert_eq!(movie_titles(&s).await, ["Alien", "Clip"]);

    // Patterns in the root of the library reach every folder.
    s.write("nas/movies/.ignore", "Clip*\n");
    s.rescan().await;
    assert_eq!(movie_titles(&s).await, ["Alien"]);
}

#[tokio::test]
async fn a_marker_in_the_library_root_hides_the_library() {
    let s = Server::new().await;
    for (folder, marker) in [("a", ".ignore"), ("b", ".nomedia")] {
        s.write(&format!("{folder}/Heat (1995).mkv"), "x");
        s.write(&format!("{folder}/{marker}"), "");
        s.library("movies", folder).await;
        assert_eq!(movie_titles(&s).await, [""; 0], "{marker}");
    }
    std::fs::remove_file(s.media().join("b/.nomedia")).unwrap();
    s.rescan().await;
    assert_eq!(movie_titles(&s).await, ["Heat"]);
}

// --- EncodedQueryStringTest -----------------------------------------------------------

#[tokio::test]
async fn queries_may_contain_anything() {
    let s = Server::new().await;
    for name in [
        "Ranma ½ (1989).avi",
        "Tom & Jerry (1992).mkv",
        "Le Fabuleux Destin d'Amélie Poulain (2001).mp4",
        "100% Wolf (2020).ogm",
        "千と千尋の神隠し (2001).mkv",
    ] {
        s.write(&format!("movies/{name}"), "x");
    }
    s.library("movies", "movies").await;
    for (query, title) in [
        ("Ranma%20%C2%BD", "Ranma ½"),
        ("Ranma+%C2%BD", "Ranma ½"),
        ("ranma%20", "Ranma ½"),
        ("%C2%BD", "Ranma ½"),
        ("%72anma", "Ranma ½"),
        ("Tom%20%26%20Jerry", "Tom & Jerry"),
        ("d%27Am%C3%A9lie", "Le Fabuleux Destin d'Amélie Poulain"),
        ("amelie", "Le Fabuleux Destin d'Amélie Poulain"),
        ("100%25", "100% Wolf"),
        ("%E5%8D%83%E3%81%A8", "千と千尋の神隠し"),
    ] {
        let search = s.get(&format!("/search?q={query}&limit=20")).await;
        assert_eq!(titles(&search["movies"]), [title], "search {query}");
        let movies = s.get(&format!("/movies?q={query}")).await;
        assert_eq!((titles(&movies["items"]), &movies["total"]), (vec![title], &json!(1)), "movies {query}");
    }
    // Search syntax, SQL and broken encodings are nothing but text.
    for query in [
        "%22",
        "%22%22%22",
        "ranma%22%20OR%20%22tom",
        "title%3Aranma",
        "NOT",
        "AND%20OR",
        "NEAR(a%20b)",
        "(*)",
        "%27%20OR%201%3D1%20--",
        "a%00b",
        "%F0%9F%8E%AC",
    ] {
        assert_eq!(s.get(&format!("/search?q={query}")).await["movies"], json!([]), "{query}");
        assert_eq!(s.get(&format!("/movies?q={query}")).await["total"], 0, "{query}");
    }
    for query in ["%ZZ", "%", "%C2", "a&q=b"] {
        let (status, _) = raw(&s, &format!("/movies?q={query}")).await;
        assert!(status < 500, "{query}: {status}");
    }
}

// --- Media lifecycle (LibraryController, PlaystateController, UserLibraryController) ----

#[tokio::test]
async fn movies_from_scan_to_watched() {
    let s = Server::new().await;
    s.write("movies/Ranma ½ (1989).avi", "avi");
    s.write("movies/Nihao My Concubine (1992).ogm", "ogm");
    s.write("movies/Heat (1995)/Heat (1995).mp4", "mp4");
    s.write("movies/Heat (1995)/Heat (1995).fr.forced.srt", SRT);
    s.write("movies/Wrong Name (1900)/film.mkv", "mkv");
    s.write(
        "movies/Wrong Name (1900)/movie.nfo",
        "<movie><title>Alien</title><year>1979</year><plot>In space.</plot><genre>Horror</genre></movie>",
    );
    s.library("movies", "movies").await;
    assert_eq!(movie_titles(&s).await, ["Alien", "Heat", "Nihao My Concubine", "Ranma ½"]);

    for (title, mime) in [
        ("Ranma ½", "video/x-msvideo"),
        ("Nihao My Concubine", "video/ogg"),
        ("Heat", "video/mp4"),
        ("Alien", "video/x-matroska"),
    ] {
        let response = s.send(&format!("/stream/video/{}", movie_id(&s, title).await), &[("range", "bytes=1-")]).await;
        assert_eq!((response.status().as_u16(), response.headers()["content-type"].to_str().unwrap()), (206, mime));
        assert_eq!(response.headers()["content-range"], "bytes 1-2/3", "{title}");
    }

    // The NFO file wins over the name.
    let alien = s.get(&format!("/media/{}", movie_id(&s, "Alien").await)).await["item"].clone();
    assert_eq!((&alien["year"], &alien["overview"]), (&json!(1979), &json!("In space.")));
    assert_eq!(alien["genres"], json!(["Horror"]));

    let id = movie_id(&s, "Heat").await;
    let streams = s.get(&format!("/media/{id}")).await["streams"].clone();
    let track = &streams[0];
    assert_eq!(
        (&track["kind"], &track["language"], &track["title"]),
        (&json!("subtitle"), &json!("fr"), &json!("Forced"))
    );
    let vtt = s.send(&format!("/stream/subtitles/{id}/{}.vtt", track["index"]), &[]).await;
    assert_eq!(vtt.headers()["content-type"], "text/vtt; charset=utf-8");
    assert_eq!(vtt.text().await.unwrap(), "WEBVTT\n\n00:00:01.000 --> 00:00:02.500\nBonjour\n\n");

    // Resume where one left off, per user.
    let member = s.member().await;
    let state = async |who: Option<&Member<'_>>| {
        let path = format!("/media/{id}");
        let body = match who {
            Some(member) => member.call(Method::GET, &path, None).await.1,
            None => s.get(&path).await,
        };
        let item = &body["item"];
        (item["progress_sec"].as_f64().unwrap(), item["completed"] == true, item["favorite"] == true)
    };
    let progress = format!("/media/{id}/progress");
    s.put(&progress, json!({ "position_sec": 600.5, "duration_sec": 6000 })).await;
    assert_eq!(state(None).await, (600.5, false, false));
    assert_eq!(state(Some(&member)).await, (0.0, false, false));
    assert_eq!(titles(&s.get("/cinema/home").await["continue_watching"]), ["Heat"]);

    s.put(&progress, json!({ "position_sec": 6000, "duration_sec": 6000, "completed": true })).await;
    assert!(state(None).await.1);
    assert_eq!(s.get("/cinema/home").await["continue_watching"], json!([]));
    s.put(&progress, json!({ "position_sec": 0, "completed": false })).await;
    assert_eq!(state(None).await, (0.0, false, false));
    for bad in [json!({ "position_sec": -1 }), json!({ "position_sec": "x" }), json!({})] {
        s.fails(Method::PUT, &progress, Some(bad), 400, "bad_request").await;
    }

    let favorite = format!("/media/{id}/favorite");
    for _ in 0..2 {
        assert_eq!(s.call(Method::POST, &favorite, None).await.0, 204);
    }
    assert!(state(None).await.2 && !state(Some(&member)).await.2);
    assert_eq!(titles(&s.get("/cinema/home").await["favorites"]), ["Heat"]);
    s.delete(&favorite).await;
    assert!(!state(None).await.2);
}

#[tokio::test]
async fn episodes_are_numbered_however_they_are_named() {
    let s = Server::new().await;
    for file in [
        "Ranma ½ (1989)/Specials/Ranma ½ S00E01.avi",
        "Ranma ½ (1989)/Season 1/Ranma ½ - S01E01-E02 - Here's Ranma.ogm",
        "Ranma ½ (1989)/Season 1/Ranma ½ - 1x03.mkv",
        "Ranma ½ (1989)/Season 2/04 - Ranma Gets Weak.mp4",
        "Ranma ½ (1989)/Season 2/Ranma ½ - S02E04.en.srt",
    ] {
        s.write(&format!("tv/{file}"), SRT);
    }
    s.library("tv", "tv").await;
    let shows = s.get("/shows").await;
    assert_eq!((titles(&shows["items"]), &shows["items"][0]["year"]), (vec!["Ranma ½"], &json!(1989)));
    let show = s.get(&format!("/shows/{}", str(&shows["items"][0]["id"]))).await;
    let mut numbers = Vec::new();
    for season in show["seasons"].as_array().unwrap() {
        for episode in season["episodes"].as_array().unwrap() {
            numbers.push((season["season_number"].as_i64().unwrap(), episode["episode_number"].as_i64().unwrap()));
        }
    }
    assert_eq!(numbers, [(0, 1), (1, 1), (1, 3), (2, 4)]);
}

// --- PlaylistsControllerTests ---------------------------------------------------------

#[tokio::test]
async fn playlists_are_edited_and_shuffled() {
    let s = Server::new().await;
    for i in 1..=12 {
        s.write(&format!("music/Artist {}/Album/{i:02} - Song {i}.wav", i % 3), wav());
    }
    s.library("music", "music").await;
    let tracks = s.get("/music/tracks?sort=title").await;
    let ids: Vec<&str> = tracks["items"].as_array().unwrap().iter().map(|t| str(&t["id"])).collect();
    assert_eq!(ids.len(), 12);
    let first = s.send(&format!("/stream/audio/{}", ids[0]), &[]).await;
    assert_eq!(first.headers()["content-type"], "audio/wav");

    s.fails(Method::POST, "/playlists", Some(json!({ "name": " " })), 400, "bad_request").await;
    let created = s.post("/playlists", json!({ "name": "Ranma ½ & friends", "description": "Mix" })).await;
    let path = format!("/playlists/{}", str(&created["playlist"]["id"]));
    s.post(&format!("{path}/items"), json!({ "track_ids": &ids[..8] })).await;
    let order = async || -> Vec<String> {
        let body = s.get(&path).await;
        assert_eq!(body["playlist"]["track_count"], body["tracks"].as_array().unwrap().len());
        body["tracks"].as_array().unwrap().iter().map(|t| str(&t["id"]).to_owned()).collect()
    };
    assert_eq!(order().await, ids[..8]);
    s.delete(&format!("{path}/items/{}", ids[0])).await;
    assert_eq!(order().await, ids[1..8]);
    let (renamed, _) = s.call(Method::PATCH, &path, Some(json!({ "name": "Renamed", "description": null }))).await;
    assert!(renamed.is_success());
    assert_eq!(s.get("/playlists").await["playlists"][0]["name"], "Renamed");

    let mut want: Vec<&str> = ids[1..8].to_vec();
    want.sort_unstable();
    for mode in ["uniform", "smart"] {
        let shuffle = json!({ "mode": mode, "playlist_id": created["playlist"]["id"], "limit": 100 });
        let deck = s.post("/music/shuffle", shuffle).await;
        assert_eq!((&deck["mode"], &deck["total_tracks"]), (&json!(mode), &json!(7)));
        let mut got: Vec<&str> = deck["tracks"].as_array().unwrap().iter().map(|t| str(&t["id"])).collect();
        got.sort_unstable();
        assert_eq!(got, want, "{mode}");
    }
    // Other people's playlists do not exist.
    let member = s.member().await;
    assert_eq!(member.call(Method::GET, &path, None).await.0, 404);
    assert_eq!(member.call(Method::DELETE, &path, None).await.0, 404);
    assert_eq!(s.call(Method::DELETE, &path, None).await.0, 204);
    s.fails(Method::GET, &path, None, 404, "not_found").await;
    assert_eq!(s.get("/music/tracks").await["total"], 12);
}

// --- Hardening ------------------------------------------------------------------------

#[tokio::test]
async fn paths_cannot_be_traversed() {
    let s = Server::new().await;
    s.write("movies/Heat (1995)/Heat (1995).mkv", "x");
    s.write("movies/Heat (1995)/Heat (1995).srt", SRT);
    s.write("movies/Heat (1995)/poster.jpg", JPEG);
    s.library("movies", "movies").await;
    let id = movie_id(&s, "Heat").await;
    for attack in [
        "../../../../etc/passwd",
        "..%2f..%2f..%2f..%2fetc%2fpasswd",
        "%2e%2e/%2e%2e/%2e%2e/etc/passwd",
        "%252e%252e%252fetc%252fpasswd",
        "..%5c..%5cetc%5cpasswd",
        "/etc/passwd",
        "%2fetc%2fpasswd",
        "....//....//etc/passwd",
        "%00",
    ] {
        for endpoint in [
            "/stream/video/".to_owned(),
            "/stream/audio/".to_owned(),
            format!("/stream/subtitles/{id}/"),
            "/art/poster/".to_owned(),
            "/art/".to_owned(),
        ] {
            let path = format!("{endpoint}{attack}");
            let (status, response) = raw(&s, &path).await;
            assert_eq!(status, 404, "{path}");
            assert!(!response.contains("root:"), "{path}");
        }
    }
    // The helper itself works, and so do the real paths.
    assert_eq!(raw(&s, &format!("/stream/subtitles/{id}/0.vtt")).await.0, 200);
    assert_eq!(raw(&s, &format!("/art/poster/{id}")).await.0, 200);
}

#[cfg(unix)]
#[tokio::test]
async fn links_do_not_lead_out_of_the_library() {
    use std::os::unix::fs::symlink;

    let s = Server::new().await;
    let outside = s.dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let secret_image = [PNG, b"top secret"].concat();
    for (name, content) in
        [("film.mkv", b"top secret".as_slice()), ("film.srt", SRT.as_bytes()), ("film.png", &secret_image)]
    {
        std::fs::write(outside.join(name), content).unwrap();
    }
    let video = s.write("movies/Heat (1995)/Heat (1995).mkv", "x");
    let subtitle = s.write("movies/Heat (1995)/Heat (1995).srt", SRT);
    let poster = s.write("movies/Heat (1995)/poster.png", PNG);
    // Links that are there from the start are not even listed.
    symlink(outside.join("film.mkv"), s.media().join("movies/Linked (2000).mkv")).unwrap();
    symlink(&outside, s.media().join("movies/Linked folder")).unwrap();
    s.library("movies", "movies").await;
    assert_eq!(movie_titles(&s).await, ["Heat"]);
    let id = movie_id(&s, "Heat").await;
    let urls = [format!("/stream/video/{id}"), format!("/stream/subtitles/{id}/0.vtt"), format!("/art/poster/{id}")];
    for url in &urls {
        assert_eq!(status(&s, url).await, 200, "{url}");
    }

    // Links that replace a known file are not followed.
    for (path, target) in [(&video, "film.mkv"), (&subtitle, "film.srt"), (&poster, "film.png")] {
        std::fs::remove_file(path).unwrap();
        symlink(outside.join(target), path).unwrap();
    }
    for url in &urls[..2] {
        assert_eq!(status(&s, url).await, 404, "{url}");
    }
    let secret = |bytes: &[u8]| bytes.windows(10).any(|w| w == b"top secret");
    assert!(!secret(&s.send(&urls[2], &[]).await.bytes().await.unwrap()));
    s.rescan().await;
    for url in &urls {
        assert!(!secret(&s.send(url, &[]).await.bytes().await.unwrap()), "{url}");
    }
}

/// `DynamicHlsControllerTests` and `HlsSegmentControllerTests`.
#[tokio::test(flavor = "multi_thread")]
async fn hls_sessions_only_serve_their_own_segments() {
    let s = Server::new().await;
    for segment in ["index.m3u8", "seg_00000.ts", "..%2fetc%2fpasswd"] {
        assert_eq!(status(&s, &format!("/stream/hls/unknown/{segment}")).await, 404, "{segment}");
    }
    if !has_ffmpeg() {
        return;
    }
    let source = s.media().join("movies/Heat (1995).mkv");
    let input =
        ["-f", "lavfi", "-i", "testsrc=size=320x240:rate=10:duration=3", "-c:v", "libx264", "-pix_fmt", "yuv420p"];
    ffmpeg(&input, &source);
    s.library("movies", "movies").await;
    let id = movie_id(&s, "Heat").await;
    let started = s.post(&format!("/stream/hls/{id}/start"), json!({ "quality": "original" })).await;
    let session = str(&started["session_id"]);
    assert_eq!(status(&s, &format!("/stream/hls/{session}/seg_00000.ts")).await, 200);

    // A folder next to the session's whose name starts the same.
    let transcodes = s.dir.path().join("data/transcodes");
    let sibling = format!("{session}-other");
    std::fs::create_dir_all(transcodes.join(&sibling)).unwrap();
    std::fs::write(transcodes.join(&sibling).join("seg_00000.ts"), "top secret").unwrap();
    for attack in [
        "../etc/passwd",
        "..%2fetc%2fpasswd",
        "../../../../etc/passwd",
        "..%2f..%2f..%2f..%2fetc%2fpasswd",
        "subdir/../../etc/passwd",
        "subdir%2f..%2f..%2fbopfin.db",
        "%2fetc%2fpasswd",
        &format!("..%2f{sibling}%2fseg_00000.ts"),
        &format!("../{sibling}/seg_00000.ts"),
        "..%5cseg_00000.ts",
        "seg_00000.ts%00",
        "seg_00000.ts%2f",
        "seg_00000.TS",
        "seg_0000a.ts",
        "seg_-0001.ts",
        ".",
        "",
    ] {
        let (status, response) = raw(&s, &format!("/stream/hls/{session}/{attack}")).await;
        assert_eq!(status, 404, "{attack}");
        assert!(!response.contains("top secret") && !response.contains("root:"), "{attack}");
    }
    assert_eq!(status(&s, &format!("/stream/hls/{sibling}/seg_00000.ts")).await, 404);
    assert_eq!(s.call(Method::DELETE, &format!("/stream/hls/{session}"), None).await.0, 204);
}

#[tokio::test]
async fn every_response_has_security_headers() {
    let mut s = Server::new().await;
    s.write("movies/Heat (1995).mp4", "x");
    s.library("movies", "movies").await;
    let video = format!("/stream/video/{}", movie_id(&s, "Heat").await);
    let check = async |s: &Server, path: &str, status: u16, range: &str| {
        let response = s.send(path, &[("range", range)]).await;
        assert_eq!(response.status(), status, "{path}");
        for (name, value) in
            [("x-content-type-options", "nosniff"), ("x-frame-options", "DENY"), ("referrer-policy", "same-origin")]
        {
            assert_eq!(response.headers()[name], value, "{path}");
        }
        assert!(response.headers()["content-security-policy"].to_str().unwrap().contains("frame-ancestors 'none'"));
    };
    check(&s, "/system/status", 200, "").await;
    check(&s, "/movies", 200, "").await;
    check(&s, "/nope", 404, "").await;
    check(&s, &video, 206, "bytes=0-0").await;
    check(&s, &video, 416, "bytes=9-").await;
    s.token.clear();
    check(&s, "/movies", 401, "").await;
}
