mod common;

#[cfg(unix)]
use common::script;
use common::{JPEG, PNG, Server, ffmpeg, find, has_ffmpeg, str, titles};
use reqwest::Method;
use serde_json::{Value, json};

/// Files without real video data: whatever the names and sidecars say has to be enough.
async fn cinema() -> Server {
    let s = Server::new().await;
    s.write("movies/Ranma ½ - Nihao My Concubine (1992).ogm", "not really a video");
    s.write("movies/Alien (1979)/alien.1979.1080p.mkv", "x");
    s.write("movies/Alien (1979)/poster.jpg", JPEG);
    s.write("movies/Alien (1979)/fanart.jpg", PNG);
    s.write("movies/Alien (1979)/Alien-trailer.mp4", "x");
    s.write(
        "movies/Alien (1979)/movie.nfo",
        "<movie><title>Alien</title><plot>In space.</plot><genre>Sci-Fi</genre><genre>Horror</genre>
         <rating>8.5</rating><mpaa>R</mpaa><runtime>117</runtime><tagline>No one can hear you.</tagline></movie>",
    );
    s.write("movies/Aliens (1986).mp4", "x");
    s.write(
        "movies/Aliens (1986).nfo",
        "<movie><title>Aliens</title><genre>Sci-Fi</genre><rating>8.4</rating></movie>",
    );
    s.library("movies", "movies").await;
    s.write("tv/Ranma ½ (1989)/Season 00/Ranma ½ - S00E01 - Special.mkv", "x");
    for e in 1..=3 {
        s.write(&format!("tv/Ranma ½ (1989)/Season 01/Ranma ½ - S01E0{e} - Part {e}.avi"), "x");
    }
    s.write("tv/Ranma ½ (1989)/Season 02/Ranma ½ - S02E01 - Later.mkv", "x");
    s.write("tv/Ranma ½ (1989)/poster.jpg", JPEG);
    s.write("tv/Ranma ½ (1989)/Season 01/Ranma ½ - S01E01 - Part 1.jpg", PNG);
    s.write(
        "tv/Ranma ½ (1989)/tvshow.nfo",
        "<tvshow><title>Ranma ½</title><plot>Cold water.</plot><genre>Comedy</genre></tvshow>",
    );
    s.library("tv", "tv").await;
    s
}

#[tokio::test]
async fn movies_are_scanned_filtered_and_sorted() {
    let s = cinema().await;
    let movies = s.get("/movies?sort=title").await;
    assert_eq!(movies["total"], 3);
    assert_eq!(titles(&movies["items"]), ["Alien", "Aliens", "Ranma ½ - Nihao My Concubine"]);
    let ranma = &movies["items"][2];
    assert_eq!((&ranma["year"], &ranma["container"], &ranma["kind"]), (&json!(1992), &json!("ogm"), &json!("movie")));
    let alien = &movies["items"][0];
    assert_eq!(alien["overview"], "In space.");
    assert_eq!((&alien["rating"], &alien["content_rating"]), (&json!(8.5), &json!("R")));
    assert_eq!((&alien["genres"], &alien["runtime_sec"]), (&json!(["Sci-Fi", "Horror"]), &json!(7020.0)));
    // Every field of the contract is there, even when it is null.
    for field in [
        "id",
        "library_id",
        "sort_title",
        "tagline",
        "width",
        "height",
        "video_codec",
        "audio_codec",
        "audio_channels",
        "hdr",
        "file_size",
        "poster_url",
        "backdrop_url",
        "thumb_url",
        "show_id",
        "show_title",
        "season_number",
        "episode_number",
        "progress_sec",
        "completed",
        "favorite",
        "added_at",
    ] {
        assert!(alien.get(field).is_some(), "{field}");
    }

    let list = |query: &'static str| {
        let s = &s;
        async move { titles(&s.get(&format!("/movies?{query}")).await["items"]).join(",") }
    };
    assert_eq!(
        list("q=&genre=&year=&sort=rating&limit=50&offset=0").await,
        "Alien,Aliens,Ranma ½ - Nihao My Concubine"
    );
    assert_eq!(list("genre=horror").await, "Alien");
    assert_eq!(list("year=1986").await, "Aliens");
    assert_eq!(list("q=concub").await, "Ranma ½ - Nihao My Concubine");
    assert_eq!(list("q=*").await, "");
    assert_eq!(list("sort=year&limit=1&offset=1").await, "Aliens");
    assert_eq!(s.get("/movies?limit=1&offset=1").await["total"], 3);
    // Random order is stable from one page to the next.
    let mut random = Vec::new();
    for offset in 0..3 {
        let page = s.get(&format!("/movies?sort=random&limit=1&offset={offset}")).await;
        random.push(page["items"][0]["title"].as_str().unwrap().to_owned());
    }
    random.sort();
    assert_eq!(random, ["Alien", "Aliens", "Ranma ½ - Nihao My Concubine"]);
    s.fails(Method::GET, "/movies?sort=size", None, 400, "bad_request").await;
    s.fails(Method::GET, "/movies?year=old", None, 400, "bad_request").await;
}

