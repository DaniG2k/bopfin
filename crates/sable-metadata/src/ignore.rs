//! `.ignore` and `.nomedia` library filtering.
//!
//! * `.nomedia` in a directory hides that directory and everything below it.
//! * `.ignore` holds gitignore-style patterns (case-insensitive). An **empty** (or
//!   whitespace-only) `.ignore`, or one with only unusable patterns, hides everything
//!   below it. A comment-only file hides nothing.
//! * A pattern with a trailing `/` matches directories only; `!pattern` re-includes.
//! * Nested `.ignore` files override outer ones: files are applied outermost to
//!   innermost, the last matching rule wins.
//! * The walk up from a path stops at the outermost configured library root, so a stray
//!   `.ignore` above the library is never consulted.
//!
//! [`IgnoreRules`]/[`check_ignore_rules`] are pure; [`DotIgnore`] reads the file system
//! and caches parsed files per directory, re-reading when the file's mtime or size changes.

use globset::{GlobBuilder, GlobMatcher};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::SystemTime;

pub const IGNORE_FILE: &str = ".ignore";
pub const NOMEDIA_FILE: &str = ".nomedia";

#[derive(Debug, Clone)]
struct Rule {
    matcher: GlobMatcher,
    negated: bool,
    dir_only: bool,
}

enum Line {
    Blank,
    Comment,
    Invalid,
    Rule(Rule),
}

/// A parsed `.ignore` file.
#[derive(Debug, Clone, Default)]
pub struct IgnoreRules {
    rules: Vec<Rule>,
    ignore_all: bool,
    invalid: usize,
}

/// Translate gitignore glob syntax to globset syntax. `None` for an invalid escape.
fn translate(pattern: &str) -> Option<String> {
    let mut out = String::with_capacity(pattern.len() + 4);
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let next = chars.next()?;
                if !matches!(
                    next,
                    ' ' | '#' | '!' | '\\' | '*' | '?' | '[' | ']' | '{' | '}'
                ) {
                    return None;
                }
                out.push('\\');
                out.push(next);
            }
            // gitignore has no alternation; keep braces literal.
            '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    Some(out)
}

fn compile(line: &str) -> Line {
    let line = line.trim();
    if line.is_empty() {
        return Line::Blank;
    }
    if line.starts_with('#') {
        return Line::Comment;
    }
    let (negated, pattern) = line
        .strip_prefix('!')
        .map_or((false, line), |rest| (true, rest));
    let dir_only = pattern.ends_with('/') && !pattern.ends_with("\\/");
    let pattern = pattern.trim_end_matches('/');
    // A slash anywhere but the end ties the pattern to the .ignore file's directory.
    let anchored = pattern.contains('/');
    let pattern = pattern.trim_start_matches('/');
    if pattern.is_empty() {
        return Line::Invalid;
    }
    let Some(translated) = translate(pattern) else {
        return Line::Invalid;
    };
    // globset only folds ASCII case; lower-casing both sides makes matching Unicode-aware.
    let glob = format!(
        "{}{}",
        if anchored { "" } else { "**/" },
        translated.to_lowercase()
    );
    match GlobBuilder::new(&glob)
        .literal_separator(true)
        .backslash_escape(true)
        .build()
    {
        Ok(glob) => Line::Rule(Rule {
            matcher: glob.compile_matcher(),
            negated,
            dir_only,
        }),
        Err(_) => Line::Invalid,
    }
}

impl IgnoreRules {
    pub fn from_lines<I, S>(lines: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let (mut rules, mut comments, mut invalid) = (Vec::new(), 0usize, 0usize);
        for line in lines {
            match compile(line.as_ref()) {
                Line::Blank => {}
                Line::Comment => comments += 1,
                Line::Invalid => invalid += 1,
                Line::Rule(rule) => rules.push(rule),
            }
        }
        // Nothing usable and not merely commented out: the file means "ignore it all".
        let ignore_all = rules.is_empty() && (comments == 0 || invalid > 0);
        Self {
            rules,
            ignore_all,
            invalid,
        }
    }

    pub fn parse(content: &str) -> Self {
        Self::from_lines(content.lines())
    }

    /// `true` when the file ignores everything (empty, whitespace-only, or all patterns unusable).
    pub fn is_ignore_all(&self) -> bool {
        self.ignore_all
    }

    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    /// Number of patterns skipped as unusable.
    pub fn invalid_count(&self) -> usize {
        self.invalid
    }

    /// Decide a path given relative to the directory of the `.ignore` file (`/` separators).
    /// `Some(true)`: ignored; `Some(false)`: re-included by a `!` rule; `None`: no opinion.
    ///
    /// A rule matching a parent directory covers everything inside it, but a later `!`
    /// rule matching the entry itself re-includes it.
    pub fn matches(&self, rel_path: &str, is_dir: bool) -> Option<bool> {
        if self.ignore_all {
            return Some(true);
        }
        let rel_path = rel_path.to_lowercase();
        let parts: Vec<&str> = rel_path
            .split('/')
            .filter(|p| !p.is_empty() && *p != ".")
            .collect();
        let candidates: Vec<(String, bool)> = (1..=parts.len())
            .map(|n| (parts[..n].join("/"), n < parts.len() || is_dir))
            .collect();
        let mut verdict = None;
        for rule in &self.rules {
            let hit = candidates.iter().any(|(path, is_dir_here)| {
                (!rule.dir_only || *is_dir_here) && rule.matcher.is_match(path)
            });
            if hit {
                verdict = Some(!rule.negated);
            }
        }
        verdict
    }
}

