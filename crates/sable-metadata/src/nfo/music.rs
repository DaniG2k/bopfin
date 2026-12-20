//! Album and artist documents.

use super::common::{Ctx, extend_unique, read_common, split_list};
use crate::ids::ProviderKind;
use crate::model::{AlbumNfo, ArtistNfo, DiscographyEntry};
use crate::xml::Node;

/// Add Kodi's music `<style>`/`<mood>` as tags.
fn add_style_tags(root: &Node, tags: &mut Vec<String>) {
    let styles = ["style", "mood"]
        .into_iter()
        .flat_map(|name| root.texts(name).flat_map(split_list));
    extend_unique(tags, styles);
}

pub(super) fn album(root: &Node) -> AlbumNfo {
    let mut common = read_common(root, Ctx::Album);
    add_style_tags(root, &mut common.tags);
    extend_unique(&mut common.studios, root.texts("label").map(str::to_owned));

    let mut album_artists = Vec::new();
    for credits in root.children_named("albumartistcredits") {
        let names = credits.texts("artist").map(str::to_owned);
        extend_unique(&mut album_artists, names);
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