#[tokio::test]
async fn shows_have_seasons_and_next_episodes() {
    let s = cinema().await;
    let shows = s.get("/shows").await;
    let show = &shows["items"][0];
    assert_eq!((&shows["total"], &show["title"], &show["year"]), (&json!(1), &json!("Ranma ½"), &json!(1989)));
    assert_eq!((&show["season_count"], &show["episode_count"]), (&json!(3), &json!(5)));
    assert_eq!(show["overview"], "Cold water.");
    assert!(show["poster_url"].is_string() && show["backdrop_url"].is_null());
    assert_eq!(s.get("/shows?q=ranma&genre=comedy&sort=year").await["total"], 1);

    let detail = s.get(&format!("/shows/{}", str(&show["id"]))).await;
    let seasons = detail["seasons"].as_array().unwrap();
    let numbers: Vec<_> = seasons.iter().map(|s| s["season_number"].as_i64().unwrap()).collect();
    assert_eq!(numbers, [0, 1, 2]);
    assert_eq!(titles(&seasons[1]["episodes"]), ["Part 1", "Part 2", "Part 3"]);
    let last = &seasons[1]["episodes"][2];
    assert_eq!((&last["show_id"], &last["show_title"]), (&show["id"], &json!("Ranma ½")));
    assert_eq!(last["genres"], json!(["Comedy"]));
    assert!(last["poster_url"].is_string() && last["thumb_url"].is_null());
    assert!(seasons[1]["episodes"][0]["thumb_url"].is_string());

    let media = s.get(&format!("/media/{}", str(&last["id"]))).await;
    assert_eq!(media["item"]["title"], "Part 3");
    assert_eq!(media["next_episode"]["title"], "Later");
    assert_eq!((&media["similar"], &media["streams"]), (&json!([]), &json!([])));
    s.fails(Method::GET, "/shows/s99", None, 404, "not_found").await;
    s.fails(Method::GET, "/shows/..%2fusers", None, 404, "not_found").await;
    s.fails(Method::GET, "/media/99", None, 404, "not_found").await;
}