/// Check `path` against raw `.ignore` lines. Backslashes are treated as separators.
pub fn check_ignore_rules<S: AsRef<str>>(path: &str, rules: &[S], is_directory: bool) -> bool {
    check_ignore_rules_with(path, rules, is_directory, true)
}

/// Like [`check_ignore_rules`], choosing whether `\` in `path` is a separator.
pub fn check_ignore_rules_with<S: AsRef<str>>(
    path: &str,
    rules: &[S],
    is_directory: bool,
    normalize_path: bool,
) -> bool {
    let rules = IgnoreRules::from_lines(rules);
    let path = if normalize_path {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    };
    rules.matches(&path, is_directory) == Some(true)
}

/// Library roots recorded as `*.mblink` files (one path per file) inside the folders of a
/// user-views directory, e.g. `<views>/Movies/Movies.mblink`. A missing directory yields none.
pub fn library_roots_from_user_views(user_views: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut scan = |dir: &Path| {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("mblink"))
                && let Ok(text) = std::fs::read_to_string(&path)
                && let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty())
            {
                roots.push(PathBuf::from(line));
            }
        }
    };
    scan(user_views);
    if let Ok(entries) = std::fs::read_dir(user_views) {
        for entry in entries.flatten().filter(|e| e.path().is_dir()) {
            scan(&entry.path());
        }
    }
    roots
}

type RootsProvider = Arc<dyn Fn() -> Vec<PathBuf> + Send + Sync>;

struct Cached {
    stamp: (Option<SystemTime>, u64),
    rules: Arc<IgnoreRules>,
}

/// File-system aware `.ignore`/`.nomedia` evaluation with a per-directory cache.
/// Safe to share between threads.
#[derive(Default)]
pub struct DotIgnore {
    cache: Mutex<HashMap<PathBuf, Cached>>,
    roots: RwLock<Option<RootsProvider>>,
    parses: AtomicUsize,
}

impl DotIgnore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Supply the library roots, evaluated on every check so they may change over time.
    pub fn set_library_roots_provider(
        &self,
        provider: impl Fn() -> Vec<PathBuf> + Send + Sync + 'static,
    ) {
        *self.roots.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(provider));
    }

    /// Fixed library roots.
    pub fn set_library_roots(&self, roots: Vec<PathBuf>) {
        self.set_library_roots_provider(move || roots.clone());
    }

    /// Take library roots from the `.mblink` files under `user_views`.
    pub fn set_user_views_path(&self, user_views: PathBuf) {
        self.set_library_roots_provider(move || library_roots_from_user_views(&user_views));
    }

    /// Forget every cached `.ignore` file.
    pub fn clear_directory_cache(&self) {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// How many times a `.ignore` file has been read and parsed (for cache diagnostics).
    pub fn parse_count(&self) -> usize {
        self.parses.load(Ordering::Relaxed)
    }

    fn load(&self, dir: &Path) -> Option<Arc<IgnoreRules>> {
        let file = dir.join(IGNORE_FILE);
        let meta = match std::fs::metadata(&file) {
            Ok(m) if m.is_file() => m,
            _ => {
                self.cache
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(dir);
                return None;
            }
        };
        let stamp = (meta.modified().ok(), meta.len());
        if let Some(hit) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(dir)
            && hit.stamp == stamp
        {
            return Some(Arc::clone(&hit.rules));
        }
        let bytes = std::fs::read(&file).ok()?;
        let rules = Arc::new(IgnoreRules::parse(&String::from_utf8_lossy(&bytes)));
        self.parses.fetch_add(1, Ordering::Relaxed);
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                dir.to_path_buf(),
                Cached {
                    stamp,
                    rules: Arc::clone(&rules),
                },
            );
        Some(rules)
    }

    /// The outermost configured library root containing `path`, if any.
    fn library_root(&self, path: &Path) -> Option<PathBuf> {
        let provider = self
            .roots
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()?;
        provider()
            .into_iter()
            .filter(|root| path.starts_with(root))
            .min_by_key(|root| root.components().count())
    }

    /// Should this file or directory be hidden from the library?
    pub fn should_ignore(&self, path: &Path, is_dir: bool) -> bool {
        let start = if is_dir {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let stop = self.library_root(path);

        // Directories to consult, innermost first, up to and including the stop root.
        let mut dirs = Vec::new();
        let mut current = Some(start);
        while let Some(dir) = current {
            dirs.push(dir);
            if stop.as_deref() == Some(dir) {
                break;
            }
            current = dir.parent().filter(|p| !p.as_os_str().is_empty());
        }

        let mut verdict = None;
        for dir in dirs.into_iter().rev() {
            if dir.join(NOMEDIA_FILE).is_file() {
                return true;
            }
            let Some(rules) = self.load(dir) else {
                continue;
            };
            let Ok(relative) = path.strip_prefix(dir) else {
                continue;
            };
            let relative = relative
                .components()
                .filter_map(|c| match c {
                    Component::Normal(part) => Some(part.to_string_lossy()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/");
            if let Some(decision) = rules.matches(&relative, is_dir) {
                verdict = Some(decision);
            }
        }
        verdict.unwrap_or(false)
    }
}

impl std::fmt::Debug for DotIgnore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DotIgnore")
            .field("parses", &self.parse_count())
            .finish_non_exhaustive()
    }
}
