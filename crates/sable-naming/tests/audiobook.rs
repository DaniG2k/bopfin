// Adapted from Jellyfin.Naming.Tests (Jellyfin contributors). See tests/LICENSE.
use sable_naming::audiobook::{AudioBookFile, resolve, resolve_list};

fn empty_file() -> AudioBookFile<'static> {
    AudioBookFile {
        path: "",
        container: "",
        part: None,
        chapter: None,
    }
}

#[test]
fn compare_same() {
    let file = empty_file();
    assert_eq!(file.cmp(&file), std::cmp::Ordering::Equal);
}

#[test]
fn compare_absent() {
    assert!(Some(empty_file()) > None);
}

#[test]
fn compare_empty_file() {
    assert_eq!(empty_file().cmp(&empty_file()), std::cmp::Ordering::Equal);
}

#[test]
fn single_file() {
    let path = "/server/AudioBooks/Larry Potter/Larry Potter.mp3";
    assert_eq!(
        resolve(path),
        Some(AudioBookFile {
            path,
            container: "mp3",
            ..empty_file()
        })
    );
}

#[test]
fn chapter() {
    let path = "/server/AudioBooks/Berry Potter/Chapter 1 .ogg";
    assert_eq!(
        resolve(path),
        Some(AudioBookFile {
            path,
            container: "ogg",
            chapter: Some(1),
            ..empty_file()
        })
    );
}

#[test]
fn part_and_chapter() {
    let path = "/server/AudioBooks/Nerry Potter/Part 3 - Chapter 2.mp3";
    assert_eq!(
        resolve(path),
        Some(AudioBookFile {
            path,
            container: "mp3",
            part: Some(3),
            chapter: Some(2)
        })
    );
}

#[test]
fn invalid_extension() {
    assert!(resolve("/server/AudioBooks/Larry Potter/Larry Potter.mp9").is_none());
}

#[test]
fn empty_file_name() {
    assert!(resolve("").is_none());
}

#[test]
fn stack_and_extras() {
    let books = resolve_list([
        "Harry Potter and the Deathly Hallows/Part 1.mp3",
        "Harry Potter and the Deathly Hallows/Part 2.mp3",
        "Harry Potter and the Deathly Hallows/Extra.mp3",
        "Batman/Chapter 1.mp3",
        "Batman/Chapter 2.mp3",
        "Batman/Chapter 3.mp3",
        "Badman/audiobook.mp3",
        "Badman/extra.mp3",
        "Superman (2020)/Part 1.mp3",
        "Superman (2020)/extra.mp3",
        "Ready Player One (2020)/audiobook.mp3",
        "Ready Player One (2020)/extra.mp3",
        ".mp3",
    ]);
    assert_eq!(
        books
            .iter()
            .map(|b| (b.name, b.files.len(), b.extras.len()))
            .collect::<Vec<_>>(),
        [
            ("Harry Potter and the Deathly Hallows", 2, 1),
            ("Batman", 3, 0),
            ("Badman", 1, 1),
            ("Superman", 1, 1),
            ("Ready Player One", 1, 1)
        ]
    );
}

#[test]
fn alternative_versions() {
    let books = resolve_list([
        "Harry Potter and the Deathly Hallows/Chapter 1.ogg",
        "Harry Potter and the Deathly Hallows/Chapter 1.mp3",
        "Deadpool.mp3",
        "Deadpool [HQ].mp3",
        "Superman/audiobook.mp3",
        "Superman/Superman.mp3",
        "Superman/Superman [HQ].mp3",
        "Superman/extra.mp3",
        "Batman/ Chapter 1 .mp3",
        "Batman/Chapter 1[loss-less].mp3",
    ]);
    assert_eq!(
        books
            .iter()
            .map(|b| b.alternate_versions.len())
            .collect::<Vec<_>>(),
        [1, 0, 0, 2, 1]
    );
    assert_eq!(books[3].files[0].path, "Superman/Superman.mp3");
    assert_eq!(
        books[3]
            .alternate_versions
            .iter()
            .map(|f| f.path)
            .collect::<Vec<_>>(),
        ["Superman/audiobook.mp3", "Superman/Superman [HQ].mp3"]
    );
}

#[test]
fn name_year_extraction() {
    let books = resolve_list([
        "Harry Potter and the Deathly Hallows (2007)/Chapter 1.ogg",
        "Batman (2020).ogg",
        "Batman( 2021 ).mp3",
        "Batman(*2021*).mp3",
        "Batman.mp3",
        " + Batman . .mp3",
        " .mp3",
    ]);
    assert_eq!(
        books.iter().map(|b| (b.name, b.year)).collect::<Vec<_>>(),
        [
            ("Harry Potter and the Deathly Hallows", Some(2007)),
            ("Batman", Some(2020)),
            ("Batman", Some(2021)),
            ("Batman(*2021*)", None),
            ("Batman", None),
            ("+ Batman .", None),
            (" ", None)
        ]
    );
}

#[test]
fn with_metadata() {
    let books = resolve_list([
        "Harry Potter and the Deathly Hallows/Chapter 1.ogg",
        "Harry Potter and the Deathly Hallows/Harry Potter and the Deathly Hallows.nfo",
    ]);
    assert_eq!(books.len(), 1);
}

#[test]
fn with_extra() {
    let books = resolve_list([
        "Harry Potter and the Deathly Hallows/Chapter 1.mp3",
        "Harry Potter and the Deathly Hallows/Harry Potter and the Deathly Hallows trailer.mp3",
    ]);
    assert_eq!(books.len(), 1);
}

#[test]
fn without_folder() {
    let books = resolve_list(["Harry Potter and the Deathly Hallows trailer.mp3"]);
    assert_eq!(books.len(), 1);
}

#[test]
fn empty() {
    let books = resolve_list([]);
    assert!(books.is_empty());
}