#[tokio::test]
async fn home_progress_and_favorites() {
    let s = cinema().await;
    let home = s.get("/cinema/home").await;
    // The only movie with a real backdrop comes first in the rotation.
    assert!(home["hero"]["title"].is_string());
    assert_eq!(home["continue_watching"], json!([]));
    assert_eq!((home["movies"].as_array().unwrap().len(), home["shows"].as_array().unwrap().len()), (3, 1));
    // Three movies and a single entry for the show.
    assert_eq!(home["recently_added"].as_array().unwrap().len(), 4);
    assert_eq!((&home["genres"][0]["name"], &home["genres"][1]["name"]), (&json!("Sci-Fi"), &json!("Horror")));
    assert_eq!(home["genres"][0]["items"].as_array().unwrap().len(), 2);

    let alien = str(&find(&home["movies"], "Alien")["id"]).to_owned();
    let progress = format!("/media/{alien}/progress");
    s.put(&progress, json!({ "position_sec": 600, "duration_sec": 7020, "completed": null })).await;
    let item = s.get(&format!("/media/{alien}")).await["item"].clone();
    assert_eq!((&item["progress_sec"], &item["completed"]), (&json!(600.0), &json!(false)));
    let media = s.get(&format!("/media/{alien}")).await;
    assert_eq!(titles(&media["similar"]), ["Aliens"]);
    assert_eq!(media["next_episode"], Value::Null);

    // Finishing an episode puts the next one on the continue list.
    let show = s.get("/shows").await["items"][0]["id"].as_str().unwrap().to_owned();
    let seasons = s.get(&format!("/shows/{show}")).await["seasons"].clone();
    let episode = str(&seasons[1]["episodes"][2]["id"]).to_owned();
    s.put(&format!("/media/{episode}/progress"), json!({ "position_sec": 95, "duration_sec": 100 })).await;
    let home = s.get("/cinema/home").await;
    let mut watching = titles(&home["continue_watching"]);
    watching.sort_unstable();
    assert_eq!(watching, ["Alien", "Later"]);

    // Progress is personal, and finished movies leave the list.
    let member = s.member().await;
    assert_eq!(member.call(Method::GET, "/cinema/home", None).await.1["continue_watching"], json!([]));
    s.put(&progress, json!({ "position_sec": 10, "completed": true })).await;
    assert_eq!(titles(&s.get("/cinema/home").await["continue_watching"]), ["Later"]);
    s.put(&progress, json!({ "position_sec": 0, "completed": false })).await;
    assert_eq!(s.get(&format!("/media/{alien}")).await["item"]["completed"], false);
    s.fails(Method::PUT, &progress, Some(json!({ "position_sec": -1 })), 400, "bad_request").await;
    s.fails(Method::PUT, "/media/99/progress", Some(json!({ "position_sec": 1 })), 404, "not_found").await;

    let favorite = format!("/media/{alien}/favorite");
    assert_eq!(s.call(Method::POST, &favorite, None).await.0, 204);
    assert_eq!(s.call(Method::POST, &favorite, None).await.0, 204);
    assert_eq!(titles(&s.get("/cinema/home").await["favorites"]), ["Alien"]);
    assert_eq!(s.call(Method::DELETE, &favorite, None).await.0, 204);
    assert_eq!(s.get("/cinema/home").await["favorites"], json!([]));
    s.fails(Method::POST, "/media/99/favorite", None, 404, "not_found").await;
}

#[tokio::test]
async fn artwork_is_served_with_etags() {
    let s = cinema().await;
    let alien = find(&s.get("/movies").await["items"], "Alien").clone();
    let path = |url: &Value| str(url).strip_prefix("/api/v1").unwrap().to_owned();
    let poster = s.send(&path(&alien["poster_url"]), &[]).await;
    assert_eq!((poster.status().as_u16(), &poster.headers()["content-type"]), (200, &"image/jpeg".parse().unwrap()));
    assert!(poster.headers().contains_key("cache-control"));
    let etag = poster.headers()["etag"].to_str().unwrap().to_owned();
    assert_eq!(poster.bytes().await.unwrap(), JPEG);
    assert_eq!(s.send(&path(&alien["poster_url"]), &[("if-none-match", &etag)]).await.status(), 304);
    let backdrop = s.send(&path(&alien["backdrop_url"]), &[]).await;
    assert_eq!(backdrop.headers()["content-type"], "image/png");

    let show = s.get("/shows").await["items"][0].clone();
    assert_eq!(s.send(&path(&show["poster_url"]), &[]).await.bytes().await.unwrap(), JPEG);
    for bad in ["/art/poster/99", "/art/secret/1", "/art/poster/..%2f..%2fbopfin.db", "/art/thumb/x"] {
        assert_eq!(s.send(bad, &[]).await.status(), 404, "{bad}");
    }
}

