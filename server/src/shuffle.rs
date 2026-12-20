//! True library-wide shuffle.
//!
//! A shuffle session is a "deck": one permutation of *every* matching track id, computed
//! once and then only ever sliced. Pages therefore cost the same at any offset, never
//! repeat a track, and carry no bias towards whatever a client happened to have loaded.

use std::{
    collections::{BTreeSet, HashMap},
    num::NonZeroUsize,
    sync::Arc,
};

use lru::LruCache;
use parking_lot::Mutex;
use rand::{Rng, SeedableRng, rngs::ChaCha20Rng};
use rusqlite::{Connection, OptionalExtension};
use sable_core_ext::shuffle::shuffle_in_place_seeded;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    db::write_tx,
    error::{ApiError, ApiResult},
    models::{Id, Track},
    queries::{self, Filter},
};

/// Sessions kept in memory across all users, and on disk for each user.
const CACHED_SESSIONS: NonZeroUsize = NonZeroUsize::new(32).unwrap();
const STORED_SESSIONS_PER_USER: i64 = 20;
/// Seeds have to survive a round trip through a JavaScript number.
const MAX_SEED: u64 = 1 << 53;
/// Deck positions looked up at a time once a page turned out to contain deleted tracks.
const REFILL: usize = 500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Uniform,
    #[default]
    Smart,
}

impl Mode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Uniform => "uniform",
            Self::Smart => "smart",
        }
    }
}

/// Which tracks take part. Stored with the session so that a reshuffle can pick up
/// tracks that were added in the meantime.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Selection {
    pub library_id: Option<Id>,
    pub genre: Option<String>,
    pub artist_id: Option<Id>,
    pub album_id: Option<Id>,
    pub playlist_id: Option<Id>,
    #[serde(deserialize_with = "null_as_default")]
    pub lossless_only: bool,
    #[serde(deserialize_with = "null_as_default")]
    pub favorites_only: bool,
}

fn null_as_default<'de, D: serde::Deserializer<'de>, T: Default + Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug)]
struct Deck {
    user_id: i64,
    mode: Mode,
    seed: i64,
    selection: Selection,
    ids: Vec<i64>,
}

#[derive(Debug, Serialize)]
pub struct ShufflePage {
    pub session_id: String,
    pub seed: i64,
    pub mode: Mode,
    pub total_tracks: usize,
    pub offset: usize,
    /// Where the next page starts. More than `tracks.len()` after `offset` when tracks were
    /// deleted since the deck was dealt.
    pub next_offset: usize,
    /// The end of the deck has been reached.
    pub exhausted: bool,
    pub tracks: Vec<Track>,
}

pub struct ShuffleStore {
    cache: Mutex<LruCache<String, Arc<Deck>>>,
}

impl Default for ShuffleStore {
    fn default() -> Self {
        Self { cache: Mutex::new(LruCache::new(CACHED_SESSIONS)) }
    }
}

/// What to shuffle and how.
#[derive(Debug, Default, Deserialize)]
pub struct ShuffleRequest {
    mode: Option<Mode>,
    seed: Option<i64>,
    #[serde(flatten)]
    selection: Selection,
    start_track_id: Option<Id>,
    /// Size of the first page; never of the deck.
    pub limit: Option<usize>,
}

impl ShuffleStore {
    pub fn create(
        &self,
        conn: &mut Connection,
        user_id: i64,
        request: ShuffleRequest,
        limit: usize,
    ) -> ApiResult<ShufflePage> {
        let ShuffleRequest { mode, seed, selection, start_track_id: start, .. } = request;
        if let Some(playlist) = selection.playlist_id {
            queries::require_playlist(conn, user_id, playlist)?;
        }
        let session_id = new_session_id();
        let seed = seed.unwrap_or_else(new_seed);
        let deck = deal(conn, user_id, mode.unwrap_or_default(), seed, selection, start.map(|s| s.0))?;
        if let Some(start) = start
            && deck.ids.first() != Some(&start.0)
        {
            return Err(ApiError::bad_request("start_track_id is not part of the selected tracks"));
        }
        self.save(conn, &session_id, deck)?;
        self.page(conn, user_id, &session_id, 0, limit)
    }

