use sable_core_ext::range::{ByteRange, RangeError, parse_byte_range, parse_byte_ranges};

#[test]
fn parse_closed_start_end_ranges_and_clamping() {
    let r = parse_byte_range("bytes=0-0", 1000).unwrap();
    assert_eq!(r, ByteRange { start: 0, end: 0 });
    assert_eq!(r.len(), 1);
    assert!(!r.is_empty());
    assert_eq!(r.content_range_header(1000), "bytes 0-0/1000");

    let r = parse_byte_range("bytes=0-499", 1000).unwrap();
    assert_eq!(r, ByteRange { start: 0, end: 499 });
    assert_eq!(r.len(), 500);
    assert_eq!(r.content_range_header(1000), "bytes 0-499/1000");

    // Case-insensitive unit + surrounding whitespace
    let r = parse_byte_range("  BYTES = 500-999  ", 1000).unwrap();
    assert_eq!(
        r,
        ByteRange {
            start: 500,
            end: 999
        }
    );

    // End beyond EOF is clamped to total_len - 1 per RFC 9110 §14.1.2
    let r = parse_byte_range("bytes=900-5000", 1000).unwrap();
    assert_eq!(
        r,
        ByteRange {
            start: 900,
            end: 999
        }
    );
    assert_eq!(r.len(), 100);
}

#[test]
fn parse_open_ended_start_ranges() {
    let r = parse_byte_range("bytes=0-", 1000).unwrap();
    assert_eq!(r, ByteRange { start: 0, end: 999 });
    assert_eq!(r.len(), 1000);

    let r = parse_byte_range("bytes=950-", 1000).unwrap();
    assert_eq!(
        r,
        ByteRange {
            start: 950,
            end: 999
        }
    );
    assert_eq!(r.len(), 50);

    let r = parse_byte_range("bytes=999-", 1000).unwrap();
    assert_eq!(
        r,
        ByteRange {
            start: 999,
            end: 999
        }
    );
    assert_eq!(r.len(), 1);
}

#[test]
fn parse_suffix_ranges() {
    let r = parse_byte_range("bytes=-500", 1000).unwrap();
    assert_eq!(
        r,
        ByteRange {
            start: 500,
            end: 999
        }
    );
    assert_eq!(r.len(), 500);

    let r = parse_byte_range("bytes=-1", 1000).unwrap();
    assert_eq!(
        r,
        ByteRange {
            start: 999,
            end: 999
        }
    );

    // Suffix larger than or equal to total_len returns full representation
    let r = parse_byte_range("bytes=-1000", 1000).unwrap();
    assert_eq!(r, ByteRange { start: 0, end: 999 });

    let r = parse_byte_range("bytes=-99999", 1000).unwrap();
    assert_eq!(r, ByteRange { start: 0, end: 999 });
}

#[test]
fn unsatisfiable_416_cases_and_content_range() {
    // Start at or past EOF
    let err = parse_byte_range("bytes=1000-", 1000).unwrap_err();
    assert_eq!(err, RangeError::Unsatisfiable { total_len: 1000 });
    assert_eq!(err.content_range_header().as_deref(), Some("bytes */1000"));

    assert_eq!(
        parse_byte_range("bytes=1000-1500", 1000).unwrap_err(),
        RangeError::Unsatisfiable { total_len: 1000 }
    );

    // Zero-length suffix is unsatisfiable per RFC 9110 §14.1.2
    assert_eq!(
        parse_byte_range("bytes=-0", 1000).unwrap_err(),
        RangeError::Unsatisfiable { total_len: 1000 }
    );

    // Empty representation (total_len == 0) makes every syntactically valid range 416
    for header in ["bytes=0-0", "bytes=0-", "bytes=-10"] {
        let err = parse_byte_range(header, 0).unwrap_err();
        assert_eq!(err, RangeError::Unsatisfiable { total_len: 0 });
        assert_eq!(err.content_range_header().as_deref(), Some("bytes */0"));
    }
}

#[test]
fn malformed_headers_rejected() {
    let malformed = [
        "",
        "bytes=",
        "bytes=-",
        "items=0-5",
        "bytes 0-5",
        "bytes=10-5",
        "bytes=-5-10",
        "bytes=+0-5",
        "bytes=0-5-10",
        "bytes=abc-def",
        "bytes=0 - 5",
        "bytes=0-5,",
        "bytes=,0-5",
    ];
    for header in malformed {
        assert_eq!(
            parse_byte_range(header, 1000).unwrap_err(),
            RangeError::MalformedHeader,
            "expected MalformedHeader for '{header}'"
        );
    }
}

#[test]
fn multi_range_parsing_and_single_range_rejection() {
    // Single-range API rejects multi-range headers explicitly
    assert_eq!(
        parse_byte_range("bytes=0-99, 200-299", 1000).unwrap_err(),
        RangeError::MultipleRangesNotSupported
    );

    // Multi-range API parses all satisfiable ranges and drops unsatisfiable ones
    let ranges = parse_byte_ranges("bytes=0-99, 2000-3000, -50", 1000).unwrap();
    assert_eq!(
        ranges,
        vec![
            ByteRange { start: 0, end: 99 },
            ByteRange {
                start: 950,
                end: 999
            },
        ]
    );

    // If ALL ranges in a multi-range header are unsatisfiable -> 416
    assert_eq!(
        parse_byte_ranges("bytes=2000-3000, -0", 1000).unwrap_err(),
        RangeError::Unsatisfiable { total_len: 1000 }
    );

    // Syntax error in ANY entry rejects the whole header as MalformedHeader
    assert_eq!(
        parse_byte_ranges("bytes=0-99, bad", 1000).unwrap_err(),
        RangeError::MalformedHeader
    );
}

#[test]
fn u64_boundary_and_overflow_safety() {
    let r = parse_byte_range("bytes=0-18446744073709551615", 500).unwrap();
    assert_eq!(r, ByteRange { start: 0, end: 499 });

    let r = parse_byte_range("bytes=-18446744073709551615", 500).unwrap();
    assert_eq!(r, ByteRange { start: 0, end: 499 });

    assert_eq!(
        parse_byte_range("bytes=18446744073709551615-", 500).unwrap_err(),
        RangeError::Unsatisfiable { total_len: 500 }
    );

    // Integer overflow (> u64::MAX) must return MalformedHeader, never panic
    assert_eq!(
        parse_byte_range("bytes=0-18446744073709551616", 500).unwrap_err(),
        RangeError::MalformedHeader
    );
}