#[tokio::test]
async fn rescans_are_incremental() {
    let s = cinema().await;
    let before = s.get("/movies?sort=title").await;
    let status = s.rescan().await;
    for field in ["files_added", "files_updated", "files_removed"] {
        assert_eq!(status[field], 0, "{field}");
    }
    assert_eq!((&status["files_scanned"], &status["last_error"]), (&json!(8), &Value::Null));
    assert!(status["started_at"].is_string() && status["finished_at"].is_string());

    // A changed sidecar updates the item in place; a removed file disappears.
    let aliens = str(&before["items"][1]["id"]).to_owned();
    s.call(Method::POST, &format!("/media/{aliens}/favorite"), None).await;
    s.write("movies/Aliens (1986).nfo", "<movie><title>Aliens</title><plot>This time it's war.</plot></movie>");
    std::fs::remove_dir_all(s.media().join("movies/Alien (1979)")).unwrap();
    s.write("movies/Heat (1995).mkv", "x");
    s.write("movies/private/.ignore", "");
    s.write("movies/private/Hidden (2000).mkv", "x");
    let status = s.rescan().await;
    let counts = [&status["files_added"], &status["files_updated"], &status["files_removed"]];
    assert_eq!(counts, [&json!(1), &json!(1), &json!(1)]);
    let after = s.get("/movies?sort=title").await;
    assert_eq!(titles(&after["items"]), ["Aliens", "Heat", "Ranma ½ - Nihao My Concubine"]);
    let item = &after["items"][0];
    assert_eq!((str(&item["id"]), &item["overview"]), (aliens.as_str(), &json!("This time it's war.")));
    assert_eq!(item["favorite"], true);
    // The removed movie's images are gone from disk as well.
    let left: i64 = s.app.db.conn().unwrap().query_row("SELECT count(*) FROM artwork", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 2);
}

#[tokio::test]
async fn an_unmounted_drive_does_not_wipe_the_library() {
    let s = cinema().await;
    let movies = s.media().join("movies");
    let parked = s.media().join("parked");
    std::fs::rename(&movies, &parked).unwrap();
    assert!(s.rescan().await["last_error"].is_string());
    std::fs::create_dir(&movies).unwrap();
    let status = s.rescan().await;
    assert!(str(&status["last_error"]).contains("mounted"), "{status}");
    assert_eq!(s.get("/movies").await["total"], 3);
    std::fs::remove_dir(&movies).unwrap();
    std::fs::rename(&parked, &movies).unwrap();
    assert_eq!(s.rescan().await["last_error"], Value::Null);
    assert_eq!(s.get("/movies").await["total"], 3);
}

#[tokio::test]
async fn a_mount_point_with_leftovers_does_not_wipe_the_library() {
    let s = cinema().await;
    s.write("music/A/B/01 - Song.mp3", "x");
    s.library("music", "music").await;
    let alien = str(&find(&s.get("/movies").await["items"], "Alien")["id"]).to_owned();
    s.post(&format!("/media/{alien}/favorite"), json!({})).await;
    s.put(&format!("/media/{alien}/progress"), json!({ "position_sec": 600, "duration_sec": 7020 })).await;
    let track = s.get("/music/tracks").await["items"][0]["id"].clone();
    s.post(&format!("/music/tracks/{}/favorite", str(&track)), json!({})).await;
    let playlist = s.post("/playlists", json!({ "name": "Mix" })).await["playlist"]["id"].clone();
    let playlist = format!("/playlists/{}", str(&playlist));
    s.post(&format!("{playlist}/items"), json!({ "track_ids": [track] })).await;

    // What is left in the folders once the drives are gone is not media.
    for folder in ["movies", "tv", "music"] {
        std::fs::rename(s.media().join(folder), s.media().join(format!("{folder}.parked"))).unwrap();
        for file in [".DS_Store", "lost+found/x", "other drive/.keep", "poster.jpg", "empty.mkv", "empty.mp3"] {
            s.write(&format!("{folder}/{file}"), "");
        }
        std::fs::create_dir(s.media().join(folder).join("Alien (1979)")).unwrap();
    }
    for _ in 0..2 {
        let status = s.rescan().await;
        assert_eq!(status["files_removed"], 0);
        assert!(str(&status["last_error"]).contains("mounted"), "{status}");
    }
    let check = async || {
        assert_eq!((&s.get("/movies").await["total"], &s.get("/shows").await["total"]), (&json!(3), &json!(1)));
        let item = s.get(&format!("/media/{alien}")).await["item"].clone();
        assert_eq!((&item["favorite"], &item["progress_sec"]), (&json!(true), &json!(600.0)));
        assert_eq!(s.get("/music/tracks?favorite=true").await["total"], 1);
        assert_eq!(s.get(&playlist).await["tracks"].as_array().unwrap().len(), 1);
    };
    check().await;

    for folder in ["movies", "tv", "music"] {
        std::fs::remove_dir_all(s.media().join(folder)).unwrap();
        std::fs::rename(s.media().join(format!("{folder}.parked")), s.media().join(folder)).unwrap();
    }
    let status = s.rescan().await;
    assert_eq!((&status["last_error"], &status["files_added"]), (&Value::Null, &json!(0)));
    check().await;
}

