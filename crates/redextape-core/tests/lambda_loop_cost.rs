//! How a loop's λ cost grows with its turns. The reducer shares nothing, so a store handed to the next turn
//! unworked is worked out again at every read of it, the turns before it included, and the cost multiplies by
//! the turn. A total pinned at one size cannot tell that from a loop that is only dear; these compare sizes.
//! Where nothing re-reads a turn, a store is left unworked, and the totals pinned here hold that.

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

const WHILE_LET: Turns = |n| {
    let xs = items(n);
    format!("let mut xs: List<Nat> = [{xs}]; let mut s: Nat = 0; while let [h, t @ ..] = xs {{ xs = t; s += h; }} s")
};
const CONTINUE: Turns = |n| format!("let mut s: Nat = 0; for i in 0..{n} {{ if i == 1 {{ continue; }} s += 1; }} s");
const IN_A_FUNCTION: Turns =
    |n| format!("fn sum_to(n: Nat) -> Nat {{ let mut t: Nat = 0; for i in 1..=n {{ t = t + i; }} t }} sum_to({n})");

/// Loops that cannot fault. All but the last three have a test in the body, or in what `..=` adds to it, that
/// reads a variable the loop carries from an earlier turn. The last three are the library's; of them only
/// `concat` has one.
const REREADS: &[(&str, Language, Turns)] = &[
    ("while let", Language::Redextape, WHILE_LET),
    ("continue", Language::Redextape, CONTINUE),
    ("in a function", Language::Redextape, IN_A_FUNCTION),
    ("a flag set in a loop no turn enters", Language::C, |n| {
        do_with("nat k = 0; while (k > 3) { f = i; f = 4; } while (f > 900) f = 0;", n)
    }),
    ("take", Language::Redextape, |n| format!("[{}].take({n})", items(n + 1))),
    ("concat", Language::Redextape, |n| format!("[{}].concat()", ["[1, 2]"].repeat(n as usize).join(", "))),
    ("string +", Language::Redextape, |n| {
        let (a, b) = ("a".repeat(n as usize), "b".repeat(n as usize));
        format!("\"{a}\" + \"{b}\"")
    }),
];

/// Twice the turns may cost up to eight times the steps: a turn's work grows with the numbers and lists it
/// walks, and a number is as long as its value. A turn that runs every turn before it again would at least
/// double the cost with each turn, which is 256 times it between 8 turns and 16.
fn assert_each_turn_runs_once(loops: &[(&str, Language, Turns)]) {
    for (name, language, program) in loops {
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

#[test]
fn a_loop_that_may_fault_runs_each_turn_once() {
    assert_each_turn_runs_once(MAY_FAULT);
}

#[test]
fn a_loop_whose_test_rereads_a_turn_runs_each_turn_once() {
    assert_each_turn_runs_once(REREADS);
}

/// An rxC `do` of `n` turns, each of which runs `body` and counts.
fn do_with(body: &str, n: u64) -> String {
    format!(
        "nat main() {{ nat f = 0; nat i = 0; nat s = 0; do {{ {body} i += 1; s += 2; }} while (i < {n}); return s; }}"
    )
}

/// A loop in a region with no `Demand` and no `Fail` takes exactly these steps, at 2, 4 and 8 turns. The first
/// three of `REREADS` have their turns worked out. The rest leave each store to its reads, and so cost what
/// plain store-passing does: no test that every turn reaches reads an earlier turn. In the last six a loop in
/// the body tests what every turn sets afresh, and what turns do carry stands on the right of an `&&`, in a
/// loop inside that one, or in an item of the list the turn builds. The flag may be set in a loop or an `if`
/// that goes the same way on every turn.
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
        ("while let", Language::Redextape, WHILE_LET, [290, 604, 1_496]),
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
        ("continue", Language::Redextape, CONTINUE, [467, 1_295, 4_495]),
        ("in a function", Language::Redextape, IN_A_FUNCTION, [396, 1_115, 3_773]),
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
        ("a flag every turn sets", Language::C, |n| do_with("while (f > 0) f = 0; f = 1;", n), [584, 1_720, 5_664]),
        (
            "the right of an &&",
            Language::C,
            |n| do_with("while (f > 0 && s > 3) s = 0; f = 0;", n),
            [518, 1_406, 4_422],
        ),
        (
            "a test in an inner loop",
            Language::C,
            |n| do_with("while (f > 0) { while (s > 3) s = 0; f = 0; } f = 0;", n),
            [508, 1_378, 4_334],
        ),
        (
            "a flag a loop in every turn sets",
            Language::C,
            |n| do_with("while (f > 0) f = 0; for (nat j = 0; j < 2; j++) f = 1;", n),
            [2_140, 6_750, 22_802],
        ),
        (
            "a list every turn builds",
            Language::Redextape,
            |n| format!("let mut s: Nat = 0; for i in 0..{n} {{ for x in [s, i] {{ s = x; }} }} s"),
            [858, 2_322, 7_258],
        ),
        (
            "a flag every turn sets past an if",
            Language::C,
            |n| do_with("while (f > 0) f = 0; nat k = 0; if (k == 1) { i += 1; continue; } f = 1;", n),
            [808, 2_456, 8_192],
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

/// A store that is worked out nests what follows it no deeper than one that is not, and a turn that is worked out
/// leaves few statements for the next to nest. Else each of these stops at `MAX_TERM_DEPTH`: a function of 20
/// variables and 200 loops, though nobody calls it; a loop of 50 turns that sets eight variables more than its test
/// reads; one of 20 turns that declares eight and sets each again; and one of 90 turns whose limit, a parameter, is 0.
#[test]
fn a_store_worked_out_leaves_room_for_what_follows() {
    let vars = |name: &str, n: u64| (0..n).map(|i| format!("let mut {name}{i}: Nat = {}; ", i % 3)).collect::<String>();
    let whiles: String = (0..200).map(|i| format!("while v{0} > 3 {{ v{0} = v{0} - 1; }} ", i % 20)).collect();
    let sets: String = (0..8).map(|i| format!("a{i} = 1; ")).collect();
    let declared: String = (0..8).map(|i| format!("let mut d{i}: Nat = i; d{i} = s; ")).collect();
    let programs = [
        ("never called", format!("fn g(p: Nat) -> Nat {{ {}{whiles}v0 + v19 }} 7", vars("v", 20))),
        (
            "eight more variables",
            format!(
                "let mut s: Nat = 0; let mut i: Nat = 0; {}while i < 50 {{ let mut k: Nat = 0; {sets}\
                 if k > s {{ break; }} s += 1; i += 1; }} s",
                vars("a", 8)
            ),
        ),
        (
            "eight declared and set",
            format!(
                "let mut s: Nat = 0; let mut i: Nat = 0; while i < 20 {{ while s > 900 {{ s = 0; }} {declared}\
                 s += 1; i += 1; }} s"
            ),
        ),
        (
            "a limit of 0",
            "fn run(warmup: Nat, n: Nat) -> Nat { let mut sum: Nat = 0; let mut odd: Nat = 0; let mut turn: Nat = 0; \
             let mut last: Nat = 0; let mut i: Nat = 0; while i < n { i += 1; last = turn; turn = i; \
             if i < warmup { continue; } sum += 1; odd = last; } sum } run(0, 90)"
                .to_string(),
        ),
    ];
    let stopped: Vec<&str> = programs
        .iter()
        .filter(|(_, src)| steps(Language::Redextape, src, 1_000_000).is_none())
        .map(|(name, _)| *name)
        .collect();
    assert!(stopped.is_empty(), "λ stopped at a cap: {stopped:?}");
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
