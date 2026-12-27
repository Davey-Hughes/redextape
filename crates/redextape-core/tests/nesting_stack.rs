//! How much stack a nested program takes to read, check and format. Each level of nesting holds the frames of the
//! parser's statement and expression functions, so one that grows, by a larger `Stmt` or by a function inlined into it,
//! overflows a caller's small stack on programs that no limit of the language refuses.
//!
//! The budgets hold the `inline(never)`s in `parser.rs` as a set, and only in a release build, where a function is
//! inlined at all. `parse_let`, `parse_while_let` and `question` each fail a shape alone when it is gone. Each of the
//! others takes a few KiB off some shape, which the room left in its budget hides.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::{analyze, format};

struct Shape {
    name: &'static str,
    /// Each level is `open`, the next level and `close`; `middle` stands in the innermost.
    open: &'static str,
    middle: &'static str,
    close: &'static str,
    levels: usize,
    /// The KiB it may take in a debug build and in a release build.
    debug: usize,
    release: usize,
}

const fn shape(
    name: &'static str,
    [open, middle, close]: [&'static str; 3],
    levels: usize,
    [debug, release]: [usize; 2],
) -> Shape {
    Shape { name, open, middle, close, levels, debug, release }
}

/// Each budget is what the shape takes and about a quarter more, for another compiler's frames.
const SHAPES: &[Shape] = &[
    shape("while", ["while n < 5 { ", "", "} "], 90, [940, 265]),
    shape("fn", ["fn g() { ", "1", "} g()"], 90, [1320, 270]),
    shape("for", ["for _i in 0..1 { ", "", "} "], 90, [1250, 300]),
    shape("loop", ["loop { ", "", "break; } "], 90, [3340, 535]),
    shape("if", ["if n == 0 { ", "1", "} else { 2 }"], 90, [3620, 700]),
    shape("match", ["match n { 0 => ", "1", ", _ => 2 }"], 90, [2980, 455]),
    shape("block", ["let x = { ", "1", "}; x"], 90, [3340, 655]),
    shape("while let", ["while let 1 = n { ", "", "} "], 20, [770, 155]),
    shape("if let", ["if let 1 = n { ", "1", "} else { 2 }"], 9, [505, 90]),
    shape("closure", ["let f = |x: Int| { ", "x", "}; f(1)"], 55, [3420, 615]),
    shape("parenthesis", ["(1 + ", "1", ")"], 90, [2940, 410]),
    shape("list", ["[", "1", "]"], 90, [2360, 390]),
    shape("call", ["id(", "1", ")"], 90, [1480, 390]),
];

/// Overflowing a stack ends the process, so each shape runs in a child. In one of its own, since a thread may be given
/// the stack of a larger one that has ended. Ignored in a release build alone, because `check-slow.sh`, the one leg that
/// has such a build, runs only what is ignored.
#[test]
#[cfg_attr(not(debug_assertions), ignore = "slow tier: the release build's budgets")]
fn nested_programs_stay_within_their_stack() {
    const CHILD: &str = "REDEXTAPE_TEST_NESTING_STACK";
    let kib = |s: &Shape| if cfg!(debug_assertions) { s.debug } else { s.release };
    let Ok(name) = std::env::var(CHILD) else {
        let overflows = SHAPES.iter().filter_map(|s| {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "nested_programs_stay_within_their_stack", "--include-ignored", "--nocapture"])
                .env(CHILD, s.name)
                .output()
                .unwrap();
            let says = String::from_utf8_lossy(&out.stderr).into_owned();
            (!out.status.success()).then(|| format!("{} in {} KiB: {says}", s.name, kib(s)))
        });
        assert_eq!(overflows.collect::<Vec<_>>(), [] as [String; 0]);
        return;
    };
    let s = SHAPES.iter().find(|s| s.name == name).unwrap();
    let nested = format!("{}{}{}", s.open.repeat(s.levels), s.middle, s.close.repeat(s.levels));
    let src = format!("fn id(x: Int) -> Int {{ x }} let mut n = 0; n = id(n); {nested}");
    std::thread::Builder::new()
        .stack_size(kib(s) * 1024)
        .spawn(move || {
            let analysis = analyze(&src);
            assert!(analysis.core.is_some(), "{:?}", analysis.diagnostics);
            format(&src).unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}
