mod common;

use common::{Server, ffmpeg, has_ffmpeg, str, wav};
#[cfg(unix)]
use common::{fake_ffmpeg, script};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

async fn with_movie(content: &[u8]) -> (Server, String) {
    let s = Server::new().await;
    s.write("movies/Film (2001).mp4", content);
    s.library("movies", "movies").await;
    let id = str(&s.get("/movies").await["items"][0]["id"]).to_owned();
    (s, id)
}

#[tokio::test]
async fn video_supports_ranges() {
    let content: Vec<u8> = (0..600_000u32).map(|i| (i % 251) as u8).collect();
    let (s, id) = with_movie(&content).await;
    let url = format!("/stream/video/{id}");
    let full = s.send(&url, &[]).await;
    assert_eq!(full.status(), 200);
    let headers = full.headers().clone();
    assert_eq!(headers["content-type"], "video/mp4");
    assert_eq!(headers["accept-ranges"], "bytes");
    assert_eq!(headers["content-length"], "600000");
    assert_eq!(full.bytes().await.unwrap(), content);

    for (range, start, end) in [
        ("bytes=0-", 0, 599_999),
        ("bytes=100-199", 100, 199),
        ("bytes=-500", 599_500, 599_999),
        ("bytes=300000-9999999", 300_000, 599_999),
    ] {
        let part = s.send(&url, &[("range", range)]).await;
        assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT, "{range}");
        assert_eq!(part.headers()["content-range"], format!("bytes {start}-{end}/600000"));
        assert_eq!(part.headers()["content-length"], (end - start + 1).to_string());
        assert_eq!(part.bytes().await.unwrap(), content[start..=end]);
    }
    let beyond = s.send(&url, &[("range", "bytes=600000-")]).await;
    assert_eq!(beyond.status(), 416);
    assert_eq!(beyond.headers()["content-range"], "bytes */600000");

    let etag = headers["etag"].to_str().unwrap();
    let modified = headers["last-modified"].to_str().unwrap();
    assert_eq!(s.send(&url, &[("if-none-match", etag)]).await.status(), 304);
    assert_eq!(s.send(&url, &[("if-modified-since", modified)]).await.status(), 304);
    assert_eq!(s.send(&url, &[("range", "bytes=0-9"), ("if-range", etag)]).await.status(), 206);
    assert_eq!(s.send(&url, &[("range", "bytes=0-9"), ("if-range", "\"old\"")]).await.status(), 200);
    let head = s.request(Method::HEAD, &url).send().await.unwrap();
    assert_eq!((head.status().as_u16(), &head.headers()["content-length"]), (200, &"600000".parse().unwrap()));
    assert!(head.bytes().await.unwrap().is_empty());
    // Media elements authenticate with the cookie.
    let cookie = format!("{}={}", bopfin_server::auth::COOKIE, s.token);
    let request = s.http.get(format!("{}/api/v1{url}", s.url)).header("cookie", cookie);
    assert_eq!(request.send().await.unwrap().status(), 200);
}

#[tokio::test]
async fn files_outside_of_the_library_are_never_served() {
    let (s, id) = with_movie(b"film").await;
    let url = format!("/stream/video/{id}");
    std::fs::write(s.dir.path().join("secret.mp4"), "secret").unwrap();
    let conn = s.app.db.conn().unwrap();
    let absolute = s.dir.path().join("secret.mp4");
    // Even a manipulated database does not open a way out.
    for path in ["../../secret.mp4", absolute.to_str().unwrap(), "x/../../../secret.mp4", "."] {
        conn.execute("UPDATE media_items SET path = ?1", [path]).unwrap();
        assert_eq!(s.send(&url, &[]).await.status(), 404, "{path}");
    }
    #[cfg(unix)]
    {
        let link = s.media().join("movies/link.mp4");
        std::os::unix::fs::symlink(&absolute, &link).unwrap();
        conn.execute("UPDATE media_items SET path = 'link.mp4'", []).unwrap();
        assert_eq!(s.send(&url, &[]).await.status(), 404);
        // The scanner does not pick it up either.
        s.rescan().await;
        assert_eq!(s.get("/movies").await["total"], 1);
    }
    for path in ["/stream/video/..%2f..%2fsecret.mp4", "/stream/video/-1", "/stream/video/99", "/stream/audio/1"] {
        assert_eq!(s.send(path, &[]).await.status(), 404, "{path}");
    }
}

