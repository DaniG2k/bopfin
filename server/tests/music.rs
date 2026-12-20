mod common;

use std::path::Path;

use common::{JPEG, PNG, Server, find, str, titles, wav};
use lofty::{
    config::WriteOptions,
    picture::{MimeType, Picture, PictureType},
    tag::{Accessor, ItemKey, Tag, TagExt, TagType},
};
use reqwest::Method;
use serde_json::{Value, json};

struct Song<'a> {
    title: &'a str,
    artist: &'a str,
    album: &'a str,
    album_artist: Option<&'a str>,
    number: u32,
    cover: Option<&'a [u8]>,
}

fn tag(path: &Path, song: &Song) {
    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_title(song.title.into());
    tag.set_artist(song.artist.into());
    tag.set_album(song.album.into());
    tag.set_genre("Electronic".into());
    tag.set_track(song.number);
    tag.insert_text(ItemKey::RecordingDate, "2001-03-12".into());
    if let Some(artist) = song.album_artist {
        tag.insert_text(ItemKey::AlbumArtist, artist.into());
    }
    if let Some(cover) = song.cover {
        let picture = Picture::unchecked(cover.to_vec()).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg);
        tag.push_picture(picture.build());
    }
    tag.save_to_path(path, WriteOptions::default()).unwrap();
}

async fn collection() -> Server {
    let s = Server::new().await;
    let add = |rel: &str, song: Song| tag(&s.write(rel, wav()), &song);
    let song = |title, artist, album, number| Song { title, artist, album, album_artist: None, number, cover: None };
    // Tagged, with an embedded cover, spread over two disc folders.
    for (disc, number, title) in [(1, 1, "One More Time"), (1, 2, "Aerodynamic"), (2, 1, "Voyager")] {
        add(
            &format!("music/Daft Punk/Discovery/CD{disc}/{number}.wav"),
            Song {
                album_artist: Some("Daft Punk"),
                cover: Some(JPEG),
                ..song(title, "Daft Punk", "Discovery", number)
            },
        );
    }
    // A compilation without any album artist tag.
    add("music/Compilations/Hits/01.wav", song("Jóga", "Björk", "Hits", 1));
    add("music/Compilations/Hits/02.wav", song("Da Funk", "Daft Punk", "Hits", 2));
    add("music/Compilations/Hits/03.wav", song("Teardrop", "Massive Attack", "Hits", 3));
    s.write("music/Compilations/Hits/folder.png", PNG);
    // No tags at all.
    s.write("music/Boards of Canada/Geogaddi/03 - Music Is Math.wav", wav());
    s.write("music/Boards of Canada/artist.jpg", JPEG);
    // Not a WAV file, whatever its name says.
    s.write("music/broken.wav", "garbage");
    s.library("music", "music").await;
    s
}

