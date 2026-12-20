// Adapted from Jellyfin.Naming.Tests (Jellyfin contributors). See tests/LICENSE.
use sable_naming::video::{resolve, resolve_directory, resolve_stacks};

#[test]
fn simple_stack() {
    let paths = [
        "Bad Boys (2006) part1.mkv",
        "Bad Boys (2006) part2.mkv",
        "Bad Boys (2006) part3.mkv",
        "Bad Boys (2006) part4.mkv",
        "Bad Boys (2006)-trailer.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 1);
    assert_eq!(
        (stacks[0].name, stacks[0].files.len()),
        ("Bad Boys (2006)", 4)
    );
}

#[test]
fn false_positives() {
    let paths = ["Bad Boys (2006).mkv", "Bad Boys (2007).mkv"];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 0);
}

#[test]
fn false_positives2() {
    let paths = ["Bad Boys 2006.mkv", "Bad Boys 2007.mkv"];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 0);
}

#[test]
fn false_positives3() {
    let paths = ["300 (2006).mkv", "300 (2007).mkv"];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 0);
}

#[test]
fn false_positives4() {
    let paths = ["300 2006.mkv", "300 2007.mkv"];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 0);
}

#[test]
fn false_positives5() {
    let paths = [
        "Star Trek 1 - The motion picture.mkv",
        "Star Trek 2- The wrath of khan.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 0);
}

#[test]
fn false_positives6() {
    let paths = [
        "Red Riding in the Year of Our Lord 1983 (2009).mkv",
        "Red Riding in the Year of Our Lord 1980 (2009).mkv",
        "Red Riding in the Year of Our Lord 1974 (2009).mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 0);
}

#[test]
fn stack_name() {
    let paths = [
        "d:/movies/300 2006 part1.mkv",
        "d:/movies/300 2006 part2.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 1);
    assert_eq!((stacks[0].name, stacks[0].files.len()), ("300 2006", 2));
}

#[test]
fn resolve_files_given_part_in_middle_of_name_returns_no_stack() {
    let paths = [
        "Bad Boys (2006).part1.stv.unrated.multi.1080p.bluray.x264-rough.mkv",
        "Bad Boys (2006).part2.stv.unrated.multi.1080p.bluray.x264-rough.mkv",
        "Bad Boys (2006).part3.stv.unrated.multi.1080p.bluray.x264-rough.mkv",
        "Bad Boys (2006).part4.stv.unrated.multi.1080p.bluray.x264-rough.mkv",
        "Bad Boys (2006)-trailer.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 0);
}

#[test]
fn resolve_files_file_names_with_missing_part_type_returns_no_stack() {
    let paths = [
        "Bad Boys (2006).mkv",
        "Bad Boys (2006) 1.mkv",
        "Bad Boys (2006) 2.mkv",
        "Bad Boys (2006) 3.mkv",
        "Bad Boys (2006)-trailer.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 0);
}

#[test]
fn simple_stack_with_numeric_name() {
    let paths = [
        "300 (2006) part1.mkv",
        "300 (2006) part2.mkv",
        "300 (2006) part3.mkv",
        "300 (2006) part4.mkv",
        "300 (2006)-trailer.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 1);
    assert_eq!((stacks[0].name, stacks[0].files.len()), ("300 (2006)", 4));
}

#[test]
fn mixed_expressions_not_allowed() {
    let paths = [
        "Bad Boys (2006) part1.mkv",
        "Bad Boys (2006) part2.mkv",
        "Bad Boys (2006) part3.mkv",
        "Bad Boys (2006) parta.mkv",
        "Bad Boys (2006)-trailer.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 1);
    assert_eq!(
        (stacks[0].name, stacks[0].files.len()),
        ("Bad Boys (2006)", 3)
    );
}

#[test]
fn dual_stacks() {
    let paths = [
        "Bad Boys (2006) part1.mkv",
        "Bad Boys (2006) part2.mkv",
        "Bad Boys (2006) part3.mkv",
        "Bad Boys (2006) part4.mkv",
        "Bad Boys (2006)-trailer.mkv",
        "300 (2006) part1.mkv",
        "300 (2006) part2.mkv",
        "300 (2006) part3.mkv",
        "300 (2006)-trailer.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 2);
    assert_eq!(
        (stacks[1].name, stacks[1].files.len()),
        ("Bad Boys (2006)", 4)
    );
    assert_eq!((stacks[0].name, stacks[0].files.len()), ("300 (2006)", 3));
}

#[test]
fn directories() {
    let paths = ["blah blah - cd 1", "blah blah - cd 2"];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve_directory));
    assert_eq!(stacks.len(), 1);
    assert_eq!((stacks[0].name, stacks[0].files.len()), ("blah blah", 2));
}

#[test]
fn missing_parttype() {
    let paths = ["300a.mkv", "300b.mkv", "300c.mkv", "300-trailer.mkv"];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 0);
}

#[test]
fn fail_sequence() {
    let paths = [
        "300 part1.mkv",
        "300 part2.mkv",
        "Avatar",
        "Avengers part1.mkv",
        "Avengers part2.mkv",
        "Avengers part3.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 2);
    assert_eq!((stacks[0].name, stacks[0].files.len()), ("300", 2));
    assert_eq!((stacks[1].name, stacks[1].files.len()), ("Avengers", 3));
}

#[test]
fn mixed_expressions() {
    let paths = [
        "Bad Boys (2006) part1.mkv",
        "Bad Boys (2006) part2.mkv",
        "Bad Boys (2006) part3.mkv",
        "Bad Boys (2006) part4.mkv",
        "Bad Boys (2006)-trailer.mkv",
        "300 (2006) parta.mkv",
        "300 (2006) partb.mkv",
        "300 (2006) partc.mkv",
        "300 (2006) partd.mkv",
        "300 (2006)-trailer.mkv",
        "300a.mkv",
        "300b.mkv",
        "300c.mkv",
        "300-trailer.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 2);
    assert_eq!((stacks[0].name, stacks[0].files.len()), ("300 (2006)", 4));
    assert_eq!(
        (stacks[1].name, stacks[1].files.len()),
        ("Bad Boys (2006)", 4)
    );
}

#[test]
fn alpha_limit_of_four() {
    let paths = [
        "300 (2006) parta.mkv",
        "300 (2006) partb.mkv",
        "300 (2006) partc.mkv",
        "300 (2006) partd.mkv",
        "300 (2006) parte.mkv",
        "300 (2006) partf.mkv",
        "300 (2006) partg.mkv",
        "300 (2006)-trailer.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 1);
    assert_eq!((stacks[0].name, stacks[0].files.len()), ("300 (2006)", 4));
}

#[test]
fn mixed() {
    let stacks = resolve_stacks([
        resolve("Bad Boys (2006) part1.mkv").unwrap(),
        resolve("Bad Boys (2006) part2.mkv").unwrap(),
        resolve_directory("300 (2006) part2").unwrap(),
        resolve_directory("300 (2006) part3").unwrap(),
        resolve_directory("300 (2006) part1").unwrap(),
    ]);
    assert_eq!(stacks.len(), 2);
    assert_eq!((stacks[0].name, stacks[0].files.len()), ("300 (2006)", 3));
    assert_eq!(
        (stacks[1].name, stacks[1].files.len()),
        ("Bad Boys (2006)", 2)
    );
}

#[test]
fn names_without_parts() {
    let paths = [
        "Harry Potter and the Deathly Hallows.mkv",
        "Harry Potter and the Deathly Hallows 1.mkv",
        "Harry Potter and the Deathly Hallows 2.mkv",
        "Harry Potter and the Deathly Hallows 3.mkv",
        "Harry Potter and the Deathly Hallows 4.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 0);
}

#[test]
fn numbers_appearing_before_part_number() {
    let paths = [
        "Neverland (2011)[720p][PG][Voted 6.5][Family-Fantasy]part1.mkv",
        "Neverland (2011)[720p][PG][Voted 6.5][Family-Fantasy]part2.mkv",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve));
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0].files.len(), 2);
    assert_eq!(
        stacks[0].name,
        "Neverland (2011)[720p][PG][Voted 6.5][Family-Fantasy]"
    );
}

#[test]
fn multi_discs() {
    let paths = [
        "M:/Movies (DVD)/Movies (Musical)/The Sound of Music/The Sound of Music (1965) (Disc 01)",
        "M:/Movies (DVD)/Movies (Musical)/The Sound of Music/The Sound of Music (1965) (Disc 02)",
    ];
    let stacks = resolve_stacks(paths.into_iter().filter_map(resolve_directory));
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0].files.len(), 2);
}
