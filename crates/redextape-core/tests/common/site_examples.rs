//! The programs the web app ships as examples, read from the directory it bundles them from, so a new
//! example is covered without being listed.
//!
//! Included by `#[path]` rather than through `common/mod.rs`, because `examples/state_cost_probe.rs`
//! reads the examples too and needs none of the test helpers there.

use redextape_core::language::Language;

/// Every example's file name, language and source, sorted by file name.
pub fn site_examples() -> Vec<(String, Language, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples");
    let mut found: Vec<(String, Language, String)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, example_language(&p), std::fs::read_to_string(&p).unwrap())
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The language an example's extension names. A file in no language fails, naming it, rather than
/// being skipped or read as redextape: either would leave an example the caller never ran.
pub fn example_language(path: &std::path::Path) -> Language {
    path.extension()
        .and_then(|x| Language::from_extension(&x.to_string_lossy()))
        .unwrap_or_else(|| panic!("{} is in no source language", path.display()))
}
