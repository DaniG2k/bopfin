use std::borrow::Cow;
use std::cmp::Ordering;

use sable_core_ext::strings::{
    count_char, escape_process_argument, has_diacritics, has_diacritics_utf16, left_part,
    natural_cmp, natural_cmp_case_insensitive, parse_comma_delimited,
    parse_comma_or_pipe_delimited, parse_pipe_delimited, remove_diacritics,
    remove_diacritics_utf16, right_part, sanitize_filename, sort_title, strip_leading_articles,
    strip_sort_articles,
};

/// Ported from `Jellyfin.Extensions.Tests/StringExtensionsTests.cs::RemoveDiacritics_ValidInput_Corrects`.
#[test]
fn remove_diacritics_ported_jellyfin_cases_and_ranma_half() {
    let cases = [
        ("", ""),
        ("Indiana Jones", "Indiana Jones"),
        ("åäö", "aao"),
        ("Jön", "Jon"),
        ("Jönssonligan", "Jonssonligan"),
        ("Kieślowski", "Kieslowski"),
        ("Cidadão Kane", "Cidadao Kane"),
        ("운명처럼 널 사랑해", "운명처럼 널 사랑해"),
        ("애타는 로맨스", "애타는 로맨스"),
        ("Le cœur a ses raisons", "Le coeur a ses raisons"),
        ("Béla Tarr", "Bela Tarr"),
        ("Ranma ½", "Ranma ½"),
        ("らんま½", "らんま½"),
        ("Björk — Homogenic", "Bjork — Homogenic"),
    ];

    for (input, expected) in cases {
        assert_eq!(
            remove_diacritics(input),
            expected,
            "remove_diacritics failed for '{input}'"
        );
    }

    // Invalid UTF-16 unpaired surrogate case ("a\ud800b" -> "ab")
    let utf16_with_surrogate: [u16; 3] = [b'a' as u16, 0xD800, b'b' as u16];
    assert_eq!(remove_diacritics_utf16(&utf16_with_surrogate), "ab");
    assert!(has_diacritics_utf16(&utf16_with_surrogate));
}

/// Ported from `Jellyfin.Extensions.Tests/StringExtensionsTests.cs::HasDiacritics_ValidInput_Corrects`.
#[test]
fn has_diacritics_ported_jellyfin_cases() {
    let cases = [
        ("", false),
        ("Indiana Jones", false),
        ("åäö", true),
        ("Jön", true),
        ("Jönssonligan", true),
        ("Kieślowski", true),
        ("Cidadão Kane", true),
        ("운명처럼 널 사랑해", false),
        ("애타는 로맨스", false),
        ("Le cœur a ses raisons", true),
        ("Béla Tarr", true),
        ("Ranma ½", false),
    ];

    for (input, expected) in cases {
        assert_eq!(
            has_diacritics(input),
            expected,
            "has_diacritics failed for '{input}'"
        );
    }
}

/// Ported from `Jellyfin.Extensions.Tests/StringExtensionsTests.cs::ReadOnlySpan_Count_Success`.
#[test]
fn count_char_ported_jellyfin_cases() {
    assert_eq!(count_char("", '_'), 0);
    assert_eq!(count_char("___", '_'), 3);
    assert_eq!(count_char("test\0", '\0'), 1);
    assert_eq!(
        count_char("Imdb=tt0119567|Tmdb=330|TmdbCollection=328", '|'),
        2
    );
}

/// Ported from `Jellyfin.Extensions.Tests/StringExtensionsTests.cs::LeftPart_ValidArgsCharNeedle_Correct`.
#[test]
fn left_part_ported_jellyfin_cases() {
    assert_eq!(left_part("", 'q'), "");
    assert_eq!(left_part("Banana split", ' '), "Banana");
    assert_eq!(left_part("Banana split", 'q'), "Banana split");
    assert_eq!(left_part("Banana split 2", ' '), "Banana");
}

/// Ported from `Jellyfin.Extensions.Tests/StringExtensionsTests.cs::RightPart_ValidArgsCharNeedle_Correct`.
#[test]
fn right_part_ported_jellyfin_cases() {
    assert_eq!(right_part("", 'q'), "");
    assert_eq!(right_part("Banana split", ' '), "split");
    assert_eq!(right_part("Banana split", 'q'), "Banana split");
    assert_eq!(right_part("Banana split.", '.'), "");
    assert_eq!(right_part("Banana split 2", ' '), "2");
}

