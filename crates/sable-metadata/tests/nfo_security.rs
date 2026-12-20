//! The parsers must be immune to hostile documents: external entities (XXE), entity
//! expansion ("billion laughs"), deep nesting, huge inputs. Also encoding robustness.

mod common;

use common::write;
use sable_metadata::{
    NfoError, parse_album_nfo, parse_artist_nfo, parse_episode_nfo, parse_movie_nfo,
    parse_movie_nfo_file, parse_season_nfo, parse_series_nfo,
};

#[test]
fn external_file_entity_is_rejected() {
    let secret = tempfile::tempdir().unwrap();
    let path = write(secret.path(), "secret.txt", "TOP-SECRET-CONTENT");
    let xml = format!(
        "<?xml version=\"1.0\"?><!DOCTYPE movie [<!ENTITY xxe SYSTEM \"file://{}\">]><movie><title>&xxe;</title></movie>",
        path.display()
    );
    let result = parse_movie_nfo(&xml);
    assert!(
        matches!(result, Err(NfoError::EntityDeclaration)),
        "got {result:?}"
    );
}

#[test]
fn external_http_entity_is_rejected_without_network() {
    let xml = "<!DOCTYPE movie [<!ENTITY xxe SYSTEM \"http://127.0.0.1:9/never\">]><movie><title>&xxe;</title></movie>";
    assert!(matches!(
        parse_movie_nfo(xml),
        Err(NfoError::EntityDeclaration)
    ));
}

#[test]
fn parameter_entity_is_rejected() {
    let xml = "<!DOCTYPE movie [<!ENTITY % pe SYSTEM \"file:///etc/passwd\">%pe;]><movie><title>x</title></movie>";
    assert!(matches!(
        parse_movie_nfo(xml),
        Err(NfoError::EntityDeclaration)
    ));
}

#[test]
fn entity_declarations_are_rejected_case_insensitively() {
    let xml = "<!DOCTYPE movie [<!entity a \"b\">]><movie><title>x</title></movie>";
    assert!(matches!(
        parse_movie_nfo(xml),
        Err(NfoError::EntityDeclaration)
    ));
}

#[test]
fn billion_laughs_is_rejected_before_any_expansion() {
    let xml = r#"<?xml version="1.0"?>
<!DOCTYPE lolz [
 <!ENTITY lol "lol">
 <!ENTITY lol2 "&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;">
 <!ENTITY lol3 "&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;">
 <!ENTITY lol4 "&lol3;&lol3;&lol3;&lol3;&lol3;&lol3;&lol3;&lol3;&lol3;&lol3;">
]>
<movie><title>&lol4;</title></movie>"#;
    assert!(matches!(
        parse_movie_nfo(xml),
        Err(NfoError::EntityDeclaration)
    ));
}

#[test]
fn undeclared_entities_are_errors_not_passthrough() {
    let result = parse_movie_nfo("<movie><title>&nbsp;&xxe;</title></movie>");
    assert!(
        matches!(result, Err(NfoError::UnknownEntity(ref name)) if name == "nbsp"),
        "got {result:?}"
    );
}

#[test]
fn plain_doctype_without_entities_is_tolerated() {
    let m = parse_movie_nfo("<!DOCTYPE movie><movie><title>Fine</title></movie>").unwrap();
    assert_eq!(m.title.as_deref(), Some("Fine"));
}

#[test]
fn every_parser_rejects_entity_declarations() {
    let doc = |root: &str| {
        format!("<!DOCTYPE {root} [<!ENTITY e \"x\">]><{root}><title>&e;</title></{root}>")
    };
    assert!(parse_movie_nfo(doc("movie")).is_err());
    assert!(parse_series_nfo(doc("tvshow")).is_err());
    assert!(parse_season_nfo(doc("season")).is_err());
    assert!(parse_episode_nfo(doc("episodedetails")).is_err());
    assert!(parse_album_nfo(doc("album")).is_err());
    assert!(parse_artist_nfo(doc("artist")).is_err());
}