    /// Up to `limit` tracks from `offset` on. Positions of tracks that have been deleted are
    /// skipped, so a page is only short at the end of the deck.
    pub fn page(
        &self,
        conn: &mut Connection,
        user_id: i64,
        session_id: &str,
        offset: usize,
        limit: usize,
    ) -> ApiResult<ShufflePage> {
        let deck = self.load(conn, user_id, session_id)?;
        let mut tracks = Vec::new();
        let mut next_offset = offset.min(deck.ids.len());
        let mut lookup = limit;
        while tracks.len() < limit && next_offset < deck.ids.len() {
            let rest = &deck.ids[next_offset..];
            let ids = &rest[..lookup.min(rest.len())];
            let mut live = queries::tracks_by_ids(conn, user_id, ids)?;
            live.truncate(limit - tracks.len());
            let full = tracks.len() + live.len() == limit;
            // A full page ends right behind its last track, whatever else was looked up.
            let last = live.last().filter(|_| full).and_then(|t| ids.iter().position(|id| *id == t.id.0));
            next_offset += last.map_or(ids.len(), |i| i + 1);
            tracks.append(&mut live);
            lookup = limit.max(REFILL);
        }
        Ok(ShufflePage {
            session_id: session_id.to_owned(),
            seed: deck.seed,
            mode: deck.mode,
            total_tracks: deck.ids.len(),
            offset,
            next_offset,
            exhausted: next_offset >= deck.ids.len(),
            tracks,
        })
    }

    /// Deals a new permutation with a new seed as a new session. The old one is left alone, so
    /// that a page of it that is still under way cannot mix two decks.
    pub fn reshuffle(
        &self,
        conn: &mut Connection,
        user_id: i64,
        session_id: &str,
        mode: Option<Mode>,
        keep_current: Option<Id>,
        limit: usize,
    ) -> ApiResult<ShufflePage> {
        let old = self.load(conn, user_id, session_id)?;
        // A current track that has since left the selection is simply not kept.
        let deck = deal(
            conn,
            user_id,
            mode.unwrap_or(old.mode),
            new_seed(),
            old.selection.clone(),
            keep_current.map(|id| id.0),
        )?;
        let session_id = new_session_id();
        self.save(conn, &session_id, deck)?;
        self.page(conn, user_id, &session_id, 0, limit)
    }

    fn load(&self, conn: &Connection, user_id: i64, session_id: &str) -> ApiResult<Arc<Deck>> {
        let cached = self.cache.lock().get(session_id).cloned();
        let deck = match cached {
            Some(deck) => Some(deck),
            None => read_deck(conn, session_id)?.map(|deck| {
                let deck = Arc::new(deck);
                self.cache.lock().put(session_id.to_owned(), deck.clone());
                deck
            }),
        };
        // Someone else's session is indistinguishable from one that does not exist.
        deck.filter(|d| d.user_id == user_id).ok_or_else(|| ApiError::not_found("Shuffle session"))
    }

    /// Stores a new session. Decks are never changed afterwards.
    fn save(&self, conn: &mut Connection, session_id: &str, deck: Deck) -> ApiResult<()> {
        let blob: Vec<u8> = deck.ids.iter().flat_map(|id| id.to_le_bytes()).collect();
        let tx = write_tx(conn)?;
        tx.prepare_cached(
            "INSERT INTO shuffle_sessions (id, user_id, mode, seed, filter, deck, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?
        .execute((
            session_id,
            deck.user_id,
            deck.mode.as_str(),
            deck.seed,
            serde_json::to_string(&deck.selection)?,
            blob,
            chrono::Utc::now().timestamp_micros(),
        ))?;
        let evicted: Vec<String> = tx
            .prepare_cached(
                "DELETE FROM shuffle_sessions WHERE id IN (
                     SELECT id FROM shuffle_sessions WHERE user_id = ?1 ORDER BY updated_at DESC LIMIT -1 OFFSET ?2)
                 RETURNING id",
            )?
            .query_map((deck.user_id, STORED_SESSIONS_PER_USER), |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        tx.commit()?;
        let mut cache = self.cache.lock();
        for id in evicted {
            cache.pop(&id);
        }
        cache.put(session_id.to_owned(), Arc::new(deck));
        Ok(())
    }
}

fn read_deck(conn: &Connection, session_id: &str) -> ApiResult<Option<Deck>> {
    let row = conn
        .prepare_cached("SELECT user_id, mode, seed, filter, deck FROM shuffle_sessions WHERE id = ?1")?
        .query_row([session_id], |r| {
            Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get::<_, String>(3)?, r.get::<_, Vec<u8>>(4)?))
        })
        .optional()?;
    let Some((user_id, mode, seed, selection, blob)) = row else { return Ok(None) };
    Ok(Some(Deck {
        user_id,
        mode: if mode == Mode::Uniform.as_str() { Mode::Uniform } else { Mode::Smart },
        seed,
        selection: serde_json::from_str(&selection)?,
        ids: blob.as_chunks::<8>().0.iter().map(|bytes| i64::from_le_bytes(*bytes)).collect(),
    }))
}

