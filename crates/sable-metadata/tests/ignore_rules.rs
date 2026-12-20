//! Pure `.ignore` pattern semantics. Ported from Jellyfin's `DotIgnoreIgnoreRuleTest`
//! (`CheckIgnoreRules_*`), plus gitignore-style behaviour the library relies on.

use sable_metadata::ignore::{IgnoreRules, check_ignore_rules, check_ignore_rules_with};

const RULE1: &[&str] = &["SPs"];
const RULE2: &[&str] = &["SPs", "!thebestshot.mkv"];
const RULE3: &[&str] = &[
    "*.txt",
    r"{\colortbl;\red255\green255\blue255;}",
    "videos/",
    r"\invalid\escape\sequence",
    "*.mkv",
];
const RULE4: &[&str] = &[
    r"{\colortbl;\red255\green255\blue255;}",
    r"\invalid\escape\sequence",
];

fn assert_cases(rules: &[&str], cases: &[(&str, bool)]) {
    for (path, expected) in cases {
        assert_eq!(
            check_ignore_rules(path, rules, false),
            *expected,
            "{path} against {rules:?}"
        );
    }
}

#[test]
fn basic_pattern_matches_any_path_component_case_insensitively() {
    assert_cases(
        RULE1,
        &[
            ("f:/cd/sps/ffffff.mkv", true),
            ("cd/sps/ffffff.mkv", true),
            ("/cd/sps/ffffff.mkv", true),
            ("cd/other/ffffff.mkv", false),
        ],
    );
}

#[test]
fn negate_pattern_re_includes_the_file() {
    assert_cases(
        RULE2,
        &[
            ("f:/cd/sps/ffffff.mkv", true),
            ("cd/sps/ffffff.mkv", true),
            ("/cd/sps/ffffff.mkv", true),
            ("f:/cd/sps/thebestshot.mkv", false),
            ("cd/sps/thebestshot.mkv", false),
            ("/cd/sps/thebestshot.mkv", false),
        ],
    );
}

#[test]
fn mixed_valid_and_invalid_patterns_skip_the_invalid_ones() {
    assert_cases(
        RULE3,
        &[
            ("test.txt", true),
            ("videos/movie.mp4", true),
            ("movie.mkv", true),
            ("test.mp3", false),
        ],
    );
}

#[test]
fn only_invalid_patterns_fall_back_to_ignore_all() {
    assert_cases(
        RULE4,
        &[("any-file.txt", true), ("any/path/to/file.mkv", true)],
    );
}

#[test]
fn windows_paths_are_normalised_by_default() {
    assert_cases(
        RULE1,
        &[
            (r"C:\cd\sps\ffffff.mkv", true),
            (r"D:\media\sps\movie.mkv", true),
            (r"\\server\share\sps\file.mkv", true),
        ],
    );
    assert_cases(
        RULE2,
        &[
            (r"C:\cd\sps\ffffff.mkv", true),
            (r"C:\cd\sps\thebestshot.mkv", false),
        ],
    );
    assert_cases(
        RULE3,
        &[
            (r"C:\videos\movie.mp4", true),
            (r"D:\documents\test.txt", true),
            (r"E:\music\song.mp3", false),
        ],
    );
}

#[test]
fn windows_paths_do_not_match_without_normalisation() {
    for path in [r"C:\cd\sps\ffffff.mkv", r"D:\media\sps\movie.mkv"] {
        assert!(
            !check_ignore_rules_with(path, RULE1, false, false),
            "{path}"
        );
    }
}

#[test]
fn explicit_normalisation_flag_matches_the_default() {
    assert!(check_ignore_rules_with(
        r"C:\cd\sps\ffffff.mkv",
        RULE1,
        false,
        true
    ));
}

#[test]
fn empty_rule_list_ignores_everything() {
    assert!(check_ignore_rules::<&str>(
        "anything/at/all.mkv",
        &[],
        false
    ));
}

#[test]
fn whitespace_only_rules_ignore_everything() {
    assert!(IgnoreRules::parse("   \n\t\n   ").is_ignore_all());
    assert!(IgnoreRules::parse("").is_ignore_all());
}

#[test]
fn comment_only_file_ignores_nothing() {
    let rules = IgnoreRules::parse("# nothing to see\n\n# really\n");
    assert!(!rules.is_ignore_all());
    assert_eq!(rules.matches("movie.mkv", false), None);
}

#[test]
fn comments_blank_lines_and_crlf_are_handled() {
    let rules = IgnoreRules::parse("# header\r\n\r\n*.nfo\r\n");
    assert_eq!(rules.rule_count(), 1);
    assert_eq!(rules.matches("a/b.nfo", false), Some(true));
}

