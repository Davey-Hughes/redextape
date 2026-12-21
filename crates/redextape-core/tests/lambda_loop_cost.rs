//! How a loop's λ cost grows with its turns. The reducer shares nothing, so a store handed to the next turn
//! unworked is worked out again at every read of it, the turns before it included, and the cost multiplies by
//! the turn. A total pinned at one size cannot tell that from a loop that is only dear; these compare sizes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::desugar::desugar;
use redextape_core::lambda::lower;
use redextape_core::language::{Language, Options, ParseFor};
use redextape_core::trace::ZipperCursor;

/// The λ steps `src` takes to its end, or `None` past `cap`.
fn steps(language: Language, src: &str, cap: u64) -> Option<u64> {
    let (program, ds) = language.parse_with(src, ParseFor::Run, Options::default());
    assert!(ds.is_empty(), "{src}: {ds:?}");
    let term = lower(&desugar(&program.unwrap())).unwrap_or_else(|e| panic!("{src}: {e}"));
    let mut cursor = ZipperCursor::new(&term, cap);
    while cursor.next().is_some() {}
    (cursor.steps_taken() < cap && !cursor.depth_capped()).then(|| cursor.steps_taken())
}

fn items(n: u64) -> String {
    (1..=n).map(|i| i.to_string()).collect::<Vec<_>>().join(", ")
}

/// A program of `n` turns.
type Turns = fn(u64) -> String;

/// Loops whose body may fault, one for each form of loop and each way out of one.
const MAY_FAULT: &[(&str, Language, Turns)] = &[
    ("while over a list", Language::Redextape, |n| {
        let xs = items(n);
        format!(
            "let mut xs = [{xs}]; let mut s = 0; while !is_empty(xs) {{ let h = head(xs); xs = tail(xs); s += h; }} s"
        )
    }),
    ("for over a range", Language::Redextape, |n| {
        format!("let mut s = 0; for i in 1..{} {{ let y = 6 / i; s += 1; }} s", n + 1)
    }),
    ("for over an inclusive range", Language::Redextape, |n| {
        format!("let mut s = 0; for i in 1..={n} {{ let y = 6 / i; s += 1; }} s")
    }),
    ("for over a list", Language::Redextape, |n| {
        format!("let mut s = 0; for x in [{}] {{ let y = 6 / x; s += x; }} s", items(n))
    }),
    ("while let", Language::Redextape, |n| {
        let xs = items(n);
        format!("let mut xs = [{xs}]; let mut s = 0; while let [h, t @ ..] = xs {{ let y = 6 / h; xs = t; s += h; }} s")
    }),
    ("a condition that may fault", Language::Redextape, |n| {
        format!("let mut i = 1; let mut s = 0; while {{ let y = 6 / i; i <= {n} }} {{ i += 1; s += 1; }} s")
    }),
    ("loop", Language::Redextape, |n| {
        format!("let mut i = 0; let mut s = 0; loop {{ if i == {n} {{ break; }} i += 1; let y = 6 / i; s += 1; }} s")
    }),
    ("loop with a value", Language::Redextape, |n| {
        format!("let mut i = 0; let r = loop {{ i += 1; let y = 6 / i; if i == {n} {{ break i; }} }}; r")
    }),
    ("loop with nothing to fault but its value", Language::Redextape, |n| {
        format!("let mut i = 0; loop {{ if i == {n} {{ break; }} i += 1; }} i")
    }),
    ("break", Language::Redextape, |n| {
        let (end, at) = (n + 9, n + 1);
        format!("let mut s = 0; for i in 1..{end} {{ if i == {at} {{ break; }} let y = 6 / i; s += 1; }} s")
    }),
    ("continue", Language::Redextape, |n| {
        format!("let mut s = 0; for i in 1..{} {{ if i == 2 {{ continue; }} let y = 6 / i; s += 1; }} s", n + 1)
    }),
    ("return", Language::Redextape, |n| {
        format!(
            "fn f(n) -> Nat {{ let mut s = 0; for i in 1..99 {{ let y = 6 / i; if i == n {{ return s; }} s += 1; }} 0 }} f({n})"
        )
    }),
    ("a parameter", Language::Redextape, |n| {
        format!("fn f(n) {{ while n > 1 {{ let y = 6 / n; n -= 1; }} n }} f({n})")
    }),
    ("a loop in a loop", Language::Redextape, |n| {
        format!("let mut s = 0; for i in 1..{} {{ for j in 1..3 {{ let y = 6 / j; s += 1; }} }} s", n + 1)
    }),
    ("a loop in a loop, left by break", Language::Redextape, |n| {
        format!(
            "let mut s = 0; for i in 0..{n} {{ for j in 0..3 {{ if j == i {{ break; }} let y = 6 / (j + 1); s += 1; }} }} s"
        )
    }),
    ("a loop that cannot fault in one that may", Language::Redextape, |n| {
        format!(
            "let mut s = 0; for i in 1..{} {{ for j in 0..9 {{ if j == 2 {{ break; }} s += 1; }} let y = 6 / i; }} s",
            n + 1
        )
    }),
    ("rxC do", Language::C, |n| {
        format!(
            "nat main() {{ nat i = 0; nat s = 0; do {{ i += 1; nat y = 6 / i; s += 1; }} while (i < {n}); return s; }}"
        )
    }),
    ("rxC for, left by break and continue", Language::C, |n| {
        format!(
            "nat main() {{ nat s = 0; for (nat i = 1; i <= 99; i += 1) {{ if (i > {n}) break; if (i == 2) continue; \
             nat y = 6 / i; s += 1; }} return s; }}"
        )
    }),
];