#[tokio::test]
async fn tags_paths_and_covers_become_a_library() {
    let s = collection().await;
    let stats = s.get("/music/stats").await;
    assert_eq!((&stats["total_tracks"], &stats["total_albums"]), (&json!(8), &json!(4)));
    assert_eq!(stats["genres"], json!([{ "name": "Electronic", "count": 6 }]));
    assert_eq!(stats["lossless_tracks"], 8);
    assert!((stats["total_duration_sec"].as_f64().unwrap() - 7.0).abs() < 0.01);

    let tracks = s.get("/music/tracks?sort=title").await;
    let track = find(&tracks["items"], "One More Time");
    assert_eq!(
        (&track["artist"], &track["album"], &track["year"]),
        (&json!("Daft Punk"), &json!("Discovery"), &json!(2001))
    );
    assert_eq!((&track["track_number"], &track["disc_number"]), (&json!(1), &json!(1)));
    assert_eq!((&track["codec"], &track["lossless"], &track["channels"]), (&json!("pcm"), &json!(true), &json!(1)));
    assert_eq!((&track["duration_sec"], &track["sample_rate"]), (&json!(1.0), &json!(8000)));
    assert_eq!((&track["play_count"], &track["favorite"]), (&json!(0), &json!(false)));
    let untagged = find(&tracks["items"], "Music Is Math");
    assert_eq!((&untagged["artist"], &untagged["album"]), (&json!("Boards of Canada"), &json!("Geogaddi")));
    assert_eq!(untagged["track_number"], 3);
    assert_eq!(find(&tracks["items"], "broken")["artist"], "Unknown Artist");

    let albums = s.get("/music/albums").await;
    assert_eq!(titles(&albums["items"]), ["Discovery", "Geogaddi", "Hits", "Unknown Album"]);
    let hits = &albums["items"][2];
    assert_eq!((&hits["artist"], &hits["track_count"]), (&json!("Various Artists"), &json!(3)));
    let discovery = s.get(&format!("/music/albums/{}", str(&albums["items"][0]["id"]))).await;
    assert_eq!(titles(&discovery["tracks"]), ["One More Time", "Aerodynamic", "Voyager"]);
    assert_eq!(discovery["album"]["duration_sec"], 3.0);

    // Embedded covers, covers in the folder and artist pictures.
    let image = |url: &Value| {
        let path = str(url).strip_prefix("/api/v1").unwrap().to_owned();
        let s = &s;
        async move { s.send(&path, &[]).await.bytes().await.unwrap().to_vec() }
    };
    assert_eq!(image(&track["art_url"]).await, JPEG);
    assert_eq!(image(&hits["art_url"]).await, PNG);
    let artists = s.get("/music/artists").await;
    let names: Vec<_> = artists["items"].as_array().unwrap().iter().map(|a| str(&a["name"])).collect();
    let want = ["Björk", "Boards of Canada", "Daft Punk", "Massive Attack", "Unknown Artist", "Various Artists"];
    assert_eq!(
        {
            let mut n = names.clone();
            n.sort_unstable();
            n
        },
        {
            let mut w = want.to_vec();
            w.sort_unstable();
            w
        }
    );
    let boards = artists["items"].as_array().unwrap().iter().find(|a| a["name"] == "Boards of Canada").unwrap();
    assert_eq!(image(&boards["art_url"]).await, JPEG);
    // Identical images are stored once.
    let images: i64 = s.app.db.conn().unwrap().query_row("SELECT count(*) FROM artwork", [], |r| r.get(0)).unwrap();
    assert_eq!(images, 2);

    let daft = artists["items"].as_array().unwrap().iter().find(|a| a["name"] == "Daft Punk").unwrap();
    assert_eq!((&daft["album_count"], &daft["track_count"]), (&json!(1), &json!(4)));
    let detail = s.get(&format!("/music/artists/{}", str(&daft["id"]))).await;
    assert_eq!(titles(&detail["albums"]), ["Discovery"]);
    assert_eq!(detail["tracks"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn tracks_can_be_filtered_played_and_liked() {
    let s = collection().await;
    let list = |query: &str| {
        let path = format!("/music/tracks?{query}");
        let s = &s;
        async move { titles(&s.get(&path).await["items"]).join(",") }
    };
    assert_eq!(list("q=björk").await, "Jóga");
    assert_eq!(list("q=joga&artist_id=&album_id=&genre=&lossless=&favorite=&sort=title").await, "Jóga");
    assert_eq!(list("genre=electronic&sort=album&limit=2").await, "One More Time,Aerodynamic");
    let id = str(&find(&s.get("/music/tracks").await["items"], "Voyager")["id"]).to_owned();
    for _ in 0..2 {
        assert_eq!(s.call(Method::POST, &format!("/music/tracks/{id}/scrobble"), None).await.0, 204);
    }
    assert_eq!(list("sort=plays&limit=1").await, "Voyager");
    assert_eq!(s.get("/music/tracks?sort=plays&limit=1").await["items"][0]["play_count"], 2);
    assert_eq!(s.call(Method::POST, &format!("/music/tracks/{id}/favorite"), None).await.0, 204);
    assert_eq!(list("favorite=true").await, "Voyager");
    assert_eq!(s.member().await.call(Method::GET, "/music/tracks?favorite=true", None).await.1["total"], 0);
    assert_eq!(s.call(Method::DELETE, &format!("/music/tracks/{id}/favorite"), None).await.0, 204);
    assert_eq!(list("favorite=true").await, "");
    assert_eq!(s.get("/music/albums?sort=year&genre=electronic").await["total"], 2);
    assert_eq!(s.get("/music/artists?q=daft").await["total"], 1);
    for path in ["/music/albums/99", "/music/artists/99", "/music/shuffle/shuf_nope"] {
        s.fails(Method::GET, path, None, 404, "not_found").await;
    }
    s.fails(Method::POST, "/music/tracks/99/scrobble", None, 404, "not_found").await;
}

#[tokio::test]
async fn search_covers_everything() {
    let s = collection().await;
    s.write("movies/Discovery Day (2012).mkv", "x");
    s.library("movies", "movies").await;
    s.write("tv/Daft Detectives/S01E01.mkv", "x");
    s.library("tv", "tv").await;
    let found = s.get("/search?q=disco&limit=20").await;
    assert_eq!(titles(&found["movies"]), ["Discovery Day"]);
    assert_eq!(titles(&found["albums"]), ["Discovery"]);
    assert_eq!(found["tracks"].as_array().unwrap().len(), 3);
    let found = s.get("/search?q=daft").await;
    assert_eq!(titles(&found["shows"]), ["Daft Detectives"]);
    assert_eq!(found["artists"][0]["name"], "Daft Punk");
    let empty = json!({ "movies": [], "shows": [], "tracks": [], "albums": [], "artists": [] });
    for q in ["", "%22", "zzz", "AND", "%27%3B--"] {
        assert_eq!(s.get(&format!("/search?q={q}")).await, empty, "{q}");
    }
}

#[tokio::test]
async fn playlists_belong_to_their_owner() {
    let s = collection().await;
    let ids: Vec<Value> =
        s.get("/music/tracks").await["items"].as_array().unwrap().iter().map(|t| t["id"].clone()).collect();
    let (status, body) =
        s.call(Method::POST, "/playlists", Some(json!({ "name": " Mix ", "description": null }))).await;
    assert_eq!(status, 201);
    let playlist = &body["playlist"];
    assert_eq!((&playlist["name"], &playlist["track_count"]), (&json!("Mix"), &json!(0)));
    let url = format!("/playlists/{}", str(&playlist["id"]));
    let items = format!("{url}/items");

    let add = json!({ "track_ids": [ids[2], ids[0], ids[1]] });
    assert_eq!(s.call(Method::POST, &items, Some(add)).await.0, 204);
    s.post(&items, json!({ "track_ids": [ids[0], ids[3]] })).await;
    s.fails(Method::POST, &items, Some(json!({ "track_ids": ["999"] })), 404, "not_found").await;
    let order =
        |body: &Value| -> Vec<Value> { body["tracks"].as_array().unwrap().iter().map(|t| t["id"].clone()).collect() };
    let body = s.get(&url).await;
    assert_eq!(order(&body), [&ids[2], &ids[0], &ids[1], &ids[3]].map(Clone::clone));
    assert_eq!(body["playlist"]["track_count"], 4);
    assert_eq!(s.call(Method::DELETE, &format!("{items}/{}", str(&ids[0])), None).await.0, 204);
    assert_eq!(order(&s.get(&url).await), [&ids[2], &ids[1], &ids[3]].map(Clone::clone));

    let patch = |body: Value| s.call(Method::PATCH, &url, Some(body));
    assert_eq!(patch(json!({ "name": "Best", "description": "of" })).await.1["playlist"]["description"], "of");
    let body = patch(json!({ "name": "Best of" })).await.1;
    assert_eq!((&body["playlist"]["name"], &body["playlist"]["description"]), (&json!("Best of"), &json!("of")));
    assert_eq!(patch(json!({ "description": null })).await.1["playlist"]["description"], Value::Null);
    s.fails(Method::POST, "/playlists", Some(json!({ "name": "  " })), 400, "bad_request").await;

    let member = s.member().await;
    assert_eq!(member.call(Method::GET, "/playlists", None).await.1, json!({ "playlists": [] }));
    for (method, path) in [(Method::GET, &url), (Method::DELETE, &url)] {
        assert_eq!(member.call(method, path, None).await.0, 404);
    }
    assert_eq!(member.call(Method::POST, &items, Some(json!({ "track_ids": [ids[0]] }))).await.0, 404);

    assert_eq!(s.get("/playlists").await["playlists"].as_array().unwrap().len(), 1);
    assert_eq!(s.call(Method::DELETE, &url, None).await.0, 204);
    s.fails(Method::GET, &url, None, 404, "not_found").await;
}

#[tokio::test]
async fn retagging_moves_tracks_and_cleans_up() {
    let s = collection().await;
    let path = s.media().join("music/Compilations/Hits/01.wav");
    let song =
        Song { title: "Hunter", artist: "Björk", album: "Homogenic", album_artist: None, number: 1, cover: None };
    tag(&path, &song);
    std::fs::remove_dir_all(s.media().join("music/Boards of Canada")).unwrap();
    std::fs::remove_file(s.media().join("music/Compilations/Hits/03.wav")).unwrap();
    let status = s.rescan().await;
    assert_eq!((&status["files_updated"], &status["files_removed"]), (&json!(1), &json!(2)));
    let albums = s.get("/music/albums").await;
    assert_eq!(titles(&albums["items"]), ["Discovery", "Hits", "Homogenic", "Unknown Album"]);
    // Only one artist is left on the compilation.
    assert_eq!(albums["items"][1]["artist"], "Daft Punk");
    let artists = s.get("/music/artists").await;
    assert_eq!(artists["total"], 3, "{artists}");
    s.delete("/libraries/1").await;
    assert_eq!(s.get("/music/artists").await["total"], 0);
    assert_eq!(s.get("/search?q=daft").await["tracks"], json!([]));
}

/// Files can be slow to read, and nobody else can write to the database in the meantime if
/// that happens inside a transaction.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn slow_artist_images_do_not_block_writers() {
    use std::{io::Write, os::unix::fs::OpenOptionsExt, time::Duration};
    let tools = tempfile::tempdir().unwrap();
    let image = tools.path().join("image");
    // Runs while the tracks are read, and turns the image into a pipe nothing comes out of yet.
    let body = format!(
        r#"case "$*" in *-version*) exit 0;; esac
path=$(cat '{0}') && rm "$path" && mkfifo "$path" && rm '{0}'
exit 1"#,
        image.display()
    );
    let ffprobe = common::script(&tools.path().join("ffprobe"), &body);
    let s = Server::with_args(&["--ffprobe", &ffprobe, "--ffmpeg", "/nope/ffmpeg"]).await.ready().await;
    s.write("music/Björk/Post/01 - Army of Me.wma", "x");
    let pipe = s.write("music/Björk/artist.jpg", JPEG);
    std::fs::write(&image, pipe.to_str().unwrap()).unwrap();
    s.post("/libraries", json!({ "name": "Music", "kind": "music", "path": s.media().join("music") })).await;

    // This succeeds only once the scanner is reading from the other end.
    let open = || std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(&pipe);
    let mut writer = None;
    for _ in 0..500 {
        // Before the script has run, this is still a regular file.
        if !image.exists()
            && let Ok(file) = open()
        {
            writer = Some(file);
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let mut writer = writer.expect("the scanner reads the image");
    let write = s.post("/playlists", json!({ "name": "Mix" }));
    tokio::time::timeout(Duration::from_secs(3), write).await.expect("the database is not locked");
    writer.write_all(JPEG).unwrap();
    drop(writer);

    assert_eq!(s.scanned().await["last_error"], Value::Null);
    let artist = s.get("/music/artists").await["items"][0].clone();
    assert_eq!(artist["name"], "Björk");
    assert!(artist["art_url"].is_string(), "{artist}");
}
