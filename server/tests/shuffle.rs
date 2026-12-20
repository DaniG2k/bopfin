//! Library-wide shuffle over more tracks than any page could hold.

mod common;

use std::collections::{HashMap, HashSet};

use common::Server;
use reqwest::Method;
use serde_json::{Value, json};

const TRACKS: usize = 12_000;
const ARTISTS: usize = 150;

/// Fills the database directly; the scanner has its own tests.
async fn big_library() -> Server {
    let s = Server::new().await;
    let mut conn = s.app.db.conn().unwrap();
    let tx = conn.transaction().unwrap();
    tx.execute("INSERT INTO libraries (name, kind, path, created_at) VALUES ('Music', 'music', '/music', '')", [])
        .unwrap();
    for a in 1..=ARTISTS {
        tx.execute("INSERT INTO artists (match_key, name, sort_name) VALUES (?1, ?1, ?1)", [format!("Artist {a}")])
            .unwrap();
        tx.execute(
            "INSERT INTO albums (library_id, match_key, title, sort_title, artist, artist_id, added_at)
             VALUES (1, ?1, ?1, ?1, ?2, ?3, '')",
            (format!("Album {a}"), format!("Artist {a}"), a as i64),
        )
        .unwrap();
    }
    for t in 0..TRACKS {
        // Skewed on purpose: low numbers have many more tracks than high ones.
        let artist = (t * t / 7 % ARTISTS) * (t % 3 + 1) / 3 + 1;
        tx.execute(
            "INSERT INTO tracks (library_id, path, fingerprint, title, sort_title, artist, artist_id, album_artist,
                 album_artist_id, album, album_id, genre, codec, lossless, file_size, duration_sec, added_at)
             VALUES (1, ?1, '', ?1, ?1, ?2, ?3, ?2, ?3, '', ?3, ?4, 'flac', ?5, 1, 1.0, '')",
            (
                format!("Track {t:05}"),
                format!("Artist {artist}"),
                artist as i64,
                if t % 4 == 0 { "Jazz" } else { "Rock" },
                t % 2 == 0,
            ),
        )
        .unwrap();
    }
    tx.commit().unwrap();
    drop(conn);
    s
}

fn ids(page: &Value) -> Vec<String> {
    page["tracks"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_owned()).collect()
}

fn artists(page: &Value) -> Vec<String> {
    page["tracks"].as_array().unwrap().iter().map(|t| t["artist_id"].as_str().unwrap().to_owned()).collect()
}

/// Walks through a whole session page by page.
async fn play_all(s: &Server, first: Value, limit: usize) -> (Vec<String>, Vec<String>) {
    let session = first["session_id"].as_str().unwrap().to_owned();
    let total = first["total_tracks"].as_u64().unwrap() as usize;
    let (mut seen, mut by) = (ids(&first), artists(&first));
    while seen.len() < total {
        let page = s.get(&format!("/music/shuffle/{session}?offset={}&limit={limit}", seen.len())).await;
        assert_eq!(page["offset"], seen.len());
        assert_eq!((&page["seed"], &page["total_tracks"]), (&first["seed"], &first["total_tracks"]));
        assert!(!ids(&page).is_empty());
        seen.extend(ids(&page));
        by.extend(artists(&page));
    }
    (seen, by)
}

