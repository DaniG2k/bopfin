//! Album and artist documents.

use super::common::{Ctx, push_unique, read_common, split_list};
use crate::ids::ProviderKind;
use crate::model::{AlbumNfo, ArtistNfo, DiscographyEntry};
use crate::xml::Node;

/// Add Kodi's music `<style>`/`<mood>` as tags.
fn add_style_tags(root: &Node, tags: &mut Vec<String>) {
    for name in ["style", "mood"] {
        for text in root.texts(name) {
            for tag in split_list(text) {
                push_unique(tags, tag);
            }
        }
    }
}

pub(super) fn album(root: &Node) -> AlbumNfo {
    let mut common = read_common(root, Ctx::Album);
    add_style_tags(root, &mut common.tags);
    for label in root.texts("label") {
        push_unique(&mut common.studios, label.to_owned());
    }

    let mut album_artists = Vec::new();
    for credits in root.children_named("albumartistcredits") {
        for name in credits.texts("artist") {
            push_unique(&mut album_artists, name.to_owned());
        }
        if let Some(id) = credits.child_text("musicbrainzartistid") {
            common
                .provider_ids
                .set_if_absent(ProviderKind::MusicBrainzAlbumArtist, id);
        }
    }

    AlbumNfo {
        common,
        artist_description: root.child_text("artistdesc").map(str::to_owned),
        album_artists,
        label: root.child_text("label").map(str::to_owned),
        release_type: root.first_text(&["releasetype", "type"]).map(str::to_owned),
        compilation: root
            .child_text("compilation")
            .is_some_and(|v| v.eq_ignore_ascii_case("true")),
    }
}

pub(super) fn artist(root: &Node) -> ArtistNfo {
    let mut common = read_common(root, Ctx::Artist);
    add_style_tags(root, &mut common.tags);
    let text = |name: &str| root.child_text(name).map(str::to_owned);
    ArtistNfo {
        common,
        disambiguation: text("disambiguation"),
        born: text("born"),
        formed: text("formed"),
        died: text("died"),
        disbanded: text("disbanded"),
        discography: root
            .children_named("album")
            .filter_map(|a| {
                Some(DiscographyEntry {
                    title: a.child_text("title")?.to_owned(),
                    year: a.child_text("year").and_then(|y| y.parse().ok()),
                })
            })
            .collect(),
    }
}
