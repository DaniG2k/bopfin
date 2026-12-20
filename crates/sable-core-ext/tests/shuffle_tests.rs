use std::collections::{HashMap, HashSet};

use sable_core_ext::shuffle::{
    count_adjacent_same_artist, shuffle_in_place, shuffle_in_place_seeded,
    smart_artist_spaced_shuffle, theoretical_min_adjacencies, uniform_shuffle_ids,
};

/// Ported from `Jellyfin.Extensions.Tests/ShuffleExtensionsTests.cs::Shuffle_Valid_Correct`.
#[test]
fn shuffle_in_place_changes_64_byte_buffer() {
    let original: Vec<u8> = (0u8..64).collect();
    let mut shuffled = original.clone();
    shuffle_in_place(&mut shuffled);

    assert_ne!(original, shuffled);

    let mut sorted = shuffled.clone();
    sorted.sort_unstable();
    assert_eq!(original, sorted);
}

#[test]
fn shuffle_in_place_seeded_is_deterministic_and_handles_edge_cases() {
    let mut empty: Vec<u32> = Vec::new();
    shuffle_in_place_seeded(&mut empty, 42);
    assert!(empty.is_empty());

    let mut single = vec![99u32];
    shuffle_in_place_seeded(&mut single, 42);
    assert_eq!(single, vec![99]);

    let mut a: Vec<u32> = (0..128).collect();
    let mut b: Vec<u32> = (0..128).collect();
    let mut c: Vec<u32> = (0..128).collect();
    shuffle_in_place_seeded(&mut a, 12345);
    shuffle_in_place_seeded(&mut b, 12345);
    shuffle_in_place_seeded(&mut c, 67890);

    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn uniform_shuffle_ids_full_coverage_zero_repeats_and_determinism() {
    let ids: Vec<String> = (0..5_000).map(|i| format!("trk_{i:05}")).collect();
    let s1 = uniform_shuffle_ids(&ids, 777);
    let s2 = uniform_shuffle_ids(&ids, 777);
    let s3 = uniform_shuffle_ids(&ids, 778);

    assert_eq!(s1, s2);
    assert_ne!(s1, s3);
    assert_ne!(s1, ids);
    assert_eq!(s1.len(), ids.len());

    let unique: HashSet<&String> = s1.iter().collect();
    assert_eq!(unique.len(), ids.len());
}

#[test]
fn smart_shuffle_handles_empty_singleton_and_single_artist() {
    assert!(smart_artist_spaced_shuffle(&[], 1).is_empty());

    let single = vec![("t1".to_owned(), "a1".to_owned())];
    assert_eq!(smart_artist_spaced_shuffle(&single, 1), vec!["t1"]);

    let one_artist: Vec<(String, String)> = (0..10)
        .map(|i| (format!("t{i}"), "solo".to_owned()))
        .collect();
    let res = smart_artist_spaced_shuffle(&one_artist, 99);
    assert_eq!(res.len(), 10);
    let unique: HashSet<&String> = res.iter().collect();
    assert_eq!(unique.len(), 10);
}

#[test]
fn smart_shuffle_eliminates_adjacency_for_balanced_and_skewed_libraries() {
    // 20 artists with varying catalog sizes (total 200 tracks, max artist = 40 <= 100)
    let mut items = Vec::new();
    let mut artist_of = HashMap::new();
    let mut track_idx = 0usize;
    for a in 0..20usize {
        let count = if a == 0 {
            40
        } else if a < 5 {
            20
        } else {
            (a % 7) + 2
        };
        let artist = format!("artist_{a:02}");
        for _ in 0..count {
            let id = format!("track_{track_idx:04}");
            artist_of.insert(id.clone(), artist.clone());
            items.push((id, artist.clone()));
            track_idx += 1;
        }
    }

    for seed in [1u64, 42, 9_999, 0xDEAD_BEEF] {
        let shuffled = smart_artist_spaced_shuffle(&items, seed);
        assert_eq!(shuffled.len(), items.len());
        let unique: HashSet<&String> = shuffled.iter().collect();
        assert_eq!(unique.len(), items.len());

        let artists: Vec<&str> = shuffled.iter().map(|id| artist_of[id].as_str()).collect();
        assert_eq!(
            count_adjacent_same_artist(&artists),
            0,
            "seed {seed} should achieve zero adjacent same-artist tracks"
        );
    }
}

#[test]
fn smart_shuffle_hits_exact_theoretical_minimum_under_extreme_dominance() {
    // Test cases where one artist owns > 50% of all tracks (both odd and even N).
    for (dominant, others) in [(4usize, 1usize), (5, 1), (4, 2), (60, 20), (25, 25)] {
        let mut items = Vec::new();
        let mut artist_of = HashMap::new();
        for i in 0..dominant {
            let id = format!("dom_{i}");
            artist_of.insert(id.clone(), "dominant".to_owned());
            items.push((id, "dominant".to_owned()));
        }
        for i in 0..others {
            let id = format!("oth_{i}");
            let artist = format!("other_{}", i % 3);
            artist_of.insert(id.clone(), artist.clone());
            items.push((id, artist));
        }

        let n = items.len();
        let expected_min = theoretical_min_adjacencies(n, dominant);

        let shuffled = smart_artist_spaced_shuffle(&items, 2026);
        assert_eq!(shuffled.len(), n);
        let unique: HashSet<&String> = shuffled.iter().collect();
        assert_eq!(unique.len(), n);

        let artists: Vec<&str> = shuffled.iter().map(|id| artist_of[id].as_str()).collect();
        let actual_adj = count_adjacent_same_artist(&artists);
        assert_eq!(
            actual_adj, expected_min,
            "dominant={dominant}, others={others} expected {expected_min}, got {actual_adj}"
        );
    }
}

#[test]
fn smart_shuffle_50k_tracks_power_law_library_zero_adjacency_100pct_coverage() {
    const TOTAL: usize = 50_000;
    let mut items = Vec::with_capacity(TOTAL);
    let mut artist_of = HashMap::with_capacity(TOTAL);

    // Build a realistic 50,000-track library:
    // - 10 mega-artists with 1,000 tracks each (10,000)
    // - 100 prolific artists with 200 tracks each (20,000)
    // - 1,000 medium artists with 15 tracks each (15,000)
    // - 5,000 single-track artists (5,000)
    let mut idx = 0usize;
    let mut push_group = |prefix: &str, artists: usize, tracks_per_artist: usize| {
        for a in 0..artists {
            let artist = format!("{prefix}_{a}");
            for _ in 0..tracks_per_artist {
                let id = format!("id_{idx:05}");
                artist_of.insert(id.clone(), artist.clone());
                items.push((id, artist.clone()));
                idx += 1;
            }
        }
    };
    push_group("mega", 10, 1_000);
    push_group("prolific", 100, 200);
    push_group("mid", 1_000, 15);
    push_group("solo", 5_000, 1);
    assert_eq!(items.len(), TOTAL);

    let out_a = smart_artist_spaced_shuffle(&items, 1_337);
    let out_b = smart_artist_spaced_shuffle(&items, 1_337);
    let out_c = smart_artist_spaced_shuffle(&items, 7_331);

    assert_eq!(out_a, out_b, "smart shuffle must be deterministic per seed");
    assert_ne!(out_a, out_c, "different seeds must yield distinct shuffles");
    assert_eq!(out_a.len(), TOTAL);

    let unique: HashSet<&String> = out_a.iter().collect();
    assert_eq!(
        unique.len(),
        TOTAL,
        "must have 100% coverage and zero repeats"
    );

    let ordered_artists: Vec<&str> = out_a.iter().map(|id| artist_of[id].as_str()).collect();
    assert_eq!(
        count_adjacent_same_artist(&ordered_artists),
        0,
        "50k realistic library must achieve zero consecutive same-artist tracks"
    );
}

#[test]
fn smart_shuffle_50k_tracks_50pct_dominant_artist_zero_adjacency() {
    const TOTAL: usize = 50_000;
    const HALF: usize = TOTAL / 2;
    let mut items = Vec::with_capacity(TOTAL);
    let mut artist_of = HashMap::with_capacity(TOTAL);

    for i in 0..HALF {
        let id = format!("a_{i:05}");
        artist_of.insert(id.clone(), "dominant_artist".to_owned());
        items.push((id, "dominant_artist".to_owned()));
    }
    for i in 0..HALF {
        let id = format!("b_{i:05}");
        let artist = format!("other_{}", i % 500);
        artist_of.insert(id.clone(), artist.clone());
        items.push((id, artist));
    }

    let shuffled = smart_artist_spaced_shuffle(&items, 4242);
    assert_eq!(shuffled.len(), TOTAL);
    let unique: HashSet<&String> = shuffled.iter().collect();
    assert_eq!(unique.len(), TOTAL);

    let ordered_artists: Vec<&str> = shuffled.iter().map(|id| artist_of[id].as_str()).collect();
    assert_eq!(count_adjacent_same_artist(&ordered_artists), 0);
}

#[test]
fn smart_shuffle_spreads_tracks_evenly_across_full_playlist() {
    // 10-track artist + 990 single-track artists (1,000 tracks total).
    // Stratified placement should spread the 10 tracks across the whole playlist,
    // not clump them at the front.
    let mut items = Vec::with_capacity(1_000);
    for i in 0..10 {
        items.push((format!("featured_{i}"), "featured_artist".to_owned()));
    }
    for i in 0..990 {
        items.push((format!("solo_{i}"), format!("solo_artist_{i}")));
    }

    let shuffled = smart_artist_spaced_shuffle(&items, 2026);
    assert_eq!(shuffled.len(), 1_000);

    let positions: Vec<usize> = shuffled
        .iter()
        .enumerate()
        .filter(|(_, id)| id.starts_with("featured_"))
        .map(|(idx, _)| idx)
        .collect();
    assert_eq!(positions.len(), 10);

    // Every consecutive pair of featured tracks should be well separated (> 20 tracks apart).
    for pair in positions.windows(2) {
        assert!(
            pair[1] - pair[0] > 20,
            "expected featured tracks to be spread out, got positions {positions:?}"
        );
    }
    // Should span from early (< 150) to late (> 850) in the 1,000-track playlist.
    assert!(positions[0] < 150);
    assert!(positions[9] > 850);
}