#[tokio::test]
async fn libraries_and_folder_picker() {
    let s = cinema().await;
    let libraries = s.get("/libraries").await["libraries"].clone();
    assert_eq!((&libraries[0]["kind"], &libraries[0]["item_count"]), (&json!("movies"), &json!(3)));
    assert!(libraries[0]["last_scan_at"].is_string());
    let duplicate = json!({ "name": "Again", "kind": "tv", "path": libraries[0]["path"] });
    s.fails(Method::POST, "/libraries", Some(duplicate), 409, "library_exists").await;
    let bad_kind = json!({ "name": "x", "kind": "books", "path": "/" });
    s.fails(Method::POST, "/libraries", Some(bad_kind), 400, "bad_request").await;
    s.fails(Method::POST, "/libraries/scan", Some(json!({ "library_id": "99" })), 404, "not_found").await;

    let media = s.media().canonicalize().unwrap();
    s.write(".hidden/x", "");
    let listing = s.get(&format!("/filesystem/browse?path={}", media.display())).await;
    assert_eq!(listing["path"], media.to_str().unwrap());
    assert_eq!(listing["parent"], media.parent().unwrap().to_str().unwrap());
    let entry = json!({ "name": "movies", "path": media.join("movies"), "is_dir": true });
    assert_eq!(listing["entries"][0], entry);
    assert_eq!(listing["entries"].as_array().unwrap().len(), 2);
    let root = s.get("/filesystem/browse?path=/").await;
    assert_eq!((&root["path"], &root["parent"]), (&json!("/"), &Value::Null));
    s.fails(Method::GET, "/filesystem/browse?path=etc", None, 400, "bad_request").await;
    s.fails(Method::GET, "/filesystem/browse?path=/nope", None, 404, "not_found").await;

    s.delete(&format!("/libraries/{}", str(&libraries[0]["id"]))).await;
    assert_eq!(s.get("/movies").await["total"], 0);
    assert_eq!(s.get("/search?q=alien").await["movies"], json!([]));
    assert_eq!(s.get("/shows").await["total"], 1);
}

#[tokio::test]
async fn real_files_are_probed_and_get_thumbnails() {
    if !has_ffmpeg() {
        return;
    }
    let s = Server::new().await;
    let source = ["-f", "lavfi", "-i", "testsrc2=s=320x180:r=10:d=3", "-f", "lavfi", "-i", "sine=d=3"];
    let encode = [&source[..], &["-c:v", "mpeg4", "-c:a", "libmp3lame", "-metadata:s:a:0", "language=jpn"]].concat();
    ffmpeg(&encode, &s.media().join("movies/Clip (2001).mkv"));
    s.write("movies/Clip (2001).en.forced.srt", "1\n00:00:01,000 --> 00:00:02,000\nHi\n");
    s.library("movies", "movies").await;
    let clip = s.get("/movies").await["items"][0].clone();
    assert_eq!((&clip["width"], &clip["height"], &clip["hdr"]), (&json!(320), &json!(180), &json!(false)));
    assert_eq!((&clip["video_codec"], &clip["audio_codec"]), (&json!("mpeg4"), &json!("mp3")));
    assert!((clip["runtime_sec"].as_f64().unwrap() - 3.0).abs() < 0.3);
    let streams = s.get(&format!("/media/{}", str(&clip["id"]))).await["streams"].clone();
    assert_eq!((&streams[0]["kind"], &streams[1]["language"]), (&json!("video"), &json!("ja")));
    assert_eq!(
        streams[2],
        json!({ "index": 2, "kind": "subtitle", "codec": "subrip", "language": "en", "title": "Forced",
                "channels": null, "external": true })
    );
    // Without a poster, a frame of the film stands in for all images.
    for url in ["poster_url", "backdrop_url", "thumb_url"] {
        let image = s.send(str(&clip[url]).strip_prefix("/api/v1").unwrap(), &[]).await;
        assert_eq!(image.headers()["content-type"], "image/jpeg");
        assert!(image.bytes().await.unwrap().len() > 1000);
    }
    assert_eq!(s.rescan().await["files_updated"], 0);
}

