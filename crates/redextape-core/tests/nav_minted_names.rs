//! No name a front end mints is a definition in a shipped example. A `$` name is minted: no source spells one,
//! so an outline or a jump to one would show a name the reader cannot find.

// Test target: an example that cannot be read IS the failure. The exemption is stated per target, as
// `tests/common/mod.rs` notes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/site_examples.rs"]
mod site_examples;

#[test]
fn no_shipped_example_defines_a_minted_name() {
    for (file, language, src) in site_examples::site_examples() {
        let nav = redextape_core::binder::nav(language, &src).unwrap_or_else(|| panic!("{file} parses"));
        let minted: Vec<&str> = nav.definitions().map(|o| o.name.as_str()).filter(|n| n.starts_with('$')).collect();
        assert!(minted.is_empty(), "{file} defines {minted:?}");
    }
}