#[tokio::test]
async fn sidecar_subtitles_become_webvtt() {
    let s = Server::new().await;
    s.write("movies/Film (2001)/Film (2001).mkv", "x");
    s.write("movies/Film (2001)/Film (2001).en.srt", "1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Hi</i>\r\n");
    s.write("movies/Film (2001)/Film (2001).de.vtt", "WEBVTT\n\n00:01.000 --> 00:02.000\nHallo\n");
    s.write(
        "movies/Film (2001)/Film (2001).ja.ass",
        "[Events]\nFormat: Start, End, Text\nDialogue: 0:00:01.00,0:00:02.00,{\\b1}こんにちは\n",
    );
    s.write("movies/Film (2001)/Film (2001).ssa", "[Events]\nFormat: Start, End, Text\n");
    s.write("movies/Film (2001)/Subs/3_French.srt", "1\n00:00:01,000 --> 00:00:02,000\nSalut\n");
    s.library("movies", "movies").await;
    let id = str(&s.get("/movies").await["items"][0]["id"]).to_owned();
    let streams = s.get(&format!("/media/{id}")).await["streams"].clone();
    assert_eq!(streams.as_array().unwrap().len(), 5);
    let fetch = |language: &str| {
        let track = streams.as_array().unwrap().iter().find(|t| t["language"] == language).unwrap();
        assert_eq!((&track["external"], &track["kind"]), (&json!(true), &json!("subtitle")));
        let path = format!("/stream/subtitles/{id}/{}.vtt", track["index"]);
        let s = &s;
        async move {
            let response = s.send(&path, &[]).await;
            assert_eq!(response.headers()["content-type"], "text/vtt; charset=utf-8");
            response.text().await.unwrap()
        }
    };
    assert_eq!(fetch("en").await, "WEBVTT\n\n00:00:01.000 --> 00:00:02.500\n<i>Hi</i>\n\n");
    assert!(fetch("de").await.contains("Hallo"));
    assert!(fetch("ja").await.ends_with("00:00:01.000 --> 00:00:02.000\n<b>こんにちは</b>\n\n"));
    assert!(fetch("fr").await.contains("Salut"));
    for path in ["99.vtt", "0", "0.srt", "..%2f0.vtt"] {
        assert_eq!(s.send(&format!("/stream/subtitles/{id}/{path}"), &[]).await.status(), 404, "{path}");
    }
}

#[tokio::test]
async fn audio_streams_directly_and_converted() {
    let s = Server::new().await;
    s.write("music/A/B/01 - Song.wav", wav());
    s.library("music", "music").await;
    let id = str(&s.get("/music/tracks").await["items"][0]["id"]).to_owned();
    let direct = s.send(&format!("/stream/audio/{id}?transcode=none"), &[("range", "bytes=0-3")]).await;
    assert_eq!((direct.status().as_u16(), &direct.headers()["content-type"]), (206, &"audio/wav".parse().unwrap()));
    assert_eq!(direct.bytes().await.unwrap(), "RIFF");
    assert_eq!(s.send(&format!("/stream/audio/{id}?transcode=mp3"), &[]).await.status(), 400);
    if !has_ffmpeg() {
        return;
    }
    let opus = s.send(&format!("/stream/audio/{id}?transcode=opus&bitrate=128"), &[("range", "bytes=0-")]).await;
    assert_eq!(opus.status(), 200);
    assert!(opus.headers()["content-type"].to_str().unwrap().starts_with("audio/ogg"));
    assert!(opus.bytes().await.unwrap().starts_with(b"OggS"));
    let aac = s.send(&format!("/stream/audio/{id}?transcode=aac&bitrate=192"), &[]).await;
    assert_eq!(aac.headers()["content-type"], "audio/aac");
    assert_eq!(aac.bytes().await.unwrap()[0], 0xFF);
}

#[tokio::test]
async fn missing_ffmpeg_only_disables_transcoding() {
    let s = Server::with_args(&["--ffmpeg", "/nope/ffmpeg", "--ffprobe", "/nope/ffprobe"]).await.ready().await;
    assert_eq!(s.get("/system/status").await["ffmpeg_available"], false);
    s.write("movies/Film (2001).mp4", "x");
    s.library("movies", "movies").await;
    s.write("music/01 - Song.wav", wav());
    s.library("music", "music").await;
    assert_eq!(s.send("/stream/video/1", &[]).await.status(), 200);
    s.fails(Method::POST, "/stream/hls/1/start", None, 503, "ffmpeg_unavailable").await;
    s.fails(Method::GET, "/stream/audio/1?transcode=opus", None, 503, "ffmpeg_unavailable").await;
}

// --- AirPlay ------------------------------------------------------------------------

/// Fetches a link the way a receiver does: without a cookie or token.
async fn receive(s: &Server, url: &str) -> reqwest::Response {
    s.http.get(format!("{}{url}", s.url)).header("range", "bytes=2-5").send().await.unwrap()
}