/// An ffprobe that fails for as long as a file called `broken` exists.
#[cfg(unix)]
fn flaky_ffprobe(dir: &std::path::Path) -> String {
    let broken = dir.join("broken");
    let body = format!(
        r#"case "$*" in *-version*) exit 0;; esac
[ -e '{}' ] && {{ echo "Input/output error" >&2; exit 1; }}
echo '{{"streams":[
  {{"index":0,"codec_type":"video","codec_name":"h264","width":640,"height":360,"pix_fmt":"yuv420p"}},
  {{"index":1,"codec_type":"audio","codec_name":"aac","channels":2}}],"format":{{"duration":"60.0"}}}}'"#,
        broken.display()
    );
    script(&dir.join("ffprobe"), &body)
}

#[cfg(unix)]
#[tokio::test]
async fn failed_probes_are_repeated_and_lose_nothing() {
    let tools = tempfile::tempdir().unwrap();
    let ffprobe = flaky_ffprobe(tools.path());
    let broken = tools.path().join("broken");
    let s = Server::with_args(&["--ffprobe", &ffprobe, "--ffmpeg", "/nope/ffmpeg"]).await.ready().await;
    let film = async || s.get("/movies").await["items"][0].clone();
    let streams = async || s.get("/media/1").await["streams"].as_array().unwrap().len();

    std::fs::write(&broken, "").unwrap();
    s.write("movies/Film (2001).mp4", "x");
    s.library("movies", "movies").await;
    assert_eq!((&film().await["video_codec"], streams().await), (&Value::Null, 0));
    // Trying again in vain is not an update.
    assert_eq!(s.rescan().await["files_updated"], 0);

    std::fs::remove_file(&broken).unwrap();
    assert_eq!(s.rescan().await["files_updated"], 1);
    let known = film().await;
    assert_eq!((&known["video_codec"], &known["runtime_sec"]), (&json!("h264"), &json!(60.0)));
    assert_eq!(streams().await, 2);
    assert_eq!(s.rescan().await["files_updated"], 0);

    // Something else changes while the file cannot be read: what is known about it stays.
    std::fs::write(&broken, "").unwrap();
    s.write("movies/Film (2001).nfo", "<movie><title>Renamed</title><runtime>90</runtime></movie>");
    s.write("movies/Film (2001).en.srt", "1\n00:00:01,000 --> 00:00:02,000\nHi\n");
    assert_eq!(s.rescan().await["files_updated"], 1);
    let renamed = film().await;
    assert_eq!(renamed["title"], "Renamed");
    for field in ["video_codec", "audio_codec", "audio_channels", "width", "height", "runtime_sec"] {
        assert_eq!(renamed[field], known[field], "{field}");
    }
    let listed = s.get("/media/1").await["streams"].clone();
    let listed: Vec<_> = listed.as_array().unwrap().iter().map(|s| (&s["index"], &s["external"])).collect();
    assert_eq!(listed, [(&json!(0), &json!(false)), (&json!(1), &json!(false)), (&json!(2), &json!(true))]);

    std::fs::remove_file(&broken).unwrap();
    assert_eq!(s.rescan().await["files_updated"], 1);
    assert_eq!((streams().await, s.rescan().await["files_updated"].clone()), (3, json!(0)));
}