/// Twice the turns may cost up to eight times the steps: a turn's work grows with the numbers and lists it
/// walks, and a number is as long as its value. A turn that runs every turn before it again would at least
/// double the cost with each turn, which is 256 times it between 8 turns and 16.
#[test]
fn a_loop_that_may_fault_runs_each_turn_once() {
    for (name, language, program) in MAY_FAULT {
        let cost =
            |n| steps(*language, &program(n), 200_000).unwrap_or_else(|| panic!("{name}: {n} turns hit the cap"));
        let mut last = cost(4);
        for n in [8, 16] {
            let now = cost(n);
            assert!(now <= 8 * last, "{name}: {now} steps for {n} turns, {last} for half as many");
            last = now;
        }
    }
}

/// A loop in a region with no `Demand` and no `Fail` leaves each store to its reads, since nothing is lost
/// when none comes, and so costs what plain store-passing does: exactly these steps, at 2, 4 and 8 turns.
#[test]
fn a_loop_that_cannot_fault_pays_nothing_for_the_walk() {
    let loops: &[(&str, Language, Turns, [u64; 3])] = &[
        (
            "while",
            Language::Redextape,
            |n| format!("let mut n: Nat = {n}; let mut s: Nat = 0; while n > 0 {{ s = s + 1; n = n - 1; }} s"),
            [189, 470, 1_532],
        ),
        (
            "for over a range",
            Language::Redextape,
            |n| format!("let mut s: Nat = 0; for i in 1..{} {{ s += i; }} s", n + 1),
            [258, 677, 2_191],
        ),
        (
            "for over a list",
            Language::Redextape,
            |n| format!("let mut s: Nat = 0; for x in [{}] {{ s += x; }} s", items(n)),
            [178, 468, 1_456],
        ),
        (
            "while let",
            Language::Redextape,
            |n| {
                format!(
                    "let mut xs: List<Nat> = [{}]; let mut s: Nat = 0; while let [h, t @ ..] = xs {{ xs = t; s += h; }} s",
                    items(n)
                )
            },
            [733, 3_734, 66_676],
        ),
        (
            "a list built",
            Language::Redextape,
            |n| format!("let mut xs: List<Nat> = []; for i in 0..{n} {{ xs = cons(i, xs); }} xs"),
            [212, 577, 1_935],
        ),
        (
            "a loop in a loop",
            Language::Redextape,
            |n| format!("let mut s: Nat = 0; for i in 0..{n} {{ for j in 0..2 {{ s += 1; }} }} s"),
            [1_884, 5_227, 16_629],
        ),
        (
            "continue",
            Language::Redextape,
            |n| format!("let mut s: Nat = 0; for i in 0..{n} {{ if i == 1 {{ continue; }} s += 1; }} s"),
            [796, 4_407, 79_643],
        ),
        (
            "in a function",
            Language::Redextape,
            |n| {
                format!(
                    "fn sum_to(n: Nat) -> Nat {{ let mut t: Nat = 0; for i in 1..=n {{ t = t + i; }} t }} sum_to({n})"
                )
            },
            [716, 4_657, 104_335],
        ),
        (
            "rxC do",
            Language::C,
            |n| format!("nat main() {{ nat i = 0; nat s = 0; do {{ i += 1; s += 2; }} while (i < {n}); return s; }}"),
            [239, 613, 1_905],
        ),
        (
            "rxC for",
            Language::C,
            |n| format!("nat main() {{ nat s = 0; for (nat i = 0; i < {n}; i += 1) s += i; return s; }}"),
            [235, 636, 2_114],
        ),
    ];
    for (name, language, program, want) in loops {
        let got = [2, 4, 8].map(|n| steps(*language, &program(n), 200_000));
        assert_eq!(got, want.map(Some), "{name}");
    }
}

/// Regions that may fault, pinned to the step: `let mut` with a value that is walked and one that is not, an
/// assignment of each kind, and a loop, so that each way a store is taken apart costs what it does now.
#[test]
fn a_region_that_may_fault_takes_these_steps() {
    for (language, src, want) in [
        (
            Language::Redextape,
            "let mut s: Nat = 0; for i in 1..9 { let mut m: Nat = i; m += 1; let y = 6 / m; s += m; } s",
            10_815,
        ),
        (
            Language::Redextape,
            "let mut a: Nat = 1; let y = head([2]); let mut b: Nat = a + y; let mut c: Nat = b * 2; c = c + head([b]); a + b + c",
            197,
        ),
        (
            Language::C,
            "nat main() { nat s = 0; for (nat i = 1; i <= 6; i += 1) { nat m = i * 2; nat y = 12 / m; s += y; } return s; }",
            23_232,
        ),
    ] {
        assert_eq!(steps(language, src, 200_000), Some(want), "{src}");
    }
}

/// The store a statement leaves has each slot as it stands, not behind one more projection: a variable that
/// none of a loop's statements sets would otherwise nest deeper with each one that runs, past the depth λ
/// can step, and here nothing but the answer reads it.
#[test]
fn a_variable_no_statement_sets_does_not_nest_deeper_with_each_one() {
    let vars: String = (0..10).map(|i| format!("let mut v{i} = {}; ", i + 1)).collect();
    let body = "s = 1; ".repeat(6);
    let src = format!("{vars}let mut s = 0; for i in 0..32 {{ head([i]); {body}}} v0");
    assert!(steps(Language::Redextape, &src, 200_000).is_some(), "λ stopped at a cap");
}
