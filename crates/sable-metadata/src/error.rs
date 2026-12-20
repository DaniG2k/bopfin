//! Error type shared by every NFO parser.

use std::fmt;
use std::io;
use std::path::PathBuf;

/// Everything that can go wrong while reading or parsing an `.nfo` file.
#[derive(Debug)]
pub enum NfoError {
    /// An empty path was given to a `*_file` helper.
    EmptyPath,
    /// The document has no content at all (or only whitespace).
    EmptyInput,
    /// The file could not be read.
    Io { path: PathBuf, source: io::Error },
    /// The document exceeds the parser's size limit.
    TooLarge { limit: usize },
    /// The XML is malformed.
    Xml(String),
    /// The document declares entities (`<!ENTITY ...>`). They are refused outright
    /// so external-entity and entity-expansion attacks are impossible.
    EntityDeclaration,
    /// The text references an entity that is not one of the five XML predefined ones.
    UnknownEntity(String),
    /// Elements are nested deeper than the parser allows.
    TooDeep { limit: usize },
    /// The document contains more elements than the parser allows.
    TooManyNodes { limit: usize },
    /// The document has no root element of the kind the parser handles.
    UnexpectedRoot {
        expected: &'static [&'static str],
        found: String,
    },
}

impl fmt::Display for NfoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPath => f.write_str("nfo path is empty"),
            Self::EmptyInput => f.write_str("nfo document is empty"),
            Self::Io { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Self::TooLarge { limit } => write!(f, "nfo document exceeds {limit} bytes"),
            Self::Xml(message) => write!(f, "malformed nfo xml: {message}"),
            Self::EntityDeclaration => f.write_str("nfo documents may not declare entities"),
            Self::UnknownEntity(name) => write!(f, "unsupported xml entity `&{name};`"),
            Self::TooDeep { limit } => write!(f, "nfo elements nested deeper than {limit}"),
            Self::TooManyNodes { limit } => write!(f, "nfo has more than {limit} elements"),
            Self::UnexpectedRoot { expected, found } => {
                write!(f, "expected root element {expected:?}, found `{found}`")
            }
        }
    }
}

impl std::error::Error for NfoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
