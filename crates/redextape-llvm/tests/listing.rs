//! The LLVM IR listing over the snapshot corpus: its lines are the snapshot's built module, each function's
//! first line is its `define`, and every pc a line carries is an instruction of that function's subroutine.

// Test target: a failure IS the report, so panicking is deliberate, as in `redextape-clif`'s tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

// Each test target uses its own part of the shared helpers.
#[allow(dead_code)]
mod common;

use common::{built, corpus};
use redextape_llvm::{LlvmInput, llvm_listing};
use redextape_native::analysis::partition;

#[test]
fn every_listing_is_its_snapshots_built_module() {
    for (key, prog) in corpus() {
        let listing = llvm_listing(&prog).unwrap();
        let text: String = listing.lines.iter().map(|line| format!("{}\n", line.text)).collect();
        assert_eq!(text, built(&key), "{key}");
    }
}

#[test]
fn each_function_starts_at_its_define_and_marks_only_its_own_pcs() {
    for (key, prog) in corpus() {
        let listing = llvm_listing(&prog).unwrap();
        let subs = partition(&prog).unwrap();
        assert_eq!(listing.functions.len(), subs.len(), "{key}");
        let mut marked = 0;
        for (k, (function, sub)) in listing.functions.iter().zip(&subs).enumerate() {
            assert_eq!(function.label, sub.name, "{key}");
            let first = function.first_line as usize;
            let define = &listing.lines[first].text;
            assert!(
                define.starts_with("define ") && define.contains(&format!("@{}(", function.name)),
                "{key}: {define}"
            );
            let end = listing.functions.get(k + 1).map_or(listing.lines.len(), |next| next.first_line as usize);
            for line in &listing.lines[first..end] {
                if let Some(pc) = line.pc {
                    assert!(sub.body.contains(&(pc as usize)), "{key}: pc {pc} is not in {}", sub.name);
                    marked += 1;
                }
            }
        }
        assert!(marked > 0, "{key}: no line carries a pc");
    }
}

/// The package takes the `clifInput()` value, of which it reads the program alone.
#[test]
fn an_input_is_read_for_its_program_alone() {
    let (_, prog) = corpus().into_iter().next().unwrap();
    let json = serde_json::json!({ "program": prog, "ty": "unary", "caps": null });
    let input: LlvmInput = serde_json::from_value(json).unwrap();
    assert_eq!(input.program, prog);
}