#[tokio::test]
async fn airplay_links_open_one_video_and_nothing_else() {
    let (s, id) = with_movie(b"0123456789").await;
    let created = s.request(Method::POST, "/stream/airplay").json(&json!({ "media_id": id })).send().await.unwrap();
    assert_eq!((created.status(), &created.headers()["cache-control"]), (StatusCode::OK, &"no-store".parse().unwrap()));
    let link: Value = created.json().await.unwrap();
    let (url, token) = (str(&link["url"]), str(&link["token"]));
    assert!(!url.contains(&s.token) && url == format!("/api/v1/stream/airplay/{token}/video"), "{url}");

    let response = receive(&s, url).await;
    assert_eq!(
        (response.status(), &response.headers()["content-type"]),
        (StatusCode::PARTIAL_CONTENT, &"video/mp4".parse().unwrap())
    );
    // The URL is a credential, so nothing on the way may keep what it leads to.
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert_eq!(response.headers()["content-length"], "4");
    assert_eq!(response.text().await.unwrap(), "2345");
    assert_eq!(s.send(&format!("/stream/video/{id}"), &[]).await.headers()["cache-control"], "private, no-cache");
    // A link is no way to sign in, neither for other files nor for the rest of the API.
    for path in [format!("stream/airplay/{token}/index.m3u8"), format!("stream/airplay/{}/video", "0".repeat(64))] {
        assert_eq!(receive(&s, &format!("/api/v1/{path}")).await.status(), 404, "{path}");
    }
    let as_bearer = s.http.get(format!("{}/api/v1/stream/video/{id}", s.url)).bearer_auth(token);
    assert_eq!(as_bearer.send().await.unwrap().status(), 401);
    assert_eq!(receive(&s, &format!("/api/v1/stream/video/{id}")).await.status(), 401);

    for body in [json!({}), json!({ "media_id": "x" }), json!({ "media_id": id, "session_id": "x" })] {
        s.fails(Method::POST, "/stream/airplay", Some(body), 400, "bad_request").await;
    }
    for body in [json!({ "media_id": "99" }), json!({ "session_id": "x" })] {
        s.fails(Method::POST, "/stream/airplay", Some(body), 404, "not_found").await;
    }

    // Only its owner can take a link back.
    let member = s.member().await;
    let own = format!("/stream/airplay/{token}");
    assert_eq!(member.call(Method::DELETE, &own, None).await.0, 404);
    assert_eq!(receive(&s, url).await.status(), 206);
    s.delete(&own).await;
    assert_eq!(receive(&s, url).await.status(), 404);

    // Signing out ends playback on the receiver.
    let url = member.call(Method::POST, "/stream/airplay", Some(json!({ "media_id": id }))).await.1["url"].clone();
    assert_eq!(receive(&s, str(&url)).await.status(), 206);
    assert_eq!(member.call(Method::POST, "/auth/logout", None).await.0, 204);
    assert_eq!(receive(&s, str(&url)).await.status(), 404);
}

#[tokio::test]
async fn airplay_links_end_with_their_own_sign_in() {
    let (s, id) = with_movie(b"0123456789").await;
    let (member, elsewhere) = (s.member().await, s.member_again().await);
    let request = || Some(json!({ "media_id": id }));
    let here = member.call(Method::POST, "/stream/airplay", request()).await.1;
    let there = elsewhere.call(Method::POST, "/stream/airplay", request()).await.1;

    // Signing out on one device leaves what another one is playing alone.
    assert_eq!(member.call(Method::POST, "/auth/logout", None).await.0, 204);
    assert_eq!(receive(&s, str(&here["url"])).await.status(), 404);
    assert_eq!(receive(&s, str(&there["url"])).await.status(), 206);
    assert!(s.app.airplay.get(str(&here["token"])).is_none(), "the link is forgotten");

    // An account takes all of its links with it.
    let user = str(&s.get("/users").await["users"][1]["id"]).to_owned();
    s.delete(&format!("/users/{user}")).await;
    assert_eq!(receive(&s, str(&there["url"])).await.status(), 404);
    assert!(s.app.airplay.get(str(&there["token"])).is_none(), "the link is forgotten");
}

