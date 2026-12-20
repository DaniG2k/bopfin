# Naming compatibility tests

The Rust integration tests adapt the active fixtures in [Jellyfin.Naming.Tests](https://github.com/jellyfin/jellyfin/tree/master/tests/Jellyfin.Naming.Tests). The adapted tests retain the [upstream license](LICENSE). They run from this crate without a Jellyfin checkout or a media library.

Each active xUnit fact or theory row maps to one Cargo test. The snapshot includes 129 facts, 564 inline cases, 16 video files and 3 audiobook files from member data. Commented-out TODO and FIXME examples are excluded. In parameterized groups, case numbers follow the source order.

The Rust tests use optional values for missing metadata and a validated calendar date for daily episodes. The additional cases in regressions.rs cover Sable-specific inputs.
