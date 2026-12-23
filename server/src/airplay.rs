//! Links for AirPlay receivers.
//!
//! A receiver such as an Apple TV fetches the video by itself, without the session cookie of
//! the browser that sent it there. A link is good for one stream only and stops working as
//! soon as its owner signs out. Players remove their links when they close, but a browser may
//! be gone before it gets to that, so links also expire by themselves. The session token
//! itself never becomes part of a URL.

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use parking_lot::Mutex;

use crate::{auth::SignIn, models::Id};

/// No link works for longer: enough for the longest film with a break.
const MAX_LIFETIME: Duration = Duration::from_secs(12 * 3600);
/// A link nobody has fetched anything from for this long has been abandoned.
const MAX_IDLE: Duration = Duration::from_secs(2 * 3600);
/// The oldest link makes room for a new one.
const MAX_LINKS_PER_USER: usize = 16;
/// The same, for all users together: as many links as the server accepts connections.
const MAX_LINKS: usize = 1024;
const PREFIX: &str = "/api/v1/stream/airplay/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stream {
    /// The original file of an item.
    Video(Id),
    /// A transcoder session.
    Hls(String),
}

/// What a link gives access to, and the sign-in it depends on.
#[derive(Clone, Debug)]
pub struct Link {
    pub stream: Stream,
    pub sign_in: SignIn,
    user_id: i64,
    created: Instant,
    /// Shared by all clones, so that a long download can keep its link alive.
    last_used: Arc<Mutex<Instant>>,
}

impl Link {
    /// Notes that a receiver is using the link.
    pub fn touch(&self) {
        self.touch_at(Instant::now());
    }

    fn touch_at(&self, now: Instant) {
        *self.last_used.lock() = now;
    }

    fn is_alive(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.created) < MAX_LIFETIME
            && now.saturating_duration_since(*self.last_used.lock()) < MAX_IDLE
    }
}

/// Kept in memory only: a restart ends all transcoder sessions as well.
#[derive(Default)]
pub struct AirplayLinks(Mutex<HashMap<String, Link>>);

impl AirplayLinks {
    /// Creates a link and returns its token.
    pub fn create(&self, stream: Stream, user_id: i64, sign_in: SignIn) -> String {
        self.create_at(stream, user_id, sign_in, Instant::now())
    }

    fn create_at(&self, stream: Stream, user_id: i64, sign_in: SignIn, now: Instant) -> String {
        let token = hex::encode(rand::random::<[u8; 32]>());
        let link = Link { stream, sign_in, user_id, created: now, last_used: Arc::new(Mutex::new(now)) };
        let mut links = self.0.lock();
        links.retain(|_, link| link.is_alive(now));
        make_room(&mut links, MAX_LINKS_PER_USER, |link| link.user_id == user_id);
        make_room(&mut links, MAX_LINKS, |_| true);
        links.insert(token.clone(), link);
        token
    }

    /// Looking a link up does not count as using it, see [`Link::touch`].
    pub fn get(&self, token: &str) -> Option<Link> {
        self.get_at(token, Instant::now())
    }

    fn get_at(&self, token: &str, now: Instant) -> Option<Link> {
        self.0.lock().get(token).filter(|link| link.is_alive(now)).cloned()
    }

    /// Whether there was such a link of this user.
    pub fn remove(&self, token: &str, user_id: i64) -> bool {
        let mut links = self.0.lock();
        let own = links.get(token).is_some_and(|link| link.user_id == user_id);
        own && links.remove(token).is_some()
    }

    /// Forgets a link whose sign-in has ended.
    pub fn revoke(&self, token: &str) {
        self.0.lock().remove(token);
    }
}

/// Removes the oldest of the links that `counts` selects if there are `max` of them. Links
/// are added one at a time, so there are never more.
fn make_room(links: &mut HashMap<String, Link>, max: usize, counts: impl Fn(&Link) -> bool) {
    if links.values().filter(|link| counts(link)).count() < max {
        return;
    }
    let counted = links.iter().filter(|(_, link)| counts(link));
    let oldest = counted.min_by_key(|(_, link)| link.created).map(|(token, _)| token.clone());
    if let Some(token) = oldest {
        links.remove(&token);
    }
}

/// Path of a file behind a link.
pub fn url(token: &str, file: &str) -> String {
    format!("{PREFIX}{token}/{file}")
}

/// A request path with its query as it may appear in logs: without the token of a link, and
/// without any query that came with it.
pub fn redact(uri: &str) -> Cow<'_, str> {
    let path = uri.split_once('?').map_or(uri, |(path, _)| path);
    if let Some(rest) = path.strip_prefix(PREFIX) {
        let file = rest.split_once('/').map_or("", |(_, file)| file);
        Cow::Owned(url("[redacted]", file))
    } else if path == PREFIX.trim_end_matches('/') {
        Cow::Borrowed(path)
    } else {
        Cow::Borrowed(uri)
    }
}

/// Apple's players want three segments before they begin. With fewer they only look again
/// after the length of a segment, which is longer than it takes to make the missing ones.
pub fn is_enough_to_start(playlist: &str) -> bool {
    playlist.matches("#EXTINF").count() >= 3 || playlist.contains("#EXT-X-ENDLIST")
}