#[test]
fn file_url_in_plain_text_is_just_text() {
    let m = parse_movie_nfo("<movie><title>file:///etc/passwd</title></movie>").unwrap();
    assert_eq!(m.title.as_deref(), Some("file:///etc/passwd"));
}

#[test]
fn deep_nesting_is_rejected() {
    let depth = 5_000;
    let xml = format!(
        "<movie>{}{}</movie>",
        "<a>".repeat(depth),
        "</a>".repeat(depth)
    );
    assert!(matches!(
        parse_movie_nfo(xml),
        Err(NfoError::TooDeep { .. })
    ));
}

#[test]
fn oversized_input_is_rejected() {
    let big = vec![b' '; 17 * 1024 * 1024];
    assert!(matches!(
        parse_movie_nfo(&big),
        Err(NfoError::TooLarge { .. })
    ));
}

#[test]
fn oversized_file_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.nfo");
    std::fs::write(&path, vec![b'a'; 17 * 1024 * 1024]).unwrap();
    assert!(matches!(
        parse_movie_nfo_file(&path),
        Err(NfoError::TooLarge { .. })
    ));
}

#[test]
fn excessive_element_count_is_rejected() {
    let xml = format!("<movie>{}</movie>", "<tag/>".repeat(260_000));
    assert!(matches!(
        parse_movie_nfo(xml),
        Err(NfoError::TooManyNodes { .. })
    ));
}

#[test]
fn malformed_xml_is_an_error_not_a_panic() {
    for bad in [
        "<movie><title>x</movie>",
        "<movie>",
        "<movie><title></movie></title>",
        "<movie attr=></movie>",
    ] {
        assert!(parse_movie_nfo(bad).is_err(), "should reject {bad:?}");
    }
}

#[test]
fn binary_garbage_never_panics() {
    let garbage: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
    assert!(parse_movie_nfo(&garbage).is_err());
}

#[test]
fn invalid_character_reference_is_an_error() {
    assert!(parse_movie_nfo("<movie><title>&#0;</title></movie>").is_err());
}

#[test]
fn utf8_bom_is_stripped() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice("<movie><title>Bom</title></movie>".as_bytes());
    assert_eq!(
        parse_movie_nfo(&bytes).unwrap().title.as_deref(),
        Some("Bom")
    );
}

#[test]
fn utf16_documents_are_decoded() {
    let text = "<movie><title>Wide é</title></movie>";
    let mut le = vec![0xFF, 0xFE];
    le.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(
        parse_movie_nfo(&le).unwrap().title.as_deref(),
        Some("Wide é")
    );
    let mut be = vec![0xFE, 0xFF];
    be.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    assert_eq!(
        parse_movie_nfo(&be).unwrap().title.as_deref(),
        Some("Wide é")
    );
}

#[test]
fn latin1_documents_fall_back_gracefully() {
    let mut bytes = b"<movie><title>Caf".to_vec();
    bytes.push(0xE9); // é in ISO-8859-1, invalid as UTF-8
    bytes.extend_from_slice(b"</title></movie>");
    assert_eq!(
        parse_movie_nfo(&bytes).unwrap().title.as_deref(),
        Some("Café")
    );
}

#[test]
fn cdata_sections_are_text() {
    let m = parse_movie_nfo("<movie><plot><![CDATA[<b>bold</b> & raw]]></plot></movie>").unwrap();
    assert_eq!(m.overview.as_deref(), Some("<b>bold</b> & raw"));
}

#[test]
fn comments_and_processing_instructions_are_ignored() {
    let m = parse_movie_nfo(
        "<?xml version=\"1.0\"?><?pi data?><!-- c --><movie><!-- c --><title>T</title></movie>",
    )
    .unwrap();
    assert_eq!(m.title.as_deref(), Some("T"));
}

#[test]
fn namespaced_tags_use_their_local_names() {
    let m = parse_movie_nfo("<movie xmlns:k=\"urn:kodi\"><k:title>Namespaced</k:title></movie>")
        .unwrap();
    assert_eq!(m.title.as_deref(), Some("Namespaced"));
}