#[test]
fn counts_invalid_patterns() {
    let rules = IgnoreRules::parse("*.txt\n\\bad\\escape\n");
    assert_eq!((rules.rule_count(), rules.invalid_count()), (1, 1));
}

#[test]
fn trailing_slash_matches_directories_only() {
    let rules = IgnoreRules::parse("videos/");
    assert_eq!(rules.matches("videos", true), Some(true));
    assert_eq!(
        rules.matches("videos", false),
        None,
        "a *file* called videos is untouched"
    );
    assert_eq!(
        rules.matches("videos/movie.mp4", false),
        Some(true),
        "contents of the directory"
    );
}

#[test]
fn slash_in_the_middle_anchors_to_the_ignore_file_directory() {
    let rules = IgnoreRules::parse("extras/trailers");
    assert_eq!(rules.matches("extras/trailers", true), Some(true));
    assert_eq!(rules.matches("extras/trailers/a.mkv", false), Some(true));
    assert_eq!(rules.matches("movie/extras/trailers", true), None);
}

#[test]
fn leading_slash_anchors_to_the_ignore_file_directory() {
    let rules = IgnoreRules::parse("/sample.mkv");
    assert_eq!(rules.matches("sample.mkv", false), Some(true));
    assert_eq!(rules.matches("sub/sample.mkv", false), None);
}

#[test]
fn unanchored_pattern_matches_at_any_depth() {
    let rules = IgnoreRules::parse("sample.mkv");
    assert_eq!(rules.matches("sample.mkv", false), Some(true));
    assert_eq!(rules.matches("a/b/c/sample.mkv", false), Some(true));
}

#[test]
fn star_does_not_cross_directories_when_anchored() {
    let rules = IgnoreRules::parse("a/*.mkv");
    assert_eq!(rules.matches("a/x.mkv", false), Some(true));
    assert_eq!(rules.matches("a/b/x.mkv", false), None);
}

#[test]
fn double_star_crosses_directories() {
    let rules = IgnoreRules::parse("a/**/x.mkv");
    assert_eq!(rules.matches("a/x.mkv", false), Some(true));
    assert_eq!(rules.matches("a/b/c/x.mkv", false), Some(true));
}

#[test]
fn question_mark_and_character_classes() {
    let rules = IgnoreRules::parse("disc?.mkv\n[xyz]-sample.mkv");
    assert_eq!(rules.matches("disc1.mkv", false), Some(true));
    assert_eq!(rules.matches("disc12.mkv", false), None);
    assert_eq!(rules.matches("x-sample.mkv", false), Some(true));
    assert_eq!(rules.matches("w-sample.mkv", false), None);
}

#[test]
fn braces_are_literal_not_alternation() {
    let rules = IgnoreRules::parse("{a,b}.mkv");
    assert_eq!(rules.matches("a.mkv", false), None);
    assert_eq!(rules.matches("{a,b}.mkv", false), Some(true));
}

#[test]
fn escaped_special_characters_are_literal() {
    let rules = IgnoreRules::parse(r"\#hash.mkv");
    assert_eq!(rules.matches("#hash.mkv", false), Some(true));
    let rules = IgnoreRules::parse(r"\!bang.mkv");
    assert_eq!(rules.matches("!bang.mkv", false), Some(true));
}

#[test]
fn last_matching_rule_wins() {
    let rules = IgnoreRules::parse("*.mkv\n!keep.mkv\nkeep.mkv");
    assert_eq!(
        rules.matches("keep.mkv", false),
        Some(true),
        "re-ignored by the final rule"
    );
    let rules = IgnoreRules::parse("*.mkv\n!keep.mkv");
    assert_eq!(rules.matches("keep.mkv", false), Some(false));
    assert_eq!(rules.matches("other.mkv", false), Some(true));
}

#[test]
fn negating_a_directory_re_includes_its_contents() {
    let rules = IgnoreRules::parse("*\n!Keep/");
    assert_eq!(rules.matches("Keep/movie.mkv", false), Some(false));
}

#[test]
fn dot_segments_and_double_slashes_are_ignored() {
    let rules = IgnoreRules::parse("a.mkv");
    assert_eq!(rules.matches("./sub//a.mkv", false), Some(true));
    assert_eq!(rules.matches("", true), None);
}

#[test]
fn unicode_names_match() {
    let rules = IgnoreRules::parse("Épisode*");
    assert_eq!(rules.matches("épisode 1.mkv", false), Some(true));
}

#[test]
fn directory_flag_is_irrelevant_for_plain_patterns() {
    assert!(check_ignore_rules("a/b", &["b"], true));
    assert!(check_ignore_rules("a/b", &["b"], false));
}

#[test]
fn rules_can_be_owned_strings() {
    let rules = vec![String::from("*.tmp")];
    assert!(check_ignore_rules("x.tmp", &rules, false));
}