#[tokio::test(flavor = "multi_thread")]
async fn airplay_links_open_a_hls_session() {
    if !has_ffmpeg() {
        return;
    }
    let (s, ready, _) = with_films(&[]).await;
    let session = s.post(&format!("/stream/hls/{ready}/start"), json!({})).await["session_id"].clone();
    let request = json!({ "session_id": session });
    // Knowing the id of somebody else's session is not enough.
    let member = s.member().await;
    assert_eq!(member.call(Method::POST, "/stream/airplay", Some(request.clone())).await.0, 404);

    let link = s.post("/stream/airplay", request).await;
    let base = str(&link["url"]).strip_suffix("index.m3u8").unwrap();
    let playlist = receive(&s, str(&link["url"])).await;
    assert_eq!(playlist.headers()["content-type"], "application/vnd.apple.mpegurl");
    assert_eq!(playlist.headers()["cache-control"], "no-store");
    // Paused players ask for nothing but the headers to keep their session: the receiver link
    // needs no credentials, while the normal playlist URL still requires authentication.
    let receiver_head = s.http.head(format!("{}{}", s.url, str(&link["url"]))).send().await.unwrap();
    assert_eq!(receiver_head.headers()["cache-control"], "no-store");
    assert_eq!((receiver_head.status().as_u16(), receiver_head.bytes().await.unwrap().len()), (200, 0));

    let own = format!("/api/v1/stream/hls/{}/index.m3u8", str(&session));
    let own_head = s.http.head(format!("{}{own}", s.url)).bearer_auth(&s.token).send().await.unwrap();
    assert!(matches!(own_head.headers()["x-bopfin-hls-complete"].to_str().unwrap(), "true" | "false"));
    assert_eq!((own_head.status().as_u16(), own_head.bytes().await.unwrap().len()), (200, 0));

    // Wait briefly for the 10s test clip to finish encoding and report confirmed completion.
    let mut confirmed = false;
    for _ in 0..40 {
        let probe = receive(&s, str(&link["url"])).await;
        if probe.headers().get("x-bopfin-hls-complete").is_some_and(|v| v == "true") {
            confirmed = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(confirmed, "finished HLS session should report x-bopfin-hls-complete: true");

    // Explicit `completed: false` prevents auto-completion past the 93% watched threshold.
    assert_eq!(
        s.call(
            Method::PUT,
            &format!("/media/{ready}/progress"),
            Some(json!({ "position_sec": 9.5, "duration_sec": 10.0, "completed": false })),
        )
        .await
        .0,
        204
    );
    let media = s.get(&format!("/media/{ready}")).await;
    assert_eq!(media["item"]["completed"], false);
    let playlist = playlist.text().await.unwrap();
    assert!(playlist.starts_with("#EXTM3U\n#EXT-X-START:TIME-OFFSET=0,PRECISE=YES\n"), "{playlist}");
    // Names are relative, so that segments are found behind the link as well.
    assert!(playlist.lines().any(|line| line == "seg_00000.ts"), "{playlist}");
    let segment = receive(&s, &format!("{base}seg_00000.ts")).await;
    assert_eq!(
        (segment.status(), &segment.headers()["content-type"]),
        (StatusCode::OK, &"video/mp2t".parse().unwrap())
    );
    for bad in ["video", "ffmpeg.log", "seg_99999.ts", "..%2f..%2fbopfin.db"] {
        assert_eq!(receive(&s, &format!("{base}{bad}")).await.status(), 404, "{bad}");
    }
    // The link ends with the session.
    s.delete(&format!("/stream/hls/{}", str(&session))).await;
    assert_eq!(receive(&s, str(&link["url"])).await.status(), 404);
}

// --- HLS ----------------------------------------------------------------------------

const VIDEO: [&str; 8] = ["-f", "lavfi", "-i", "testsrc2=s=640x360:r=25:d=10", "-f", "lavfi", "-i", "sine=d=10"];

/// One H.264 film with embedded subtitles and one in a codec browsers cannot play.
async fn with_films(args: &[&str]) -> (Server, String, String) {
    let s = Server::with_args(args).await.ready().await;
    let subtitles = s.write("subs.srt", "1\n00:00:01,000 --> 00:00:03,000\nEmbedded\n");
    let h264 = ["-i", subtitles.to_str().unwrap(), "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"];
    let rest = ["-g", "50", "-c:a", "aac", "-c:s", "srt", "-map", "0", "-map", "1", "-map", "2"];
    ffmpeg(&[&VIDEO[..], &h264, &rest].concat(), &s.media().join("movies/Ready ½ (2001).mkv"));
    ffmpeg(&[&VIDEO[..], &["-c:v", "mpeg4", "-c:a", "ac3"]].concat(), &s.media().join("movies/Zold (1999).avi"));
    s.library("movies", "movies").await;
    let movies = s.get("/movies?sort=title").await;
    let id = |i: usize| str(&movies["items"][i]["id"]).to_owned();
    let (ready, old) = (id(0), id(1));
    (s, ready, old)
}

async fn set(s: &Server, patch: Value) {
    assert_eq!(s.call(Method::PATCH, "/settings", Some(patch)).await.0, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn hls_remuxes_and_transcodes() {
    if !has_ffmpeg() {
        return;
    }
    let (s, ready, old) = with_films(&[]).await;
    set(&s, json!({ "transcode_hw_accel": "none" })).await;
    for (id, quality, start, mode) in [
        (&ready, "original", 0, "remux"),
        (&ready, "original", 2, "transcode"),
        (&ready, "480p", 2, "transcode"),
        (&old, "original", 2, "transcode"),
    ] {
        let request = json!({ "quality": quality, "audio_track": null, "start_sec": start });
        let started = s.post(&format!("/stream/hls/{id}/start"), request).await;
        assert_eq!((&started["mode"], &started["hw_accel"]), (&json!(mode), &json!("none")));
        let session = str(&started["session_id"]);
        assert_eq!(started["playlist_url"], format!("/api/v1/stream/hls/{session}/index.m3u8"));

        let response = s.send(&format!("/stream/hls/{session}/index.m3u8"), &[]).await;
        assert_eq!(response.headers()["content-type"], "application/vnd.apple.mpegurl");
        let playlist = response.text().await.unwrap();
        assert!(playlist.starts_with("#EXTM3U") && playlist.contains("seg_00000.ts"), "{playlist}");
        let segment = s.send(&format!("/stream/hls/{session}/seg_00000.ts"), &[]).await;
        assert_eq!(segment.headers()["content-type"], "video/mp2t");
        // MPEG-TS packets start with a sync byte every 188 bytes.
        let bytes = segment.bytes().await.unwrap();
        assert!(bytes[0] == 0x47 && bytes[188] == 0x47);

        for bad in ["ffmpeg.log", "seg_0.ts", "seg_99999.ts", "..%2f..%2fbopfin.db", "%2e%2e%2fbopfin.db"] {
            assert_eq!(s.send(&format!("/stream/hls/{session}/{bad}"), &[]).await.status(), 404, "{bad}");
        }
        assert_eq!(s.call(Method::DELETE, &format!("/stream/hls/{session}"), None).await.0, 204);
        assert_eq!(s.send(&format!("/stream/hls/{session}/index.m3u8"), &[]).await.status(), 404);
    }
    let url = format!("/stream/hls/{ready}/start");
    s.fails(Method::POST, &url, Some(json!({ "audio_track": 0 })), 400, "bad_request").await;
    s.fails(Method::POST, &url, Some(json!({ "quality": "8k" })), 400, "bad_request").await;
    s.fails(Method::POST, &url, Some(json!({ "start_sec": -1 })), 400, "bad_request").await;
    s.fails(Method::POST, "/stream/hls/99/start", None, 404, "not_found").await;

    // Deleted sessions leave nothing behind.
    let transcodes = s.dir.path().join("data/transcodes");
    for _ in 0..100 {
        if std::fs::read_dir(&transcodes).unwrap().next().is_none() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(std::fs::read_dir(&transcodes).unwrap().next().is_none());

    let streams = s.get(&format!("/media/{ready}")).await["streams"].clone();
    let track = streams.as_array().unwrap().iter().find(|t| t["kind"] == "subtitle").unwrap();
    assert_eq!(track["external"], false);
    for _ in 0..2 {
        let vtt = s.send(&format!("/stream/subtitles/{ready}/{}.vtt", track["index"]), &[]).await;
        assert_eq!(vtt.status(), 200);
        let text = vtt.text().await.unwrap();
        assert!(text.starts_with("WEBVTT") && text.contains("Embedded"), "{text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn hardware_encoders_are_used_or_replaced_by_software() {
    if !has_ffmpeg() {
        return;
    }
    let (s, _, old) = with_films(&[]).await;
    // "vaapi" is broken on most test machines, "auto" picks whatever works on this one.
    for setting in ["vaapi", "auto"] {
        set(&s, json!({ "transcode_hw_accel": setting })).await;
        let started = s.post(&format!("/stream/hls/{old}/start"), json!({ "quality": "480p" })).await;
        let status = s.get("/system/status").await;
        if setting == "vaapi" {
            assert_eq!(status["hw_accel"], "vaapi");
            assert!(["vaapi", "none"].contains(&str(&started["hw_accel"])));
        } else {
            assert_eq!(started["hw_accel"], status["hw_accel"]);
        }
        let session = format!("/stream/hls/{}", str(&started["session_id"]));
        let segment = s.send(&format!("{session}/seg_00000.ts"), &[]).await;
        assert_eq!(segment.status(), 200, "{setting}");
        assert_eq!(segment.bytes().await.unwrap()[0], 0x47);
        assert_eq!(s.call(Method::DELETE, &session, None).await.0, 204);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn hls_sessions_are_limited_private_and_reaped() {
    if !has_ffmpeg() {
        return;
    }
    let (s, _, old) = with_films(&["--transcode-idle-secs", "2"]).await;
    // Long enough to still be encoding while the limit is tested.
    let source = s.media().join("movies/Zold (1999).avi");
    let looped = s.dir.path().join("long.avi");
    let input = source.to_str().unwrap();
    ffmpeg(&["-stream_loop", "400", "-i", input, "-c", "copy"], &looped);
    std::fs::rename(&looped, &source).unwrap();
    s.rescan().await;
    set(&s, json!({ "transcode_hw_accel": "none", "max_transcode_jobs": 1 })).await;

    let url = format!("/stream/hls/{old}/start");
    let started = s.post(&url, json!({})).await;
    let session = format!("/stream/hls/{}", str(&started["session_id"]));
    assert_eq!(s.app.transcoder.active_jobs(), 1);
    s.fails(Method::POST, &url, None, 503, "transcode_limit").await;

    let member = s.member().await;
    for path in ["index.m3u8", "seg_00000.ts"] {
        assert_eq!(member.call(Method::GET, &format!("{session}/{path}"), None).await.0, 404);
    }
    assert_eq!(member.call(Method::DELETE, &session, None).await.0, 404);

    // Watched sessions stay alive past the idle limit...
    for _ in 0..8 {
        assert_eq!(s.send(&format!("{session}/index.m3u8"), &[]).await.status(), 200);
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
    // ...abandoned ones do not, and free their slot.
    for _ in 0..100 {
        if s.app.transcoder.active_jobs() == 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(s.send(&format!("{session}/index.m3u8"), &[]).await.status(), 404);

    // Shutting down kills whatever is still running.
    s.post(&url, json!({})).await;
    assert_eq!(s.app.transcoder.active_jobs(), 1);
    s.app.transcoder.shutdown().await;
    assert_eq!(s.app.transcoder.active_jobs(), 0);
    assert!(std::fs::read_dir(s.dir.path().join("data/transcodes")).unwrap().next().is_none());
}

/// Waits until FFmpeg is done and returns the length of everything it made.
async fn finished_length(s: &Server, session: &str) -> f64 {
    for _ in 0..300 {
        let playlist = s.send(&format!("/stream/hls/{session}/index.m3u8"), &[]).await.text().await.unwrap();
        if playlist.contains("#EXT-X-ENDLIST") {
            let lengths =
                playlist.lines().filter_map(|l| l.strip_prefix("#EXTINF:")?.split(',').next()?.parse::<f64>().ok());
            return lengths.sum();
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the stream did not end");
}

#[tokio::test(flavor = "multi_thread")]
async fn seeking_starts_at_the_requested_time() {
    if !has_ffmpeg() {
        return;
    }
    let s = Server::new().await;
    // The only keyframe is the first frame, so that a copy could only start there.
    let h264 = ["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-g", "1000", "-c:a", "aac"];
    ffmpeg(&[&VIDEO[..], &h264].concat(), &s.media().join("movies/Film (2001).mp4"));
    s.library("movies", "movies").await;
    set(&s, json!({ "transcode_hw_accel": "none" })).await;
    for (start, mode) in [(0.0, "remux"), (7.3, "transcode")] {
        let started = s.post("/stream/hls/1/start", json!({ "start_sec": start })).await;
        assert_eq!(started["mode"], mode);
        let length = finished_length(&s, str(&started["session_id"])).await;
        assert!((length - (10.0 - start)).abs() < 0.2, "{length} from {start}");
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn files_that_could_not_be_probed_are_not_played_silently() {
    if !has_ffmpeg() {
        return;
    }
    let tools = tempfile::tempdir().unwrap();
    let ffprobe = script(&tools.path().join("ffprobe"), r#"case "$*" in *-version*) exit 0;; esac; exit 1"#);
    let s = Server::with_args(&["--ffprobe", &ffprobe]).await.ready().await;
    let h264 = ["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"];
    ffmpeg(&[&VIDEO[..], &h264, &["-c:a", "ac3"]].concat(), &s.media().join("movies/A (2001).mkv"));
    ffmpeg(&[&VIDEO[..4], &h264].concat(), &s.media().join("movies/Silent (2001).mkv"));
    s.library("movies", "movies").await;
    set(&s, json!({ "transcode_hw_accel": "none" })).await;
    for (i, audio) in [(0, "aac"), (1, "")] {
        let film = s.get("/movies?sort=title").await["items"][i].clone();
        assert_eq!(film["audio_codec"], Value::Null);
        let started = s.post(&format!("/stream/hls/{}/start", str(&film["id"])), json!({ "quality": "480p" })).await;
        let segment = s.send(&format!("/stream/hls/{}/seg_00000.ts", str(&started["session_id"])), &[]).await;
        let file = s.write("segment.ts", segment.bytes().await.unwrap());
        let mut probe = std::process::Command::new("ffprobe");
        probe.args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=codec_name", "-of", "csv=p=0"]);
        let found = String::from_utf8(probe.arg(file).output().unwrap().stdout).unwrap();
        assert_eq!(found.split_whitespace().next().unwrap_or_default(), audio);
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn an_encoder_that_dies_is_reported() {
    let tools = tempfile::tempdir().unwrap();
    let hls = r#"echo "$header" > "$dir/index.m3u8"; echo x > "$dir/seg_00000.ts"; sleep 1; echo oops >&2; exit 1"#;
    let late = fake_ffmpeg(&tools.path().join("late"), hls);
    let early = fake_ffmpeg(&tools.path().join("early"), r#"echo "$header" > "$dir/index.m3u8"; exit 1"#);
    let server = async |ffmpeg: &str| {
        let s = Server::with_args(&["--ffmpeg", ffmpeg, "--ffprobe", "/nope/ffprobe"]).await.ready().await;
        s.write("movies/Film (2001).mp4", "x");
        s.library("movies", "movies").await;
        set(&s, json!({ "transcode_hw_accel": "none" })).await;
        s
    };

    let s = server(&late).await;
    let started = s.post("/stream/hls/1/start", json!({})).await;
    let session = format!("/stream/hls/{}", str(&started["session_id"]));
    let playlist = format!("{session}/index.m3u8");
    assert_eq!(s.send(&playlist, &[]).await.status(), 200);
    for _ in 0..100 {
        if s.send(&playlist, &[]).await.status() != 200 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    s.fails(Method::GET, &playlist, None, 502, "transcode_failed").await;
    // What has been made until then can still be watched.
    assert_eq!(s.send(&format!("{session}/seg_00000.ts"), &[]).await.status(), 200);

    // Nothing is started when it is already known to have failed.
    let s = server(&early).await;
    let mut codes = Vec::new();
    for _ in 0..3 {
        let (status, body) = s.call(Method::POST, "/stream/hls/1/start", None).await;
        // FFmpeg may be noticed to have written something before it is noticed to be gone.
        codes.push(if status == 200 {
            let playlist = format!("/stream/hls/{}/index.m3u8", str(&body["session_id"]));
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            s.call(Method::GET, &playlist, None).await.0.as_u16()
        } else {
            status.as_u16()
        });
    }
    assert!(codes.iter().all(|code| [500, 502].contains(code)), "{codes:?}");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn finished_sessions_do_not_pile_up() {
    let tools = tempfile::tempdir().unwrap();
    let hls = r#"echo x > "$dir/seg_00000.ts"; echo "$header
#EXT-X-ENDLIST" > "$dir/tmp"; mv "$dir/tmp" "$dir/index.m3u8""#;
    let ffmpeg = fake_ffmpeg(&tools.path().join("ffmpeg"), hls);
    let s = Server::with_args(&["--ffmpeg", &ffmpeg, "--ffprobe", "/nope/ffprobe"]).await.ready().await;
    s.write("movies/Film (2001).mp4", "x");
    s.library("movies", "movies").await;
    // Four sessions of all users together.
    set(&s, json!({ "transcode_hw_accel": "none", "max_transcode_jobs": 2 })).await;
    let transcodes = s.dir.path().join("data/transcodes");
    let folders = async |want: usize| {
        for _ in 0..100 {
            if std::fs::read_dir(&transcodes).unwrap().count() == want {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("{} folders instead of {want}", std::fs::read_dir(&transcodes).unwrap().count());
    };
    let done = async || {
        while s.app.transcoder.active_jobs() > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    let start = async || {
        let started = s.post("/stream/hls/1/start", json!({})).await;
        done().await;
        format!("/stream/hls/{}/index.m3u8", str(&started["session_id"]))
    };
    let status = async |url: &str| s.send(url, &[]).await.status().as_u16();

    let (a, b, c) = (start().await, start().await, start().await);
    folders(3).await;
    // Still being watched, unlike the second one.
    assert_eq!(status(&a).await, 200);
    let d = start().await;
    folders(3).await;
    assert_eq!([status(&a).await, status(&b).await, status(&c).await, status(&d).await], [200, 404, 200, 200]);

    // Others get what is left, and make room for themselves but not for each other.
    let member = s.member().await;
    for _ in 0..3 {
        assert_eq!(member.call(Method::POST, "/stream/hls/1/start", None).await.0, 200);
        done().await;
        folders(4).await;
    }
    assert_eq!([status(&a).await, status(&c).await, status(&d).await], [200, 200, 200]);
    s.post("/users", json!({ "username": "third", "password": common::PASSWORD })).await;
    let token = s.post("/auth/login", json!({ "username": "third", "password": common::PASSWORD })).await;
    let request = s.http.post(format!("{}/api/v1/stream/hls/1/start", s.url)).bearer_auth(str(&token["token"]));
    assert_eq!(request.send().await.unwrap().status(), 503);
    folders(4).await;
}

// --- Untrusted files ----------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn playlists_disguised_as_media_are_not_followed() {
    if !has_ffmpeg() {
        return;
    }
    let s = Server::new().await;
    let av = ["-c:v", "mpeg4", "-c:a", "aac", "-t", "2"];
    ffmpeg(&[&VIDEO[..], &av].concat(), &s.media().join("movies/private/secret.mp4"));
    s.write("movies/private/.nomedia", "");
    let concat = "ffconcat version 1.0\nfile 'private/secret.mp4'\n";
    let hls = "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2.0,\nprivate/secret.mp4\n#EXT-X-ENDLIST\n";
    let disguised = s.write("movies/Concat (2001).mkv", concat);
    s.write("movies/Playlist (2001).ts", hls);
    s.write("movies/01 - Concat.mp3", concat);
    s.library("movies", "movies").await;
    set(&s, json!({ "transcode_hw_accel": "none" })).await;

    // FFmpeg would follow it if it was allowed to.
    let plain = std::process::Command::new("ffprobe").args(["-v", "error"]).arg(&disguised).output().unwrap();
    assert!(plain.status.success(), "{}", String::from_utf8_lossy(&plain.stderr));
    assert!(s.app.ffmpeg.probe(&disguised).is_err());
    assert!(s.app.ffmpeg.thumbnail(&disguised, 0.0, 320).is_err());

    let movies = s.get("/movies").await["items"].clone();
    assert_eq!(movies.as_array().unwrap().len(), 2);
    for movie in movies.as_array().unwrap() {
        assert_eq!((&movie["video_codec"], &movie["thumb_url"]), (&Value::Null, &Value::Null), "{movie}");
        let url = format!("/stream/hls/{}/start", str(&movie["id"]));
        s.fails(Method::POST, &url, None, 500, "transcode_failed").await;
    }
    // The same file as a track.
    let music = s.media().join("movies");
    s.app.db.conn().unwrap().execute("DELETE FROM libraries", []).unwrap();
    s.post("/libraries", json!({ "name": "Music", "kind": "music", "path": music })).await;
    s.scanned().await;
    let track = s.get("/music/tracks").await["items"][0]["id"].clone();
    let url = format!("/stream/audio/{}?transcode=aac", str(&track));
    s.fails(Method::GET, &url, None, 500, "transcode_failed").await;
}

/// The list of allowed containers must not leave out any that is supported.
#[test]
fn every_supported_container_can_be_opened() {
    if !has_ffmpeg() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let ffmpeg_bin = bopfin_server::ffmpeg::Ffmpeg::detect("ffmpeg".as_ref(), "ffprobe".as_ref());
    let mpeg4: &[&str] = &["-c:v", "mpeg4", "-c:a", "aac"];
    let mpeg2: &[&str] = &["-c:v", "mpeg2video", "-c:a", "mp2"];
    let wmv: &[&str] = &["-c:v", "wmv2", "-c:a", "wmav2"];
    let audio = |codec: &'static str| ["-vn", "-c:a", codec];
    let cases: [(&str, &[&str]); 25] = [
        ("mp4", mpeg4),
        ("m4v", &["-c:v", "mpeg4", "-c:a", "aac", "-f", "mp4"]),
        ("mov", mpeg4),
        ("mkv", mpeg4),
        ("avi", &["-c:v", "mpeg4", "-c:a", "ac3"]),
        ("divx", &["-c:v", "mpeg4", "-c:a", "ac3", "-f", "avi"]),
        ("ts", mpeg2),
        ("m2ts", mpeg2),
        ("mpg", mpeg2),
        ("mpeg", &["-c:v", "mpeg2video", "-an", "-f", "mpeg2video"]),
        ("wmv", wmv),
        ("flv", &["-c:v", "flv1", "-c:a", "aac"]),
        ("ogm", &["-vn", "-c:a", "flac", "-f", "ogg"]),
        ("webm", &["-c:v", "mpeg4", "-c:a", "flac", "-f", "matroska"]),
        ("flac", &audio("flac")),
        ("m4a", &audio("aac")),
        ("alac", &["-vn", "-c:a", "alac", "-f", "mp4"]),
        ("aac", &audio("aac")),
        ("wav", &audio("pcm_s16le")),
        ("aiff", &audio("pcm_s16be")),
        ("aif", &audio("pcm_s16be")),
        ("wv", &audio("wavpack")),
        ("wma", &audio("wmav2")),
        ("oga", &audio("flac")),
        ("mp3", &["-vn", "-c:a", "mp2", "-f", "mp2"]),
    ];
    let source = ["-f", "lavfi", "-i", "testsrc2=s=320x240:r=25:d=1", "-f", "lavfi", "-i", "sine=d=1:r=44100"];
    for (ext, encode) in cases {
        let file = dir.path().join(format!("a.{ext}"));
        ffmpeg(&[&source[..], &["-ac", "2"], encode].concat(), &file);
        let probe = ffmpeg_bin.probe(&file).unwrap_or_else(|err| panic!("{ext}: {err:#}"));
        assert!(!probe.streams.is_empty(), "{ext}");
    }
}
