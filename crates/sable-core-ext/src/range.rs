//! RFC 9110 §14.1.2 HTTP `Range: bytes=...` parser for media streaming and seeking.

use std::fmt;

/// Resolved inclusive byte range `[start, end]` within a representation of known length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ByteRange {
    /// Zero-based inclusive start offset.
    pub start: u64,
    /// Zero-based inclusive end offset (`start <= end < total_len`).
    pub end: u64,
}

impl ByteRange {
    /// Returns the number of bytes covered by this inclusive range (`end - start + 1`).
    #[must_use]
    pub const fn len(&self) -> u64 {
        self.end - self.start + 1
    }

    /// Always returns `false` since a valid resolved [`ByteRange`] always contains at least 1 byte.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        false
    }

    /// Formats the corresponding RFC 9110 §14.4 `Content-Range` response header value
    /// (e.g. `"bytes 0-99/1000"`).
    #[must_use]
    pub fn content_range_header(&self, total_len: u64) -> String {
        format!("bytes {}-{}/{total_len}", self.start, self.end)
    }
}

/// Errors produced when parsing or evaluating an HTTP `Range` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RangeError {
    /// Header is syntactically invalid or uses a unit other than `bytes`.
    MalformedHeader,
    /// Header specifies multiple comma-separated byte ranges where only a single range is accepted.
    MultipleRangesNotSupported,
    /// None of the syntactically valid byte ranges overlap the representation (HTTP 416).
    Unsatisfiable { total_len: u64 },
}

impl RangeError {
    /// For [`RangeError::Unsatisfiable`], formats the RFC 9110 §14.4 `Content-Range`
    /// header value required on HTTP 416 responses (`"bytes */<total_len>"`).
    #[must_use]
    pub fn content_range_header(&self) -> Option<String> {
        match self {
            Self::Unsatisfiable { total_len } => Some(format!("bytes */{total_len}")),
            _ => None,
        }
    }
}

impl fmt::Display for RangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedHeader => write!(f, "malformed HTTP Range header"),
            Self::MultipleRangesNotSupported => {
                write!(f, "multiple byte ranges are not supported by this endpoint")
            }
            Self::Unsatisfiable { total_len } => {
                write!(f, "byte range not satisfiable for length {total_len}")
            }
        }
    }
}

impl std::error::Error for RangeError {}

#[derive(Debug, Clone, Copy)]
enum RawSpec {
    /// `start-end` (both bounds inclusive, `start <= end`).
    Closed { start: u64, end: u64 },
    /// `start-` (open-ended to EOF).
    FromStart { start: u64 },
    /// `-suffix` (last `suffix` bytes).
    Suffix { length: u64 },
}

fn parse_strict_u64(s: &str) -> Result<u64, RangeError> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RangeError::MalformedHeader);
    }
    s.parse::<u64>().map_err(|_| RangeError::MalformedHeader)
}

fn parse_raw_specs(header: &str) -> Result<Vec<RawSpec>, RangeError> {
    let trimmed = header.trim();
    let Some((unit, spec_list)) = trimmed.split_once('=') else {
        return Err(RangeError::MalformedHeader);
    };
    if !unit.trim().eq_ignore_ascii_case("bytes") {
        return Err(RangeError::MalformedHeader);
    }
    let spec_list = spec_list.trim();
    if spec_list.is_empty() {
        return Err(RangeError::MalformedHeader);
    }

    let mut specs = Vec::new();
    for raw in spec_list.split(',') {
        let token = raw.trim();
        let Some((left, right)) = token.split_once('-') else {
            return Err(RangeError::MalformedHeader);
        };
        if right.contains('-') {
            return Err(RangeError::MalformedHeader);
        }

        let spec = match (left.is_empty(), right.is_empty()) {
            (true, true) => return Err(RangeError::MalformedHeader),
            (true, false) => RawSpec::Suffix {
                length: parse_strict_u64(right)?,
            },
            (false, true) => RawSpec::FromStart {
                start: parse_strict_u64(left)?,
            },
            (false, false) => {
                let start = parse_strict_u64(left)?;
                let end = parse_strict_u64(right)?;
                if start > end {
                    return Err(RangeError::MalformedHeader);
                }
                RawSpec::Closed { start, end }
            }
        };
        specs.push(spec);
    }

    Ok(specs)
}

fn resolve_spec(spec: RawSpec, total_len: u64) -> Option<ByteRange> {
    if total_len == 0 {
        return None;
    }
    let last_byte = total_len - 1;
    match spec {
        RawSpec::Closed { start, end } => {
            if start >= total_len {
                None
            } else {
                Some(ByteRange {
                    start,
                    end: end.min(last_byte),
                })
            }
        }
        RawSpec::FromStart { start } => {
            if start >= total_len {
                None
            } else {
                Some(ByteRange {
                    start,
                    end: last_byte,
                })
            }
        }
        RawSpec::Suffix { length } => {
            if length == 0 {
                None
            } else {
                Some(ByteRange {
                    start: total_len.saturating_sub(length),
                    end: last_byte,
                })
            }
        }
    }
}

/// Parses an RFC 9110 `Range: bytes=...` header expecting a single byte range.
///
/// Supports:
/// - `bytes=start-end` (clamps `end` to `total_len - 1` when `start < total_len`)
/// - `bytes=start-` (open-ended range to EOF)
/// - `bytes=-suffix` (last `suffix` bytes; clamped to `0..=total_len - 1` when `suffix >= total_len`)
///
/// Returns [`RangeError::Unsatisfiable`] (HTTP 416) when `total_len == 0`, `start >= total_len`,
/// or `suffix == 0`.
pub fn parse_byte_range(header: &str, total_len: u64) -> Result<ByteRange, RangeError> {
    let specs = parse_raw_specs(header)?;
    if specs.len() > 1 {
        return Err(RangeError::MultipleRangesNotSupported);
    }
    resolve_spec(specs[0], total_len).ok_or(RangeError::Unsatisfiable { total_len })
}

/// Parses an RFC 9110 `Range: bytes=...` header supporting one or more comma-separated ranges.
///
/// Syntactic validity of every range specifier is checked first; unsatisfiable individual
/// ranges are dropped per RFC 9110 §14.1.2, and [`RangeError::Unsatisfiable`] (HTTP 416)
/// is returned if zero ranges remain satisfiable.
pub fn parse_byte_ranges(header: &str, total_len: u64) -> Result<Vec<ByteRange>, RangeError> {
    let specs = parse_raw_specs(header)?;
    let resolved: Vec<ByteRange> = specs
        .into_iter()
        .filter_map(|s| resolve_spec(s, total_len))
        .collect();
    if resolved.is_empty() {
        Err(RangeError::Unsatisfiable { total_len })
    } else {
        Ok(resolved)
    }
}
