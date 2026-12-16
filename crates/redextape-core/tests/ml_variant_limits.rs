//! Parse-only checks for expansions whose size can exceed the written token count.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]

use std::fmt::Write as _;

use redextape_core::language::{Currying, Language, Options, ParseFor};

fn assert_parses_in_both_modes(src: &str) {
    for currying in Currying::ALL {
        let (program, diagnostics) = Language::Ml.parse_with(src, ParseFor::Run, Options { currying });
        assert!(program.is_some() && diagnostics.is_empty(), "{currying:?}: {diagnostics:?}");
    }
}

fn assert_refused_in_both_modes(src: &str, limit: &str) {
    for currying in Currying::ALL {
        let options = Options { currying };
        let (run, diagnostics) = Language::Ml.parse_with(src, ParseFor::Run, options);
        assert!(run.is_none(), "{currying:?}: expected a parse-time budget refusal");
        assert!(matches!(diagnostics.as_slice(), [d] if d.message.contains(limit)), "{currying:?}: {diagnostics:?}");
        let (program, nav_diagnostics) = Language::Ml.parse_with(src, ParseFor::Nav, options);
        assert_eq!(nav_diagnostics, diagnostics, "{currying:?}");
        let program = program.expect("navigation keeps the recovered program");
        assert!(program.block.tail.is_some(), "{currying:?}: recovery lost `let main`");
    }
}

fn generic_declarations(extra_variant: bool) -> String {
    let parameters = (0..250).map(|i| format!("'a{i}")).collect::<Vec<_>>().join(", ");
    let groups: &[(usize, usize)] = if extra_variant { &[(0, 200), (1, 201), (1, 200)] } else { &[(0, 200), (1, 200)] };
    let mut src = String::new();
    for &(group, variants) in groups {
        write!(src, "type ({parameters}) t{group} = ").unwrap();
        for variant in 0..variants {
            if variant > 0 {
                src.push_str(" | ");
            }
            write!(src, "C{group}_{variant}").unwrap();
        }
        src.push('\n');
    }
    src.push_str("let main = 0");
    src
}

#[test]
fn generated_constructor_result_arguments_are_budgeted_across_type_items() {
    // Two individually affordable declarations use 100,000 result arguments together.
    assert_parses_in_both_modes(&generic_declarations(false));
    // One more constructor adds 250 arguments without bringing the source near the token limit.
    // Recovery can read the original declaration again: the refusal consumed no budget or names.
    assert_refused_in_both_modes(&generic_declarations(true), "constructor result argument limit");
}

fn wide_wildcard_alternatives(alternatives: usize) -> String {
    let mut src = format!("type wide = Wide of {}nat\nlet f v = match v with ", "nat * ".repeat(126));
    src.push_str(&"Wide _ | ".repeat(alternatives - 1));
    src.push_str("Wide _ -> 1\nlet main = 0");
    src
}

#[test]
fn wildcard_expansion_is_budgeted_across_constructor_patterns() {
    // One 127-field pattern fits the arm limit. The same pattern repeated in one arm expands
    // by 100,044 generated fields with only a few thousand source tokens.
    assert_parses_in_both_modes(&wide_wildcard_alternatives(1));
    assert_refused_in_both_modes(&wide_wildcard_alternatives(794), "constructor wildcard expansion limit");
}