/// Ported from `Jellyfin.Extensions.Tests/StringExtensionsTests.cs::EscapeProcessArgument_*`.
#[test]
fn escape_process_argument_ported_jellyfin_cases() {
    let cases = [
        ("", ""),
        ("/media/movies/Film.mkv", "/media/movies/Film.mkv"),
        (r"C:\media\movies\Film.mkv", r"C:\media\movies\Film.mkv"),
        (r#"/media/a"b.mkv"#, r#"/media/a\"b.mkv"#),
        (r#"/media/a\"b.mkv"#, r#"/media/a\\\"b.mkv"#),
        (r#"/media/a\\"b.mkv"#, r#"/media/a\\\\\"b.mkv"#),
        (r#"/media/a\b"c.mkv"#, r#"/media/a\b\"c.mkv"#),
        (r"/media/trailing\", r"/media/trailing\\"),
        (
            r#"/media/evil\" -f lavfi -i sine .mkv"#,
            r#"/media/evil\\\" -f lavfi -i sine .mkv"#,
        ),
    ];

    for (input, expected) in cases {
        assert_eq!(escape_process_argument(input).as_ref(), expected);
    }

    // Zero-allocation borrowed fast path when nothing needs escaping.
    assert!(matches!(
        escape_process_argument("/media/movies/Film with spaces.mkv"),
        Cow::Borrowed(_)
    ));
    assert!(matches!(
        escape_process_argument(r"C:\media\movies\Film.mkv"),
        Cow::Borrowed(_)
    ));
}

#[test]
fn natural_cmp_orders_numbers_naturally_and_is_strict_total_order() {
    assert_eq!(natural_cmp("Track 2", "Track 10"), Ordering::Less);
    assert_eq!(natural_cmp("Track 10", "Track 2"), Ordering::Greater);
    assert_eq!(natural_cmp("Track 2", "Track 2"), Ordering::Equal);

    let mut titles = vec![
        "Track 10",
        "Track 2",
        "Track 1",
        "Track 100",
        "Track 20",
        "Track 02",
        "Track 3",
    ];
    titles.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(
        titles,
        vec![
            "Track 1",
            "Track 2",
            "Track 02",
            "Track 3",
            "Track 10",
            "Track 20",
            "Track 100",
        ]
    );

    // Arbitrarily large integers must not overflow u64.
    assert_eq!(
        natural_cmp(
            "ep 99999999999999999999999999999999999",
            "ep 100000000000000000000000000000000000"
        ),
        Ordering::Less
    );

    // Case-insensitive natural ordering
    assert_eq!(
        natural_cmp_case_insensitive("track 2", "Track 10"),
        Ordering::Less
    );
    assert_eq!(
        natural_cmp_case_insensitive("album", "Album"),
        Ordering::Greater
    );
}

#[test]
fn sort_title_strips_leading_articles_and_preserves_edge_cases() {
    assert_eq!(strip_sort_articles("The Matrix"), "Matrix");
    assert_eq!(strip_sort_articles("the matrix"), "matrix");
    assert_eq!(
        strip_sort_articles("A Clockwork Orange"),
        "Clockwork Orange"
    );
    assert_eq!(
        strip_sort_articles("An American Werewolf in London"),
        "American Werewolf in London"
    );
    assert_eq!(strip_sort_articles("Theater"), "Theater");
    assert_eq!(strip_sort_articles("The"), "The");
    assert_eq!(strip_sort_articles("A-Team"), "A-Team");
    assert_eq!(strip_sort_articles("  The   Shining  "), "Shining");

    // Custom non-English articles
    assert_eq!(
        strip_leading_articles("Les Misérables", &["le", "la", "les"]),
        "Misérables"
    );

    // Combined sort_title folds diacritics while preserving Ranma ½
    assert_eq!(
        sort_title("The Béla Tarr Collection"),
        "Bela Tarr Collection"
    );
    assert_eq!(sort_title("The Ranma ½ OVA"), "Ranma ½ OVA");
}

#[test]
fn sanitize_filename_handles_forbidden_chars_reserved_names_and_dots() {
    assert_eq!(sanitize_filename("Normal Track.flac"), "Normal Track.flac");
    assert_eq!(
        sanitize_filename("AC/DC: Back in Black?"),
        "AC_DC_ Back in Black_"
    );
    assert_eq!(sanitize_filename("bad\0name\x07.mp3"), "bad_name_.mp3");
    assert_eq!(sanitize_filename("trailing..."), "trailing");
    assert_eq!(sanitize_filename("   "), "_");
    assert_eq!(sanitize_filename("."), "_");
    assert_eq!(sanitize_filename(".."), "_");
    assert_eq!(sanitize_filename("CON"), "_CON");
    assert_eq!(sanitize_filename("nul.txt"), "_nul.txt");
    assert_eq!(sanitize_filename("COM1.mp3"), "_COM1.mp3");
    assert_eq!(sanitize_filename("LPT9"), "_LPT9");
    assert_eq!(
        sanitize_filename("Ranma ½ - Ep 01.mkv"),
        "Ranma ½ - Ep 01.mkv"
    );
}

/// Ported from `Jellyfin.Extensions.Tests/Json/Converters/JsonCommaDelimitedCollectionTests.cs`
/// plus pipe-delimited support.
#[test]
fn delimited_list_parsing_handles_commas_pipes_spaces_and_empties() {
    assert_eq!(parse_comma_delimited(""), Vec::<&str>::new());
    assert_eq!(parse_comma_delimited("a,b,c"), vec!["a", "b", "c"]);
    assert_eq!(parse_comma_delimited("a, b, c"), vec!["a", "b", "c"]);
    assert_eq!(
        parse_comma_delimited("MoveUp,,MoveDown"),
        vec!["MoveUp", "MoveDown"]
    );
    assert_eq!(
        parse_pipe_delimited("Rock | Jazz || Ambient | "),
        vec!["Rock", "Jazz", "Ambient"]
    );
    assert_eq!(
        parse_comma_or_pipe_delimited("Sci-Fi, Action | Drama, , Thriller"),
        vec!["Sci-Fi", "Action", "Drama", "Thriller"]
    );
}
