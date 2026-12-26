//! A text formatted in an editor passes `fmt --check`, in every form `fmt` accepts.
//!
//! The language server and `fmt` each call core's printers, so a step that one of them adds around that call the
//! other has to add too. Where they differ, a check in CI refuses the file that the editor leaves.
//!
//! This holds at the default width: `--width` and `redextape.toml` give `fmt` another, and the server reads neither.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::path::Path;

use assert_cmd::Command;
use redextape_lsp::language::Language;

/// Every extension `fmt` tells apart, with the `languageId` an editor sends for it. `fmt` refuses rxC and rxML, and
/// the server has no printer for them either. `.rxlambda` is left out: `fmt` refuses it and the server formats it.
const FORMS: [(&str, &str); 5] = [
    ("rxt", "redextape"),
    ("rxc", "redextape_c"),
    ("rxml", "redextape_ml"),
    ("tm", "redextape_tm"),
    ("rxm", "redextape_rxm"),
];

/// The text of every file under `dir` with this extension.
fn texts_under(dir: &Path, extension: &str) -> Vec<String> {
    let mut texts = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            texts.extend(texts_under(&path, extension));
        } else if path.extension().is_some_and(|e| e == extension) {
            texts.push(std::fs::read_to_string(&path).unwrap());
        }
    }
    texts
}

#[test]
fn the_language_server_formats_every_text_as_fmt_does() {
    let dir = redextape_test_support::ScratchDir::new("editor-agreement").unwrap();
    let programs = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cmd");
    let mut cases = Vec::new();
    for (extension, id) in FORMS {
        let mut texts = texts_under(&programs, extension);
        assert!(!texts.is_empty(), "no `.{extension}` program under tests/cmd");
        texts.extend(["", "  ", "; c", "// c"].map(String::from));
        for text in texts {
            let body = text.trim_end();
            // How a text ends is what a caller of a printer is likeliest to change.
            for variant in [
                text.clone(),
                body.to_string(),
                format!("{body}\n"),
                format!("{body}\n\n"),
                format!("\n{text}"),
                text.replace('\n', "\r\n"),
            ] {
                let name = format!("{}.{extension}", cases.len());
                std::fs::write(dir.join(&name), &variant).unwrap();
                cases.push((id, name, variant));
            }
        }
    }

    Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&dir)
        .args(["--no-config", "fmt"])
        .args(cases.iter().map(|(_, name, _)| name))
        .output()
        .unwrap();

    let mut rewritten = BTreeSet::new();
    for (id, name, text) in &cases {
        let by_fmt = std::fs::read_to_string(dir.join(name)).unwrap();
        // `fmt` leaves a file it refuses as it is, and the server answers no edit for one it cannot format.
        let by_server = Language::from_language_id(id).unwrap().format(text).unwrap_or_else(|| text.clone());
        assert_eq!(by_server, by_fmt, "{id} {text:?}");
        if by_fmt != *text {
            rewritten.insert(*id);
        }
    }
    assert_eq!(rewritten, BTreeSet::from(["redextape", "redextape_rxm", "redextape_tm"]), "the forms `fmt` rewrote");
}