#[tokio::test(flavor = "multi_thread")]
async fn visits_every_track_exactly_once() {
    let s = big_library().await;
    for mode in ["uniform", "smart"] {
        let first = s.post("/music/shuffle", json!({ "mode": mode, "limit": 100 })).await;
        assert_eq!(
            (&first["mode"], &first["total_tracks"], &first["offset"]),
            (&json!(mode), &json!(TRACKS), &json!(0))
        );
        assert!(first["session_id"].as_str().unwrap().starts_with("shuf_"));
        assert!(first["seed"].as_u64().unwrap() < 1 << 53);
        assert_eq!(ids(&first).len(), 100);
        let (played, by) = play_all(&s, first, 500).await;
        assert_eq!(played.len(), TRACKS);
        assert_eq!(played.iter().collect::<HashSet<_>>().len(), TRACKS, "{mode} repeats tracks");
        let repeats = by.windows(2).filter(|w| w[0] == w[1]).count();
        if mode == "smart" {
            assert_eq!(repeats, 0, "smart shuffle plays an artist twice in a row");
        } else {
            assert!(repeats > 0, "a uniform shuffle of this library has some repeats");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn first_page_is_drawn_from_the_whole_library() {
    let s = big_library().await;
    let mut tenths = HashMap::new();
    for seed in 0..40 {
        for mode in ["uniform", "smart"] {
            let page = s.post("/music/shuffle", json!({ "mode": mode, "seed": seed, "limit": 100 })).await;
            for id in ids(&page) {
                *tenths.entry((mode, (id.parse::<usize>().unwrap() - 1) * 10 / TRACKS)).or_insert(0) += 1;
            }
        }
    }
    // 4000 draws per mode, so about 400 from each tenth of the library.
    assert_eq!(tenths.len(), 20);
    assert!(tenths.values().all(|n| (300..=500).contains(n)), "{tenths:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn seeds_start_tracks_and_reshuffles() {
    let s = big_library().await;
    for mode in ["uniform", "smart"] {
        let request = json!({ "mode": mode, "seed": 42, "start_track_id": "777", "limit": 50 });
        let a = s.post("/music/shuffle", request.clone()).await;
        let b = s.post("/music/shuffle", request).await;
        assert_eq!(a["seed"], 42);
        assert_eq!(ids(&a), ids(&b));
        assert_ne!(a["session_id"], b["session_id"]);
        assert_eq!(ids(&a)[0], "777");

        let url = format!("/music/shuffle/{}/reshuffle", a["session_id"].as_str().unwrap());
        let current = ids(&a)[7].clone();
        let c = s.post(&url, json!({ "mode": null, "keep_current_track_id": current, "limit": 100 })).await;
        assert_eq!((&c["mode"], &c["offset"], &c["next_offset"]), (&a["mode"], &json!(0), &json!(100)));
        // The old deck is still what it was.
        assert_ne!(c["session_id"], a["session_id"]);
        let again = s.get(&format!("/music/shuffle/{}?limit=50", a["session_id"].as_str().unwrap())).await;
        assert_eq!((&again["seed"], ids(&again)), (&a["seed"], ids(&a)));
        assert_ne!(c["seed"], a["seed"]);
        assert_eq!(ids(&c)[0], current);
        assert_ne!(ids(&c)[1..20], ids(&a)[1..20]);
        let (played, _) = play_all(&s, c, 500).await;
        assert_eq!(played.iter().collect::<HashSet<_>>().len(), TRACKS);
    }
    let a = s.post("/music/shuffle", json!({ "mode": "uniform" })).await;
    let url = format!("/music/shuffle/{}/reshuffle", a["session_id"].as_str().unwrap());
    assert_eq!(s.post(&url, json!({ "mode": "smart" })).await["mode"], "smart");
    // The contract's defaults apply to an empty request.
    let default = s.post("/music/shuffle", json!({})).await;
    assert_eq!((&default["mode"], ids(&default).len()), (&json!("smart"), 100));
}

#[tokio::test(flavor = "multi_thread")]
async fn deleted_tracks_are_skipped_without_repeating_others() {
    let s = big_library().await;
    let first = s.post("/music/shuffle", json!({ "genre": "Jazz", "limit": 100 })).await;
    assert_eq!((&first["next_offset"], &first["exhausted"]), (&json!(100), &json!(false)));
    let url = format!("/music/shuffle/{}", first["session_id"].as_str().unwrap());
    let total = TRACKS / 4;
    let mut deck = ids(&first);
    for offset in (100..total).step_by(500) {
        deck.extend(ids(&s.get(&format!("{url}?offset={offset}&limit=500")).await));
    }
    assert_eq!(deck.len(), total);

    // One track here and there, more in a row than a page holds, and the very end.
    let gone = |i: usize| i % 7 == 3 || (400..1600).contains(&i) || i >= total - 30;
    let conn = s.app.db.conn().unwrap();
    for (_, id) in deck.iter().enumerate().filter(|(i, _)| gone(*i)) {
        conn.execute("DELETE FROM tracks WHERE id = ?1", [id]).unwrap();
    }
    drop(conn);

    let (mut played, mut offset) = (Vec::new(), 0);
    loop {
        let page = s.get(&format!("{url}?offset={offset}&limit=100")).await;
        assert_eq!((&page["offset"], &page["total_tracks"]), (&json!(offset), &json!(total)));
        let next = page["next_offset"].as_u64().unwrap() as usize;
        assert!(next > offset);
        played.extend(ids(&page));
        offset = next;
        if page["exhausted"] == true {
            break;
        }
        assert_eq!(ids(&page).len(), 100, "only the last page may be short");
    }
    assert_eq!(offset, total);
    let live: Vec<_> = deck.iter().enumerate().filter(|(i, _)| !gone(*i)).map(|(_, id)| id.clone()).collect();
    assert_eq!(played, live);
    let end = s.get(&format!("{url}?offset={}", total + 5)).await;
    assert_eq!((&end["tracks"], &end["next_offset"], &end["exhausted"]), (&json!([]), &json!(total), &json!(true)));
}

#[tokio::test(flavor = "multi_thread")]
async fn selections_limit_the_deck() {
    let s = big_library().await;
    let total = |body: Value| async { s.post("/music/shuffle", body).await["total_tracks"].as_u64().unwrap() as usize };
    assert_eq!(total(json!({ "genre": "jazz" })).await, TRACKS / 4);
    assert_eq!(total(json!({ "lossless_only": true })).await, TRACKS / 2);
    assert_eq!(total(json!({ "library_id": "1", "lossless_only": null })).await, TRACKS);
    assert_eq!(total(json!({ "library_id": "2" })).await, 0);
    assert_eq!(total(json!({ "favorites_only": true })).await, 0);
    s.post("/music/tracks/5/favorite", json!({})).await;
    assert_eq!(total(json!({ "favorites_only": true })).await, 1);

    let of_artist = s.get("/music/tracks?artist_id=3&limit=1").await["total"].as_u64().unwrap() as usize;
    assert_eq!(total(json!({ "artist_id": "3" })).await, of_artist);
    assert_eq!(total(json!({ "album_id": "3" })).await, of_artist);

    let playlist = s.post("/playlists", json!({ "name": "Mix" })).await["playlist"]["id"].clone();
    s.post(&format!("/playlists/{}/items", playlist.as_str().unwrap()), json!({ "track_ids": ["9", "8", "7"] })).await;
    assert_eq!(total(json!({ "playlist_id": playlist })).await, 3);
    let (status, _) =
        s.member().await.call(Method::POST, "/music/shuffle", Some(json!({ "playlist_id": playlist }))).await;
    assert_eq!(status, 404);

    let outside = json!({ "genre": "Jazz", "start_track_id": "2" });
    s.fails(Method::POST, "/music/shuffle", Some(outside), 400, "bad_request").await;
    s.fails(Method::POST, "/music/shuffle", Some(json!({ "mode": "random" })), 400, "bad_request").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_are_private_persistent_and_bounded() {
    let s = big_library().await;
    let first = s.post("/music/shuffle", json!({ "limit": 10 })).await;
    let url = format!("/music/shuffle/{}", first["session_id"].as_str().unwrap());
    let member = s.member().await;
    assert_eq!(member.call(Method::GET, &url, None).await.0, 404);
    assert_eq!(member.call(Method::POST, &format!("{url}/reshuffle"), None).await.0, 404);

    // A server that has never seen the session reads it back from the database.
    let cold = bopfin_server::shuffle::ShuffleStore::default();
    let mut conn = s.app.db.conn().unwrap();
    let page = cold.page(&mut conn, 1, first["session_id"].as_str().unwrap(), 0, 10).unwrap();
    assert_eq!(ids(&serde_json::to_value(page).unwrap()), ids(&first));
    drop(conn);

    // Past the end there is simply nothing left.
    let end = s.get(&format!("{url}?offset={TRACKS}&limit=10")).await;
    assert_eq!((&end["tracks"], &end["total_tracks"]), (&json!([]), &json!(TRACKS)));
    assert_eq!(ids(&s.get(&format!("{url}?offset={}&limit=10", TRACKS - 3)).await).len(), 3);

    for _ in 0..20 {
        s.post("/music/shuffle", json!({ "limit": 1 })).await;
    }
    let stored: i64 =
        s.app.db.conn().unwrap().query_row("SELECT count(*) FROM shuffle_sessions", [], |r| r.get(0)).unwrap();
    assert_eq!(stored, 20);
    s.fails(Method::GET, &url, None, 404, "not_found").await;
}
