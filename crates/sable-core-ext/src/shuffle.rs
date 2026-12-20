//! Shuffle utilities and Sable's Global Library Shuffle algorithms.
//!
//! Includes generic in-place Fisher-Yates shuffling (seeded and OS-random) as well as
//! Sable's full-library uniform shuffle and artist-spaced smart shuffle capable of
//! scaling cleanly to 50,000+ tracks with 100% coverage, zero duplicates, and
//! mathematically minimized consecutive same-artist adjacency.

use std::collections::HashMap;

/// Fast, cross-platform deterministic PRNG (Xoshiro256** seeded via SplitMix64).
#[derive(Debug, Clone)]
struct DeterministicRng {
    state: [u64; 4],
}

impl DeterministicRng {
    fn from_seed(mut seed: u64) -> Self {
        let mut next_sm = || {
            seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = seed;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        Self {
            state: [next_sm(), next_sm(), next_sm(), next_sm()],
        }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        let result = self.state[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.state[1] << 17;

        self.state[2] ^= self.state[0];
        self.state[3] ^= self.state[1];
        self.state[1] ^= self.state[2];
        self.state[0] ^= self.state[3];

        self.state[2] ^= t;
        self.state[3] = self.state[3].rotate_left(45);

        result
    }

    /// Unbiased uniform integer in `0..bound` (Lemire's rejection method).
    #[inline]
    fn gen_index(&mut self, bound: usize) -> usize {
        debug_assert!(bound > 0);
        let bound_u64 = bound as u64;
        let threshold = bound_u64.wrapping_neg() % bound_u64;
        loop {
            let x = self.next_u64();
            let prod = u128::from(x) * u128::from(bound_u64);
            let low = prod as u64;
            if low >= threshold {
                return (prod >> 64) as usize;
            }
        }
    }

    /// Uniform `f64` in `[0.0, 1.0)`.
    #[inline]
    fn next_f64(&mut self) -> f64 {
        const SCALE: f64 = 1.0 / ((1u64 << 53) as f64);
        ((self.next_u64() >> 11) as f64) * SCALE
    }
}

/// Shuffles a slice in place using Fisher-Yates with OS randomness.
pub fn shuffle_in_place<T>(items: &mut [T]) {
    let seed: u64 = rand::random();
    shuffle_in_place_seeded(items, seed);
}

/// Shuffles a slice in place using a deterministic Fisher-Yates shuffle driven by `seed`.
pub fn shuffle_in_place_seeded<T>(items: &mut [T], seed: u64) {
    let mut rng = DeterministicRng::from_seed(seed);
    shuffle_with_rng(items, &mut rng);
}

fn shuffle_with_rng<T>(items: &mut [T], rng: &mut DeterministicRng) {
    let len = items.len();
    if len <= 1 {
        return;
    }
    for i in (1..len).rev() {
        let j = rng.gen_index(i + 1);
        items.swap(i, j);
    }
}

/// Returns a uniform permutation of `ids` determined by `seed`.
///
/// Guarantees 100% coverage and zero repeats (every element in `ids` appears exactly once).
#[must_use]
pub fn uniform_shuffle_ids(ids: &[String], seed: u64) -> Vec<String> {
    let mut out = ids.to_vec();
    shuffle_in_place_seeded(&mut out, seed);
    out
}

/// Counts the number of adjacent pairs in `ordered_artists` that share the same artist.
#[must_use]
pub fn count_adjacent_same_artist<S: AsRef<str>>(ordered_artists: &[S]) -> usize {
    ordered_artists
        .windows(2)
        .filter(|w| w[0].as_ref() == w[1].as_ref())
        .count()
}

/// Computes the mathematical lower bound on consecutive same-artist pairs for a library
/// of `total_tracks` tracks where the largest single artist has `max_artist_tracks` tracks.
#[must_use]
pub const fn theoretical_min_adjacencies(total_tracks: usize, max_artist_tracks: usize) -> usize {
    (2 * max_artist_tracks).saturating_sub(total_tracks + 1)
}

/// Sable's Global Library Smart Shuffle.
///
/// Takes `(track_id, artist_id)` pairs and returns a full-library ordering of `track_id`s
/// with:
/// - **100% coverage and zero repeats** (exact permutation of input track IDs),
/// - **Deterministic output** for a given `seed`,
/// - **Uniform full-library spread** for every artist via stratified jittered spacing, and
/// - **Mathematically minimized consecutive same-artist adjacency** (`0` whenever no single
///   artist exceeds `ceil(n / 2)` tracks, and `2 * max_artist_count - n - 1` otherwise).
///
/// Runs in `O(n log n)` time and comfortably handles 50,000+ tracks in milliseconds.
#[must_use]
pub fn smart_artist_spaced_shuffle(items: &[(String, String)], seed: u64) -> Vec<String> {
    let n = items.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![items[0].0.clone()];
    }

    let mut rng = DeterministicRng::from_seed(seed);

    // Group track indices by artist in deterministic first-seen order.
    let mut artist_to_idx: HashMap<&str, usize> = HashMap::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (idx, (_, artist)) in items.iter().enumerate() {
        let group_idx = match artist_to_idx.get(artist.as_str()) {
            Some(&g) => g,
            None => {
                let g = groups.len();
                artist_to_idx.insert(artist.as_str(), g);
                groups.push(Vec::new());
                g
            }
        };
        groups[group_idx].push(idx);
    }

    let max_count = groups.iter().map(Vec::len).max().unwrap_or(0);
    let min_possible = theoretical_min_adjacencies(n, max_count);

    // Shuffle tracks within each artist group.
    for group in &mut groups {
        shuffle_with_rng(group, &mut rng);
    }

    // Stage 1: Stratified jittered placement for natural, full-library spacing.
    #[derive(Clone, Copy)]
    struct PlacedTrack {
        pos: f64,
        tie: u64,
        item_idx: usize,
        artist_idx: usize,
    }

    let mut placed = Vec::with_capacity(n);
    for (artist_idx, group) in groups.iter().enumerate() {
        let k = group.len();
        if k == 1 {
            placed.push(PlacedTrack {
                pos: rng.next_f64(),
                tie: rng.next_u64(),
                item_idx: group[0],
                artist_idx,
            });
        } else {
            let phase = rng.next_f64();
            let k_f64 = k as f64;
            for (rank, &item_idx) in group.iter().enumerate() {
                // Keep jitter within [-0.20, 0.20] of a cell so consecutive tracks of the
                // same artist remain well separated while preserving organic randomness.
                let jitter = (rng.next_f64() - 0.5) * 0.40;
                let pos = (rank as f64 + 0.25 + phase * 0.50 + jitter) / k_f64;
                placed.push(PlacedTrack {
                    pos,
                    tie: rng.next_u64(),
                    item_idx,
                    artist_idx,
                });
            }
        }
    }

    placed.sort_unstable_by(|a, b| a.pos.total_cmp(&b.pos).then_with(|| a.tie.cmp(&b.tie)));

    let mut order: Vec<(usize, usize)> =
        placed.iter().map(|p| (p.item_idx, p.artist_idx)).collect();

    // Stage 2: Fast O(n) local swap-repair pass to eliminate jitter-induced collisions.
    repair_adjacencies(&mut order, min_possible);

    // Stage 3: Guarantee exact theoretical minimum adjacency even under extreme dominance.
    if count_adjacent_idx(&order) > min_possible {
        order = optimal_interleave_slots(&groups, n, &mut rng);
    }

    order
        .into_iter()
        .map(|(item_idx, _)| items[item_idx].0.clone())
        .collect()
}

fn count_adjacent_idx(order: &[(usize, usize)]) -> usize {
    order.windows(2).filter(|w| w[0].1 == w[1].1).count()
}

/// Counts adjacent same-artist conflicts on edges touched by indices `i` and `j`
/// when `order[i].1` is `ai` and `order[j].1` is `aj`.
#[inline]
fn conflict_delta(order: &[(usize, usize)], i: usize, j: usize) -> isize {
    if i == j {
        return 0;
    }
    let (a, b) = if i < j { (i, j) } else { (j, i) };
    let artist_a = order[a].1;
    let artist_b = order[b].1;
    if artist_a == artist_b {
        return 0;
    }

    let n = order.len();
    let mut before = 0isize;
    let mut after = 0isize;

    // Edge (a - 1, a)
    if a > 0 {
        let left = order[a - 1].1;
        if left == artist_a {
            before += 1;
        }
        if left == artist_b {
            after += 1;
        }
    }

    if b == a + 1 {
        // Middle edge (a, b) is symmetric (artist_a != artist_b) so contributes 0 both ways.
    } else {
        // Edge (a, a + 1)
        let right_a = order[a + 1].1;
        if artist_a == right_a {
            before += 1;
        }
        if artist_b == right_a {
            after += 1;
        }
        // Edge (b - 1, b)
        let left_b = order[b - 1].1;
        if left_b == artist_b {
            before += 1;
        }
        if left_b == artist_a {
            after += 1;
        }
    }

    // Edge (b, b + 1)
    if b + 1 < n {
        let right_b = order[b + 1].1;
        if artist_b == right_b {
            before += 1;
        }
        if artist_a == right_b {
            after += 1;
        }
    }

    after - before
}

fn repair_adjacencies(order: &mut [(usize, usize)], target_min: usize) {
    let n = order.len();
    if n < 3 {
        return;
    }

    let max_probe = n.min(256);
    let mut cursor = 0usize;

    for _pass in 0..2 {
        let mut remaining = count_adjacent_idx(order);
        if remaining <= target_min {
            return;
        }
        let mut improved = false;

        for i in 1..n {
            if order[i].1 != order[i - 1].1 {
                continue;
            }
            if remaining <= target_min {
                return;
            }

            let mut swapped = false;
            for step in 0..max_probe {
                let j = (cursor + step) % n;
                let delta = conflict_delta(order, i, j);
                if delta < 0 {
                    order.swap(i, j);
                    remaining = remaining.saturating_sub((-delta) as usize);
                    cursor = (j + 1) % n;
                    swapped = true;
                    improved = true;
                    break;
                }
            }
            if !swapped {
                cursor = (cursor + max_probe) % n;
            }
        }

        if !improved {
            break;
        }
    }
}

/// Provably achieves `theoretical_min_adjacencies(n, max_count)` for every distribution
/// while randomizing both within-artist track order and equal-size artist order.
fn optimal_interleave_slots(
    groups: &[Vec<usize>],
    n: usize,
    rng: &mut DeterministicRng,
) -> Vec<(usize, usize)> {
    let mut ranked: Vec<(usize, u64)> = (0..groups.len()).map(|g| (g, rng.next_u64())).collect();
    ranked.sort_unstable_by(|a, b| {
        groups[b.0]
            .len()
            .cmp(&groups[a.0].len())
            .then_with(|| a.1.cmp(&b.1))
    });

    let mut result = vec![(0usize, 0usize); n];
    let even_slots = n.div_ceil(2);
    let top_artist = ranked[0].0;
    let top_len = groups[top_artist].len();

    if top_len > even_slots {
        // Place the dominant artist in all even slots, place every non-dominant track in
        // interior odd slots (1, 3, ...) so each breaks two adjacencies, then fill any
        // remaining odd slots with the overflow from the dominant artist.
        let top_tracks = &groups[top_artist];
        for (slot_idx, &item_idx) in top_tracks.iter().take(even_slots).enumerate() {
            result[slot_idx * 2] = (item_idx, top_artist);
        }

        let mut odd_pos = 1usize;
        for &(artist_idx, _) in ranked.iter().skip(1) {
            for &item_idx in &groups[artist_idx] {
                result[odd_pos] = (item_idx, artist_idx);
                odd_pos += 2;
            }
        }
        for &item_idx in top_tracks.iter().skip(even_slots) {
            result[odd_pos] = (item_idx, top_artist);
            odd_pos += 2;
        }
    } else {
        // Every group has size <= ceil(n / 2): filling even slots then odd slots in
        // descending size order is guaranteed to yield 0 adjacent same-artist pairs.
        let mut slot = 0usize;
        for &(artist_idx, _) in &ranked {
            for &item_idx in &groups[artist_idx] {
                result[slot] = (item_idx, artist_idx);
                slot += 2;
                if slot >= n {
                    slot = 1;
                }
            }
        }
    }

    result
}
