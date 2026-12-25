//! A program's `fst` and `snd` leave rxML's library as it is.
//!
//! The type tables `desugar` reads are keyed by byte range, and a library file's ranges overlap the program's.
//! Lowered with the program's table, a library variable at the bytes of the program's `snd` becomes a pair
//! part, so `List.rev` answers another list or a function.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::language::{Currying, Language, Options, ParseFor};
use redextape_core::typeck::result_type;
use redextape_core::{library, run_with};

/// What `src` prints in `currying`'s mode, or its error.
fn printed(currying: Currying, src: &str) -> String {
    let options = Options { currying };
    let value = match run_with(Language::Ml, options, src) {
        Ok(value) => value,
        Err(e) => return format!("{e:?}"),
    };
    let (program, _) = Language::Ml.parse_with(src, ParseFor::Run, options);
    let ty = result_type(&program.expect("it ran")).expect("it ran");
    Language::Ml.value_text(&value, &ty, usize::MAX).expect("no cap")
}

/// The fixture's layout is the test: a `snd` in it stands at the bytes of a variable that `List.rev` reads.
/// Reformatting it hides the bug.
#[test]
fn a_programs_snd_leaves_the_library_alone() {
    let src = include_str!("fixtures/curried-fun.rxml");
    let got = Currying::ALL.map(|currying| (currying, printed(currying, src)));
    assert_eq!(got, Currying::ALL.map(|currying| (currying, "[[1]; [0; 2]]".to_owned())));
}

const REVERSED: &str = "let main = let u = snd (1, true) in List.rev [2; 0]";

/// Where the `snd` of `REVERSED` stands after the shortest comment: `with_snd_at` can put it no earlier.
fn first_snd() -> usize {
    "(**)\n".len() + REVERSED.find("snd").unwrap()
}

/// `REVERSED` after a comment that puts its `snd` at byte `at`.
fn with_snd_at(at: usize) -> String {
    let dashes = at.checked_sub(first_snd()).expect("room for a comment");
    let src = format!("(*{}*)\n{REVERSED}", "-".repeat(dashes));
    assert_eq!(src.find("snd"), Some(at));
    src
}

/// `snd` over every three-letter word of the library's list file, so an edit that moves the library's words
/// moves this test with them.
#[test]
fn a_snd_over_any_library_word_leaves_the_library_alone() {
    let text = library::sources_of(Language::Ml)[0];
    let mut words = Vec::new();
    let mut at = 0;
    for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '\'')) {
        if word.len() == 3 && at >= first_snd() {
            words.push((at, word));
        }
        at += word.len() + 1;
    }
    assert!(words.iter().all(|&(at, word)| text.get(at..at + 3) == Some(word)), "a word is not at its offset");
    assert!(words.iter().any(|&(_, word)| word == "acc"), "no `acc` among {words:?}");
    let wrong: Vec<String> = words
        .iter()
        .flat_map(|&(at, word)| Currying::ALL.map(|currying| (at, word, currying)))
        .filter_map(|(at, word, currying)| {
            let got = printed(currying, &with_snd_at(at));
            (got != "[0; 2]").then(|| format!("over `{word}` at byte {at}, {currying:?}: {got}"))
        })
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}