/// Players join a playlist that is still growing near its end, unless it says otherwise.
pub fn from_the_beginning(playlist: &str) -> String {
    playlist.replacen("#EXTM3U\n", "#EXTM3U\n#EXT-X-START:TIME-OFFSET=0,PRECISE=YES\n", 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_belong_to_one_user_and_make_room() {
        let links = AirplayLinks::default();
        let create = |user_id| links.create(Stream::Video(Id(1)), user_id, SignIn("hash".into()));
        let other = create(2);
        let first = create(1);
        assert_eq!(links.get(&first).unwrap().stream, Stream::Video(Id(1)));
        assert!(!links.remove(&first, 2) && links.get(&first).is_some());
        let rest: Vec<String> = (0..MAX_LINKS_PER_USER).map(|_| create(1)).collect();
        assert!(links.get(&first).is_none() && links.get(&other).is_some());
        assert!(rest.iter().all(|token| links.get(token).is_some()));
        assert!(links.remove(&rest[0], 1) && !links.remove(&rest[0], 1));
        assert!(links.get(&rest[0]).is_none());
    }

    fn create_at(links: &AirplayLinks, user_id: i64, now: Instant) -> String {
        links.create_at(Stream::Video(Id(1)), user_id, SignIn("hash".into()), now)
    }

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn unused_links_expire() {
        let links = AirplayLinks::default();
        let start = Instant::now();
        let token = create_at(&links, 1, start);
        assert!(links.get_at(&token, start + MAX_IDLE - SECOND).is_some());
        // Looking it up was no use of it.
        assert!(links.get_at(&token, start + MAX_IDLE).is_none());

        let token = create_at(&links, 1, start);
        links.get_at(&token, start).unwrap().touch_at(start + MAX_IDLE - SECOND);
        assert!(links.get_at(&token, start + MAX_IDLE).is_some());
        assert!(links.get_at(&token, start + 2 * MAX_IDLE - SECOND).is_none());
    }

    #[test]
    fn links_in_use_expire_in_the_end() {
        let links = AirplayLinks::default();
        let start = Instant::now();
        let token = create_at(&links, 1, start);
        let link = links.get_at(&token, start).unwrap();
        link.touch_at(start + MAX_LIFETIME - SECOND);
        assert!(links.get_at(&token, start + MAX_LIFETIME - SECOND).is_some());
        link.touch_at(start + MAX_LIFETIME);
        assert!(links.get_at(&token, start + MAX_LIFETIME).is_none());
    }

    #[test]
    fn the_total_is_limited() {
        let links = AirplayLinks::default();
        let start = Instant::now();
        // One link per user, so that only the limit for all of them applies.
        let max = u32::try_from(MAX_LINKS).unwrap();
        let tokens: Vec<String> = (0..max).map(|i| create_at(&links, i.into(), start + SECOND * i)).collect();
        let last = start + SECOND * max;
        assert!(last < start + MAX_IDLE && links.0.lock().len() == MAX_LINKS);

        // The oldest goes, even if it was used just now.
        links.get_at(&tokens[0], last).unwrap().touch_at(last);
        let new = create_at(&links, -1, last);
        assert_eq!(links.0.lock().len(), MAX_LINKS);
        assert!(links.get_at(&tokens[0], last).is_none());
        assert!(tokens[1..].iter().chain([&new]).all(|token| links.get_at(token, last).is_some()));

        // Expired links go first, and then nobody else has to.
        let kept = links.get_at(&tokens[1], last).unwrap();
        let later = start + MAX_IDLE + SECOND * 10;
        kept.touch_at(later);
        create_at(&links, -2, later);
        assert!(links.get_at(&tokens[1], later).is_some() && links.get_at(&new, later).is_some());
        assert!(links.0.lock().len() < MAX_LINKS);
    }

    #[test]
    fn tokens_stay_out_of_logs() {
        for (path, want) in [
            ("/api/v1/stream/airplay/abc/seg_00000.ts", "/api/v1/stream/airplay/[redacted]/seg_00000.ts"),
            ("/api/v1/stream/airplay/abc", "/api/v1/stream/airplay/[redacted]/"),
            ("/api/v1/stream/airplay/abc/video?key=abc", "/api/v1/stream/airplay/[redacted]/video"),
            ("/api/v1/stream/airplay/abc?a/b", "/api/v1/stream/airplay/[redacted]/"),
            ("/api/v1/stream/airplay", "/api/v1/stream/airplay"),
            ("/api/v1/stream/airplay?token=abc", "/api/v1/stream/airplay"),
            ("/api/v1/movies?q=a", "/api/v1/movies?q=a"),
        ] {
            assert_eq!(redact(path), want);
        }
    }

    #[test]
    fn playlists_wait_for_three_segments_or_the_end() {
        let segments = |n| "#EXTINF:4.0,\nseg.ts\n".repeat(n);
        assert!(!is_enough_to_start(&segments(2)) && is_enough_to_start(&segments(3)));
        assert!(is_enough_to_start(&(segments(1) + "#EXT-X-ENDLIST\n")));
    }

    #[test]
    fn playlists_start_at_the_beginning() {
        let playlist = from_the_beginning("#EXTM3U\n#EXT-X-VERSION:6\n");
        assert_eq!(playlist, "#EXTM3U\n#EXT-X-START:TIME-OFFSET=0,PRECISE=YES\n#EXT-X-VERSION:6\n");
    }
}