fn deal(
    conn: &Connection,
    user_id: i64,
    mode: Mode,
    seed: i64,
    selection: Selection,
    start: Option<i64>,
) -> ApiResult<Deck> {
    let mut filter = Filter::new(user_id);
    filter.eq("t.library_id", selection.library_id);
    filter.eq("t.genre", selection.genre.clone().filter(|g| !g.is_empty()));
    filter.eq("t.album_id", selection.album_id);
    filter.artist(selection.artist_id);
    if let Some(playlist) = selection.playlist_id {
        let id = filter.bind(playlist.0);
        filter.push(format!("t.id IN (SELECT track_id FROM playlist_items WHERE playlist_id = {id})"));
    }
    if selection.lossless_only {
        filter.push("t.lossless = 1");
    }
    if selection.favorites_only {
        filter.push(queries::FAVORITE_TRACK);
    }
    // Ordered by id: a seed always reproduces the same deck for the same tracks.
    let tracks: Vec<(i64, i64)> = conn
        .prepare(&format!("SELECT t.id, t.artist_id FROM tracks t {} ORDER BY t.id", filter.where_sql()))?
        .query_map(filter.params(), |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let ids = match mode {
        Mode::Uniform => uniform(&tracks, seed, start),
        Mode::Smart => smart(&tracks, seed, start),
    };
    Ok(Deck { user_id, mode, seed, selection, ids })
}

fn new_session_id() -> String {
    format!("shuf_{}", hex::encode(rand::random::<[u8; 16]>()))
}

fn new_seed() -> i64 {
    (rand::random::<u64>() % MAX_SEED) as i64
}

/// ChaCha20 keyed with the hashed seed. Places artists in [`smart`] decks.
fn rng(seed: i64) -> ChaCha20Rng {
    ChaCha20Rng::from_seed(
        Sha256::new().chain_update(b"bopfin-shuffle-v1").chain_update(seed.to_le_bytes()).finalize().into(),
    )
}

fn unit(rng: &mut impl Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64
}

/// Every permutation is equally likely. `tracks` are `(track id, artist id)` pairs.
fn uniform(tracks: &[(i64, i64)], seed: i64, start: Option<i64>) -> Vec<i64> {
    let mut ids: Vec<i64> = tracks.iter().map(|t| t.0).collect();
    shuffle_in_place_seeded(&mut ids, seed as u64);
    if let Some(i) = start.and_then(|s| ids.iter().position(|id| *id == s)) {
        ids.swap(0, i);
    }
    ids
}

/// Spreads each artist evenly over the whole deck and never plays the same artist twice
/// in a row, unless one artist has more tracks than all others together can separate.
///
/// `sable_core_ext` has a similar shuffle, but falls back to clustering artists when one of
/// them owns close to half of the library, and cannot begin with a given track.
fn smart(tracks: &[(i64, i64)], seed: i64, start: Option<i64>) -> Vec<i64> {
    let mut rng = rng(seed);
    let mut shuffled = tracks.to_vec();
    shuffle_in_place_seeded(&mut shuffled, rng.next_u64());
    let start = start.and_then(|s| shuffled.iter().copied().find(|(id, _)| *id == s));

    // Stacks of tracks by artist; artists are numbered in shuffled, hence random, order.
    let mut numbers: HashMap<i64, usize> = HashMap::new();
    let mut stacks: Vec<Vec<i64>> = Vec::new();
    for (id, artist) in &shuffled {
        let number = *numbers.entry(*artist).or_insert_with(|| {
            stacks.push(Vec::new());
            stacks.len() - 1
        });
        stacks[number].push(*id);
    }
    let mut first = None;
    if let Some((id, artist)) = start {
        let number = numbers[&artist];
        let stack = &mut stacks[number];
        // The stack is popped from the end.
        if let Some(i) = stack.iter().position(|t| *t == id) {
            let last = stack.len() - 1;
            stack.swap(i, last);
        }
        first = Some(number);
    }
    let order = artist_order(&stacks.iter().map(Vec::len).collect::<Vec<_>>(), first, &mut rng);
    order.into_iter().filter_map(|artist| stacks[artist].pop()).collect()
}

/// Decides which artist plays at each position, given how many tracks each one has.
fn artist_order(counts: &[usize], first: Option<usize>, rng: &mut impl Rng) -> Vec<usize> {
    let total: usize = counts.iter().sum();
    let Some((top, &most)) = counts.iter().enumerate().max_by_key(|(_, n)| **n) else { return Vec::new() };

    // With `others` separators there is room for this many runs of the top artist.
    let others = total - most;
    let leads = first.is_none_or(|f| f == top);
    let runs = others + usize::from(leads);
    if most > runs {
        // Repeats are unavoidable: keep the runs as short and as equal as possible.
        let mut rest = counts.to_vec();
        rest[top] = 0;
        let rest = artist_order(&rest, first.filter(|f| *f != top), rng);
        let mut lengths: Vec<usize> = (0..runs).map(|i| most / runs + usize::from(i < most % runs)).collect();
        shuffle_in_place_seeded(&mut lengths, rng.next_u64());
        let mut lengths = lengths.into_iter();
        let mut order = Vec::with_capacity(total);
        if leads {
            order.extend(std::iter::repeat_n(top, lengths.next().unwrap_or(0)));
        }
        for artist in rest {
            order.push(artist);
            order.extend(std::iter::repeat_n(top, lengths.next().unwrap_or(0)));
        }
        return order;
    }

    // Each artist's tracks are due at evenly spaced points with a random phase and a
    // little jitter. Walking through them in that order spreads artists over the deck.
    // An ordered set rather than a heap, because forcing an artist removes them from the middle.
    let mut due: BTreeSet<(u64, usize)> = BTreeSet::new();
    let mut due_time = vec![0; counts.len()];
    let phase: Vec<f64> = counts.iter().map(|_| unit(rng)).collect();
    let mut due_at = |artist: usize, nth: usize| {
        let at = (nth as f64 + 0.75 * phase[artist] + 0.25 * unit(rng)) / counts[artist] as f64;
        (at * (1u64 << 52) as f64) as u64
    };
    for artist in (0..counts.len()).filter(|a| counts[*a] > 0) {
        due_time[artist] = due_at(artist, 0);
        due.insert((due_time[artist], artist));
    }
    let mut remaining = counts.to_vec();
    let mut by_count: BTreeSet<(usize, usize)> = counts.iter().enumerate().map(|(a, n)| (*n, a)).collect();
    let mut order: Vec<usize> = Vec::with_capacity(total);
    let mut forced = first;
    while order.len() < total {
        let last = order.last().copied();
        let left = total - order.len();
        // Once an artist makes up more than half of what is left, every other slot has to
        // go to them. Checking this at each step is what guarantees a valid ending.
        let critical = by_count.last().filter(|(n, _)| 2 * n > left).map(|(_, a)| *a);
        let artist = match forced.take().or(critical) {
            Some(artist) => artist,
            // At most the first one in line can be the artist that has just played.
            None => match due.iter().map(|(_, a)| *a).find(|a| Some(*a) != last) {
                Some(artist) => artist,
                None => break,
            },
        };
        due.remove(&(due_time[artist], artist));
        by_count.remove(&(remaining[artist], artist));
        remaining[artist] -= 1;
        by_count.insert((remaining[artist], artist));
        if remaining[artist] > 0 {
            due_time[artist] = due_at(artist, counts[artist] - remaining[artist]);
            due.insert((due_time[artist], artist));
        }
        order.push(artist);
    }
    order
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use sable_core_ext::shuffle::theoretical_min_adjacencies;

    use super::*;

    /// `counts[i]` tracks by artist `i`, in library order.
    fn library(counts: &[usize]) -> Vec<(i64, i64)> {
        let artists = counts.iter().enumerate().flat_map(|(a, n)| std::iter::repeat_n(a as i64, *n));
        artists.enumerate().map(|(id, artist)| (id as i64 + 1, artist)).collect()
    }

    fn assert_permutation(tracks: &[(i64, i64)], deck: &[i64]) {
        assert_eq!(deck.len(), tracks.len());
        assert_eq!(deck.iter().collect::<HashSet<_>>(), tracks.iter().map(|t| &t.0).collect());
    }

    fn repeats(tracks: &[(i64, i64)], deck: &[i64]) -> usize {
        let artist: HashMap<i64, i64> = tracks.iter().copied().collect();
        deck.windows(2).filter(|w| artist[&w[0]] == artist[&w[1]]).count()
    }

    #[test]
    fn decks_are_complete_and_reproducible() {
        let tracks = library(&[500; 24]);
        for deal in [uniform, smart] {
            let deck = deal(&tracks, 7, None);
            assert_permutation(&tracks, &deck);
            assert_eq!(deck, deal(&tracks, 7, None));
            assert_ne!(deck, deal(&tracks, 8, None));
            let deck = deal(&tracks, 7, Some(4321));
            assert_eq!(deck[0], 4321);
            assert_permutation(&tracks, &deck);
            assert!(deal(&[], 1, None).is_empty());
            assert_eq!(deal(&library(&[1]), 1, Some(99)), [1]);
        }
    }

    #[test]
    fn uniform_has_no_positional_bias() {
        // Where does the first track of a 10-track library land over many seeds?
        let tracks = library(&[10]);
        let mut landed = [0; 10];
        for seed in 0..10_000 {
            let deck = uniform(&tracks, seed, None);
            landed[deck.iter().position(|id| *id == 1).unwrap()] += 1;
        }
        // Chi-squared with 9 degrees of freedom; 27.9 is the 0.1% critical value.
        let chi2: f64 = landed.iter().map(|n| (f64::from(*n) - 1000.0).powi(2) / 1000.0).sum();
        assert!(chi2 < 27.9, "{landed:?}");
    }

    #[test]
    fn smart_never_repeats_an_artist_when_avoidable() {
        let cases: &[&[usize]] = &[
            &[1, 1],
            &[2, 1],
            &[3, 2, 1],
            &[5, 5],
            &[6, 5],
            &[50, 30, 20, 1],
            &[500, 200, 200, 101],
            &[3, 3, 3],
            &[1; 40],
            &[400, 3, 9, 27, 81, 243, 60],
        ];
        for counts in cases {
            let tracks = library(counts);
            for seed in 0..200 {
                let deck = smart(&tracks, seed, None);
                assert_permutation(&tracks, &deck);
                assert_eq!(repeats(&tracks, &deck), 0, "{counts:?} seed {seed}");
            }
        }
    }

    #[test]
    fn smart_with_a_start_track_stays_spaced() {
        let tracks = library(&[50, 30, 20, 5]);
        for (seed, (start, _)) in tracks.iter().enumerate() {
            let deck = smart(&tracks, seed as i64, Some(*start));
            assert_eq!(deck[0], *start);
            assert_permutation(&tracks, &deck);
            assert_eq!(repeats(&tracks, &deck), 0);
        }
    }

    #[test]
    fn smart_minimises_unavoidable_repeats() {
        // 80 tracks in 21 runs: at least 59 repeats, and no run longer than 4.
        let tracks = library(&[80, 12, 8]);
        for seed in 0..50 {
            let deck = smart(&tracks, seed, None);
            assert_permutation(&tracks, &deck);
            assert_eq!(repeats(&tracks, &deck), theoretical_min_adjacencies(100, 80));
            let run = deck.chunk_by(|a, b| *a <= 80 && *b <= 80).map(<[i64]>::len).max();
            assert_eq!(run, Some(4));
        }
        // A start track by someone else takes away the leading run.
        let deck = smart(&library(&[3, 1]), 1, Some(4));
        assert_eq!(deck[0], 4);
        let deck = smart(&library(&[3]), 1, Some(2));
        assert_eq!((deck[0], deck.len()), (2, 3));
    }

    #[test]
    fn smart_is_fast_when_one_artist_owns_half_of_the_library() {
        // Every other slot is forced, which used to cost a pass over all artists each time.
        let mut counts = vec![1; 50_000];
        counts[0] = 50_000;
        let tracks = library(&counts);
        let started = std::time::Instant::now();
        let deck = smart(&tracks, 1, None);
        let elapsed = started.elapsed();
        assert_permutation(&tracks, &deck);
        assert_eq!(repeats(&tracks, &deck), 0);
        // Takes milliseconds when optimised, and minutes in a debug build if it is quadratic.
        assert!(elapsed < std::time::Duration::from_secs(3), "{elapsed:?}");
    }

    #[test]
    fn smart_spreads_artists_over_the_whole_deck() {
        let tracks = library(&[100, 900, 900, 900, 200]);
        let deck = smart(&tracks, 3, None);
        // Each tenth of the deck should hold about a tenth of the first artist.
        for part in deck.chunks(300) {
            let n = part.iter().filter(|id| **id <= 100).count();
            assert!((7..=13).contains(&n), "{n}");
        }
    }
}
