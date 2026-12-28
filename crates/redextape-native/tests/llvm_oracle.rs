// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
#![cfg(all(feature = "llvm", feature = "cranelift"))]
//! The LLVM oracle leg: extends `native_oracle.rs`'s four-way oracle
//! (`reference == λ == TM == native`) with a SECOND native codegen backend behind the same
//! `Codegen`/`run_native_with` seam. Every case here is checked `reference == cranelift == llvm`.
//!
//! Gated on BOTH `llvm` and `cranelift` (not just `llvm`): this file's distinctive job is the DIRECT
//! `cranelift == llvm` comparison, so it inherently needs both backends compiled in. `llvm`-only
//! builds (`--no-default-features --features llvm`) still compile this crate/workspace cleanly --
//! this test module just has zero tests in that configuration, rather than spuriously failing every
//! case on `Codegen::Cranelift` reporting `unsupported("cranelift")`.
//!
//! The sharpened claim this file adds (not just each backend separately pinned to the reference,
//! which would let a cranelift-only or llvm-only bug hide behind "both happen to match the
//! interpreter"): a DIRECT `cranelift == llvm` comparison, at every `OptLevel` (`O0`..`O3` plus the
//! size-oriented `Os`/`Oz`). This is the literal cross-backend leg, and it checks that
//! `default<O1..O3>` optimization, size attributes included, never changes the observable outcome relative to
//! the unoptimized `O0` build OR relative to the independently-implemented Cranelift backend.
//!
//! `llvm.rs`'s own unit tests already sweep `OptLevel` against `run_rxm` on hand-built `Program`s
//! (internal, white-box); this file instead drives the PUBLIC surface (`run_native_with`, `Core` ->
//! `Program` lowering included) the way an external caller — or the other oracle files — would.

use proptest::prelude::*;
use redextape_core::desugar::desugar;
use redextape_core::language::{Currying, Language, Options};
use redextape_core::parser::parse;
use redextape_core::tm::{DEFAULT_CAPS, RxmRun, decode_rxm_reason, decode_rxm_ty_opaque, lower_program, run_rxm};
use redextape_core::ty::Ty;
use redextape_core::typeck::result_type;
use redextape_core::value::Value;
use redextape_core::{RunError, run, run_in, run_with};
use redextape_native::{Codegen, NativeRun, OptLevel, jit, llvm, run_native_with};

use redextape_core::tm::{Instr, Program, Reg, RxmForm, lower_program_as};
use redextape_test_support::{arb_expr_below, nat_program};

mod common;
use common::{assert_refused_at, core_of, core_of_in, parsed_with};

/// Every level `OptLevel` offers, the size-oriented ones (`Os`/`Oz`) included, swept rather than
/// spot-checking `O3` and hoping.
const OPT_LEVELS: [OptLevel; 6] = [OptLevel::O0, OptLevel::O1, OptLevel::O2, OptLevel::O3, OptLevel::Os, OptLevel::Oz];

/// Decode a `NativeRun` that must have produced a value, panicking with `label` for context
/// otherwise -- every call site here expects `Ran`, so a `Fault`/`HitCap`/`LowerError` is itself the
/// bug the oracle exists to catch. The outcome is read twice, by the witness decoder and by
/// `decode_rxm_ty_opaque` at `ty`, and both must agree.
fn ran(run: &NativeRun, expected: &Value, ty: &Ty, label: &str) -> Value {
    match run {
        NativeRun::Ran(o) => {
            let value = decode_rxm_reason(o, expected).unwrap_or_else(|e| panic!("{label}: decode failed: {e:?}"));
            assert_eq!(decode_rxm_ty_opaque(o, ty), Some(value.clone()), "{label}: type decode");
            value
        }
        other => panic!("{label}: expected Ran, got {other:?}"),
    }
}

/// `reference == cranelift == llvm` for every `OptLevel`, with an explicit `cranelift == llvm`
/// comparison at each level (not just each transitively agreeing with `reference`). A function in the
/// result is compared as the opaque `Value::Function`, the one thing every leg can report of it.
///
/// BOTH backends are swept: Cranelift's `opt_level` collapses the six levels onto three
/// (`none`/`speed`/`speed_and_size`), so sweeping it is partly redundant compile work — but it is
/// what makes "every `(backend, OptLevel)` pair agrees" a checked claim rather than an inference from
/// how the levels happen to map today.
fn assert_cross_backend_agree(src: &str) {
    assert_cross_backend_agree_in(Language::Redextape, src);
}

const EXAMPLE_DEMOS: &[&str] = &["map-fold", "countdown", "shapes", "parse-digits", "box-span", "signed", "rect-move"];

#[test]
fn llvm_oracle_on_the_examples() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/examples");
    for stem in EXAMPLE_DEMOS {
        let path = dir.join(format!("{stem}.rxt"));
        let src = std::fs::read_to_string(&path).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
        assert_cross_backend_agree(&src);
    }
}

/// `assert_cross_backend_agree` over `src` written in `language`.
fn assert_cross_backend_agree_in(language: Language, src: &str) {
    assert_cross_backend_agree_with(language, Options::default(), src);
}

/// `assert_cross_backend_agree_in` with `src` parsed under `options`, on every leg including the reference.
fn assert_cross_backend_agree_with(language: Language, options: Options, src: &str) {
    let witness = run_with(language, options, src);
    let prog = parsed_with(language, options, src, &witness);
    let witness = witness.unwrap_or_else(|e| panic!("reference run failed for `{src}`: {e:?}"));
    let reference = witness.observable();
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in `{src}`: {e:?}"));
    let core = desugar(&prog);

    let mut cl_values = Vec::new();
    for opt in OPT_LEVELS {
        let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
        let cl_value = ran(&cl, &witness, &ty, &format!("cranelift {opt:?} `{src}`"));
        assert_eq!(cl_value, reference, "cranelift {opt:?} vs reference disagree for: {src}");
        cl_values.push(cl_value);
    }

    for (opt, cl_value) in OPT_LEVELS.into_iter().zip(&cl_values) {
        let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
        let llvm_value = ran(&llvm, &witness, &ty, &format!("llvm {opt:?} `{src}`"));
        assert_eq!(llvm_value, reference, "llvm {opt:?} vs reference disagree for: {src}");
        assert_eq!(&llvm_value, cl_value, "llvm {opt:?} vs cranelift {opt:?} disagree for: {src}");
    }
}

/// The twin reads its program in the language it is given. `1 + 2` is clean redextape that it passes,
/// so a twin that read it as redextape would not stop at the refusal: a reference run that read
/// redextape stops at `parsed_with`'s check that the reference refused too, and a parse reading redextape
/// reaches the reference's failure instead.
#[test]
fn the_cross_backend_oracle_reads_its_program_in_the_language_it_is_given() {
    for language in [Language::C, Language::Ml] {
        assert_refused_at("parse errors for `1 + 2`: ", language, || {
            assert_cross_backend_agree_in(language, "1 + 2");
        });
    }
}

/// The demo set: arithmetic, comparison, list construction/access, recursion, and a defunctionalized
/// higher-order program (`map`) -- first-order and higher-order lowering paths both exercised, plus
/// a value beyond the TM's `MAX_FIELD_WIDTH` (native has no such ceiling on either backend).
const CASES: &[&str] = &[
    "1 + 2 * 3",
    "10 > 3",
    "[1, 2, 3]",
    "fn sum(n){ if n==0 {0} else { n + sum(n-1) } } sum(100)",
    "fn map(xs,f){ if is_empty(xs){nil}else{cons(f(head(xs)),map(tail(xs),f))} } fn add1(x){x+1} [5,6].map(add1)",
    "head(tail([1, 2, 3]))",
    "100 * 100",
    // A mutually recursive group (`Core::LetRecGroup`): a genuine SCC AMONG SUBROUTINES. Everything
    // above is either self-recursive (`sum`) or a DAG (defunc'd `map` + `$apply1`), and an SCC is
    // exactly what LLVM's bottom-up inliner treats specially. Three members, so the answer
    // 1+2+4+1 = 8 pins the rotation of the cycle rather than merely its members.
    "fn s0(n){ if n == 0 { 0 } else { 1 + s1(n - 1) } } \
     fn s1(n){ if n == 0 { 0 } else { 2 + s2(n - 1) } } \
     fn s2(n){ if n == 0 { 0 } else { 4 + s0(n - 1) } } s0(4)",
    // `==` and `!=` on lists of lists and on `Bool`s, lowered through root `$eq{n}` helpers and `if`s.
    "[[1], [], [2, 3]] == [[1], [], [2, 3]]",
    "[[1, 2]] == [[1, 3]]",
    "(1 > 2) != (2 > 1)",
    // On a tuple of a tuple and a list of `Char`s, a list of strings, and a tuple of a string and a `Char`.
    "((1, \"2\"), ['3']) == ((1, \"2\"), ['3'])",
    "[\"0\", \"\", \"#!\"] == [\"0\", \"\", \"#!\"]",
    "(\"1\", '2') == (\"1\", '3')",
];

#[test]
fn reference_cranelift_llvm_agree() {
    for src in CASES {
        assert_cross_backend_agree(src);
    }
}

/// `for` loops over exclusive ranges. A copy of `redextape-core`'s `three_way_oracle.rs`
/// `FOR_RANGE_DEMOS`, kept equal to it by that file's `for_range_demos_stay_synced_with_every_copy`.
const FOR_RANGE_DEMOS: &[&str] = &[
    "let mut s = 0; for i in 0..5 { s = s + i; } s",
    "let mut c = 0; for _ in 5..2 { c = c + 1; } c",
    "let mut n = 3; let mut c = 0; for _ in 0..n { n = n + 1; c = c + 1; } c * 10 + n",
    "let i = 3; let mut s = 0; for i in 0..i { s = s + i; } s + i * 10",
    "let mut s = 0; for i in 0..3 { for j in 0..2 { s = s + i + j; } } s",
    "let mut s = 0; for i in 0..3 { let f = |x| x + i; s = s + f(1); } s",
];

#[test]
fn reference_cranelift_llvm_agree_on_for_loops() {
    for src in FOR_RANGE_DEMOS {
        assert_cross_backend_agree(src);
    }
}

/// `/` and `%` on `Int` and on `Nat`. A copy of `redextape-core`'s `three_way_oracle.rs` `DIV_MOD_DEMOS`, kept equal
/// to it by that file's `div_mod_demos_stay_synced_with_every_copy`, and run as `CASES` is.
const DIV_MOD_DEMOS: &[&str] = &[
    "17 / 5",
    "17 % 5",
    // Euclid by `%`, through three calls: gcd(9, 6), gcd(6, 3), gcd(3, 0).
    "fn gcd(a, b) { if b == 0 { a } else { gcd(b, a % b) } } gcd(9, 6)",
    // The caller reads `a` after the call, so a gadget that leaves the STACK other than it found it
    // shifts the caller's frame and the sum comes out wrong.
    "fn f(n) { n % 3 + n / 2 } let a = 7; f(a) + a",
    "let a: Nat = 17; a / 5",
    "let a: Nat = 17; a % 5",
    "fn gcd(a: Nat, b) { if b == 0 { a } else { gcd(b, a % b) } } gcd(9, 6)",
    "fn f(n: Nat) { n % 3 + n / 2 } let a = 7; f(a) + a",
];

/// A zero divisor, faulting as `head(nil)` does. A copy of `three_way_oracle.rs`'s `DIV_MOD_FAULT_DEMOS`,
/// kept equal the same way, and run in `llvm_faults_and_caps_match`.
const DIV_MOD_FAULT_DEMOS: &[&str] = &["7 / 0", "7 % 0", "let a: Nat = 7; a / 0", "let a: Nat = 7; a % 0"];

#[test]
fn reference_cranelift_llvm_agree_on_div_mod() {
    for src in DIV_MOD_DEMOS {
        assert_cross_backend_agree(src);
    }
}

/// A function result as a bare closure, in a list, and holding a captured list in its environment:
/// each function is a `cons(tag, env)` heap cell.
const FUNCTION_RESULT_CASES: &[&str] = &["|x| x + 1", "[|x| x, |y| y + 1]", "let xs = [1, 2]; |y| head(xs) + y"];

/// The decode reads any word that points at a heap cell as the same opaque `Value::Function`, so
/// `assert_cross_backend_agree` cannot see a closure with a wrong tag or environment. Each backend's
/// raw result word and heap must equal the rxm interpreter's on the same lowered `Program`, at every
/// `OptLevel`, as `native_oracle.rs` checks for the default Cranelift build.
#[test]
fn reference_cranelift_llvm_agree_on_function_results() {
    for src in FUNCTION_RESULT_CASES {
        assert_cross_backend_agree(src);
        let core = core_of(src);
        let prog = lower_program(&core).unwrap_or_else(|e| panic!("lowering failed for `{src}`: {e:?}"));
        let RxmRun::Ran(rxm) = run_rxm(&prog, DEFAULT_CAPS) else { panic!("rxm-interp did not run `{src}`") };
        for opt in OPT_LEVELS {
            for codegen in [Codegen::Cranelift { opt }, Codegen::Llvm { opt }] {
                let NativeRun::Ran(outcome) = run_native_with(&core, DEFAULT_CAPS, codegen) else {
                    panic!("{codegen:?} did not run `{src}`")
                };
                assert_eq!(outcome, rxm, "{codegen:?} vs rxm-interp result word or heap differ for: {src}");
            }
        }
    }
}

/// Strings and characters. A copy of `redextape-core`'s `three_way_oracle.rs` `STRING_DEMOS`, kept
/// equal to it by that file's `string_demos_stay_synced_with_every_copy`.
const STRING_DEMOS: &[&str] = &[
    "\"12 3\"",
    "\"\"",
    "'!'",
    "chars(\"1+2\")",
    "\"1+2\".chars()",
    "[\"0\", \"\", \"#!\"]",
    "string(['4', '2'])",
    "['4', '2'].string()",
    "code('0')",
    "'0'.code()",
    "char(33)",
    "let n = 33; n.char()",
    "\"\\t\\n\\\"\\'\\0\\u{21}\"",
    "fn rev(xs, acc) { if is_empty(xs) { acc } else { rev(tail(xs), cons(head(xs), acc)) } } \
     string(rev(chars(\"123\"), nil))",
    "fn count(xs, n) { if is_empty(xs) { 0 } else { let here = if code(head(xs)) == n { 1 } else { 0 }; \
     here + count(tail(xs), n) } } count(chars(\"1121\"), code('1'))",
    "fn code(c) { 7 } code('0')",
    "fn ap(g, x) { g(x) } ap(|s| chars(s), \"12\")",
];

/// A Char is a word and a String a chain of heap cells, so besides the decoded comparison each
/// backend's raw result word and heap must equal the rxm interpreter's, at every `OptLevel`.
#[test]
fn reference_cranelift_llvm_agree_on_strings_and_chars() {
    for src in STRING_DEMOS {
        assert_cross_backend_agree(src);
        let core = core_of(src);
        let prog = lower_program(&core).unwrap_or_else(|e| panic!("lowering failed for `{src}`: {e:?}"));
        let RxmRun::Ran(rxm) = run_rxm(&prog, DEFAULT_CAPS) else { panic!("rxm-interp did not run `{src}`") };
        for opt in OPT_LEVELS {
            for codegen in [Codegen::Cranelift { opt }, Codegen::Llvm { opt }] {
                let NativeRun::Ran(outcome) = run_native_with(&core, DEFAULT_CAPS, codegen) else {
                    panic!("{codegen:?} did not run `{src}`")
                };
                assert_eq!(outcome, rxm, "{codegen:?} vs rxm-interp result word or heap differ for: {src}");
            }
        }
    }
}

/// Programs built from tuples. A copy of `redextape-core`'s `three_way_oracle.rs` `TUPLE_DEMOS`, kept equal
/// to it by that file's `tuple_demos_stay_synced_with_every_copy`.
const TUPLE_DEMOS: &[&str] = &[
    "(1, true)",
    "let t = ((1, 2), [3]); t.0.1 + head(t.1)",
    "fn swap(p) { let (a, b) = p; (b, a) } (swap((1, true)), swap((false, 2)))",
    "[(1, 2), (3, 4)]",
    "fn sum(ps) { if is_empty(ps) { 0 } else { let (a, b) = head(ps); a * b + sum(tail(ps)) } } sum([(1, 2), (3, 4)])",
    "let mut p = (0, 1); let mut n = 5; while n > 0 { let (a, b) = p; p = (b, a + b); n = n - 1; } p",
    "(|x| x + 1, 2)",
    "fn head(x) { x + 1 } (1, 2).1",
    "('1', \"2 3\")",
];

/// `match` programs. A copy of `redextape-core`'s `three_way_oracle.rs` `MATCH_DEMOS`, kept equal to it by
/// that file's `match_demos_stay_synced_with_every_copy`, and run as `CASES` is.
const MATCH_DEMOS: &[&str] = &[
    "fn sum(xs) { match xs { [] => 0, [h, t @ ..] => h + sum(t) } } sum([1, 2, 3])",
    "fn c(n) { match n { 0 | 1 => 10, x if x > 10 => 20, _ => 30 } } [c(1), c(11), c(5)]",
    "fn g(s) { match s { \"12\" => 1, \"\" => 0, _ => 2 } } [g(\"12\"), g(\"\"), g(\"1\"), g(\"13\"), g(\"123\")]",
    "match '2' { '1' => 1, '2' => 2, _ => 3 }",
    "fn zip(xs, ys) { match (xs, ys) { ([x, xt @ ..], [y, yt @ ..]) => cons((x, y), zip(xt, yt)), _ => [] } } zip([1, 2, 3], [true, false])",
    "match (0, 5) { (x, 0) | (0, x) => x, _ => 9 }",
    "match [3, 4] { [a, ..] if a > 5 => 1, [a, b] => a * b, _ => 0 }",
    "fn both(p) { match p { (true, true) => 1, (true, false) | (false, true) => 2, (false, false) => 3 } } [both((true, true)), both((false, true)), both((false, false))]",
    "fn f(xs) { match xs { [x, ..] => match x { 0 => 1, _ => 2 }, [] => 0 } } [f([0]), f([5]), f([])]",
    "match 1 { 0 => head([]), _ => 7 }",
    "let (a, (b, c)) = (1, (2, 3)); a + b + c",
    "fn head(x) { x + 1 } fn tail(x) { x } fn is_empty(_x) { false } match [7, 8] { [] => 0, [a, b] => a + b, _ => 1 }",
    "fn pick(n: Nat) -> Nat { match n { 0 => return 7, _ => n } } [pick(0), pick(3)]",
];

/// Matches whose fallback or demanded scrutinee faults. A copy of `three_way_oracle.rs`'s `MATCH_FAULT_DEMOS`, kept equal the
/// same way, and run in `llvm_faults_and_caps_match`.
const MATCH_FAULT_DEMOS: &[&str] = &[
    "fn second(xs) { match xs { [_, b, ..] => b, _ => head(tail(xs)) } } second([1])",
    // Using the binding demands the scrutinee even on λ.
    "match head([]) { n => n }",
    // No arm reads the scrutinee: it faults all the same.
    "match head([]) { _ => 7 }",
    "if let _ = panic(\"head\") { 1 } else { 2 }",
    "while let _ = panic(\"head\") { break; } 7",
];

#[test]
fn reference_cranelift_llvm_agree_on_match() {
    for src in MATCH_DEMOS {
        assert_cross_backend_agree(src);
    }
}

/// Each tuple demo agrees across both backends at every level, and each backend's raw result word and
/// heap equal the rxm interpreter's, since a tuple holding a closure decodes as opaquely as a closure.
#[test]
fn reference_cranelift_llvm_agree_on_tuples() {
    for src in TUPLE_DEMOS {
        assert_cross_backend_agree(src);
        let core = core_of(src);
        let prog = lower_program(&core).unwrap_or_else(|e| panic!("lowering failed for `{src}`: {e:?}"));
        let RxmRun::Ran(rxm) = run_rxm(&prog, DEFAULT_CAPS) else { panic!("rxm-interp did not run `{src}`") };
        for opt in OPT_LEVELS {
            for codegen in [Codegen::Cranelift { opt }, Codegen::Llvm { opt }] {
                let NativeRun::Ran(outcome) = run_native_with(&core, DEFAULT_CAPS, codegen) else {
                    panic!("{codegen:?} did not run `{src}`")
                };
                assert_eq!(outcome, rxm, "{codegen:?} vs rxm-interp result word or heap differ for: {src}");
            }
        }
    }
}

#[test]
fn llvm_faults_and_caps_match() {
    // `head(nil)`/`tail(nil)` and `CAPTURE_FAULT_DEMOS`: the reference faults at runtime, and every
    // codegen backend, at every opt level, must report `Fault` -- not a value, not a crash, not a
    // spurious `HitCap`.
    //
    // The message TEXT is compared too, beyond the same outcome CLASS. It costs nothing -- both
    // backends route every fault through the same `rt_*` host functions, so the text is the
    // runtime's, not either codegen's -- and it catches a whole "right class, wrong message"
    // regression class: a backend synthesizing its own fault, or tripping a DIFFERENT fault
    // condition than the other while landing in the same class.
    for src in ["head(nil)", "tail(nil)"]
        .iter()
        .chain(DIV_MOD_FAULT_DEMOS)
        .chain(CAPTURE_FAULT_DEMOS)
        .chain(TYPE_ANNOTATION_FAULT_DEMOS)
        .chain(EXIT_FAULT_DEMOS)
        .chain(LOOP_SUGAR_FAULT_DEMOS)
        .chain(LAMBDA_UNREAD_FAULT_DEMOS)
        .chain(MATCH_FAULT_DEMOS)
        .chain(PANIC_FAULT_DEMOS)
        .chain(ROOT_FN_FAULT_DEMOS)
        .chain(LIFT_FAULT_DEMOS)
        .chain(ENUM_FAULT_DEMOS)
        .chain(RECORD_FAULT_DEMOS)
        .chain(MATCH_ENUM_FAULT_DEMOS)
        .chain(STRUCT_PATTERN_FAULT_DEMOS)
        .chain(STRUCT_PATTERN_FAULT_REWRITES)
        .chain(AT_AND_RANGE_PATTERN_FAULT_DEMOS)
        .chain(LET_ELSE_FAULT_DEMOS)
        .chain(LOOP_VALUE_EXIT_FAULT_DEMOS)
        .chain(LOOP_VALUE_EXIT_FREE_FAULT_DEMOS)
    {
        let core = core_of(src);
        assert!(matches!(run(src), Err(RunError::Runtime(_))), "the reference must fault on `{src}`");
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            let NativeRun::Fault(cl_msg) = &cl else { panic!("cranelift {opt:?} `{src}`: {cl:?}") };
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            let NativeRun::Fault(llvm_msg) = &llvm else { panic!("llvm {opt:?} `{src}`: {llvm:?}") };
            assert_eq!(llvm_msg, cl_msg, "llvm {opt:?} vs cranelift {opt:?} fault message for `{src}`");
        }
    }

    // `spin(n) = spin(n)`: infinite recursion must trip the depth cap on every backend/opt level, not
    // overflow the OS stack (an uncatchable process abort) or loop forever.
    let spin = core_of("fn spin(n){ spin(n) } spin(0)");
    for opt in OPT_LEVELS {
        let cl_spin = run_native_with(&spin, DEFAULT_CAPS, Codegen::Cranelift { opt });
        assert!(matches!(cl_spin, NativeRun::HitCap), "cranelift {opt:?} spin: {cl_spin:?}");
        let llvm_spin = run_native_with(&spin, DEFAULT_CAPS, Codegen::Llvm { opt });
        assert!(matches!(llvm_spin, NativeRun::HitCap), "llvm {opt:?} spin: {llvm_spin:?}");
    }
}

// `arb_expr_below(1000)`:
// A small first-order expression generator (arithmetic/comparison/if only; shape supplied by
// `redextape-test-support`'s `arb_expr_over`, shared with `native_oracle.rs`'s generators rather than
// copied from them) for a randomized cross-backend differential. Kept deliberately SMALL: each
// generated program here compiles thirteen times (one Cranelift pivot, then both backends at all six
// opt levels), unlike the single-backend suite whose generator this one shares.
proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// The literal cross-backend leg on randomized first-order programs, on `Int` and on `Nat`:
    /// `cranelift == llvm` at every opt level, AND both against `reference`. As written a literal is an
    /// `Int`, so without the `Nat` run no random program would compare the backends' unsigned instructions.
    /// Bounded to 12 cases (rather than the 64 the single-backend generator in `native_oracle.rs` uses)
    /// because each program here JIT-compiles thirteen times: one Cranelift pivot run (which establishes
    /// the reference/native outcome pairing the match below is built on), then BOTH backends at all six
    /// opt levels.
    #[test]
    fn cranelift_and_llvm_agree_on_random_first_order_programs(src in arb_expr_below(1000)) {
        for src in [nat_program(&src), src] {
            let (prog, ds) = parse(&src);
            prop_assume!(ds.is_empty()); // skip anything that does not parse
            let core = desugar(&prog.unwrap());
            let reference = run(&src);
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt: OptLevel::default() });
            match (reference, cl) {
                (Ok(rv), NativeRun::Ran(cl_outcome)) => {
                    let cl_value = decode_rxm_reason(&cl_outcome, &rv).unwrap_or_else(|e| panic!("decode cranelift: {e:?}"));
                    prop_assert_eq!(&cl_value, &rv, "cranelift vs reference disagree: {}", src);
                    for opt in OPT_LEVELS {
                        match run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt }) {
                            NativeRun::Ran(o) => {
                                let cl_at = decode_rxm_reason(&o, &rv).unwrap_or_else(|e| panic!("decode cranelift: {e:?}"));
                                prop_assert_eq!(&cl_at, &rv, "cranelift {:?} vs reference disagree: {}", opt, src);
                            }
                            other => prop_assert!(false, "cranelift {:?} did not run {}: {:?}", opt, src, other),
                        }
                        match run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt }) {
                            NativeRun::Ran(o) => {
                                let llvm_value = decode_rxm_reason(&o, &rv).unwrap_or_else(|e| panic!("decode llvm: {e:?}"));
                                prop_assert_eq!(&llvm_value, &rv, "llvm {:?} vs reference disagree: {}", opt, src);
                                prop_assert_eq!(&llvm_value, &cl_value, "llvm {:?} vs cranelift disagree: {}", opt, src);
                            }
                            other => prop_assert!(false, "llvm {:?} did not run {}: {:?}", opt, src, other),
                        }
                    }
                }
                // Unreachable with THIS generator, and deliberately strict about it: `arb_expr_below(1000)`
                // emits only `+`, `-`, comparisons and `if` over `0..1000` literals, none of which
                // can error in the reference or fault/cap natively, so `(Ok, Ran)` is the only legitimate
                // pairing. If the generator ever gains a PARTIAL operation (`head`/`tail`, division, a
                // recursive `fn`), a "reference errors AND the backend faults" pairing becomes a legitimate
                // agreement and this arm must grow a case for it rather than staying a blanket failure.
                (r, n) => prop_assert!(false, "mismatch for {}:\n  reference={:?}\n  cranelift={:?}", src, r, n),
            }
        }
    }
}

/// `else if`, `&&`, `||` and `!`, a copy of `redextape-core`'s `three_way_oracle.rs` `BOOL_OP_DEMOS`, kept
/// equal to it by that file's `bool_op_demos_stay_synced_with_every_copy`.
const BOOL_OP_DEMOS: &[&str] = &[
    "fn sign(n) { if n > 5 { 2 } else if n > 0 { 1 } else { 0 } } sign(0) + sign(3) * 3 + sign(9) * 9",
    "let a = 3; a > 1 && a < 5 || a == 9",
    "!(1 > 2) && !false",
    "false && head(nil) > 0",
    "true || head(nil) > 0",
    "fn ev(n) { n == 0 || od(n - 1) } fn od(n) { n != 0 && ev(n - 1) } ev(4)",
    "fn a(n) { if n == 0 { true } else { !b(n - 1) } } fn b(n) { if n == 0 { true } else { !a(n - 1) } } a(3)",
];

#[test]
fn reference_cranelift_llvm_agree_on_the_bool_op_demos() {
    for src in BOOL_OP_DEMOS {
        assert_cross_backend_agree(src);
    }
}

/// Root names shadowing a builtin or an earlier root binder, and bindings named `nil`, copies of `redextape-core`'s
/// `three_way_oracle.rs` `CAPTURE_DEMOS`, `CAPTURE_FAULT_DEMOS`, `CAPTURE_TM_ONLY_DEMOS`, `CAPTURE_BOX_DEMOS`,
/// `CAPTURE_REFUSED_DEMOS` and `CAPTURE_LITERAL_DEMOS`, kept equal to them by that file's
/// `capture_demos_stay_synced_with_every_copy`.
const CAPTURE_DEMOS: &[&str] = &[
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let k = 0; fn head(x) { x + 10 } [1, 2].map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let k = 0; fn tail(x) { nil } [1, 2].map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let k = 0; fn is_empty(x) { true } [1, 2].map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let xs = [1, 2]; fn cons(a, b) { b } xs.map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let xs = [1, 2]; fn nil(x) { x + 1 } xs.map(nil)",
    "fn first(xs) { head(xs) } fn ap(g, x) { g(x) } let k = 0; fn head(x) { x + 10 } ap(first, [1, 2])",
    "fn f(x) { x + 1 } fn g(h, x) { h(f(x)) } let k = 0; fn f(x) { x * 10 } g(|y| y + f(1), 2)",
    "fn ap(f, x) { f(x) } fn twice(f, x) { ap(f, ap(f, x)) } let k = 0; fn ap(f, x) { f(x) * 10 } fn inc(x) { x + 1 } twice(inc, 1) + ap(inc, 1)",
    "fn f(xs) { head(xs) } let head = 5; fn ap(g, x) { g(x) } ap(f, [head])",
    "let f = 5; fn f(y) { y + 1 } fn ap(g, x) { g(x) } ap(f, 1)",
    "fn ev(n) { if n == 0 { 1 } else { od(n - 1) } } fn od(n) { if n == 0 { 0 } else { ev(n - 1) } } fn ap(g, x) { g(x) } let k = 0; fn ev(n) { n + 5 } ap(od, 3) + ev(1)",
    "fn f(xs) { head(xs) } fn ap(g, x) { g(x) } let mut head = 5; head = head + 1; ap(f, [head])",
    "fn f(xs) { head(xs) } let head = 5; fn ap(g, x) { g(x) } ap(|head| head + 1, 2) + ap(f, [head])",
    "let a = 1; let a = a + 1; fn ap(g, x) { g(x) } ap(|y| y + a, 1)",
    "fn f(x) { x + 1 } fn h(x) { f(x) } fn ap(g, x) { g(x) } let k = 0; fn f(n) { if n == 0 { 0 } else { f(n - 1) + 2 } } ap(f, 3) + ap(h, 1)",
    "fn od(n) { n * 30 } fn ap(g, x) { g(x) } let k = od(1); fn ev(n) { if n == 0 { 1 } else { od(n - 1) } } fn od(n) { if n == 0 { 0 } else { ev(n - 1) } } ap(ev, 4) + k",
    "fn ap(g, x) { g(x) } fn m(xs) { head(xs) } let k = 0; fn head(x) { x + 10 } fn h(y) { let head = |z| z * 2; head(y) } h(5) + m([1]) + head(0) + ap(|w| w + 1, 0)",
    "let nil = 3; let g = |x| x + nil; g(1)",
    "fn f(x) { let nil = 5; let g = |y| y + nil; g(x) } f(1)",
    "fn k(nil) { let g = |y| y + nil; g(1) } k(3)",
    "let g = |nil| { let h = |y| y + nil; h(1) }; g(3)",
    "let nil = 3; let g = |x| { let h = |y| y + nil; h(x) }; g(1)",
    "let nil = 2; let mut s = 0; for i in 0..3 { let f = |x| x + nil; s = s + f(i); } s",
    "fn ap(g, x) { g(x) } let (a, b) = (1, 2); let (c, d) = (a + 10, b); ap(|y| y + c, d)",
    "fn enc(c) { code(c) } fn ap(g, x) { g(x) } let k = 0; fn code(x) { x + 1 } int(ap(enc, char(3))) + code(1)",
];

const CAPTURE_FAULT_DEMOS: &[&str] = &[
    // The builtin `head` of `tail([1])`, the empty list.
    "fn first(xs) { head(xs) } fn ap(g, x) { g(x) } let k = 0; fn head(x) { x + 1 } ap(first, tail([1]))",
];

const CAPTURE_TM_ONLY_DEMOS: &[&str] = &[
    // `ap(n)` calls `fn n`, while `g` reads the mutable `n`.
    "let mut n = 0; let g = |x| x + n; fn n(z) { z + 1 } fn ap(h) { h(0) } ap(n) + g(5)",
];

const CAPTURE_BOX_DEMOS: &[&str] = &[
    // A closure made inside another reads the box the outer one captured.
    "fn ap(f, x) { f(x) } let mut n = 1; let mk = |x| |y| x + y + n; n = 5; ap(mk(1), 2)",
    // A closure calls a captured mutable named like a builtin function, at the root or in a `fn`, and from a
    // closure made inside another: the call is the mutable's function, not the builtin. The last, under a name
    // no builtin has.
    "fn ap(f, x) { f(x) } let mut head = |x| x + 1; let g = |y| head(y); ap(g, 1)",
    "fn ap(f, x) { f(x) } let mut tail = |x| x + 1; let g = |y| tail(y); ap(g, 1)",
    "fn ap(f, x) { f(x) } let mut cons = |a, b| a + b; let g = |y| cons(y, 1); ap(g, 1)",
    "fn ap(f, x) { f(x) } let mut is_empty = |x| x + 1; let g = |y| is_empty(y); ap(g, 1)",
    "fn ap(f, x) { f(x) } fn k(z) { let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) } k(1)",
    "fn ap(f, x) { f(x) } let mut head = |z| z + 1; let mk = |x| |y| head(y) + x; ap(mk(1), 2)",
    "fn ap(f, x) { f(x) } let mut h = |x| x + 1; let g = |y| h(y); ap(g, 1)",
    // A closure reads a captured mutable named like a builtin, `nil` included, at the root or in a `fn`.
    "let mut head = 5; let g = |x| x + head; head = 6; g(1)",
    "let mut nil = 5; let g = |x| x + nil; nil = 6; g(1)",
    "fn k(z) { let mut nil = z; let g = |x| x + nil; nil = nil + 1; g(1) } k(5)",
    // Outside the mutable's scope, in another `fn` or before its `let`, the name is still the builtin.
    "fn ap(f, x) { f(x) } fn m(xs) { head(xs) } fn k(z) { let mut head = 5; let g = |x| x + head; head = 6; ap(g, z) } m([1]) + k(1)",
    "fn ap(f, x) { f(x) } fn m(xs) { head(xs) } fn k(z) { let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) } m([1]) + k(1)",
    "fn ap(f, x) { f(x) } fn k(z) { let r = head([z]); let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) + r } k(1)",
];

const CAPTURE_REFUSED_DEMOS: &[&str] = &[
    // A nested `fn` reads a parameter named `nil` that a later `let` rebinds where the `fn` is called.
    "fn p(nil) { fn g(x) { x + nil } let nil = 100; g(1) } p(3)",
    // A nested `fn` writes a parameter named `nil`, whose box handle would have to stand in for the parameter.
    "fn p(nil) { fn bump() { nil = nil + 1; nil } bump() } p(3)",
];

const CAPTURE_LITERAL_DEMOS: &[&str] = &[
    "let nil = 3; is_empty(tail([7]))",
    "let nil = 3; fn f(x) { head([x]) } f(4) + nil == 7",
    "fn cons(a, b) { a + b } cons(1, 2) == 3 && head(tail([1, 2])) == 2",
    "fn ap(f, x) { f(x) } fn cons(a, b) { a + b + 1 } ap(|x| head([x, 5]), 1) == 1",
    "let nil = 5; is_empty(tail(tail(chars(\"\\n\\n\"))))",
    "fn cons(a, b) { b } code(head(chars(\"\\n\"))) == 10",
    "fn nil(x) { x } fn ap(g, x) { g(x) } is_empty(tail([1])) && ap(nil, 2) == 2",
    "let nil = 3; let g = |x| [x]; is_empty(tail(g(nil)))",
    "let mut nil = 0; let mut xs = [nil]; for i in 0..2 { nil = nil + 1; xs = cons(nil, xs); } head(xs) == 2 && is_empty(tail(tail(tail(xs))))",
    "fn cons(a, b) { b } [1, 2] == [1, 2] && [1] != [2]",
    "fn ap(f, x) { f(x) } fn k(z) { let mut nil = z; nil = nil + 1; nil } ap(|y| head([y]), 1) + k(1) == 3",
];

#[test]
fn reference_cranelift_llvm_agree_on_the_capture_demos() {
    for src in CAPTURE_DEMOS.iter().chain(CAPTURE_TM_ONLY_DEMOS).chain(CAPTURE_BOX_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// Each literal demo is `true` on the reference, and both codegens give the reference's value at every level.
#[test]
fn reference_cranelift_llvm_read_a_capture_literal_demo_as_true() {
    for src in CAPTURE_LITERAL_DEMOS {
        assert!(matches!(run(src), Ok(Value::Bool(true))), "the reference must read {src} as `true`");
        assert_cross_backend_agree(src);
    }
}

/// The refused demos: both codegens refuse each at every level, rather than run with the empty list for `nil`.
#[test]
fn cranelift_and_llvm_refuse_the_refused_capture_demos() {
    for src in CAPTURE_REFUSED_DEMOS {
        let core = core_of(src);
        for opt in OPT_LEVELS {
            for codegen in [Codegen::Cranelift { opt }, Codegen::Llvm { opt }] {
                let outcome = run_native_with(&core, DEFAULT_CAPS, codegen);
                assert!(matches!(outcome, NativeRun::LowerError(_)), "{codegen:?} did not refuse {src}: {outcome:?}");
            }
        }
    }
}

/// A copy of `three_way_oracle.rs`'s `ROOT_LET_WIDE_DEMOS`.
const ROOT_LET_WIDE_DEMOS: &[&str] =
    &["let n = 1; fn f(x) { x + n } let n = 100; f(5)", "let n = 1; fn f(x) { x + n } { let n = 100; f(5) }"];

/// Root `let`s functions read and cyclic higher-order call graphs, copies of `redextape-core`'s
/// `three_way_oracle.rs` `ROOT_LET_AND_HO_CYCLE_DEMOS` and `ROOT_LET_MUT_DEMOS`, kept equal to them by that
/// file's `root_let_and_ho_cycle_demos_stay_synced_with_every_copy`.
const ROOT_LET_AND_HO_CYCLE_DEMOS: &[&str] = &[
    "let base = 10; fn f(x) { x + base } f(5)",
    "let a = 1; fn f(x) { x + a } let b = 2; fn g(x) { f(x) + b } g(3)",
    "let n = 1; fn f(x) { x + n } fn g(n) { f(n) } g(5)",
    "let base = 10; fn a(n) { if n == 0 { base } else { b(n - 1) } } fn b(n) { if n == 0 { 0 } else { a(n - 1) } } b(1)",
    "let n = 5; fn f(x) { x + n } fn ap(g, x) { g(x) } f(1) + ap(f, 1)",
    "let k = 2; let add = |x| x + k; fn apply_add(y) { add(y) } apply_add(5)",
    "let nil = 3; fn f(x) { nil + x } f(1)",
    "let nil = 3; fn f(x) { let g = |y| y + nil; g(x) } f(1)",
    "fn ap(head, x) { head(x) } fn mk(x) { [x, x] } fn nil(xs) { if is_empty(xs) { 5 } else { ap(nil, tail(xs)) } } nil(mk(1))",
    "[1, 2].map(|x| [3, 4].map(|y| x * y).sum()).sum()",
    "fn inc(x) { x + 1 } fn t(g) { g(3) } fn ap(h, y) { h(y) } t(inc) + ap(t, inc)",
    "fn add(a, b) { a + b } fn inc(x) { x + 1 } fn f(g) { g(1, 2) } fn h(p, q) { p(q) } fn ap1(k, x) { k(x) } fn ap2(k, a, b) { k(a, b) } f(add) + h(inc, 5) + ap1(f, add) + ap2(h, inc, 5)",
    "fn p(n, d) { fn go(k) { if k == 0 { d } else { p(k - 1, d) + 1 } } go(n) } p(3, 5)",
];
const ROOT_LET_MUT_DEMOS: &[&str] = &[
    "let mut nil = 3; fn f(x) { nil + x } f(1)",
    "let mut c = 0; fn inc(x) { c = c + x; c } inc(2) + inc(3) + c",
    "let mut c = 0; fn inc(x) { c = c + x; c } fn g(c) { c * 2 } inc(5) + g(3)",
    "let mut x = 0; while x < 3 { x = x + 1; } fn f(y) { y + x } f(1)",
    "let mut x = 0; fn set(v) { x = v; v } fn ap(g, v) { g(v) } ap(set, 5); x",
];

#[test]
fn reference_cranelift_llvm_agree_on_root_lets_and_ho_cycles() {
    for src in ROOT_LET_AND_HO_CYCLE_DEMOS.iter().chain(ROOT_LET_WIDE_DEMOS).chain(ROOT_LET_MUT_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// Copies of `redextape-core`'s `three_way_oracle.rs` lists, kept equal to them by that file's
/// `mutable_demos_stay_synced_with_every_copy`: mutable variables through closures, nested blocks and
/// local functions, and `let mut` shadowing.
const MUTABLE_TM_ONLY_DEMOS: &[&str] = &[
    "fn ap(g, v) { g(v) } let mut n = 0; ap(|y| { n = n + y; n }, 5); n",
    "fn ap(g, v) { g(v) } let mut n = 0; let mut i = 0; while i < 3 { ap(|y| { n = n + y; n }, 2); i = i + 1; } n",
    "fn ap(g, v) { g(v) } fn f(x) { let mut m = x; ap(|y| { m = m + y; m }, 5); m } f(1)",
    "let mut n = 0; 1 + { n = n + 1; 0 }; n",
    "fn id(x) { x } let mut n = 0; id({ n = n + 1; 0 }); n",
    "let mut x = 0; while x < 1 { fn f(y) { y + 1 } x = f(x); } x",
    "let n = 3; let mut n = 0; n = 5; let g = |x| x + n; g(0)",
    "fn f(x) { x = x + 1; 1 + { let mut m = 0; m = x; m } } f(1)",
    "fn f(x) { let mut m = 1; let r = { x = x + 1; x }; r + m + x } f(1)",
    "fn f(x) { let r = { x = x + 1; x }; r + x } f(1)",
    "fn f(x) { let r = if x > 0 { x = x + 1; 0 } else { 0 }; r + x } f(1)",
    "fn ap(g, v) { g(v) } ap(|y| { let r = { y = y + 1; y }; r + y }, 1)",
    "let mut n = 5; fn n(z) { z + 1 } n(1)",
    "fn ap(g, v) { g(v) } let mut n = 5; ap(|y| y + n, 1); n",
    "fn f(n) { n = 1; let r = 1 + { fn h(y) { y } n = 5; 0 }; r + n } f(1)",
    // The programs from here on pin the descents of λ's refusal walks in `three_way_oracle.rs`, which
    // runs λ on them.
    "fn f(x) { { x = x + 1; x } + x } f(1)",
    "fn g(a, b) { a + b } fn f(x) { g({ x = x + 1; x }, x) } f(1)",
    "fn f(x) { if { x = x + 1; x > 1 } { x } else { 0 } } f(1)",
    "fn f(x) { fn g(y) { y } let r = { x = x + 1; x }; r + x } f(1)",
    "fn f(x) { fn a(y) { if y < 1 { 0 } else { b(y) } } fn b(y) { a(0) } let r = { x = x + 1; x }; r + x } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; if t < 1 { t = n; 0 } else { 0 }; t } } f(1)",
    "fn id(v) { v } fn f(n) { n = 2; 1 + { let mut t = 0; t = id(n); t } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; while t < 1 { t = t + n; } t } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut u = 0; let t = n; u = t; u } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; if t > 1 { 0 } else { t = n; 0 }; t } } f(1)",
    "fn f(x) { if x < 5 { { x = x + 1; x } + x } else { 0 } } f(1)",
    "fn f(x) { if x > 5 { 0 } else { { x = x + 1; x } + x } } f(1)",
    "fn f(x) { x + ({ x = x + 1; x } + x) } f(1)",
    "fn g(a) { a } fn f(x) { { x = x + 1; g }(x) } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; t = n + 0; t } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; while t < n { t = t + 1; } t } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; t = 1; t + n } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; if n > 1 { t = 5; 0 } else { 0 }; t } } f(1)",
    "fn f(x) { let k = 0; { x = x + 1; x } + x + k } f(1)",
    "fn f(x) { 1 + { let r = { x = x + 1; x }; r } + x } f(1)",
    "fn f(x) { 1 + { let r = 0; x = x + 1; r } + x } f(1)",
    "fn f(x) { 1 + { fn a(y) { if y < 1 { 0 } else { b(y) } } fn b(y) { a(0) } x = x + 1; a(0) } + x } f(1)",
    "fn f(x) { 1 + (if { x = x + 1; x > 1 } { 0 } else { 0 }) + x } f(1)",
    "fn f(x) { 1 + (if x > 5 { 0 } else { x = x + 1; 0 }) + x } f(1)",
    "fn g(a) { a } fn f(x) { { x = x + 1; g }(x) + x } f(1)",
    "fn g(a) { a } fn f(x) { g({ x = x + 1; x }) + x } f(1)",
    "fn f(x) { 1 + { fn h(y) { y } x = x + 1; h(0) } + x } f(1)",
    "fn f(x) { 1 + { x + 0; x = x + 1; 0 } + x } f(1)",
    "fn f(x) { 1 + { while x < 3 { x = x + 1; } 0 } + x } f(1)",
];

/// See `MUTABLE_TM_ONLY_DEMOS`.
const MUTABLE_DEMOS: &[&str] = &[
    "fn f(n) { let mut n = n; n } f(3)",
    "let n = 3; let mut n = n + 1; n",
    "let mut x = 1; if true { let mut x = 5; x = 6; 0 } else { 0 }; x",
    "let mut y = 1; { let mut y = 2; y = 3; y }; y",
    "fn f(x) { x = x + 1; let mut x = x * 2; x } f(1)",
    "fn f(n) { let mut n = n; n = n + 1; fn g(y) { y } n + g(0) } f(3)",
    "fn ap(g, v) { g(v) } let mut n = 1; n = 2; let r = ap(|n| n + 1, 5); r + n",
    "let mut n = 1; let r = { let mut n = 5; n = n + 1; n }; r + n",
    "fn ap(g, v) { g(v) } let mut n = 0; ap(|y| { let mut m = y; m = m + 1; m }, 5); n = n + 1; n",
    "fn f(n) { if n > 10 { n = n - 10; n * 2 } else { n } } f(15)",
    "fn f(x) { fn g(y) { y } x = x + 1; g(x) } f(1)",
    "let out = 5; fn g(x) { let mut out = 0; out = out + x; out } g(2) + out",
    "let r = { let mut q = 0; q = 1; q }; let q = 5; let g = |x| x + q; g(0) + r",
    "let mut a = 0; a = 1; let k = head([5]); let mut head = 2; head = head + a; k + head",
    "fn f(x) { let r = { let mut t = 0; t = x + 1; t }; r + x } f(1)",
];

#[test]
fn reference_cranelift_llvm_agree_on_mutable_variables() {
    for src in MUTABLE_TM_ONLY_DEMOS.iter().chain(MUTABLE_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// Programs with type annotations and declared type parameters. A copy of `redextape-core`'s
/// `three_way_oracle.rs` `TYPE_ANNOTATION_DEMOS`, kept equal to it by that file's
/// `type_annotation_demos_stay_synced_with_every_copy`.
const TYPE_ANNOTATION_DEMOS: &[&str] = &[
    "fn id<T>(x: T) -> T { x } let a: Nat = id(3); let b: Bool = id(true); if b { a } else { 0 }",
    "fn compose<A, B, C>(f: fn(B) -> C, g: fn(A) -> B) -> fn(A) -> C { |x: A| f(g(x)) } compose(|n: Nat| n * 2, |n: Nat| n + 1)(4)",
    "fn count<T>(xs: List<T>) -> Nat { if xs.is_empty() { 0 } else { 1 + count(xs.tail()) } } count([true, false]) + count([[1], [], [2, 3]])",
    "fn swap<A, B>(p: (A, B)) -> (B, A) { (p.1, p.0) } let q: (Bool, Nat) = swap((7, true)); q.1",
    "let f = |p: (Nat, Nat)| p.0 * p.1; let ps: List<(Nat, Nat)> = [(1, 2), (3, 4)]; f(ps.head()) + f(ps.tail().head())",
    "let xs: List<_> = [1, 2]; let f: fn(_) -> _ = |x| x; f(xs.tail().head())",
    "fn outer<U>(y: U) -> U { let keep = |x: U| x; let z: U = keep(y); z } outer(5)",
];

/// A copy of `three_way_oracle.rs`'s `TYPE_ANNOTATION_FAULT_DEMOS`, kept equal the same way.
const TYPE_ANNOTATION_FAULT_DEMOS: &[&str] = &["fn first<T>(xs: List<T>) -> T { xs.head() } \
    let e: List<Nat> = []; first(e)"];

/// Each demo agrees across both backends at every level, and each backend's raw result word and heap
/// equal the rxm interpreter's, as for the tuples.
#[test]
fn reference_cranelift_llvm_agree_on_type_annotations() {
    for src in TYPE_ANNOTATION_DEMOS {
        assert_cross_backend_agree(src);
        let core = core_of(src);
        let prog = lower_program(&core).unwrap_or_else(|e| panic!("lowering failed for `{src}`: {e:?}"));
        let RxmRun::Ran(rxm) = run_rxm(&prog, DEFAULT_CAPS) else { panic!("rxm-interp did not run `{src}`") };
        for opt in OPT_LEVELS {
            for codegen in [Codegen::Cranelift { opt }, Codegen::Llvm { opt }] {
                let NativeRun::Ran(outcome) = run_native_with(&core, DEFAULT_CAPS, codegen) else {
                    panic!("{codegen:?} did not run `{src}`")
                };
                assert_eq!(outcome, rxm, "{codegen:?} vs rxm-interp result word or heap differ for: {src}");
            }
        }
    }
}

/// Programs with type aliases. A copy of `redextape-core`'s `three_way_oracle.rs` `TYPE_ALIAS_DEMOS`, kept equal
/// to it by that file's `type_alias_demos_stay_synced_with_every_copy`.
const TYPE_ALIAS_DEMOS: &[&str] = &[
    "type Pair = (Int, Int); fn swap(p: Pair) -> Pair { (p.1, p.0) } let p: Pair = (3, 4); swap(p)",
    "type Pair = (Int, Int); type Pairs = List<Pair>; fn total(xs: Pairs) -> Int { let mut s = 0; for (a, b) in xs { s += a * b; } s } total([(1, 2), (3, 4)])",
    "let q: A = (1, true); type A = (B, Bool); type B = Int; q",
    "struct Road { len: Metres, lanes: Nat } type Metres = Int; type R = Road; fn longer(r: R) -> R { Road { len: r.len + 5, ..r } } longer(Road { len: 2, lanes: 3 })",
    "enum Tree { Node(Int, Kids) } type Kids = List<Tree>; fn sum(t: Tree) -> Int { match t { Tree::Node(v, ks) => { let mut s = v; for k in ks { s += sum(k); } s } } } sum(Tree::Node(1, [Tree::Node(2, []), Tree::Node(4, [])]))",
    "type Op = fn(Int) -> Int; fn twice(f: Op, x: Int) -> Int { f(f(x)) } twice(|y| y * 3, 2)",
    "type Found = Option<Int>; fn or_nine(x: Found) -> Int { x.unwrap_or(9) } (or_nine(Option::Some(2)), or_nine(Option::None))",
    "type Option = Int; let x: Option = 3; x + 1",
    "type T = Bool; fn id<T>(x: T) -> T { x } let b: T = true; (id(4), b)",
    "let mut type = 1; type = type + 2; struct Row { type: Int } let r = Row { type: type }; r.type + type",
];

/// A copy of `three_way_oracle.rs`'s `TYPE_ALIAS_WIDE_DEMOS`. Only the unary TM refuses it, so both native
/// backends run it.
const TYPE_ALIAS_WIDE_DEMOS: &[&str] = &["type Name = String; fn hi(n: Name) -> Name { \"a\" + n } hi(\"b\")"];

#[test]
fn reference_cranelift_llvm_agree_on_type_aliases() {
    for src in TYPE_ALIAS_DEMOS.iter().chain(TYPE_ALIAS_WIDE_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// A copy of `three_way_oracle.rs`'s `EXIT_DEMOS`, kept equal as `MUTABLE_DEMOS` is.
const EXIT_DEMOS: &[&str] = &[
    "fn pick<T>(yes: Bool, x: T, y: T) -> T { while yes { return x; } y } let f: fn(Nat) -> Nat = |n: Nat| { if n > 0 { return n + 1; } 0 }; (pick(true, f(3), 1), pick(false, true, false))",
    "fn f(n) { if n == 0 { return 7; } n + 1 } f(0) + f(4) * 2",
    "let mut s = 0; for i in 0..6 { if i == 2 { continue; } s = s + i; } s",
    "let mut c = 0; for i in 0..3 { for j in 0..9 { if j == i { break; } c = c + 1; } } c",
    "fn pair(n) { for i in 0..n { for j in 0..n { if i * j == 2 { return i * 10 + j; } } } 0 } pair(3) + pair(1)",
    "let mut s = 0; let mut i = 0; while i < 5 { i = i + 1; if i > 1 { if i == 3 { continue; } s = s + 2; } else { s = s + 1; } s = s + 5; } s",
    "fn g(n) { let mut r = 0; if n > 2 { if n == 5 { return 20; } r = 1; } else { r = 2; } r + 10 } g(5) + g(3) + g(1)",
    "fn m(n) { if n > 1 { if n > 2 { return 3 } else { 1 } } else { 2 }; 9 } m(3) * 10 + m(2) + m(0)",
    "fn h(n) { let f = |xs| { while true { if head(xs) > 1 { return head(xs); } xs = tail(xs); } 0 }; f(n) + 1 } h([1, 3]) * 10 + h([2])",
    "fn firsts(xs) { while true { if is_empty(xs) { return [0]; } if head(xs) > 2 { return [head(xs), 1]; } xs = tail(xs); } [9] } firsts([1, 5])",
    "let mut xs = [3, 1]; let mut n = 0; while head(xs) > 0 { n = n + 1; xs = tail(xs); if is_empty(xs) { break; } } n",
    "let mut x = 0; let k = 2; if k == 1 { x = 10; } else if k == 2 { x = 20; } if false { x = 1; } else { x = x + 1; } x",
];

/// A copy of `three_way_oracle.rs`'s `EXIT_FAULT_DEMOS`, run with the other faults.
const EXIT_FAULT_DEMOS: &[&str] = &["fn f(xs) { for i in 0..3 { if i == 1 { return head(xs); } } 0 } f(nil)"];

#[test]
fn reference_cranelift_llvm_agree_on_early_exits() {
    for src in EXIT_DEMOS.iter().chain(EXIT_BEFORE_UNREAD_FAULT_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// `loop`, `break` values and exits where a value is wanted. A copy of `redextape-core`'s
/// `three_way_oracle.rs` `LOOP_VALUE_EXIT_DEMOS`, kept equal to it by that file's
/// `loop_value_exit_demos_stay_synced_with_every_copy`.
const LOOP_VALUE_EXIT_DEMOS: &[&str] = &[
    "let mut i = 0; let mut s = 0; let r = loop { if i == 5 { break s; } s += i; i += 1; }; r",
    "let mut n = 0; loop { n += 1; if n == 3 { break; } } n",
    "1 + loop { break 41 }",
    "fn unwrap_or_zero(o: Option<Nat>) -> Nat { let v = match o { Option::Some(x) => x, Option::None => return 0 }; v + 1 } (unwrap_or_zero(Option::Some(9)), unwrap_or_zero(Option::None))",
    "fn f(x) { 10 + if x == 0 { return 7 } else { x } } (f(0), f(5))",
    "let mut sum = 0; for i in 0..4 { let v = if i % 2 == 0 { continue } else { i }; sum += v; } sum",
    "let mut x = 0; let r = loop { x += 1; let v = if x == 4 { break x * 10 } else { x }; if v == 2 { continue } }; r",
    "fn f(xs: List<Nat>) { let mut i = 0; loop { if i == xs.len() { return 0; } let v = match xs.get(i) { Option::Some(n) => n, Option::None => return 0 }; if v > 5 { break v } i += 1; } } (f([1, 8]), f([1]))",
    "fn f(c) { let b = c && if true { return 1 } else { false }; if b { 2 } else { 3 } } (f(false), f(true))",
    "fn f(x) { let mut i = 0; while (if i == x { return 50 + i } else { i < 3 }) { i += 1; } i } (f(2), f(9))",
    "fn f() -> Nat { let v = { while true { return 7; } 2 }; v } f()",
    "fn f(x) { let mut a = 0; let r = { a = 1; if x == 0 { return a } else { 2 } } + 3; r } (f(0), f(1))",
    "fn f() { let _ = (return 7) + head([]); 0 } f()",
    "fn f() { let _ = false && (return 7); 1 } f()",
    "fn f() { let _ = true || (return 7); 1 } f()",
    "let x = loop { break 1 } + loop { break 2 }; x",
    "let v = loop { break loop { break 3 } }; v",
    "fn f() { loop { break return 5 } } f()",
    "fn f() { return loop { break 4 } } f()",
    "let mut n = 0; for i in 0..2 { while if i == 0 { continue } else { false } { } n += 1; } n",
    "fn f() { assert({ return true; }); false } f()",
    "fn f() -> Nat { for i in 0..loop { break 3 } { if i == 1 { return 10; } } 99 } f()",
    "fn f(xs: List<Nat>) -> Nat { for x in (if xs.len() == 0 { return 0 } else { xs }) { if x > 2 { return x; } } 1 } (f([5]), f([]))",
    "fn f(c: Bool) -> Nat { let v = if c { return 0 } else { fn g() -> Nat { 1 } g() }; v } (f(false), f(true))",
    "struct Point { x: Nat, y: Nat } let mut s = 0; for Point { x, y } in [Point { x: 0, y: 9 }, Point { x: 2, y: 5 }] { let v = if x == 0 { continue } else { y }; s += v; } s",
    "struct Point { x: Nat, y: Nat } fn f(c: Bool, p: Point) -> Nat { let Point { x, y } = if c { return 0 } else { p }; x * 10 + y } (f(true, Point { x: 1, y: 2 }), f(false, Point { x: 3, y: 4 }))",
    "struct Point { x: Nat, y: Nat } fn f(c: Bool, ps: List<Point>) -> Nat { let mut s = 0; for Point { x, y } in (if c { return 9 } else { ps }) { s += x * y; } s } (f(true, [Point { x: 1, y: 2 }]), f(false, [Point { x: 1, y: 2 }, Point { x: 3, y: 1 }]))",
    "let mut sum = 0; for i in 0..6 { let v = if i % 2 == 0 { continue } else { i }; sum += v; } sum",
    "fn f(x) { let mut i = 0; while (if i == x { return 50 + i } else { i < 10 }) { i += 1; } i } (f(3), f(20))",
];

/// A copy of `three_way_oracle.rs`'s `LOOP_VALUE_EXIT_WIDE_DEMOS`. Only the unary TM refuses it, so both
/// native backends run it.
const LOOP_VALUE_EXIT_WIDE_DEMOS: &[&str] =
    &["fn f(x) { let y = if x == 0 { return 99 } else { x * 2 }; y + 1 } (f(0), f(4))"];

/// A copy of `three_way_oracle.rs`'s `LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS`. Only the unary TM caps it, so
/// both native backends run it.
const LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS: &[&str] = &[
    "fn f(xs: List<Nat>) { let mut i = 0; loop { if i == xs.len() { return 0; } let v = match xs.get(i) { Option::Some(n) => n, Option::None => return 0 }; if v > 5 { break v } i += 1; } } (f([1, 8, 2]), f([1, 2]))",
];

/// A copy of `three_way_oracle.rs`'s `LOOP_VALUE_EXIT_FAULT_DEMOS`; `llvm_faults_and_caps_match` compares
/// its text.
const LOOP_VALUE_EXIT_FAULT_DEMOS: &[&str] = &["fn f() { let _ = head([]) + (return 7); 0 } f()"];

/// A copy of `three_way_oracle.rs`'s `LOOP_VALUE_EXIT_FREE_FAULT_DEMOS`, whose type is free; `llvm_faults_and_caps_match`
/// compares its fault text.
const LOOP_VALUE_EXIT_FREE_FAULT_DEMOS: &[&str] = &["fn k(a: Nat) -> Bool { true } k(panic(\"x\")); 5"];

#[test]
fn reference_cranelift_llvm_agree_on_loops_and_value_exits() {
    for src in LOOP_VALUE_EXIT_DEMOS.iter().chain(LOOP_VALUE_EXIT_WIDE_DEMOS).chain(LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS)
    {
        assert_cross_backend_agree(src);
    }
}

/// Labelled loops. A copy of `redextape-core`'s `three_way_oracle.rs` `LABEL_DEMOS`, kept equal to it by that
/// file's `label_demos_stay_synced_with_every_copy`.
const LABEL_DEMOS: &[&str] = &[
    "let mut n = 0; 'outer: loop { let mut i = 0; while i < 5 { n += 1; if n == 7 { break 'outer; } i += 1; } } n",
    "let r = 'find: loop { for row in [[1, 2], [3, 8], [9]] { for x in row { if x > 5 { break 'find x; } } } break 0; }; r",
    "let mut c = 0; 'next: for n in 2..12 { for d in 2..n { if n % d == 0 { continue 'next; } } c += 1; } c",
    "let mut n = 0; for a in 0..3 { 'mid: for b in 0..3 { for c in 0..3 { n += 1; if c == 1 { break 'mid; } } n += 3; } n += 5; } n",
    "fn f(x) { 'a: loop { let v = loop { if x == 0 { break 'a 4; } break x; }; break v + 10; } } (f(0), f(2))",
    "fn f(k) { let mut n = 0; 'a: loop { loop { n += 1; if n == k { return n; } if n == 5 { break 'a; } if n % 2 == 0 { continue 'a; } } } n + 10 } (f(3), f(9))",
    "fn f(c) { let mut n = 0; 'a: loop { if c { return 7; } else { while true { break 'a; } } n = 9; break; } n } (f(true), f(false))",
    "let mut n = 0; 'a: loop { let v = { while true { break 'a; } 2 }; n = v; break; } n",
    "let mut xs = [1, 2, 3, 4]; let mut s = 0; 'w: while let [h, t @ ..] = xs { xs = t; for k in 0..3 { if k == h { continue 'w; } } s += h; } s",
    "let mut s = 0; 'o: for i in 1..=3 { for j in 1..=3 { if j == i { continue 'o; } s += j; } } s",
    "let mut n = 0; 'a: loop { loop { while (if n == 3 { break 'a } else { n < 10 }) { n += 1; } } } n",
    "fn f(xs) { 'a: loop { for i in 0..2 { break 'a; } head(xs); } 1 } f([])",
    "let mut n = 0; 'a: loop { while let [h, t @ ..] = (if n == 2 { break 'a } else { [1] }) { n += 1; } n += 10; } n",
    "let mut s = 0; 'a: for xs in [[1, 2], [3, 0, 4], [7], [5]] { for x in xs { let n @ 1..=9 = x else { continue 'a; }; s += n; if n == 7 { break 'a } } s += 10; } s",
    "let xs = [3, 4]; let mut i = 0; let mut s = 0; 'a: loop { loop { let Option::Some(x) = xs.get(i) else { break 'a; }; s += x; i += 1; } } s",
    "fn f(xs) { let mut s = 0; 'a: for x in xs { loop { s += x?; continue 'a; } } Option::Some(s) } (f([Option::Some(1), Option::Some(2)]), f([Option::Some(1), Option::None]))",
    "fn f(o) { 'a: loop { if true { while true { let Option::Some(x) = o else { break 'a; }; return x; } } } 0 } (f(Option::Some(4)), f(Option::None))",
    "let mut n = 0; 'a: loop { n += 1; let v = { let 1..=2 = n else { break 'a; }; 5 }; n += v; } n",
];

#[test]
fn reference_cranelift_llvm_agree_on_labelled_loops() {
    for src in LABEL_DEMOS {
        assert_cross_backend_agree(src);
    }
}

/// Loop sugar. Copies of `redextape-core`'s `three_way_oracle.rs` `LOOP_SUGAR_DEMOS`, `LOOP_SUGAR_TM_ONLY_DEMOS` and
/// `LOOP_SUGAR_FAULT_DEMOS`, kept equal to them by that file's `loop_sugar_demos_stay_synced_with_every_copy`.
const LOOP_SUGAR_DEMOS: &[&str] = &[
    "let mut s = 0; for x in [1, 2, 3] { s += x; } s",
    "let mut c = 0; for _ in [] { c += 1; } c",
    "let mut xs = [1, 2]; for x in xs { xs = cons(x, xs); } xs",
    "let mut s = 0; for xs in [[1, 2], [3]] { for x in xs { s += x; } } s",
    "let mut s = 0; for f in [|x| x + 1, |x| x * 2] { s = f(s + 1); } s",
    "let mut s = 0; for p in [(1, 2), (3, 4)] { s += p.0 * p.1; } s",
    "let mut s = []; for c in \"12\".chars() { s = cons(c, s); } s.string()",
    "let mut s = 0; for i in 1..=4 { s += i; } s",
    "let mut s = 0; for i in 3..=2 { s += i; } s",
    "let mut s = 0; for i in 4..=4 { s += i; } s",
    "let mut n = 2; let mut c = 0; for _ in 0..=n { n += 1; c += 1; } c * 10 + n",
    "let mut s = 0; for x in [1, 2] { for i in 1..=x { s += i; } } s",
    "let mut x = 10; x += 5; x -= 3; x *= 4; x /= 6; x %= 5; x",
    "let mut s = 0; for x in [1, 2, 3, 4] { if x == 2 { continue; } if x == 4 { break; } s += x; } s",
    "let mut s = 0; for i in 1..=5 { if i == 3 { continue; } s += i; } s",
    "fn pick(xs: List<Nat>) -> Nat { for x in xs { for i in 1..=x { if i == 2 { return x; } } } 0 } pick([1, 3])",
];

/// See `LOOP_SUGAR_DEMOS`.
const LOOP_SUGAR_TM_ONLY_DEMOS: &[&str] = &[
    "let mut n = 0; let mut s = 0; for x in { n += 1; [1, 2, 3] } { s += x; } s * 10 + n",
    "let mut x = 1; x += { x = 10; 2 }; x",
];

/// See `LOOP_SUGAR_DEMOS`.
const LOOP_SUGAR_FAULT_DEMOS: &[&str] = &[
    "let mut x = 7; x /= 0; x",
    "let mut x = 7; x %= 0; x",
    // The zero comes on the second step, after `s /= 3` has run.
    "let mut s = 6; for d in [3, 0] { s /= d; } s",
    "let mut s = 0; for _ in [1 / 0] { s += _; } s",
    // Nothing reads the quotient or the item: they fault all the same.
    "let mut x = 7; x /= 0; 42",
    "let mut s = 0; for _ in [1 / 0] { s += 1; } s",
];

/// Faults in values nothing reads. A copy of `redextape-core`'s `three_way_oracle.rs`
/// `LAMBDA_UNREAD_FAULT_DEMOS`, kept equal to it by that file's
/// `lambda_unread_fault_demos_stay_synced_with_every_copy`. That file says what each leg does.
const LAMBDA_UNREAD_FAULT_DEMOS: &[&str] = &[
    "let x = 1 / 0; 3",
    "let unused = head([]); 7",
    "let n = head([]); n",
    "fn f() -> Nat { let t: Nat = head([]); return 7; } f()",
    "fn check(x) { assert(x > 0); } check(0); 5",
    "{ let a = 1; head([]) }; 4",
    "let mut x = 1; x = head([]); x = 2; x",
    "let (a, b) = (1, head([])); a",
    "let xs = [1, head([])]; 5",
    "let p = (1, (2, 1 / 0)); 3",
    "struct P { a: Nat, b: Bool } let p = P { a: 1 / 0, b: true }; 2",
    "enum T { Leaf, Node(T, Nat, T) } let t = T::Node(T::Leaf, head([]), T::Leaf); 1",
    "let mut n = 0; while n < 3 { n = n + 1; assert(n != 2); } 9",
    "let s = [1, 0].map(|x| 4 / x); 0",
    "fn f() -> Nat { let xs = [head([]), return 7]; 0 } f()",
    "struct P { a: Nat, b: Nat } fn f() -> Nat { let p = P { a: head([]), b: return 9 }; 0 } f()",
    "struct P { x: Nat, y: Nat } let p = P { x: 1, y: 2, ..head([]) }; p.x",
    "struct P { x: Nat, y: Nat } let p = P { x: 1, ..P { x: head([]), y: 2 } }; p.y",
    "fn f(c) -> Nat { let x = if c { head([]) } else { return 1 }; 5 } f(true)",
    "fn f(c) -> Nat { let x = [if c { head([]) } else { return 1 }, return 7]; 5 } f(true)",
    "fn f(n: Nat) -> Nat { let x = match n { 0 => return 1, _ => head([]) }; 5 } f(3)",
    "fn f(c) -> Nat { let x = c && (if head([]) { true } else { return 2 }); 5 } f(true)",
    "let x = loop { break head([]) }; 5",
    "for i in head([])..0 { } 5",
    "struct P { x: Nat, y: Nat } let P { x, y } = P { x: 1, y: head([]) }; x",
    "let mut s = 0; for (a, b) in [(1, head([]))] { s += a; } s",
    "let x = cons(head([]), nil); 5",
    "fn cons(a, b) { head([]) } let x = cons(1, 2); 5",
    "fn f(c) -> Nat { match head([]) { _ if (if c { return 1 } else { true }) => 7, _ => 8 } } f(false)",
    "struct P { x: Nat, y: Nat } let mut p = P { x: 1, y: 2 }; p.x = head([]); p.y",
    "let mut x = 1; x += head([]); 42",
    "fn f(c) -> Nat { let x = if c { head(if c { [] } else { return 1 }) } else { return 2 }; 5 } f(true)",
    "let x = (head([]), 1).0; 3",
    "struct P { a: Nat, b: Nat } let x = P { a: head([]), b: 1 }.a; 3",
    "let x = !head([]); 3",
    "let x = if head([]) { 1 } else { 2 }; 3",
    "let x = 1 + head([]); 3",
    "enum T { Leaf, Node(T, Nat, T) } let t = T::Node(T::Node(T::Leaf, head([]), T::Leaf), 1, T::Leaf); 1",
    "let mut n = 3; n += 1; if n > 0 { let mut i = n; i -= 1; assert(i > 9); } n",
    "let mut n = 3; n += 1; if head([]) { let mut i = n; i -= 1; } n",
    "let mut n = 3; n += 1; if n > 0 { for i in [n, 0] { let y = 4 / i; } } n",
    "let mut n = 3; n += 1; match n { 4 => { let mut i = n; i += 1; assert(i > 9); } _ => {} } n",
    "fn f(n) { n += 1; if n > 0 { let mut i = n; i -= 1; assert(i > 9); } n } f(3)",
    "while head([]) { } 3",
    "let mut n = 3; while 6 / n > 1 { n -= 1; } 5",
    "fn c(n) { assert(n > 2); n > 0 } let mut n = 3; while c(n) { n -= 1; } 5",
    "fn f() -> Nat { let mut n = 3; while (if n > 9 { return 1 } else { 6 / n > 1 }) { n -= 1; } 5 } f()",
];

/// The same faults in rxML and rxC, and exits that come before one. Copies of `three_way_oracle.rs`'s lists,
/// kept equal as `LAMBDA_UNREAD_FAULT_DEMOS` is.
const ML_UNREAD_FAULT_DEMOS: &[&str] = &[
    "type p = { x : nat; y : nat } let main = let r = { (List.hd []) with x = 1; y = 2 } in r.x",
    "let main = let u = 1 / 0 in 3",
    "let main = let (a as b) = List.hd [] in 7",
    "let main = match List.hd [] with _ as b -> 7",
    "let main = let x = [] |> List.hd in 7",
    "let main = let x = Some (List.hd []) in 7",
];
const C_UNREAD_FAULT_DEMOS: &[&str] = &[
    "nat main() { nat a = 1, b = 1 / 0; return a; }",
    "typedef struct { nat x; nat y; } s_t; nat main() { s_t p = {.x = 1, .y = 1 / 0}; return p.x; }",
    "typedef struct { nat x; nat y; } s_t; nat main() { s_t p = {.x = 1, .y = 2}; p = (s_t){.x = 3, .y = 1 / 0}; return p.x; }",
    "nat main() { nat n = 3; n += 1; if (n / 0 > 0) { nat m = n; m += 1; } return n; }",
    "nat main() { nat n = 3; n += 1; switch (n / 0) { case 1: nat m = n; m += 1; break; default: break; } return n; }",
    "nat main() { nat n = 3; while (6 / n > 1) { n--; } return 5; }",
    "nat main() { nat n = 3; do { n--; } while (6 / n > 1); return 5; }",
    "nat main() { nat s = 0; for (nat i = 3; 6 / i > 1; i -= 1) s += 1; return 5; }",
];
const EXIT_BEFORE_UNREAD_FAULT_DEMOS: &[&str] = &[
    "fn f() -> Nat { let xs = [return 7, head([])]; 0 } f()",
    "fn f() -> Nat { return 7; let x: Nat = head([]); x } f()",
    "fn f(n) -> Nat { if n > 1 { return 7; } let x: Nat = head([]); 0 } f(2)",
    "let mut s = 0; loop { s += 1; if s == 2 { break; } if s == 3 { let x = 1 / 0; } } s",
    "let mut s = 0; for i in 0..5 { if i == 2 { break; } s += i; let y = 4 / (2 - i); } s",
];

/// A copy of `native_oracle.rs`'s `LOOP_SUGAR_WIDE_DEMOS`, kept equal by `three_way_oracle.rs`'s
/// `loop_sugar_wide_demos_stay_synced_between_the_native_oracles`.
const LOOP_SUGAR_WIDE_DEMOS: &[&str] = &[
    "let lo: Nat = 18446744073709551613; let hi: Nat = 18446744073709551615; let mut s: Nat = 0; for i in lo..=hi { s += i - 18446744073709551612; } s",
    "let max: Nat = 18446744073709551615; let mut c: Nat = 0; for _ in max..=max { c += 1; } c",
];

#[test]
fn reference_cranelift_llvm_agree_on_loop_sugar() {
    for src in LOOP_SUGAR_DEMOS.iter().chain(LOOP_SUGAR_TM_ONLY_DEMOS).chain(LOOP_SUGAR_WIDE_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// Copies of `redextape-core`'s `three_way_oracle.rs` `STDLIB_DEMOS` and `STDLIB_FAULT_DEMOS`, kept equal to them by
/// that file's `stdlib_demos_stay_synced_with_every_copy`.
const STDLIB_DEMOS: &[&str] = &[
    "[3, 1, 2].map(|x| x + 1) == [4, 2, 3]",
    "(1..6).filter(|x| x > 2).map(|x| x * x).sum() == 50",
    "(1..=4).fold(0, |acc, x| acc + x) == 10",
    "[1, 2, 3].reverse() == [3, 2, 1]",
    "[1, 2].append([3]) == [1, 2, 3]",
    "(4..2, 3..=2, 2..=2) == ([], [], [2])",
    "fn total(xss) { xss.map(|xs| xs.sum()).sum() } total([[1, 2], [3]]) == 6",
    "[1, 2, 3].zip([true, false]) == [(1, true), (2, false)]",
    "let mut s = 0; for i in (0..3) { s = s + i; } s == 3",
    "fn len(xs) { 42 } [1, 2].len() == 42",
    "let n = [1].map(|x| x).len(); fn len(xs) -> Nat { 40 } n + [5].len() == 41",
    "let k = 0; fn head(x) { x + 10 } [1, 2].map(|x| x * 10) == [10, 20]",
    "fn rev<T>(xs: List<T>) -> List<T> { xs.reverse() } let ys: List<Nat> = rev(1..=3); let mut s = 0; for i in (0..=3) { if i == 1 { continue; } s += i; } match ys { [h, t @ ..] => h + t.sum() + s == 11, [] => false }",
];

const STDLIB_FAULT_DEMOS: &[&str] = &["[0, 1].map(|x| head(0..x))"];

/// Each stdlib demo is `true` on the reference, and both codegens give the reference's value at every level.
#[test]
fn reference_cranelift_llvm_read_a_stdlib_demo_as_true() {
    for src in STDLIB_DEMOS {
        assert!(matches!(run(src), Ok(Value::Bool(true))), "the reference must read {src} as `true`");
        assert_cross_backend_agree(src);
    }
}

/// A fault inside a library function: both codegens fault at every level, with the reference's words.
#[test]
fn cranelift_and_llvm_fault_on_a_stdlib_fault_demo() {
    for src in STDLIB_FAULT_DEMOS {
        let Err(RunError::Runtime(fault)) = run(src) else { panic!("the reference must fault on `{src}`") };
        let core = core_of(src);
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
        }
    }
}

/// `panic` and `assert` on paths that never fault. A copy of `redextape-core`'s `three_way_oracle.rs`
/// `PANIC_DEMOS`, kept equal to it by that file's `panic_demos_stay_synced_with_every_copy`.
const PANIC_DEMOS: &[&str] = &[
    "fn get(xs, i) { if is_empty(xs) { panic(\"index out of range\") } else if i == 0 { head(xs) } else { get(tail(xs), i - 1) } } get([4, 5, 6], 2)",
    "let mut n = 3; let mut acc = 0; while n > 0 { assert(n <= 3, \"n grew\"); acc = acc + n; n = n - 1; } acc",
    "let xs = if false { panic(\"no list\") } else { [1, 2] }; head(tail(xs))",
    "fn total(xs: List<Nat>) -> Nat { assert(xs.len() > 0); for i in 1..=2 { if i == 1 { continue; } return match xs { [] => panic(\"empty\"), [h, t @ ..] => h + t.sum() }; } 0 } total([1, 2, 3])",
];

/// Programs that fault through a `panic` or a failed `assert`. A copy of `three_way_oracle.rs`'s
/// `PANIC_FAULT_DEMOS`, kept equal the same way; `llvm_faults_and_caps_match` compares their texts.
const PANIC_FAULT_DEMOS: &[&str] = &[
    "panic(\"boom\")",
    "fn get(xs, i) { if is_empty(xs) { panic(\"index out of range\") } else if i == 0 { head(xs) } else { get(tail(xs), i - 1) } } get([4, 5, 6], 3)",
    "let x = 2; assert(x > 3); x",
    "let mut n = 3; while n > 0 { n = n - 1; assert(n != 1, \"n reached 1\"); } n",
    "fn pick(n) { if n == 0 { panic(\"zero\") } else if n == 1 { panic(\"one\") } else { n } } pick(1)",
    "panic(\"first\"); 5",
    "fn total(xs: List<Nat>) -> Nat { assert(xs.len() > 0, \"empty input\"); match xs { [] => panic(\"wrong site\"), [h, t @ ..] => h + t.sum() } } total([])",
];

#[test]
fn reference_cranelift_llvm_agree_on_panics_that_never_fire() {
    for src in PANIC_DEMOS {
        assert_cross_backend_agree(src);
    }
}

/// Top-level functions after a statement or an `assert`. Copies of `redextape-core`'s `three_way_oracle.rs`
/// `ROOT_FN_DEMOS`, `ROOT_FN_FAULT_DEMOS` and `ROOT_FN_TM_ONLY_DEMOS`, kept equal to them by that file's
/// `root_fn_demos_stay_synced_with_every_copy`.
const ROOT_FN_DEMOS: &[&str] = &[
    "fn a(x) { x } a(1); fn b(f) { f(1) } b(a)",
    "let mut i = 0; let mut s = 0; while i < 4 { i = i + 1; s = s + i; } fn twice(f, x) { f(f(x)) } fn inc(x) { x + 1 } twice(inc, s)",
    "fn ap(g, v) { g(v) } let a = ap(|x| x + 1, 1); ap(|x| x, a); let b = a * 3; fn dbl(x) { x * 2 } ap(dbl, b)",
    "fn ap(g, v) { g(v) } if ap(|x| x, true) { 1 } else { 2 }; fn inc(x) { x + 1 } ap(inc, 2)",
    "let mut k = 3; k = k + 1; fn even(n) { if n == 0 { true } else { odd(n - 1) } } fn odd(n) { if n == 0 { false } else { even(n - 1) } } fn pick(p, x) { if p(x) { 1 } else { 0 } } pick(even, k) * 10 + pick(odd, k)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } [0].map(|x| x); fn head(x) { x + 10 } [1, 2].map(|x| x * 10)",
    "fn a(x) { x + 1 } fn ap(g, v) { g(v) } let mut r = 1; r = ap(a, r); fn a(x) { x * 10 } ap(a, r)",
    "let mut r = 0; r = head([3, 4]); fn head(x) { x + 10 } fn ap(g, v) { g(v) } ap(head, r)",
    "let mut s = 0; for i in 0..4 { s = s + i; } fn ap(g, v) { g(v) } ap(|y| y + 1, s)",
    "fn ap(g, v) { g(v) } assert(ap(|x| x, true)); fn inc(x) { x + 1 } ap(inc, 2)",
    "fn ap(g, v) { g(v) } let k = ap(|x| x + 1, 1); assert(k == 2, \"k\"); let m = k * 2; fn dbl(x) { x * 2 } ap(dbl, m)",
    "fn ap(g, v) { g(v) } let n = 3; if n == 0 { panic(\"zero\") } fn inc(x) { x + 1 } ap(inc, n)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } assert(true); fn head(x) { x + 10 } [1, 2].map(|x| x * 10)",
];

/// See `ROOT_FN_DEMOS`; `llvm_faults_and_caps_match` compares their texts.
const ROOT_FN_FAULT_DEMOS: &[&str] = &[
    "fn first(xs) { head(xs) } let e = tail([1]); is_empty(e); fn ap(g, x) { g(x) } ap(first, e)",
    "fn ap(g, v) { g(v) } assert(ap(|x| x, false), \"no\"); fn inc(x) { x + 1 } ap(inc, 2)",
];

/// See `ROOT_FN_DEMOS`.
const ROOT_FN_TM_ONLY_DEMOS: &[&str] = &[
    "let mut i = 0; while i < 2 { i = i + 1; } fn ap(g, v) { g(v) } ap(|y| y + i, 1)",
    "let mut n = 0; fn ap(g, v) { g(v) } ap(|y| { n = n + y; n }, 5); fn id(x) { x } ap(id, n)",
];

#[test]
fn reference_cranelift_llvm_agree_on_root_fns_after_statements() {
    for src in ROOT_FN_DEMOS.iter().chain(ROOT_FN_TM_ONLY_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

const ROOT_FN_UNIT_DEMOS: &[&str] = &["fn ap(g, v) { g(v) } ap(|x| x, 1); fn inc(x) { x + 1 }"];

#[test]
fn a_dead_root_fn_at_the_end_returns_unit_on_llvm() {
    for src in ROOT_FN_UNIT_DEMOS {
        let core = core_of(src);
        for opt in OPT_LEVELS {
            let cranelift = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            let (NativeRun::Ran(cranelift), NativeRun::Ran(llvm)) = (&cranelift, &llvm) else {
                panic!("{src} at {opt:?} must halt: Cranelift={cranelift:?}, LLVM={llvm:?}");
            };
            assert_eq!(llvm, cranelift, "{src} at {opt:?}: LLVM and Cranelift raw outcomes differ");
            assert_eq!(decode_rxm_ty_opaque(llvm, &Ty::Unit), Some(Value::Unit));
        }
    }
}

/// Enums. A copy of `redextape-core`'s `three_way_oracle.rs` `ENUM_DEMOS`, kept equal to it by that file's
/// `enum_demos_stay_synced_with_every_copy`.
const ENUM_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } [Option::None, Option::Some(1)]",
    "enum Tree { Leaf, Node(Tree, Nat, Tree) } fn build(n: Nat) -> Tree { if n == 0 { Tree::Leaf } else { Tree::Node(build(n - 1), n, Tree::Leaf) } } build(3)",
    "enum Option<T> { None, Some(T) } [1, 2].map(Option::Some)",
    "enum Shape { Dot, Square(Nat) } (Shape::Square(2), Shape::Dot)",
    "enum Either<A, B> { Left(A), Right(B) } [Either::Left(1), Either::Right(true)]",
    "enum Forest { Empty, Grove(Rose, Forest) } enum Rose { Rose(Nat, Forest) } Rose::Rose(1, Forest::Empty)",
    "enum Peano { Z, S(Peano) } let mut n = Peano::Z; for _i in 0..4 { n = Peano::S(n); } n",
    "fn cons(a, b) { a } let x = Option::Some(1); enum Option<T> { None, Some(T) } x",
    "enum Op { Inc(fn(Nat) -> Nat), Const(Nat) } Op::Inc(|x| x + 1)",
    "enum Option<T> { None, Some(T) } match Option::Some(1) { v => [v], }",
];

/// A field whose own argument faults. A copy of `three_way_oracle.rs`'s `ENUM_FAULT_DEMOS`, kept equal the
/// same way; `llvm_faults_and_caps_match` compares its text.
const ENUM_FAULT_DEMOS: &[&str] = &["enum Option<T> { None, Some(T) } Option::Some(panic(\"no\"))"];

#[test]
fn reference_cranelift_llvm_agree_on_enums() {
    for src in ENUM_DEMOS {
        assert_cross_backend_agree(src);
    }
}

/// Matching on enum variants, `if let` and `while let`. A copy of `redextape-core`'s `three_way_oracle.rs`
/// `MATCH_ENUM_DEMOS`, kept equal to it by that file's `match_enum_demos_stay_synced_with_every_copy`.
const MATCH_ENUM_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } fn head(x) { x } fn tail(x) { x } fn or_else(o, d) { match o { Option::Some(x) => x, Option::None => d } } or_else(Option::Some(3), 0) + or_else(Option::None, 4)",
    "enum Option<T> { None, Some(T) } fn add(a, b) { match (a, b) { (Option::Some(x), Option::Some(y)) => x + y, (Option::Some(x), _) | (_, Option::Some(x)) => x, _ => 0, } } [add(Option::Some(1), Option::Some(2)), add(Option::None, Option::Some(5))]",
    "enum Tree { Leaf, Node(Tree, Nat, Tree) } fn sum(t) { match t { Tree::Leaf => 0, Tree::Node(l, v, r) => sum(l) + v + sum(r) } } fn depth(t) { match t { Tree::Leaf => 0, Tree::Node(l, _, r) => { let a = depth(l); let b = depth(r); if a > b { a + 1 } else { b + 1 } } } } let e = Tree::Leaf; let t = Tree::Node(Tree::Node(e, 1, e), 2, Tree::Node(Tree::Node(e, 3, e), 4, e)); (sum(t), depth(t))",
    "enum Option<T> { None, Some(T) } fn f(a, b) { let mut n = 0; if let Option::Some(x) = a { n = x; } if let Option::Some(y) = b { n = n + y * 10; } else if let Option::None = a { n = 9; } n } [f(Option::Some(1), Option::None), f(Option::None, Option::Some(2)), f(Option::None, Option::None)]",
    "enum Option<T> { None, Some(T) } let mut q = [Option::Some(1), Option::Some(2), Option::Some(4), Option::None, Option::Some(9)]; let mut s = 0; while let [Option::Some(x), r @ ..] = q { q = r; if x == 2 { continue; } s = s + x; } s",
    "enum E { Lit(Nat), Add(E, E), Mul(E, E) } fn ev(e) { match e { E::Lit(n) => n, E::Add(a, b) => ev(a) + ev(b), E::Mul(a, b) => ev(a) * ev(b), } } ev(E::Add(E::Lit(2), E::Mul(E::Lit(3), E::Lit(4))))",
    "enum Option<T> { None, Some(T) } enum Tm { Var(Nat), Lam(Tm), App(Tm, Tm) } fn up(t, c) { match t { Tm::Var(k) => if k < c { t } else { Tm::Var(k + 1) }, Tm::Lam(b) => Tm::Lam(up(b, c + 1)), Tm::App(f, a) => Tm::App(up(f, c), up(a, c)), } } fn sub(t, j, s) { match t { Tm::Var(k) => if k == j { s } else if k > j { Tm::Var(k - 1) } else { t }, Tm::Lam(b) => Tm::Lam(sub(b, j + 1, up(s, 0))), Tm::App(f, a) => Tm::App(sub(f, j, s), sub(a, j, s)), } } fn step(t) { match t { Tm::App(Tm::Lam(b), a) => Option::Some(sub(b, 0, a)), Tm::App(f, a) => if let Option::Some(g) = step(f) { Option::Some(Tm::App(g, a)) } else { Option::None }, _ => Option::None, } } fn norm(t, n) { if n == 0 { t } else if let Option::Some(u) = step(t) { norm(u, n - 1) } else { t } } norm(Tm::App(Tm::Lam(Tm::Var(0)), Tm::Var(5)), 2)",
    "enum Option<T> { None, Some(T) } fn g(o) { match o { Option::Some(x) if x > 0 => x, Option::Some(_) => 9, Option::None => 0 } } [g(Option::Some(3)), g(Option::Some(0)), g(Option::None)]",
    "enum A { X, Y } enum B { Y, X } enum One { Value(Nat) } fn a(v) { match v { A::X => 2, A::Y => 0 } } fn b(v) { match v { B::X => 3, B::Y => 0 } } fn one(v) -> Nat { match v { One::Value(n) => n } } a(A::X) + b(B::X) + int(one(One::Value(4)))",
    "enum E { A(Nat), B(Nat, Nat) } fn f(e) { match e { E::A(x) | E::B(_, x) => x } } [f(E::A(3)), f(E::B(1, 5))]",
];

/// A copy of `three_way_oracle.rs`'s `MATCH_ENUM_WIDE_DEMOS`. Only the unary TM refuses it, so both
/// native backends run it.
const MATCH_ENUM_WIDE_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } fn f(a, b) { let mut n = 0; if let Option::Some(x) = a { n = x; } if let Option::Some(y) = b { n = n + y * 10; } else if let Option::None = a { n = 99; } n } [f(Option::Some(1), Option::None), f(Option::None, Option::Some(2)), f(Option::None, Option::None)]",
];

/// A copy of `three_way_oracle.rs`'s `MATCH_ENUM_UNARY_CAPPED_DEMOS`. Only the unary TM caps it, so both
/// native backends run it.
const MATCH_ENUM_UNARY_CAPPED_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } enum Tm { Var(Nat), Lam(Tm), App(Tm, Tm) } fn up(t, c) { match t { Tm::Var(k) => if k < c { t } else { Tm::Var(k + 1) }, Tm::Lam(b) => Tm::Lam(up(b, c + 1)), Tm::App(f, a) => Tm::App(up(f, c), up(a, c)), } } fn sub(t, j, s) { match t { Tm::Var(k) => if k == j { s } else if k > j { Tm::Var(k - 1) } else { t }, Tm::Lam(b) => Tm::Lam(sub(b, j + 1, up(s, 0))), Tm::App(f, a) => Tm::App(sub(f, j, s), sub(a, j, s)), } } fn step(t) { match t { Tm::App(Tm::Lam(b), a) => Option::Some(sub(b, 0, a)), Tm::App(f, a) => if let Option::Some(g) = step(f) { Option::Some(Tm::App(g, a)) } else { Option::None }, _ => Option::None, } } fn norm(t, n) { if n == 0 { t } else if let Option::Some(u) = step(t) { norm(u, n - 1) } else { t } } norm(Tm::App(Tm::App(Tm::Lam(Tm::Lam(Tm::Var(1))), Tm::Var(5)), Tm::Var(3)), 5)",
];

/// A copy of `three_way_oracle.rs`'s `MATCH_ENUM_FAULT_DEMOS`; `llvm_faults_and_caps_match` compares its text.
const MATCH_ENUM_FAULT_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } fn un(o) { match o { Option::Some(x) => x, Option::None => panic(\"empty\") } } un(Option::None)",
];

#[test]
fn reference_cranelift_llvm_agree_on_match_enums() {
    for src in MATCH_ENUM_DEMOS.iter().chain(MATCH_ENUM_WIDE_DEMOS).chain(MATCH_ENUM_UNARY_CAPPED_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// Struct, tuple and parameter patterns. A copy of `redextape-core`'s `three_way_oracle.rs`
/// `STRUCT_PATTERN_DEMOS`, kept equal to it by that file's `struct_pattern_demos_stay_synced_with_every_copy`.
const STRUCT_PATTERN_DEMOS: &[&str] = &[
    "struct Point { x: Nat, y: Nat } let p = Point { x: 3, y: 4 }; match p { Point { x: 0, y } => y, Point { x, y } => x * 10 + y }",
    "struct Point { x: Nat, y: Nat } let Point { y, .. } = Point { x: 1, y: 9 }; y",
    "struct Empty {} match (Empty {}) { Empty {} => 42 }",
    "struct Box<T> { value: T } let b = Box { value: Option::Some(5) }; if let Box { value: Option::Some(n) } = b { n + 1 } else { 0 }",
    "struct Pair<A, B> { left: A, right: B } let mut p = Pair { left: 3, right: 0 }; while let Pair { left: n, right: acc } = p { if n == 0 { break; } p = Pair { left: n - 1, right: acc + n }; } p.right",
    "struct Point { x: Nat, y: Nat } let mut s = 0; for Point { x, y } in [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }] { s += x * y; } s",
    "struct Point { x: Nat, y: Nat } fn norm2(Point { x, y }: Point) -> Nat { x * x + y * y } norm2(Point { x: 3, y: 4 })",
    "fn pick((a, b), c) { a + b + c } pick((1, 2), 5)",
    "struct Point { x: Nat, y: Nat } [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }].map(|Point { x, y }| x + y)",
    "[1, 2, 3].zip([4, 5, 6]).map(|(a, b)| a + b)",
    "struct Point { x: Nat, y: Nat } let p = Point { x: 0, y: 5 }; match p { Point { x: 0, y: v } | Point { x: v, y: 0 } => v, _ => 99 }",
    "struct P { x: Nat, y: Nat } match (P { x: 5, y: 0 }) { P { y: 0, .. } => 1, _ => 2 }",
    "struct S { a: Nat, b: Nat, c: Nat, d: Nat } let s = S { a: 1, b: 2, c: 3, d: 4 }; match s { S { d: 9, .. } => 50, S { c: 3, a, .. } => a + 10, _ => 0 }",
];

/// A copy of `three_way_oracle.rs`'s `STRUCT_PATTERN_WIDE_DEMOS`. Only the unary TM refuses it, so both
/// native backends run it.
const STRUCT_PATTERN_WIDE_DEMOS: &[&str] =
    &["let mut s = 0; for (a, b) in [1, 2, 3].zip([10, 20, 30]) { s += a * b; } s"];

/// Copies of `three_way_oracle.rs`'s `STRUCT_PATTERN_FAULT_DEMOS` and `STRUCT_PATTERN_FAULT_REWRITES`: each
/// faults on the reference, and Cranelift and LLVM at every opt level must fault with its text, the pattern form and its rewrite alike.
const STRUCT_PATTERN_FAULT_DEMOS: &[&str] = &[
    "fn f((a, b), c) { a } f((1, 1 / 0), head([]))",
    "struct P { x: Nat, y: Nat } let P { x, .. } = P { x: 1, y: 1 / 0 }; x",
    "struct P { x: Nat, y: Nat } let mut s = 0; for P { x, .. } in [P { x: 1, y: 1 / 0 }] { s += x; } s",
    "[(1, 1 / 0)].map(|(a, b)| a)",
];

/// See `STRUCT_PATTERN_FAULT_DEMOS`.
const STRUCT_PATTERN_FAULT_REWRITES: &[&str] = &[
    "fn f(p: (Int, Int), c) { p.0 } f((1, 1 / 0), head([]))",
    "struct P { x: Nat, y: Nat } let p = P { x: 1, y: 1 / 0 }; p.x",
    "struct P { x: Nat, y: Nat } let mut s = 0; for p in [P { x: 1, y: 1 / 0 }] { s += p.x; } s",
    "[(1, 1 / 0)].map(|p| p.0)",
];

#[test]
fn reference_cranelift_llvm_agree_on_struct_patterns() {
    for src in STRUCT_PATTERN_DEMOS.iter().chain(STRUCT_PATTERN_WIDE_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// `name @ pattern` and range patterns. A copy of `redextape-core`'s `three_way_oracle.rs` `AT_AND_RANGE_PATTERN_DEMOS`,
/// kept equal to it by that file's `at_and_range_pattern_demos_stay_synced_with_every_copy`.
const AT_AND_RANGE_PATTERN_DEMOS: &[&str] = &[
    "match 5 { n @ 5 => n, _ => 2 }",
    "fn d(x) { match x { 0..=9 => 1, 10..20 => 2, -5..=-1 => 3, _ => 4 } } [d(0), d(9), d(10), d(19), d(20), d(-5), d(-6)]",
    "fn size(n: Nat) { match n { 0 => 0, small @ 1..=9 => small, big @ (10 | 20) => big + 1, _ => 60 } } (size(0), size(7), size(20), size(50))",
    "fn f(n: Nat) { match n { 10..=18446744073709551615 => 2, 0..=9 => 1 } } (f(3), f(12))",
    "fn sign(n) { match n { -9223372036854775808..=-1 => -1, 0 => 0, 1..=9223372036854775807 => 1 } } (sign(-7), sign(0), sign(9))",
    "match [7, 3, 4] { whole @ [first @ 5..=9, rest @ ..] => (whole.len(), first, rest.sum()), _ => (0, 0, 0) }",
    "let p @ (a, b) = (1, 2); let f = |q @ (c, d)| q.0 + c * d; let mut s = 0; for e @ (i, j) in [(1, 2), (3, 4)] { s += i * j + e.0; } (p.1, a, b, f((3, 4)), s)",
    "let mut xs = [1, 2, 30, 4]; let mut s = 0; while let [x @ 0..=9, r @ ..] = xs { s += x; xs = r; } s",
    "fn f(n: Nat) { match [n] { [a @ (0..5 | 8)] => a, [b] => b + 10, _ => 0 } } (f(4), f(5), f(8))",
    "fn f(p: (Nat, Bool)) { let (n @ 0..=18446744073709551615, b) = p; if b { n } else { 0 } } f((3, true))",
];

/// A copy of `three_way_oracle.rs`'s `AT_AND_RANGE_PATTERN_WIDE_DEMOS`. Only the unary TM refuses it, so both native
/// backends run it.
const AT_AND_RANGE_PATTERN_WIDE_DEMOS: &[&str] = &[
    "fn kind(c) { match c { 'a'..='z' => 1, 'A'..='Z' | '_' => 2, '0'..='9' => 3, _ => 0 } } (kind('q'), kind('_'), kind('7'), kind(' '))",
];

/// A copy of `three_way_oracle.rs`'s `AT_AND_RANGE_PATTERN_FAULT_DEMOS`: Cranelift and LLVM fault with the reference's
/// text at every opt level.
const AT_AND_RANGE_PATTERN_FAULT_DEMOS: &[&str] = &["match 1 / 0 { 0..=9 => 1, _ => 2 }"];

#[test]
fn reference_cranelift_llvm_agree_on_at_and_range_patterns() {
    for src in AT_AND_RANGE_PATTERN_DEMOS.iter().chain(AT_AND_RANGE_PATTERN_WIDE_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// `let … else` and `?`. A copy of `redextape-core`'s `three_way_oracle.rs` `LET_ELSE_DEMOS`, kept equal to
/// it by that file's `let_else_demos_stay_synced_with_every_copy`.
const LET_ELSE_DEMOS: &[&str] = &[
    "fn first(xs) { let Option::Some(x) = xs.get(0) else { return 0; }; x + 1 } (first([4]), first([]))",
    "fn f(o) { let x = 9; let Option::Some(x) = o else { return x; }; x.sum() } (f(Option::Some([3, 4])), f(Option::None))",
    "let mut s = 0; let mut i = 0; let xs = [3, 4]; loop { let Option::Some(x) = xs.get(i) else { break; }; s += x; i += 1; } s",
    "let mut s = 0; for t in [(1, 2), (0, 5), (1, 7)] { let (1, n) = t else { s += 10; continue; }; s += n; } s",
    "fn f(o) { let Option::Some(x) = o else { return 0; }; { let Option::Some(y) = x else { return 1; }; if y > 2 { return y; } }; 2 } [f(Option::Some(Option::Some(5))), f(Option::Some(Option::Some(1))), f(Option::Some(Option::None)), f(Option::None)]",
    "let mut n = 1; let [a, r @ ..] = [5, 6, 7] else { panic(\"empty\") }; n += a; n + r.len()",
    "fn add(a, b) { Option::Some(a? + b?) } (add(Option::Some(2), Option::Some(3)), add(Option::Some(2), Option::None))",
    "let f = |o: Option<Int>| { let x = o?; Option::Some(x + 1) }; (f(Option::Some(1)), f(Option::None))",
    "fn sum(xs) { let mut s = 0; for o in xs { s += o?; } Option::Some(s) } (sum([Option::Some(1), Option::Some(2)]), sum([Option::Some(1), Option::None]))",
    "fn f(xs) { xs.get(1)?.first() } (f([[1], [2, 3]]), f([[1]]))",
    "fn f(o) { Option::Some(o??) } (f(Option::Some(Option::Some(4))), f(Option::Some(Option::None)))",
    "type Found = Option<Int>; fn f(o: Found) -> Found { let n @ (1 | 5..=9) = o? else { return Option::Some(0); }; Option::Some(n + 1) } (f(Option::Some(7)), f(Option::Some(3)), f(Option::None))",
];

/// A copy of `three_way_oracle.rs`'s `LET_ELSE_LETTER_DEMOS`. Only the unary TM refuses it, so both native
/// backends run it.
const LET_ELSE_LETTER_DEMOS: &[&str] = &["fn f(s) { let \"go\" = s else { return 0; }; 1 } (f(\"go\"), f(\"no\"))"];

/// A copy of `three_way_oracle.rs`'s `LET_ELSE_FAULT_DEMOS`; `llvm_faults_and_caps_match` compares its text.
const LET_ELSE_FAULT_DEMOS: &[&str] = &["let Option::Some(x) = [].first() else { panic(\"nothing\") }; x + 1"];

#[test]
fn reference_cranelift_llvm_agree_on_let_else_and_question() {
    for src in LET_ELSE_DEMOS.iter().chain(LET_ELSE_LETTER_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// Structs, field reads and field assignment. A copy of `redextape-core`'s `three_way_oracle.rs`
/// `RECORD_DEMOS`, kept equal to it by that file's `record_demos_stay_synced_with_every_copy`.
const RECORD_DEMOS: &[&str] = &[
    "struct Link<T> { next: Chain<T> } enum Chain<T> { End(T), Next(Link<T>) } \
     Chain::Next(Link { next: Chain::End(true) })",
    "struct P { x: Nat, y: Nat } P { x: 1, y: 2 }",
    "struct P { x: Nat, y: Nat } let p = P { y: 2, x: 1 }; p.x * 10 + p.y",
    "struct P { x: Nat, y: Nat } let x = 3; let p = P { x, y: 4 }; P { y: 9, ..p }",
    "struct P { x: Nat, y: Nat } fn mk(n: Nat) -> P { P { x: n, y: n } } P { y: 7, ..mk(1) }",
    "struct P { x: Nat, y: Nat } let mut c = P { x: 0, y: 0 }; while c.x < 5 { c.x = c.x + 1; c.y = c.y + c.x; } c",
    "struct P { x: Nat, y: Nat } fn head(x) { x + 1 } fn tail(x) { x } P { x: 1, y: 2 }.y",
    "struct P { x: Nat, y: Nat } let mut c = P { x: 1, y: 0 }; c.x += 4; c.x *= 3; c.x",
    "struct Pair<A, B> { a: A, b: B } fn swap<A, B>(p: Pair<A, B>) -> Pair<B, A> { Pair { a: p.b, b: p.a } } swap(Pair { a: 1, b: [true] })",
    "struct In { v: Nat } struct Out { i: In, w: Bool } let mut o = Out { i: In { v: 1 }, w: true }; let before = o; o.i.v = 7; (before.i.v, o)",
    "struct T { v: Nat, kids: List<T> } let t = T { v: 1, kids: [T { v: 2, kids: [] }] }; (t.v + head(t.kids).v, t)",
    "struct P { x: Nat, y: Nat } [P { x: 1, y: 2 }, P { x: 3, y: 4 }].map(|p| p.x)",
];

/// A field read feeding `head(nil)`. A copy of `three_way_oracle.rs`'s `RECORD_FAULT_DEMOS`, kept equal
/// the same way; `llvm_faults_and_caps_match` compares its text.
const RECORD_FAULT_DEMOS: &[&str] = &["struct Q { xs: List<Nat> } head(Q { xs: [] }.xs)"];

#[test]
fn reference_cranelift_llvm_agree_on_records() {
    for src in RECORD_DEMOS {
        assert_cross_backend_agree(src);
    }
}

/// Programs written in the rxC front-end. A copy of `redextape-core`'s `three_way_oracle.rs`
/// `C_DEMOS`, kept equal to it by that file's `c_demos_stay_synced_with_every_copy`.
const C_DEMOS: &[&str] = &[
    "nat main() { nat s = 0; for (nat i = 0; i < 6; i++) { if (i == 2) continue; s += i; } return s; }",
    "nat main() { nat k = 0; k--; k++; return k; }",
    "nat main() { nat n = 0; for (;;) { n++; if (n == 3) break; } return n; }",
    "bool odd(nat n) { if (n == 0) return false; return even(n - 1); } \
     bool even(nat n) { if (n == 0) return true; return odd(n - 1); } bool main() { return even(7); }",
    "nat main() { nat a = 17; bool b = a % 5 == 2 && !(a / 5 < 3) || false; \
     if (b) return a / 5 * 10 + a % 5; return 0; }",
    "nat pair(nat n) { for (nat i = 0; i < n; i++) { for (nat j = 0; j < n; j++) { \
     if (i * j == 2) return i * 10 + j; } } return 0; } nat main() { return pair(3); }",
];

/// A copy of `three_way_oracle.rs`'s `C_FAULT_DEMOS`, kept equal to it the same way.
const C_FAULT_DEMOS: &[&str] = &["nat main() { list<nat> xs = {}; return head(xs); }"];

const C_DISCARDED_STEP_FAULT_DEMOS: &[&str] = &[
    "nat main() { nat n = 0; for (; n < 1; head({})) n++; return n; }",
    "nat main() { nat n = 0; for (; n < 1; head({})) { n++; continue; } return n; }",
    "nat main() { nat n = 0; for (; n < 1; 1 / 0) n++; return n; }",
];

const C_FOR_INITIALIZER_FAULT_DEMOS: &[&str] = &[
    "nat main() { for (head({});;) return 1; }",
    "nat main() { for (nat x = head({}); false;) {} return 1; }",
    "nat main() { nat x = 0; for (x = head({}); false;) {} return 1; }",
    "nat main() { nat x = 1; for (x %= 0; false;) {} return 1; }",
];

const C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS: &[&str] = &[
    "nat main() { nat x = 1; for (nat i = 0; i < 1; x /= 0) i++; return 1; }",
    "nat main() { nat x = 1; for (nat i = 0; i < 1; x = head({})) { i++; continue; } return 1; }",
];

#[test]
fn reference_cranelift_llvm_agree_on_the_c_demos() {
    for src in C_DEMOS {
        assert_cross_backend_agree_in(Language::C, src);
    }
}

/// An rxC fault: both codegens fault at every level, with the reference's words.
#[test]
fn cranelift_and_llvm_fault_on_a_c_fault_demo() {
    for src in [
        C_FAULT_DEMOS,
        C_DISCARDED_STEP_FAULT_DEMOS,
        C_FOR_INITIALIZER_FAULT_DEMOS,
        C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS,
        C_UNREAD_FAULT_DEMOS,
    ]
    .into_iter()
    .flatten()
    {
        let Err(RunError::Runtime(fault)) = run_in(Language::C, src) else {
            panic!("the reference must fault on `{src}`")
        };
        let core = core_of_in(Language::C, src);
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
        }
    }
}

/// rxC structs, enumerators and `switch`. A copy of `redextape-core`'s `three_way_oracle.rs`
/// `C_STRUCT_DEMOS`, kept equal to it by that file's `c_struct_demos_stay_synced_with_every_copy`.
const C_STRUCT_DEMOS: &[&str] = &[
    "struct point { nat x; nat y; }; nat bump(struct point p) { p.x += 8; return p.x + p.y; } \
     nat main() { struct point a = {.x = 1, .y = 2}; struct point b = a; b.x = 7; return a.x * 10 + b.x + bump(a); }",
    "struct point { nat x; nat y; }; struct point mk(nat n) { return (struct point){.y = n + 1, .x = n}; } \
     struct point main() { struct point p = mk(3); p.y *= 2; return p; }",
    "enum light { RED, AMBER, GREEN, OFF }; int main() { int n = 0; for (int c = RED; c <= OFF; c++) { \
     switch (c) { case OFF: continue; default: n += 1; break; case AMBER: case GREEN: n += 4; break; } n += 10; } \
     return n; }",
    "nat main() { switch (2) { case 1: case 2: return 4; default: return 0; } return 0; }",
];

/// A copy of `three_way_oracle.rs`'s `C_STRUCT_FAULT_DEMOS`, kept equal to it the same way.
const C_STRUCT_FAULT_DEMOS: &[&str] = &["struct bag { list<nat> xs; }; \
     nat main() { struct bag b = {.xs = {}}; return head(b.xs); }"];

#[test]
fn reference_cranelift_llvm_agree_on_the_c_struct_demos() {
    for src in C_STRUCT_DEMOS {
        assert_cross_backend_agree_in(Language::C, src);
    }
}

#[test]
fn reference_cranelift_llvm_agree_on_the_c_shapes_example() {
    let src = include_str!("../../../web/src/examples/shapes.rxc");
    assert_eq!(run_in(Language::C, src).ok(), Some(Value::Int(19)));
    assert_cross_backend_agree_in(Language::C, src);
}

/// An rxC struct fault: both codegens fault at every level, with the reference's words.
#[test]
fn cranelift_and_llvm_fault_on_a_c_struct_fault_demo() {
    for src in C_STRUCT_FAULT_DEMOS {
        let Err(RunError::Runtime(fault)) = run_in(Language::C, src) else {
            panic!("the reference must fault on `{src}`")
        };
        let core = core_of_in(Language::C, src);
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
        }
    }
}

/// rxC's everyday pieces: `do … while`, `?:`, characters, strings and the list library. A copy of
/// `redextape-core`'s `three_way_oracle.rs` `C_EVERYDAY_DEMOS`, kept equal to it by that file's
/// `c_everyday_demos_stay_synced_with_every_copy`.
const C_EVERYDAY_DEMOS: &[&str] = &[
    "nat main() { nat n = 5; do { n++; } while (n < 3); return n; }",
    "nat main() { nat n = 0; do { n++; if (n < 9) continue; n = 50; } while (false); return n; }",
    "nat main() { nat n = 1; do { if (n == 1) break; } while (head({}) == 0); return n; }",
    "bool small(nat n) { return n < 3; } nat main() { nat n = 0; do n++; while (small(n)); return n; }",
    "nat main() { nat s = 0; nat i = 0; do { nat j = 0; do { s++; j++; } while (j < 3); i++; } while (i < 3); \
     return s; }",
    "nat find(list<nat> xs, nat x) { nat i = 0; do { if (head(xs) == x) return i; xs = tail(xs); i++; } \
     while (!is_empty(xs)); return 9; } nat main() { return find({4, 5, 6}, 6); }",
    "nat main() { nat n = 5; return n < 3 ? 1 : n < 6 ? 2 : 3; }",
    "nat main() { nat d = 0; return d == 0 ? 9 : 1 / d; }",
    "nat main() { nat s = 0; for (nat i = 3 > 2 ? 3 : 2; i > 0; i--) s += i; return s; }",
    "bool main() { char c = '7'; return c - '0' == 7; }",
    "bool main() { return \"12\" \"3\" == {'1', 50, '3'}; }",
    "int kind(char c) { switch (c) { case '+': case '-': return 1; case '0': return 2; default: return 3; } } \
     int main() { return kind('-') * 10 + kind('9'); }",
    "int main() { return length({{1}, {}}); }",
    "list<int> main() { return append(reverse({1, 2}), {length({4, 5, 6}), sum({3, 4}), strlen(\"12\")}); }",
    "int length(list<int> xs) { return 7; } int main() { return strlen(\"12\") * 10 + length({1}); }",
    "nat main() { nat sum = 0; for (nat i = 0; i < 4; i++) sum += i; return sum; }",
];

/// rxC strings whose codes pass 63, which unary cannot hold. A copy of `three_way_oracle.rs`'s
/// `C_LETTER_DEMOS`, kept equal to it the same way.
const C_LETTER_DEMOS: &[&str] = &["list<char> main() { return \"hi\"; }", "int main() { return strlen(\"abc\"); }"];

/// A library call in a `for` initializer, which λ refuses. A copy of `three_way_oracle.rs`'s
/// `C_LAMBDA_REFUSED_DEMOS`, kept equal to it the same way.
const C_LAMBDA_REFUSED_DEMOS: &[&str] = &[
    "int main() { int s = 0; for (int i = length({1, 2}); i > 0; i--) s += i; return s; }",
    "int main() { int s = 0; for (int i = 0, k = length({1, 2}); i < k; i++) s += k; return s; }",
];

/// A copy of `three_way_oracle.rs`'s `C_EVERYDAY_FAULT_DEMOS`, kept equal to it the same way.
const C_EVERYDAY_FAULT_DEMOS: &[&str] = &[
    "nat main() { nat n = 0; do { n = 0; } while (1 / n > 0); return n; }",
    "int parse(list<char> s) { int n = 0; do { n = n * 10 + (head(s) - '0'); s = tail(s); } while (!is_empty(s)); \
     return n; } bool main() { return parse(\"\") == 42; }",
];

#[test]
fn reference_cranelift_llvm_agree_on_the_c_everyday_demos() {
    for src in C_EVERYDAY_DEMOS.iter().chain(C_LETTER_DEMOS).chain(C_LAMBDA_REFUSED_DEMOS) {
        assert_cross_backend_agree_in(Language::C, src);
    }
}

/// An rxC `do` or library fault: both codegens fault at every level, with the reference's words.
#[test]
fn cranelift_and_llvm_fault_on_a_c_everyday_fault_demo() {
    for src in C_EVERYDAY_FAULT_DEMOS {
        let Err(RunError::Runtime(fault)) = run_in(Language::C, src) else {
            panic!("the reference must fault on `{src}`")
        };
        let core = core_of_in(Language::C, src);
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
        }
    }
}

/// rxC's typedefs, declarations of several names and the list library's newer functions: a chain of
/// typedefs over `nat` and a list, `typedef list<char> string`, an untagged struct's typedef given by a
/// designated initializer, a compound literal and a list, a tagged struct's typedef beside its tag, one
/// named as its tag, untagged and tagged `enum` typedefs, declarators that read the ones before them,
/// two `for` variables, the second read from the first, in a loop that turns and in one that leaves on its
/// first turn, and `min`, `max`, `take`, `skip`, `nth` and `strcat`, which a local `min` shadows. A copy of
/// `redextape-core`'s `three_way_oracle.rs` `C_TYPEDEF_STDLIB_DEMOS`, kept equal to it by that file's
/// `c_typedef_stdlib_demos_stay_synced_with_every_copy`.
const C_TYPEDEF_STDLIB_DEMOS: &[&str] = &[
    "typedef int u64; typedef list<u64> nums; u64 main() { nums xs = {1, 2, 3}; return sum(xs); }",
    "typedef list<char> string; int main() { string s = \"12\"; return strlen(s); }",
    "typedef struct { nat x, y; } pt; nat main() { pt a = {.x = 2, .y = 3}, b = (pt){.x = 4, .y = 5}; \
     list<pt> ps = {a, b}; return nth(ps, 1).x + a.y; }",
    "typedef struct s { nat v; } s_t; nat main() { struct s a = {.v = 3}; s_t b = a; return b.v; }",
    "typedef struct pt { nat x; nat y; } pt; nat main() { pt p = {.x = 1, .y = 2}; struct pt q = p; \
     return q.x + q.y; }",
    "typedef enum { A = 1, B = 4 } kind_t; int main() { kind_t k = B; \
     switch (k) { case A: return 10; case B: return 20; default: return 0; } }",
    "typedef enum kind { A, B = 5 } kind; int main() { kind k = B; enum kind j = A; return k + j; }",
    "nat main() { nat a = 1, b = a + 2, c = b * 3; a += 10; return a + b + c; }",
    "nat main() { nat out = 0; for (nat i = 1, s = i + 1; i < 4; i++) { s += i; out = s; } return out; }",
    "nat main() { for (nat a = 3, b = a + 1; ; ) { return a * 10 + b; } }",
    "int main() { return min(7, 3) * 10 + max(7, 3); }",
    "list<nat> main() { return take({4, 5, 6}, 2); }",
    "list<nat> main() { return take({4, 5}, 9); }",
    "list<nat> main() { return take({4, 5}, 0); }",
    "list<nat> main() { return skip({4, 5, 6}, 2); }",
    "list<nat> main() { return skip({4, 5}, 9); }",
    "nat main() { return nth({5, 6, 7}, 1); }",
    "bool main() { return strcat(\"12\", \"3\") == \"123\"; }",
    "int main() { int min = 9; return min + max(1, 2); }",
];

/// `strcat` of strings whose codes pass 63, which unary cannot hold. A copy of `three_way_oracle.rs`'s
/// `C_TYPEDEF_STDLIB_LETTER_DEMOS`, kept equal to it the same way.
const C_TYPEDEF_STDLIB_LETTER_DEMOS: &[&str] = &["list<char> main() { return strcat(\"hi\", \"!\"); }"];

/// `nth` past a list's end. A copy of `three_way_oracle.rs`'s `C_TYPEDEF_STDLIB_FAULT_DEMOS`, kept equal
/// to it the same way.
const C_TYPEDEF_STDLIB_FAULT_DEMOS: &[&str] = &["nat main() { return nth({1, 2}, 5); }"];

#[test]
fn reference_cranelift_llvm_agree_on_the_c_typedef_stdlib_demos() {
    for src in C_TYPEDEF_STDLIB_DEMOS.iter().chain(C_TYPEDEF_STDLIB_LETTER_DEMOS) {
        assert_cross_backend_agree_in(Language::C, src);
    }
}

/// `nth` past a list's end: both codegens fault at every level, with the reference's words.
#[test]
fn cranelift_and_llvm_fault_on_a_c_typedef_stdlib_fault_demo() {
    for src in C_TYPEDEF_STDLIB_FAULT_DEMOS {
        let Err(RunError::Runtime(fault)) = run_in(Language::C, src) else {
            panic!("the reference must fault on `{src}`")
        };
        let core = core_of_in(Language::C, src);
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
        }
    }
}

/// A copy of `three_way_oracle.rs`'s `ML_DEMOS`, kept equal by that file's
/// `ml_demos_stay_synced_with_every_copy`.
const ML_DEMOS: &[&str] = &[
    "let rec id x = x let rec pick b = if id b then id 1 else id 2 let main = pick true",
    "let rec dd xs = match xs with x :: y :: r when x = y -> dd (y :: r) | x :: r -> x :: dd r | [] -> [] \
     let main = dd [1; 1; 2; 3; 3]",
    "let rec small xs = match xs with [] -> true | x :: r -> x < 10 && small r \
     let main = small [1; 2] && not (small [1; 20]) || 1 <> 1",
    "let twice (f : nat -> nat) (x : nat) : nat = f (f x) let main = twice (fun n -> n * 2) 3",
    "let main = let rec ev n = if n = 0 then true else od (n - 1) and od n = if n = 0 then false else ev (n - 1) \
     in od 7",
    "let cons a b = b let main = [[1; 2]; 3 :: []] (* nested *)",
];

/// A copy of `three_way_oracle.rs`'s `ML_EXAMPLES`: `.rxml` stems in `web/src/examples`.
const ML_EXAMPLES: &[&str] = &[
    "fact",
    "sum-to",
    "countdown",
    "is-even",
    "shapes",
    "run-lengths",
    "count-passing",
    "rect-move",
    "first-big",
    "signed",
];

/// A copy of `three_way_oracle.rs`'s `ML_TM_CAPPED`. Only the TM caps them, so both native backends
/// take them with the rest.
const ML_TM_CAPPED: &[&str] = &["map-fold"];

/// The text of `web/src/examples/{stem}.rxml`.
fn ml_example(stem: &str) -> String {
    let path = format!("{}/../../web/src/examples/{stem}.rxml", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

#[test]
fn reference_cranelift_llvm_agree_on_the_ml_demos() {
    for src in ML_DEMOS {
        assert_cross_backend_agree_in(Language::Ml, src);
    }
    for stem in ML_EXAMPLES.iter().chain(ML_TM_CAPPED) {
        assert_cross_backend_agree_in(Language::Ml, &ml_example(stem));
    }
}

/// A copy of `three_way_oracle.rs`'s `ML_CURRYING_DEMOS`, kept equal by that file's
/// `ml_currying_demos_stay_synced_with_every_copy`.
const ML_CURRYING_DEMOS: &[&str] = &[
    "let rec add3 a b c = a + b + c let main = let f = add3 (1 + 1) in f 3 4",
    "let pick b = if b then (fun x -> x + 1) else (fun x -> x * 2) let main = pick false 5",
    "let add a b = a + b let ap add x = add x let main = ap (fun y -> y * 3) 4 + add 1 2",
    "let mul = fun a b -> a * b let main = mul 6 7",
    "let add3 a b c = a + b + c let main = let g = add3 1 in let h = g 2 in h 3",
    "let ap2 (f : nat -> nat -> nat) x y = f x y let add a b = a + b let main = ap2 add 1 2",
    "let f eq b c = if b then eq + c else c\nlet main = let g = f (1 + 1) ([1] = [1]) in g 3",
];

#[test]
fn reference_cranelift_llvm_agree_on_the_ml_currying_demos_in_both_modes() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_CURRYING_DEMOS.iter().chain(ML_DEMOS) {
            assert_cross_backend_agree_with(Language::Ml, options, src);
        }
        for stem in ML_EXAMPLES.iter().chain(ML_TM_CAPPED) {
            assert_cross_backend_agree_with(Language::Ml, options, &ml_example(stem));
        }
    }
}

/// A copy of `three_way_oracle.rs`'s `ML_VARIANT_DEMOS`, kept equal by that file's
/// `ml_variant_demos_stay_synced_with_every_copy`: programs over ML `type` declarations.
const ML_VARIANT_DEMOS: &[&str] = &[
    "type shape = Square of nat | Rect of nat * nat let main = [Square 3; Rect (2, 5)]",
    "type 'a option = None | Some of 'a let get d o = match o with None -> d | Some x -> x \
     let main = get 0 (Some 3) + get 4 None",
    "type 'a option = None | Some of 'a let rec somes xs = match xs with [] -> [] \
     | Some x :: r when x > 1 -> x :: somes r | _ :: r -> somes r let main = somes [Some 1; None; Some 3]",
    "type tree = Leaf | Node of tree * nat * tree let rec sum t = match t with Leaf -> 0 \
     | Node (l, v, r) -> sum l + v + sum r let main = sum (Node (Node (Leaf, 1, Leaf), 2, Node (Leaf, 3, Leaf)))",
    "type 'a option = None | Some of 'a let f o = match o with Some (Some x) -> x | Some None -> 1 | None -> 0 \
     let main = f (Some (Some 5)) + f (Some None) + f None",
    "type tree = Leaf | Node of tree * nat * tree type 'a option = None | Some of 'a \
     let main = [Some (Node (Leaf, 1, Leaf)); Some Leaf; None]",
];

#[test]
fn reference_cranelift_llvm_agree_on_the_ml_variant_demos_in_both_modes() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_VARIANT_DEMOS {
            assert_cross_backend_agree_with(Language::Ml, options, src);
        }
    }
}

/// Copies of `three_way_oracle.rs`'s `ML_EVERYDAY_DEMOS`, `ML_EVERYDAY_UNARY_STOPS` and
/// `ML_EVERYDAY_FAULT_DEMOS`, kept equal by that file's `ml_everyday_demos_stay_synced_with_every_copy`:
/// rxML's tuples, strings, characters, `^`, `/`, `mod` and `function`.
const ML_EVERYDAY_DEMOS: &[&str] = &[
    "let main = (fun (a, b) a -> a + b) (1, 2) 5",
    "let rec add a b = a + b let main = let (f, g) = (add 1, add 2) in f 10 + g 20",
    "let rec f a b = a + b let main = let (f, _) = ((fun x -> x), 1) in f 3",
    "let inc x = x + 1 let main = (fst (1, true), snd (1, true), fst (inc, 0) 3)",
    "let rec map f = function [] -> [] | x :: r -> f x :: map f r \
     let main = (map fst [(1, true)], map snd [(1, true)])",
    "let a = fst (1, 2) let rec fst x = x + 10 let main = fst a",
    "type t = P of (nat * nat) | Q of nat * nat let f t = match t with P (a, b) -> a + b | Q (a, b) -> a * b \
     let main = (P (1, 2), f (P (1, 2)), f (Q (3, 4)))",
    "let rec len = function [] -> 0 | _ :: r -> 1 + len r \
     let main = len [4; 5; 6] + (function (0, _) | (_, 0) -> 0 | (a, b) -> a * b) (3, 4)",
    "let main = (17 / 5, 17 mod 5, 2 * 7 / 4 mod 3, 10 - 7 mod 4)",
    "let main = [\"12\" < \"2\"; '1' < '2'; \"1\" ^ \"2\" = \"12\"; (1, '2') = (1, '2')]",
    "let f s = match s with \"0\" -> 0 | \"12\" -> 1 | _ -> 2 let main = (f \"12\", f \"1\", '3')",
    "type 'a option = None | Some of 'a let main = (1, Some 2) = (1, None)",
];

/// Only the unary TM stops on the join, so both codegens run it.
const ML_EVERYDAY_UNARY_STOPS: &[&str] = &["let main = \"ab\" ^ \"c\""];

/// A zero divisor and a zero modulus.
const ML_EVERYDAY_FAULT_DEMOS: &[&str] = &["let main = 1 / 0", "let main = let (a, b) = (1, 0) in a mod b"];

#[test]
fn reference_cranelift_llvm_agree_on_the_ml_everyday_demos_in_both_modes() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_EVERYDAY_DEMOS.iter().chain(ML_EVERYDAY_UNARY_STOPS) {
            assert_cross_backend_agree_with(Language::Ml, options, src);
        }
    }
}

/// A zero divisor: both codegens fault at every level, with the reference's words, in each mode.
#[test]
fn cranelift_and_llvm_fault_on_the_ml_everyday_faults_in_both_modes() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_EVERYDAY_FAULT_DEMOS.iter().chain(ML_UNREAD_FAULT_DEMOS) {
            let reference = run_with(Language::Ml, options, src);
            let core = desugar(&parsed_with(Language::Ml, options, src, &reference));
            let Err(RunError::Runtime(fault)) = reference else { panic!("the reference must fault on `{src}`") };
            for opt in OPT_LEVELS {
                let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
                assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
                let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
                assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
            }
        }
    }
}

/// Copies of `three_way_oracle.rs`'s `ML_RECORD_DEMOS` and `ML_RECORD_FAULT_DEMOS`, kept equal by that
/// file's `ml_record_demos_stay_synced_with_every_copy`: rxML's records, reads and `with` updates.
const ML_RECORD_DEMOS: &[&str] = &[
    "type point = { x : nat; y : nat } let main = let p = { y = 2; x = 1 } in (p.x, p.y, p)",
    "type point = { x : nat; y : nat } let main = let x = 3 in let y = 4 in { x; y }",
    "type point = { x : nat; y : nat } let move p dx = { p with x = p.x + dx } let main = move { x = 1; y = 2 } 5",
    "type 'a box = { value : 'a } let unbox b = b.value let main = (unbox { value = 7 }, unbox { value = [1; 2] })",
    "type inner = { a : int } type outer = { inner : inner; f : int -> int } let rec add x y = x + y \
     let main = let o = { inner = { a = 4 }; f = add 3 } in o.f o.inner.a",
    "type point = { x : nat; y : nat } let main = List.map (fun p -> p.x) [{ x = 1; y = 2 }; { x = 3; y = 4 }]",
    "type node = { v : nat; next : link } and link = End | Next of node \
     let rec sum = function End -> 0 | Next n -> n.v + sum n.next \
     let main = sum (Next { v = 3; next = Next { v = 4; next = End } })",
    "type point = { x : nat; y : nat } let p = { x = 1; y = 2 } \
     let main = [p = { y = 2; x = 1 }; p <> { x = 1; y = 3 }; { p with y = 2 } = p]",
    "type pair_box = { pair : nat * bool; items : nat list } let main = { pair = (1, true); items = [2; 3] }",
    "type ops = { f : nat -> nat } let add x y = x + y let main = ({ f = add 1 }).f 2",
];

/// An update whose base faults on `head` before its written field divides by zero.
const ML_RECORD_FAULT_DEMOS: &[&str] = &["type point = { x : nat; y : nat } let main = { head [] with x = 1 / 0 }"];

#[test]
fn reference_cranelift_llvm_agree_on_the_ml_record_demos_in_both_modes() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_RECORD_DEMOS {
            assert_cross_backend_agree_with(Language::Ml, options, src);
        }
    }
}

/// The update's base faults first: both codegens fault on `head` at every level, with the reference's
/// words, in each mode.
#[test]
fn cranelift_and_llvm_fault_on_the_ml_record_faults_in_both_modes() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_RECORD_FAULT_DEMOS {
            let reference = run_with(Language::Ml, options, src);
            let core = desugar(&parsed_with(Language::Ml, options, src, &reference));
            let Err(RunError::Runtime(fault)) = reference else { panic!("the reference must fault on `{src}`") };
            assert!(fault.message.contains("head"), "reference fault for `{src}`: {}", fault.message);
            for opt in OPT_LEVELS {
                let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
                assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
                let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
                assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
            }
        }
    }
}

/// Copies of `redextape-core`'s `three_way_oracle.rs` string-operator lists, kept equal to them by that
/// file's `string_op_demos_stay_synced_with_every_copy`.
const STRING_OP_DEMOS: &[&str] = &[
    "\"12\" + \"3\"",
    "\"\" + \"\"",
    "\"12\" < \"2\"",
    "\"1\" < \"12\"",
    "\"2\" <= \"2\"",
    "\"3\" > \"21\"",
    "'9' >= '0'",
    "\"21\" >= \"3\"",
    "[\"1\", \"2\", \"3\"].fold(\"\", |acc, s| acc + s)",
    "[\"12\", \"3\"].map(|s| s.len())",
    "([1].len(), \"123\".len())",
    "fn len(s) { 7 } \"12\".len()",
    "0.to_string()",
    "7.to_string()",
    "\"7\".parse_nat()",
    "\"007\".parse_nat()",
    "(3.to_string() + \"0\").parse_nat() + 1",
    "let mut s = \"\"; for c in [\"1\", \"2\", \"3\"] { s += c; } s",
    "struct Box { text: String } let mut b = Box { text: \"1\" }; b.text += \"2\"; b.text",
    "fn cons(a, b) { b } fn head(x) { x } \"1\" + \"2\" < \"13\"",
];

const STRING_OP_STRICT_DEMOS: &[&str] = &["42.to_string()", "(3.to_string() + \"0\").parse_nat().to_string()"];

const STRING_OP_LAMBDA_REFUSED_DEMOS: &[&str] = &[
    "let mut n = 1; let b = { n = n * 2; \"1\" } > { n = n + 1; \"2\" }; if b { n } else { n + 10 }",
    "let mut n = 1; let b = { n = n * 2; 1 } > { n = n + 1; 2 }; if b { n } else { n + 10 }",
];

const STRING_OP_FAULT_DEMOS: &[&str] = &["\"4:\".parse_nat()", "\"-1\".parse_nat()", "\"\".parse_nat()"];

const STRING_OP_WIDE_DEMOS: &[&str] = &["\"18446744073709551615\".parse_nat()", "\"18446744073709551616\".parse_nat()"];

/// Every value-producing string-operator demo and the saturated parses: both codegens give the
/// reference's value at every level.
#[test]
fn reference_cranelift_llvm_agree_on_string_operators_and_methods() {
    for src in STRING_OP_DEMOS
        .iter()
        .chain(STRING_OP_STRICT_DEMOS)
        .chain(STRING_OP_LAMBDA_REFUSED_DEMOS)
        .chain(STRING_OP_WIDE_DEMOS)
    {
        assert_cross_backend_agree(src);
    }
}

/// `parse_nat`'s faults: both codegens fault at every level, with the reference's words.
#[test]
fn cranelift_and_llvm_fault_on_parse_nat() {
    for src in STRING_OP_FAULT_DEMOS {
        let Err(RunError::Runtime(fault)) = run(src) else { panic!("the reference must fault on `{src}`") };
        let core = core_of(src);
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
        }
    }
}

/// Nested functions, which `defunc` lifts to the top level. Copies of `redextape-core`'s
/// `three_way_oracle.rs` `LIFT_DEMOS`, `LIFT_ML_DEMOS`, `LIFT_TM_ONLY_DEMOS` and `LIFT_FAULT_DEMOS`, kept
/// equal to them by that file's `lift_demos_stay_synced_with_every_copy`.
const LIFT_DEMOS: &[&str] = &[
    "fn outer(n) { fn add(x) { x + n } add(1) + add(2) } outer(5)",
    "fn sum_to(n) { fn go(acc, k) { if k > n { acc } else { go(acc + k, k + 1) } } go(0, 1) } sum_to(4)",
    "fn parity(n, one) { fn ev(k) { if k == 0 { one } else { od(k - 1) } } fn od(k) { if k == 0 { 0 } else { ev(k - 1) } } ev(n) } parity(4, 7)",
    "fn p(n) { fn a(x) { x + n } fn b(y) { a(y) * 2 } b(1) } p(3)",
    "fn p(n) { fn q(m) { fn r(k) { k + n - m } r(1) } q(2) } p(4)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn scale(xs, k) { fn times(x) { x * k } map(xs, times) } scale([1, 2, 3], 2)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn dbl(xs) { fn twice(x) { x * 2 } map(xs, twice) } dbl([1, 2, 3])",
    "fn ap(g, v) { g(v) } fn p(k) { fn add(x) { x + k } add(1) + ap(add, 2) } p(10)",
    "fn ap(g, v) { g(v) } ap(|x| { fn d(y) { y * 2 } d(x) + 1 }, 3)",
    "fn a(n) { fn go(k) { k + n } go(1) } fn b(n) { fn go(k) { k * n } go(2) } a(3) + b(4)",
    "fn go(k) { k + 50 } fn p(n) { fn go(k) { k + n } go(1) } p(2) + go(0)",
    "fn p(g, n) { let r = g + n; fn g(x) { x * n } g(r) } p(3, 4)",
    "fn ap(g, v) { g(v) } fn p(n) { fn g(x) { x + n } ap(|x| g(x), 2) } p(5)",
];

/// See `LIFT_DEMOS`.
const LIFT_ML_DEMOS: &[&str] = &[
    "let rec sum_to n = let rec go acc k = if k > n then acc else go (acc + k) (k + 1) in go 0 1\nlet main = sum_to 4",
    "let outer n = let rec add a b = n + a + b in let with_one = add 1 in with_one 2\nlet main = outer 4",
];

/// See `LIFT_DEMOS`.
const LIFT_TM_ONLY_DEMOS: &[&str] = &[
    "fn count(n) { let mut c = 0; fn bump(k) { c = c + k; c } bump(n); bump(1) } count(3)",
    "fn f(a) { let mut c = a; fn get() { c } c = c + 5; get() } f(1)",
    "fn p(a) { let mut c = a; fn get() { c } let f = get; c = 5; f() } p(1)",
    "let k = 2; let mut x = 0; while x < 4 { fn f(y) { y + k } x = f(x); } x",
    "let mut x = 0; let mut s = 0; while x < 3 { fn add(y) { y + x } x = x + 1; s = add(s); } s",
    "fn ap(g, v) { g(v) } let mut x = 0; while x < 1 { fn f(y) { y + 1 } x = ap(f, x); } x",
];

/// See `LIFT_DEMOS`; `llvm_faults_and_caps_match` compares their texts.
const LIFT_FAULT_DEMOS: &[&str] = &["fn p(xs) { fn first(k) { head(xs) + k } first(1) } p(tail([1]))"];

#[test]
fn reference_cranelift_llvm_agree_on_lifted_functions() {
    for src in LIFT_DEMOS.iter().chain(LIFT_TM_ONLY_DEMOS) {
        assert_cross_backend_agree(src);
    }
    for currying in Currying::ALL {
        for src in LIFT_ML_DEMOS {
            assert_cross_backend_agree_with(Language::Ml, Options { currying }, src);
        }
    }
}

/// LLVM agrees with `run_rxm` at every level when an instruction's destination repeats an operand
/// (`common::repeated_register_programs`): the result word, the heap and a fault's text, as
/// `native_oracle.rs`'s test of the same name holds Cranelift to it.
#[test]
fn repeated_registers_match_rxm() {
    for (label, prog) in common::repeated_register_programs() {
        let want = run_rxm(&prog, DEFAULT_CAPS);
        for opt in OPT_LEVELS {
            let got = match llvm::compile_and_run(&prog, DEFAULT_CAPS, opt) {
                NativeRun::Ran(out) => RxmRun::Ran(out),
                NativeRun::Fault(why) => RxmRun::Fault(why),
                NativeRun::HitCap => RxmRun::HitCap,
                NativeRun::LowerError(e) => panic!("{label} at {opt:?}: {e:?}"),
            };
            assert_eq!(got, want, "{label} at {opt:?}");
        }
    }
}

#[test]
fn llvm_signed_rxm_matches_cranelift_and_rxm_at_every_opt_level() {
    use std::collections::BTreeSet;
    let mut seen_faults = BTreeSet::new();
    for (label, prog) in common::signed_oracle_programs() {
        let rxm = run_rxm(&prog, DEFAULT_CAPS);
        if let RxmRun::Fault(ref msg) = rxm {
            seen_faults.insert(msg.clone());
        }
        for opt in OPT_LEVELS {
            let cl = jit::compile_and_run(&prog, DEFAULT_CAPS, opt);
            let ll = llvm::compile_and_run(&prog, DEFAULT_CAPS, opt);
            assert_ends_alike(&cl, &rxm, &format!("cranelift {label} at {opt:?}"));
            assert_ends_alike(&ll, &rxm, &format!("llvm {label} at {opt:?}"));
        }
    }
    let want_faults: BTreeSet<String> = [
        "cannot convert a negative integer to a natural number",
        "division by zero",
        "integer overflow",
        "remainder by zero",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(seen_faults, want_faults, "all four rt_trap fault texts must be exercised");

    for (label, prog) in common::signed_repeated_register_programs() {
        let rxm = run_rxm(&prog, DEFAULT_CAPS);
        for opt in OPT_LEVELS {
            let cl = jit::compile_and_run(&prog, DEFAULT_CAPS, opt);
            let ll = llvm::compile_and_run(&prog, DEFAULT_CAPS, opt);
            assert_ends_alike(&cl, &rxm, &format!("cranelift {label} at {opt:?}"));
            assert_ends_alike(&ll, &rxm, &format!("llvm {label} at {opt:?}"));
        }
    }
}

/// A copy of `redextape-core`'s `three_way_oracle.rs` `OPTIMIZE_DEMOS`, kept equal to it by that file's
/// `optimize_demos_stay_synced_with_every_copy`.
const OPTIMIZE_DEMOS: &[&str] = &[
    "fn a(n) { b(n) + 1 } fn b(n) { n * 2 } a(3)",
    "fn go(n, a, b) { if n == 0 { a * 10 + b } else { go(n - 1, b, a) } } go(3, 1, 2)",
    "let mut a = 1; let mut b = 2; let mut n = 3; while n > 0 { let t = a; a = b; b = t; n = n - 1; } a * 10 + b",
    "let ys = [4]; let x = head([9]); head(ys)",
    "let a = 3; let b = 2; let c = a * b; c + b",
    "fn f(x) { x + 1 } let a = f(1); let b = f(5); a * 10 + b",
    "fn g(n) { n + 1 } fn f(n) { g(n * 2) } f(3) + g(1)",
    "let xs = [1, 2, 3]; 7",
];

/// A copy of `three_way_oracle.rs`'s `OPTIMIZE_FAULT_DEMOS`.
const OPTIMIZE_FAULT_DEMOS: &[&str] = &["let x = head(nil); 5", "let a = 1 / 0; let b = head(nil); 3"];

/// A copy of `redextape-core`'s `three_way_oracle.rs` `CONST_FOLD_DEMOS`, kept equal to it by that file's
/// `const_fold_demos_stay_synced_with_every_copy`.
const CONST_FOLD_DEMOS: &[&str] = &[
    "1 + 2 * 3 + (10 - 15)",
    "17 / 5 + 17 % 5",
    "fn f(x) { (x + 0) * 1 + (x * 0) + (x - x) + (x / 1) + (x % 1) } f(9)",
    "fn cmp(x) { (if x == x { 10 } else { 0 }) + (if x != x { 100 } else { 1 }) + (if x < x { 100 } else { 2 }) + \
     (if x <= x { 4 } else { 0 }) } cmp(5)",
    "if is_empty(nil) { if is_empty([1, 2]) { 99 } else { 42 } } else { head(nil) }",
    "if true { if false { 1 / 0 } else { 7 } } else { head(nil) }",
    "fn f(x) { if x > 9 { f(x - 1) } else { (x + 0) * 1 + (0 + x) + (1 * x) + (x * 0) + (0 * x) + \
     (x - x) + (0 - x) + (x - 0) + (x / 1) + (x % 1) + (if x < 0 { 100 } else { 1 }) + \
     (if x >= 0 { 2 } else { 100 }) + (if 0 > x { 100 } else { 4 }) + \
     (if 0 <= x { 8 } else { 100 }) } } f(10)",
    "fn cmp(x) { if x > 9 { cmp(x - 1) } else { (if x == x { 10 } else { 0 }) + (if x != x { 100 } else { 1 }) + \
     (if x < x { 100 } else { 2 }) + (if x <= x { 4 } else { 0 }) + (if x >= x { 8 } else { 0 }) + \
     (if x > x { 100 } else { 16 }) } } cmp(10)",
    "let a: Nat = 1; a + 2 * 3 + (10 - 15)",
    "let a: Nat = 17; a / 5 + a % 5",
    "fn f(x: Nat) { (x + 0) * 1 + (x * 0) + (x - x) + (x / 1) + (x % 1) } f(9)",
    "fn cmp(x: Nat) -> Nat { (if x == x { 10 } else { 0 }) + (if x != x { 100 } else { 1 }) + \
     (if x < x { 100 } else { 2 }) + (if x <= x { 4 } else { 0 }) } cmp(5)",
    "let r: Nat = if is_empty(nil) { if is_empty([1, 2]) { 99 } else { 42 } } else { head(nil) }; r",
    "fn f(x: Nat) { if x > 9 { f(x - 1) } else { (x + 0) * 1 + (0 + x) + (1 * x) + (x * 0) + (0 * x) + \
     (x - x) + (0 - x) + (x - 0) + (x / 1) + (x % 1) + (if x < 0 { 100 } else { 1 }) + \
     (if x >= 0 { 2 } else { 100 }) + (if 0 > x { 100 } else { 4 }) + \
     (if 0 <= x { 8 } else { 100 }) } } f(10)",
    "fn cmp(x: Nat) -> Nat { if x > 9 { cmp(x - 1) } else { (if x == x { 10 } else { 0 }) + \
     (if x != x { 100 } else { 1 }) + (if x < x { 100 } else { 2 }) + (if x <= x { 4 } else { 0 }) + \
     (if x >= x { 8 } else { 0 }) + (if x > x { 100 } else { 16 }) } } cmp(10)",
];

/// A copy of `three_way_oracle.rs`'s `CONST_FOLD_FAULT_DEMOS`.
const CONST_FOLD_FAULT_DEMOS: &[&str] = &[
    "let x = 1 / 0; 5",
    "let x = 1 % 0; 5",
    "fn z(x) { 0 / x } z(0)",
    "fn s(x) { x / x } s(0)",
    "let a = 7 / 0; let b = head(nil); 1",
    "fn z(x) { if x > 0 { z(x - 1) } else { 0 / x } } z(2)",
    "fn s(x) { if x > 0 { s(x - 1) } else { x / x } } s(2)",
    "fn m(x) { if x > 0 { m(x - 1) } else { 0 % x } } m(2)",
    "fn n(x) { if x > 0 { n(x - 1) } else { x % x } } n(2)",
    "fn d(x) { if x > 0 { d(x - 1) } else { x / 0 } } d(2)",
    "fn r(x) { if x > 0 { r(x - 1) } else { x % 0 } } r(2)",
    "let x: Nat = 1 / 0; 5",
    "let x: Nat = 1 % 0; 5",
    "fn z(x: Nat) { 0 / x } z(0)",
    "fn s(x: Nat) { x / x } s(0)",
    "let a: Nat = 7 / 0; let b = head(nil); 1",
    "fn z(x: Nat) { if x > 0 { z(x - 1) } else { 0 / x } } z(2)",
    "fn s(x: Nat) { if x > 0 { s(x - 1) } else { x / x } } s(2)",
    "fn m(x: Nat) { if x > 0 { m(x - 1) } else { 0 % x } } m(2)",
    "fn n(x: Nat) { if x > 0 { n(x - 1) } else { x % x } } n(2)",
    "fn d(x: Nat) { if x > 0 { d(x - 1) } else { x / 0 } } d(2)",
    "fn r(x: Nat) { if x > 0 { r(x - 1) } else { x % 0 } } r(2)",
];

/// A copy of `three_way_oracle.rs`'s `TAIL_CALL_CSE_DEMOS`, kept equal to it by that file's
/// `tail_call_cse_demos_stay_synced_with_every_copy`.
const TAIL_CALL_CSE_DEMOS: &[&str] = &[
    "fn f(a, b) { (a + b) * (b + a) } f(3, 4)",
    "fn f(a, b) { let x = a - b; let y = b - a; x * 10 + y } f(7, 2)",
    "fn f(a, b) { let mut x = a; x = x + b; let y = x + b; y } f(3, 4)",
    "fn f(xs) { if is_empty(xs) { 1 } else if is_empty(xs) { 2 } else { head(xs) } } f([5])",
    "fn bump(x) { let a = x + 1; let b = x + 1; a + b } fn step(n) { bump(n * 2) } step(3)",
    "fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } } \
     fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } } is_even(4) && is_odd(5)",
    "fn r0(n) { if n == 0 { 0 } else { r1(n - 1) } } fn r1(n) { if n == 0 { 1 } else { r2(n - 1) } } \
     fn r2(n) { if n == 0 { 2 } else { r0(n - 1) } } r0(7) * 100 + r1(7) * 10 + r2(7)",
    "fn f(a) { g(a, a + 1) } fn g(x, y) { x * 10 + y } f(3)",
    "fn box_pair(x) { let mut a = x; let mut b = x; a = a + 1; a * 10 + b } box_pair(4)",
    "fn f(a, b) { if a > 2 { f(a - 1, b) } else { (a + b) * (b + a) } } f(3, 1)",
    "fn f(a, b) { if a > 6 { f(a - 1, b) } else { let x = a - b; let y = b - a; x * 10 + y } } f(7, 2)",
    "fn f(xs, n) { if n > 0 { f(xs, n - 1) } else { let a = is_empty(xs); let b = is_empty(xs); \
     if a { 1 } else if b { 2 } else { 3 } } } f([5], 1)",
    "fn bump(x) { if x > 9 { bump(x - 1) } else { let a = x + 1; let b = x + 1; a + b } } \
     fn step(n) { if n > 3 { step(n - 1) } else { bump(n * 2) } } step(4)",
    "fn f(a) { if a > 3 { f(a - 1) } else { g(a, a + 1) } } fn g(x, y) { if x > 9 { g(x - 1, y) } else { x * 10 + y } } f(4)",
    "fn f(x, y) { if x > 5 { f(x - 1, y) } else { let a = x > y; let b = x < y; let c = x >= y; let d = x <= y; \
     (if a { 1 } else { 0 }) + (if b { 2 } else { 0 }) + (if c { 4 } else { 0 }) + (if d { 8 } else { 0 }) } } f(6, 9)",
    "fn r0(n) { if n == 0 { 0 } else { r1(n - 1) } } fn r1(n) { if n == 0 { 1 } else { r2(n - 1) } } \
     fn r2(n) { if n == 0 { 2 } else { r3(n - 1) } } fn r3(n) { if n == 0 { 3 } else { r4(n - 1) } } \
     fn r4(n) { if n == 0 { 4 } else { r0(n - 1) } } r0(0) + r4(0) + r4(0) + r4(0) + r4(0)",
    "fn a(n, x) { if n == 0 { x / 2 + x / 3 + x % 4 + x / 5 + x % 6 + x / 7 } else { b(n - 1, x) } } \
     fn b(n, x) { if n == 0 { x % 2 + x / 4 + x % 5 + x / 6 + x % 7 } else { a(n - 1, x) } } a(1, 30) + b(1, 30)",
    "fn a(n, x) { if n == 0 { x * 2 + x * 3 + x * 4 + x * 5 + x * 6 + x * 7 + x * 8 + x * 9 + x * 10 } \
     else { b(n - 1, x) } } fn b(n, x) { if n == 0 { x * 2 + x * 3 + x * 4 + x * 5 + x * 6 + x * 7 + x * 8 + x * 9 } \
     else { a(n - 1, x) } } a(1, 1) + b(1, 0)",
    "fn h(x) { if x > 9 { h(x - 1) } else { x } } fn a(n) { if n == 0 { 0 } else { b(n - 1) } } \
     fn b(n) { if n == 0 { h(1) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) } else { a(n - 1) } } a(0) + b(0)",
    "fn h(x) { if x > 9 { h(x - 1) } else { x } } fn a(n) { if n == 0 { 0 } else { b(n - 1) } } \
     fn b(n) { if n == 0 { h(1) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + \
     h(0) + h(0) + h(0) } else { a(n - 1) } } a(0) + b(0) + b(0) + b(0)",
    "fn f(a: Nat, b) { let mut x = a; x = x + b; let y = x + b; y } f(3, 4)",
    "fn f(a: Nat, b) { if a > 2 { f(a - 1, b) } else { (a + b) * (b + a) } } f(3, 1)",
    "fn f(a: Nat, b) { if a > 6 { f(a - 1, b) } else { let x = a - b; let y = b - a; x * 10 + y } } f(7, 2)",
    "fn bump(x: Nat) { if x > 9 { bump(x - 1) } else { let a = x + 1; let b = x + 1; a + b } } \
     fn step(n) { if n > 3 { step(n - 1) } else { bump(n * 2) } } step(4)",
    "fn f(x: Nat, y) { if x > 5 { f(x - 1, y) } else { let a = x > y; let b = x < y; let c = x >= y; let d = x <= y; \
     (if a { 1 } else { 0 }) + (if b { 2 } else { 0 }) + (if c { 4 } else { 0 }) + (if d { 8 } else { 0 }) } } f(6, 9)",
];

/// A copy of `three_way_oracle.rs`'s `TAIL_CALL_CSE_FAULT_DEMOS`.
const TAIL_CALL_CSE_FAULT_DEMOS: &[&str] = &[
    "fn f(a, b) { let x = a / b; let y = a / b; x + y } f(1, 0)",
    "fn f(a: Nat, b) { let x = a / b; let y = a / b; x + y } f(1, 0)",
    "fn a(n, xs) { if n == 0 { head(xs) } else { b(n - 1, xs) } } \
     fn b(n, xs) { if n == 0 { 1 / n } else { a(n - 1, xs) } } a(2, [5]) + b(1, nil) + 7 / 0",
];

/// How an optimized list's entries are read.
#[derive(Clone, Copy)]
enum Read {
    Rxt,
    C,
    /// rxML, in both currying modes.
    Ml,
    RxtStem,
    MlStem,
}

/// Every list this file runs, `OPTIMIZE_DEMOS` first; `every_list_is_run_optimized` keeps it whole.
const OPTIMIZED: &[(&str, &[&str], Read)] = &[
    ("OPTIMIZE_DEMOS", OPTIMIZE_DEMOS, Read::Rxt),
    ("OPTIMIZE_FAULT_DEMOS", OPTIMIZE_FAULT_DEMOS, Read::Rxt),
    ("CONST_FOLD_DEMOS", CONST_FOLD_DEMOS, Read::Rxt),
    ("CONST_FOLD_FAULT_DEMOS", CONST_FOLD_FAULT_DEMOS, Read::Rxt),
    ("TAIL_CALL_CSE_DEMOS", TAIL_CALL_CSE_DEMOS, Read::Rxt),
    ("TAIL_CALL_CSE_FAULT_DEMOS", TAIL_CALL_CSE_FAULT_DEMOS, Read::Rxt),
    ("LIVE_LOC_FRAME_DEMOS", LIVE_LOC_FRAME_DEMOS, Read::Rxt),
    ("EXAMPLE_DEMOS", EXAMPLE_DEMOS, Read::RxtStem),
    ("CASES", CASES, Read::Rxt),
    ("FOR_RANGE_DEMOS", FOR_RANGE_DEMOS, Read::Rxt),
    ("DIV_MOD_DEMOS", DIV_MOD_DEMOS, Read::Rxt),
    ("DIV_MOD_FAULT_DEMOS", DIV_MOD_FAULT_DEMOS, Read::Rxt),
    ("FUNCTION_RESULT_CASES", FUNCTION_RESULT_CASES, Read::Rxt),
    ("STRING_DEMOS", STRING_DEMOS, Read::Rxt),
    ("TUPLE_DEMOS", TUPLE_DEMOS, Read::Rxt),
    ("MATCH_DEMOS", MATCH_DEMOS, Read::Rxt),
    ("MATCH_FAULT_DEMOS", MATCH_FAULT_DEMOS, Read::Rxt),
    ("BOOL_OP_DEMOS", BOOL_OP_DEMOS, Read::Rxt),
    ("CAPTURE_DEMOS", CAPTURE_DEMOS, Read::Rxt),
    ("CAPTURE_FAULT_DEMOS", CAPTURE_FAULT_DEMOS, Read::Rxt),
    ("CAPTURE_TM_ONLY_DEMOS", CAPTURE_TM_ONLY_DEMOS, Read::Rxt),
    ("CAPTURE_BOX_DEMOS", CAPTURE_BOX_DEMOS, Read::Rxt),
    ("CAPTURE_REFUSED_DEMOS", CAPTURE_REFUSED_DEMOS, Read::Rxt),
    ("CAPTURE_LITERAL_DEMOS", CAPTURE_LITERAL_DEMOS, Read::Rxt),
    ("ROOT_LET_AND_HO_CYCLE_DEMOS", ROOT_LET_AND_HO_CYCLE_DEMOS, Read::Rxt),
    ("ROOT_LET_WIDE_DEMOS", ROOT_LET_WIDE_DEMOS, Read::Rxt),
    ("ROOT_LET_MUT_DEMOS", ROOT_LET_MUT_DEMOS, Read::Rxt),
    ("MUTABLE_TM_ONLY_DEMOS", MUTABLE_TM_ONLY_DEMOS, Read::Rxt),
    ("MUTABLE_DEMOS", MUTABLE_DEMOS, Read::Rxt),
    ("TYPE_ANNOTATION_DEMOS", TYPE_ANNOTATION_DEMOS, Read::Rxt),
    ("TYPE_ANNOTATION_FAULT_DEMOS", TYPE_ANNOTATION_FAULT_DEMOS, Read::Rxt),
    ("TYPE_ALIAS_DEMOS", TYPE_ALIAS_DEMOS, Read::Rxt),
    ("TYPE_ALIAS_WIDE_DEMOS", TYPE_ALIAS_WIDE_DEMOS, Read::Rxt),
    ("EXIT_DEMOS", EXIT_DEMOS, Read::Rxt),
    ("EXIT_FAULT_DEMOS", EXIT_FAULT_DEMOS, Read::Rxt),
    ("LABEL_DEMOS", LABEL_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_DEMOS", LOOP_VALUE_EXIT_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_WIDE_DEMOS", LOOP_VALUE_EXIT_WIDE_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS", LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_FAULT_DEMOS", LOOP_VALUE_EXIT_FAULT_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_FREE_FAULT_DEMOS", LOOP_VALUE_EXIT_FREE_FAULT_DEMOS, Read::Rxt),
    ("LOOP_SUGAR_DEMOS", LOOP_SUGAR_DEMOS, Read::Rxt),
    ("LOOP_SUGAR_TM_ONLY_DEMOS", LOOP_SUGAR_TM_ONLY_DEMOS, Read::Rxt),
    ("LOOP_SUGAR_FAULT_DEMOS", LOOP_SUGAR_FAULT_DEMOS, Read::Rxt),
    ("LAMBDA_UNREAD_FAULT_DEMOS", LAMBDA_UNREAD_FAULT_DEMOS, Read::Rxt),
    ("ML_UNREAD_FAULT_DEMOS", ML_UNREAD_FAULT_DEMOS, Read::Ml),
    ("C_UNREAD_FAULT_DEMOS", C_UNREAD_FAULT_DEMOS, Read::C),
    ("EXIT_BEFORE_UNREAD_FAULT_DEMOS", EXIT_BEFORE_UNREAD_FAULT_DEMOS, Read::Rxt),
    ("LOOP_SUGAR_WIDE_DEMOS", LOOP_SUGAR_WIDE_DEMOS, Read::Rxt),
    ("STDLIB_DEMOS", STDLIB_DEMOS, Read::Rxt),
    ("STDLIB_FAULT_DEMOS", STDLIB_FAULT_DEMOS, Read::Rxt),
    ("PANIC_DEMOS", PANIC_DEMOS, Read::Rxt),
    ("PANIC_FAULT_DEMOS", PANIC_FAULT_DEMOS, Read::Rxt),
    ("ROOT_FN_DEMOS", ROOT_FN_DEMOS, Read::Rxt),
    ("ROOT_FN_FAULT_DEMOS", ROOT_FN_FAULT_DEMOS, Read::Rxt),
    ("ROOT_FN_TM_ONLY_DEMOS", ROOT_FN_TM_ONLY_DEMOS, Read::Rxt),
    ("ROOT_FN_UNIT_DEMOS", ROOT_FN_UNIT_DEMOS, Read::Rxt),
    ("ENUM_DEMOS", ENUM_DEMOS, Read::Rxt),
    ("ENUM_FAULT_DEMOS", ENUM_FAULT_DEMOS, Read::Rxt),
    ("MATCH_ENUM_DEMOS", MATCH_ENUM_DEMOS, Read::Rxt),
    ("MATCH_ENUM_WIDE_DEMOS", MATCH_ENUM_WIDE_DEMOS, Read::Rxt),
    ("MATCH_ENUM_UNARY_CAPPED_DEMOS", MATCH_ENUM_UNARY_CAPPED_DEMOS, Read::Rxt),
    ("MATCH_ENUM_FAULT_DEMOS", MATCH_ENUM_FAULT_DEMOS, Read::Rxt),
    ("STRUCT_PATTERN_DEMOS", STRUCT_PATTERN_DEMOS, Read::Rxt),
    ("STRUCT_PATTERN_WIDE_DEMOS", STRUCT_PATTERN_WIDE_DEMOS, Read::Rxt),
    ("STRUCT_PATTERN_FAULT_DEMOS", STRUCT_PATTERN_FAULT_DEMOS, Read::Rxt),
    ("STRUCT_PATTERN_FAULT_REWRITES", STRUCT_PATTERN_FAULT_REWRITES, Read::Rxt),
    ("AT_AND_RANGE_PATTERN_DEMOS", AT_AND_RANGE_PATTERN_DEMOS, Read::Rxt),
    ("AT_AND_RANGE_PATTERN_WIDE_DEMOS", AT_AND_RANGE_PATTERN_WIDE_DEMOS, Read::Rxt),
    ("AT_AND_RANGE_PATTERN_FAULT_DEMOS", AT_AND_RANGE_PATTERN_FAULT_DEMOS, Read::Rxt),
    ("LET_ELSE_DEMOS", LET_ELSE_DEMOS, Read::Rxt),
    ("LET_ELSE_LETTER_DEMOS", LET_ELSE_LETTER_DEMOS, Read::Rxt),
    ("LET_ELSE_FAULT_DEMOS", LET_ELSE_FAULT_DEMOS, Read::Rxt),
    ("RECORD_DEMOS", RECORD_DEMOS, Read::Rxt),
    ("RECORD_FAULT_DEMOS", RECORD_FAULT_DEMOS, Read::Rxt),
    ("C_DEMOS", C_DEMOS, Read::C),
    ("C_FAULT_DEMOS", C_FAULT_DEMOS, Read::C),
    ("C_DISCARDED_STEP_FAULT_DEMOS", C_DISCARDED_STEP_FAULT_DEMOS, Read::C),
    ("C_FOR_INITIALIZER_FAULT_DEMOS", C_FOR_INITIALIZER_FAULT_DEMOS, Read::C),
    ("C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS", C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS, Read::C),
    ("C_STRUCT_DEMOS", C_STRUCT_DEMOS, Read::C),
    ("C_STRUCT_FAULT_DEMOS", C_STRUCT_FAULT_DEMOS, Read::C),
    ("ML_DEMOS", ML_DEMOS, Read::Ml),
    ("ML_EXAMPLES", ML_EXAMPLES, Read::MlStem),
    ("ML_TM_CAPPED", ML_TM_CAPPED, Read::MlStem),
    ("ML_CURRYING_DEMOS", ML_CURRYING_DEMOS, Read::Ml),
    ("ML_VARIANT_DEMOS", ML_VARIANT_DEMOS, Read::Ml),
    ("STRING_OP_DEMOS", STRING_OP_DEMOS, Read::Rxt),
    ("STRING_OP_STRICT_DEMOS", STRING_OP_STRICT_DEMOS, Read::Rxt),
    ("STRING_OP_LAMBDA_REFUSED_DEMOS", STRING_OP_LAMBDA_REFUSED_DEMOS, Read::Rxt),
    ("STRING_OP_FAULT_DEMOS", STRING_OP_FAULT_DEMOS, Read::Rxt),
    ("STRING_OP_WIDE_DEMOS", STRING_OP_WIDE_DEMOS, Read::Rxt),
    ("LIFT_DEMOS", LIFT_DEMOS, Read::Rxt),
    ("LIFT_ML_DEMOS", LIFT_ML_DEMOS, Read::Ml),
    ("LIFT_TM_ONLY_DEMOS", LIFT_TM_ONLY_DEMOS, Read::Rxt),
    ("LIFT_FAULT_DEMOS", LIFT_FAULT_DEMOS, Read::Rxt),
    ("KNOWN_CLOSURE_DEMOS", KNOWN_CLOSURE_DEMOS, Read::Rxt),
    ("KNOWN_CLOSURE_ML_DEMOS", KNOWN_CLOSURE_ML_DEMOS, Read::Ml),
    ("KNOWN_CLOSURE_ML_UNARY_CAPPED_DEMOS", KNOWN_CLOSURE_ML_UNARY_CAPPED_DEMOS, Read::Ml),
    ("KNOWN_CLOSURE_TM_ONLY_DEMOS", KNOWN_CLOSURE_TM_ONLY_DEMOS, Read::Rxt),
    ("KNOWN_CLOSURE_FAULT_DEMOS", KNOWN_CLOSURE_FAULT_DEMOS, Read::Rxt),
    ("INLINE_DEMOS", INLINE_DEMOS, Read::Rxt),
    ("INLINE_TM_ONLY_DEMOS", INLINE_TM_ONLY_DEMOS, Read::Rxt),
    ("INLINE_FAULT_DEMOS", INLINE_FAULT_DEMOS, Read::Rxt),
    ("NAMED_EQUALITY_DEMOS", NAMED_EQUALITY_DEMOS, Read::Rxt),
    ("ML_NAMED_EQUALITY_DEMOS", ML_NAMED_EQUALITY_DEMOS, Read::Ml),
    ("NAMED_EQUALITY_TM_ONLY_DEMOS", NAMED_EQUALITY_TM_ONLY_DEMOS, Read::Rxt),
    ("NAMED_EQUALITY_FAULT_DEMOS", NAMED_EQUALITY_FAULT_DEMOS, Read::Rxt),
    ("NAMED_EQUALITY_SKIPPED_FAULTS", NAMED_EQUALITY_SKIPPED_FAULTS, Read::Rxt),
    ("OPTION_DEMOS", OPTION_DEMOS, Read::Rxt),
    ("OPTION_LAMBDA_CAPPED_DEMOS", OPTION_LAMBDA_CAPPED_DEMOS, Read::Rxt),
    ("OPTION_NESTED_CLOSURE_DEMOS", OPTION_NESTED_CLOSURE_DEMOS, Read::Rxt),
    ("OPTION_FAULT_DEMOS", OPTION_FAULT_DEMOS, Read::Rxt),
    ("LIST_METHOD_DEMOS", LIST_METHOD_DEMOS, Read::Rxt),
    ("LIST_METHOD_CAPPED_DEMOS", LIST_METHOD_CAPPED_DEMOS, Read::Rxt),
    ("LIST_METHOD_LETTER_DEMOS", LIST_METHOD_LETTER_DEMOS, Read::Rxt),
    ("STRING_METHOD_DEMOS", STRING_METHOD_DEMOS, Read::Rxt),
    ("STRING_METHOD_LETTER_DEMOS", STRING_METHOD_LETTER_DEMOS, Read::Rxt),
    ("STRING_METHOD_LAMBDA_CAPPED_DEMOS", STRING_METHOD_LAMBDA_CAPPED_DEMOS, Read::Rxt),
    ("STRING_METHOD_UNARY_CAPPED_DEMOS", STRING_METHOD_UNARY_CAPPED_DEMOS, Read::Rxt),
    ("LAMBDA_LOOP_DEMOS", LAMBDA_LOOP_DEMOS, Read::Rxt),
    ("ML_EVERYDAY_DEMOS", ML_EVERYDAY_DEMOS, Read::Ml),
    ("ML_EVERYDAY_UNARY_STOPS", ML_EVERYDAY_UNARY_STOPS, Read::Ml),
    ("ML_EVERYDAY_FAULT_DEMOS", ML_EVERYDAY_FAULT_DEMOS, Read::Ml),
    ("ML_RECORD_DEMOS", ML_RECORD_DEMOS, Read::Ml),
    ("ML_RECORD_FAULT_DEMOS", ML_RECORD_FAULT_DEMOS, Read::Ml),
    ("ML_LIBRARY_DEMOS", ML_LIBRARY_DEMOS, Read::Ml),
    ("ML_LIBRARY_UNARY_CAPPED_DEMOS", ML_LIBRARY_UNARY_CAPPED_DEMOS, Read::Ml),
    ("ML_LIBRARY_TM_CAPPED_DEMOS", ML_LIBRARY_TM_CAPPED_DEMOS, Read::Ml),
    ("ML_LIBRARY_PARTIAL_CLOSURE_DEMOS", ML_LIBRARY_PARTIAL_CLOSURE_DEMOS, Read::Ml),
    ("ML_LIBRARY_FOLD_RECURSION_DEMOS", ML_LIBRARY_FOLD_RECURSION_DEMOS, Read::Ml),
    ("ML_LIBRARY_FAULT_DEMOS", ML_LIBRARY_FAULT_DEMOS, Read::Ml),
    ("ML_OPTION_PIPE_AS_DEMOS", ML_OPTION_PIPE_AS_DEMOS, Read::Ml),
    ("ML_OPTION_PIPE_AS_UNARY_CAPPED_DEMOS", ML_OPTION_PIPE_AS_UNARY_CAPPED_DEMOS, Read::Ml),
    ("ML_OPTION_PIPE_AS_LETTER_DEMOS", ML_OPTION_PIPE_AS_LETTER_DEMOS, Read::Ml),
    ("ML_OPTION_PIPE_AS_FAULT_DEMOS", ML_OPTION_PIPE_AS_FAULT_DEMOS, Read::Ml),
    ("ML_RECORD_PATTERN_DEMOS", ML_RECORD_PATTERN_DEMOS, Read::Ml),
    ("ML_ABBREVIATION_DEMOS", ML_ABBREVIATION_DEMOS, Read::Ml),
    ("ML_ANNOTATED_DEMOS", ML_ANNOTATED_DEMOS, Read::Ml),
    ("ML_RECORD_PATTERN_FAULT_DEMOS", ML_RECORD_PATTERN_FAULT_DEMOS, Read::Ml),
    ("C_EVERYDAY_DEMOS", C_EVERYDAY_DEMOS, Read::C),
    ("C_LETTER_DEMOS", C_LETTER_DEMOS, Read::C),
    ("C_LAMBDA_REFUSED_DEMOS", C_LAMBDA_REFUSED_DEMOS, Read::C),
    ("C_EVERYDAY_FAULT_DEMOS", C_EVERYDAY_FAULT_DEMOS, Read::C),
    ("C_TYPEDEF_STDLIB_DEMOS", C_TYPEDEF_STDLIB_DEMOS, Read::C),
    ("C_TYPEDEF_STDLIB_LETTER_DEMOS", C_TYPEDEF_STDLIB_LETTER_DEMOS, Read::C),
    ("C_TYPEDEF_STDLIB_FAULT_DEMOS", C_TYPEDEF_STDLIB_FAULT_DEMOS, Read::C),
];

/// The optimized program of every entry of `OPTIMIZED` that lowers, rxML in both modes, with its text
/// and whether it differs from the as-built lowering.
fn optimized_programs() -> Vec<(String, Program, bool)> {
    let mut out = Vec::new();
    for &(_, entries, read) in OPTIMIZED {
        for entry in entries {
            let (language, src) = match read {
                Read::Rxt => (Language::Redextape, (*entry).to_owned()),
                Read::C => (Language::C, (*entry).to_owned()),
                Read::Ml => (Language::Ml, (*entry).to_owned()),
                Read::RxtStem => {
                    let path = format!("{}/../../web/src/examples/{entry}.rxt", env!("CARGO_MANIFEST_DIR"));
                    (Language::Redextape, std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}")))
                }
                Read::MlStem => (Language::Ml, ml_example(entry)),
            };
            let modes = if language == Language::Ml {
                Currying::ALL.map(|currying| Options { currying }).to_vec()
            } else {
                vec![Options::default()]
            };
            for options in modes {
                let (prog, ds) = language.parse_with(&src, redextape_core::language::ParseFor::Run, options);
                assert!(ds.is_empty(), "parse errors for `{src}`: {ds:?}");
                let core = desugar(&prog.unwrap());
                if let Ok(optimized) = lower_program_as(&core, RxmForm::Optimized) {
                    let changed = lower_program(&core).as_ref() != Ok(&optimized);
                    out.push((src.clone(), optimized, changed));
                }
            }
        }
    }
    out
}

/// `OPTIMIZED` names every `&[&str]` constant in this file, save `MUTUAL_TAIL_CALL_DEMOS`, which runs past the
/// stack cap and so only where its own test runs it.
#[test]
fn every_list_is_run_optimized() {
    let own = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/llvm_oracle.rs")).unwrap();
    let mut declared: Vec<&str> = own
        .lines()
        .filter_map(|line| line.strip_prefix("const "))
        .filter_map(|rest| rest.split_once(": &[&str]"))
        .map(|(name, _)| name)
        .filter(|&name| name != "MUTUAL_TAIL_CALL_DEMOS")
        .collect();
    declared.sort_unstable();
    let mut run: Vec<&str> = OPTIMIZED.iter().map(|row| row.0).collect();
    run.sort_unstable();
    assert_eq!(run, declared);
}

/// Panics unless `native` and `rxm` ended alike: the same raw result word and heap, the same fault
/// text, or both at a cap.
fn assert_ends_alike(native: &NativeRun, rxm: &RxmRun, label: &str) {
    match (native, rxm) {
        (NativeRun::Ran(n), RxmRun::Ran(r)) => assert_eq!(n, r, "{label}: result word or heap differ"),
        (NativeRun::Fault(n), RxmRun::Fault(r)) => assert_eq!(n, r, "{label}: fault text differs"),
        (NativeRun::HitCap, RxmRun::HitCap) => {}
        (n, r) => panic!("{label}: native ended {n:?}, rxm {r:?}"),
    }
}

/// LLVM runs every list's optimized program as `run_rxm` does at every level, raw result and heap
/// included: a native callee's `Loc`s start at zero, and a function's arity is the `Arg`s it reads. The
/// pass changes every `OPTIMIZE_DEMOS` program, as `native_oracle.rs` checks too.
#[test]
fn optimized_llvm_matches_rxm_at_every_level() {
    for src in OPTIMIZE_DEMOS {
        let core = core_of(src);
        let built = lower_program(&core).unwrap();
        assert_ne!(lower_program_as(&core, RxmForm::Optimized).unwrap(), built, "the pass left `{src}` as built");
    }
    let mut changed = 0;
    for (src, prog, differed) in optimized_programs() {
        changed += usize::from(differed);
        let rxm = run_rxm(&prog, DEFAULT_CAPS);
        for opt in OPT_LEVELS {
            let native = llvm::compile_and_run(&prog, DEFAULT_CAPS, opt);
            assert_ends_alike(&native, &rxm, &format!("{src} at {opt:?}"));
        }
    }
    assert!(changed > 50, "only {changed} programs changed optimized");
}

/// A sum past `u64::MAX` folds, optimized, to an `li` of `u64::MAX`, the word LLVM at every level and
/// `run_rxm` both saturate the sum to as built.
#[test]
fn an_optimized_saturating_sum_matches_rxm_at_every_level() {
    let src = "let a: Nat = 18446744073709551615; a + 1";
    let prog = lower_program_as(&core_of(src), RxmForm::Optimized).unwrap();
    assert_eq!(prog.code, [Instr::Li(Reg::Rr, u64::MAX), Instr::Halt]);
    let rxm = run_rxm(&prog, DEFAULT_CAPS);
    let RxmRun::Ran(outcome) = &rxm else { panic!("{src} gave no value on rxm") };
    assert_eq!(decode_rxm_ty_opaque(outcome, &Ty::Nat), Some(Value::Nat(u64::MAX)));
    for opt in OPT_LEVELS {
        assert_ends_alike(&llvm::compile_and_run(&prog, DEFAULT_CAPS, opt), &rxm, &format!("{src} at {opt:?}"));
    }
}

/// A self tail call no longer grows the stack, so a loop past the stack cap runs optimized at every
/// level; one that never ends caps in both forms.
#[test]
fn optimized_self_tail_calls_run_past_the_stack_cap_on_llvm() {
    let go = core_of("fn go(n, acc) { if n == 0 { acc } else { go(n - 1, acc + 1) } } go(150000, 0)");
    let spin = core_of("fn spin(n) { spin(n) } spin(0)");
    for opt in OPT_LEVELS {
        let run = |core, form| {
            redextape_native::llvm::compile_and_run(&lower_program_as(core, form).unwrap(), DEFAULT_CAPS, opt)
        };
        assert!(matches!(run(&go, RxmForm::AsBuilt), NativeRun::HitCap), "{opt:?}");
        let NativeRun::Ran(outcome) = run(&go, RxmForm::Optimized) else {
            panic!("{opt:?}: the optimized loop gave no value")
        };
        assert_eq!(decode_rxm_ty_opaque(&outcome, &Ty::Nat), Some(Value::Nat(150_000)), "{opt:?}");
        for form in [RxmForm::AsBuilt, RxmForm::Optimized] {
            assert!(matches!(run(&spin, form), NativeRun::HitCap), "{opt:?} {form:?}");
        }
    }
}

/// Functions that tail-call each other no longer grow the stack, so a run past the stack cap ends
/// optimized at every level, whether the cycle has one way in or is called at two of its functions; a
/// cycle that never ends caps in both forms.
#[test]
fn optimized_mutual_tail_calls_run_past_the_stack_cap_on_llvm() {
    for (src, form, want) in mutual_tail_call_cases() {
        let prog = lower_program_as(&core_of(src), form).unwrap();
        for opt in OPT_LEVELS {
            let got = redextape_native::llvm::compile_and_run(&prog, DEFAULT_CAPS, opt);
            match want {
                Some(want) => {
                    let NativeRun::Ran(outcome) = got else { panic!("{src} ({form:?}) at {opt:?} gave {got:?}") };
                    let value = decode_rxm_ty_opaque(&outcome, &Ty::Bool);
                    assert_eq!(value, Some(Value::Bool(want)), "{src} ({form:?}) at {opt:?}");
                }
                None => assert!(matches!(got, NativeRun::HitCap), "{src} ({form:?}) at {opt:?} gave {got:?}"),
            }
        }
    }
}

/// A copy of `three_way_oracle.rs`'s `MUTUAL_TAIL_CALL_DEMOS`, kept equal to it by that file's
/// `tail_call_cse_demos_stay_synced_with_every_copy`.
const MUTUAL_TAIL_CALL_DEMOS: &[&str] = &[
    "fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } } \
     fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } } is_even(150000)",
    "fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } } \
     fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } } is_even(150000) && is_odd(150001)",
    "fn a(n) { b(n) } fn b(n) { a(n) } a(0)",
];

/// The programs of `three_way_oracle.rs`'s `optimized_mutual_tail_calls_run_past_the_stack_cap_on_rxm`,
/// each in each form with the `bool` it gives, `None` where it caps.
fn mutual_tail_call_cases() -> Vec<(&'static str, RxmForm, Option<bool>)> {
    let mut out = Vec::new();
    for (k, &src) in MUTUAL_TAIL_CALL_DEMOS.iter().enumerate() {
        // The last never ends.
        let ends = k + 1 < MUTUAL_TAIL_CALL_DEMOS.len();
        out.push((src, RxmForm::AsBuilt, None));
        out.push((src, RxmForm::Optimized, ends.then_some(true)));
    }
    out
}

/// A copy of `three_way_oracle.rs`'s `LIVE_LOC_FRAME_DEMOS`, kept equal to it by that file's
/// `live_loc_frame_demos_stay_synced_with_every_copy`: programs whose call sites keep few locals live
/// across the call, run as built here and optimized by `optimized_llvm_matches_rxm_at_every_level`.
const LIVE_LOC_FRAME_DEMOS: &[&str] = &[
    "fn f(x) { x + 1 } fn g(a, b, c) { let t = a + b + c; f(t) } g(1, 2, 3)",
    "fn leaf(n) { n * 2 } fn work(n) { let a = n + 1; let b = a + 2; let c = b + 3; let r = leaf(c); r + a } work(4)",
    "fn fib(n) { if n <= 1 { n } else { fib(n - 1) + fib(n - 2) } } fib(7)",
    "fn f(x) { x + 1 } let a = f(1); let b = f(2); let c = f(3); a * 100 + b * 10 + c",
    "fn id(x) { x } fn deep(n) { if n == 0 { 0 } else { let k = n + 1; id(deep(n - 1) + k) } } deep(5)",
    "fn f(x) { if x > 9 { f(x - 1) } else { x + 1 } } \
     fn g(a, b, c) { if a > 1 { g(a - 1, b, c) } else { let t = a + b + c; f(t) + 1 } } g(1, 2, 3)",
    "fn leaf(n) { if n > 30 { leaf(n - 1) } else { n * 2 } } \
     fn work(n) { if n > 4 { work(n - 1) } else { \
     let a = n + 1; let b = a + 2; let c = b + 3; let r = leaf(c); r + a } } work(4)",
    "fn f(x) { if x > 9 { f(x - 1) } else { x + 1 } } let a = f(1); let b = f(2); let c = f(3); a * 100 + b * 10 + c",
];

#[test]
fn reference_cranelift_llvm_agree_on_live_loc_frames() {
    for src in LIVE_LOC_FRAME_DEMOS {
        assert_cross_backend_agree(src);
    }
}

/// Copies of `three_way_oracle.rs`'s four known-closure lists, kept equal to them by that file's
/// `known_closure_demos_stay_synced_with_every_copy`: programs whose closures are known where they are
/// called, run as built here and optimized by `optimized_llvm_matches_rxm_at_every_level`.
const KNOWN_CLOSURE_DEMOS: &[&str] = &[
    "let n = 2; let f = |x| x + n; let n = 10; f(1) + n",
    "fn run(f) { f(1) } run(|x| x + 1)",
    "fn f(n) { fn add(x) { x + n } [1, 2].map(add).sum() } f(3)",
    "fn compose(f, g) { |x| f(g(x)) } compose(compose(|x| x + 1, |x| x * 2), |x| x + 3)(4)",
    "fn ap(f, x) { f(x) } fn go(f, n) { ap(|y| f(y) + n, 1) } let a = 1; let b = 2; go(|x| x * a + b, 5)",
    "fn go(n, f) { if n == 0 { f(0) } else { go(n - 1, f) } } let a = 1; let b = 2; let c = 3; let d = 4; let e = 5; \
     go(12, |x| x + a + b + c + d + e)",
    "fn ap(f, x) { f(x) } fn inc(x) { x + 1 } let fs = [inc, |x| x * 2]; \
     if fs.map(|f| f(3)).sum() == 10 { head(fs)(1) } else { ap(inc, 5) }",
    "fn f(g, n) { if n == 0 { g(0) } else { f(|x| g(x) + 1, n - 1) } } f(|x| x, 6) + [1, 2].map(|x| x + 1).sum()",
    "fn ap(f, x) { f(x) } let a = 1; let b = 2; let f = |x| x + a + b; ap(f, ap(f, ap(f, ap(f, 0))))",
    "fn go(n, a, b, c, d) { if n == 0 { a(b(c(d(0)))) } else { go(n - 1, b, c, d, a) + go(n - 1, b, a, c, d) } } \
     go(1, |x| x + 1, |x| x * 2, |x| x + 3, |x| x)",
];

/// See `KNOWN_CLOSURE_DEMOS`; rxML, run in both currying modes.
const KNOWN_CLOSURE_ML_DEMOS: &[&str] = &["let add3 a b c = a + b + c let rec map f xs = match xs with \
     | [] -> [] | x :: rest -> f x :: map f rest let main = map (add3 (1 + 1) 2) [1; 2]"];

/// See `KNOWN_CLOSURE_DEMOS`; rxML, run in both currying modes.
const KNOWN_CLOSURE_ML_UNARY_CAPPED_DEMOS: &[&str] = &["let inc x = x + 1 let ap f x = f x let rec go n f x = \
     if n = 0 then f x else go (n - 1) f (f x) let main = ap (if 1 = 1 then go 2 inc else inc) (go 0 inc 0)"];

/// See `KNOWN_CLOSURE_DEMOS`; λ refuses it.
const KNOWN_CLOSURE_TM_ONLY_DEMOS: &[&str] = &["fn adder(k) { |x| x + k } fn go(a, f, b) { f(a) * 2 + b } \
     let mut n = 1; go({ n = n + 1; n }, adder({ n = n * 5; n }), { n = n + 3; n })"];

/// See `KNOWN_CLOSURE_DEMOS`; it faults.
const KNOWN_CLOSURE_FAULT_DEMOS: &[&str] = &["fn k(a) { |x| x } fn ap(f, x) { f(x) } ap(k(1 / 0), 3)"];

#[test]
fn reference_cranelift_llvm_agree_on_known_closures() {
    for src in KNOWN_CLOSURE_DEMOS.iter().chain(KNOWN_CLOSURE_TM_ONLY_DEMOS) {
        assert_cross_backend_agree(src);
    }
    for currying in Currying::ALL {
        for src in KNOWN_CLOSURE_ML_DEMOS.iter().chain(KNOWN_CLOSURE_ML_UNARY_CAPPED_DEMOS) {
            assert_cross_backend_agree_with(Language::Ml, Options { currying }, src);
        }
    }
    for src in KNOWN_CLOSURE_FAULT_DEMOS {
        let Err(RunError::Runtime(fault)) = run(src) else { panic!("the reference must fault on `{src}`") };
        let core = core_of(src);
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
        }
    }
}

/// Copies of `three_way_oracle.rs`'s three inline lists, kept equal to them by that file's
/// `inline_demos_stay_synced_with_every_copy`: small direct calls the optimized form replaces with the
/// callee's body, run as built here and optimized through `OPTIMIZED`.
const INLINE_DEMOS: &[&str] = &[
    "fn sq(x) { x * x } fn sum_sq(a, b) { sq(a) + sq(b) } sum_sq(3, 4)",
    "fn inc(x) { x + 1 } fn dbl(x) { x * 2 } dbl(inc(dbl(3)))",
    "fn add(a, b) { a + b } [1, 2, 3].map(|x| add(x, 1)).sum()",
    "fn k(a, b) { a } k(1, 2) + k(3, 4)",
    "fn f(x) { let y = x + 1; y * y } f(2) + f(3)",
];

/// See `INLINE_DEMOS`; λ refuses these.
const INLINE_TM_ONLY_DEMOS: &[&str] = &[
    "fn sq(x) { x * x } let mut n = 1; sq({ n = n + 1; n }) * 10 + n",
    "fn swap_sub(a, b) { b - a } let mut n = 1; swap_sub(n, { n = n + 5; n })",
    "fn k(a, b) { a } let mut n = 1; let r = k(10, { n = n + 4; n }); r + n",
];

/// See `INLINE_DEMOS`; these fault.
const INLINE_FAULT_DEMOS: &[&str] = &["fn k(a, b) { a } k(1, 1 / 0)", "fn second(a, b) { b } second(head(nil), 1 / 0)"];

#[test]
fn reference_cranelift_llvm_agree_on_inlined_calls() {
    for src in INLINE_DEMOS.iter().chain(INLINE_TM_ONLY_DEMOS) {
        assert_cross_backend_agree(src);
    }
    for src in INLINE_FAULT_DEMOS {
        let Err(RunError::Runtime(fault)) = run(src) else { panic!("the reference must fault on `{src}`") };
        let core = core_of(src);
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
        }
    }
}

/// `==` and `!=` on enums and structs. Copies of `redextape-core`'s `three_way_oracle.rs`
/// `NAMED_EQUALITY_DEMOS`, `ML_NAMED_EQUALITY_DEMOS`, `NAMED_EQUALITY_TM_ONLY_DEMOS`,
/// `NAMED_EQUALITY_FAULT_DEMOS` and `NAMED_EQUALITY_SKIPPED_FAULTS`, kept equal to them by that file's
/// `named_equality_demos_stay_synced_with_every_copy`. That file says which legs each list leaves out
/// and why.
const NAMED_EQUALITY_DEMOS: &[&str] = &[
    "enum E { A, B } [E::A == E::A, E::A == E::B, E::A != E::B]",
    "struct P { x: Nat, y: Bool } [P { x: 1, y: true } == P { y: true, x: 1 }, P { x: 1, y: true } == P { x: 1, y: false }]",
    "enum Option<T> { None, Some(T) } [Option::Some(1) == Option::Some(2), Option::Some(1) == Option::None, Option::None == Option::None]",
    "enum Option<T> { None, Some(T) } (Option::Some(true) == Option::Some(false), Option::Some(Option::Some(1)) == Option::Some(Option::Some(1)))",
    "struct T { v: Nat, kids: List<T> } let t = T { v: 1, kids: [T { v: 2, kids: [] }] }; let u = T { v: 1, kids: [T { v: 3, kids: [] }] }; [t == t, t == u, t != u]",
    "enum Even { Z, S(Odd) } enum Odd { S(Even) } let two = Even::S(Odd::S(Even::Z)); [two == two, two == Even::Z]",
    "enum Shape { Circle(Nat), Rect(Nat, Nat), Dot } let s = [Shape::Circle(1), Shape::Rect(1, 2), Shape::Dot]; s == [Shape::Circle(1), Shape::Rect(1, 3), Shape::Dot]",
    "enum V { One(Nat, Bool) } struct U {} [V::One(1, true) == V::One(1, false), U {} == U {}]",
    "enum Tagged<T> { A, B(Nat) } fn same<T>(a: Tagged<T>, b: Tagged<T>) { a == b } same(Tagged::B(1), Tagged::B(2))",
    "enum Option<T> { None, Some(T) } fn ap(g, x) { g(x) } ap(|o| o == Option::Some(1), Option::Some(1))",
    "enum Option<T> { None, Some(T) } match Option::Some(2) { o if o == Option::Some(2) => 1, _ => 0 }",
];

/// rxML's `=` and `<>` on a variant type, run in both currying modes.
const ML_NAMED_EQUALITY_DEMOS: &[&str] = &[
    "type 'a tree = Leaf | Node of 'a tree * 'a * 'a tree let t = Node (Leaf, 1, Leaf) let main = [t = t; t <> t; t = Leaf]",
];

/// λ refuses the nested-block mutation; both codegens run it.
const NAMED_EQUALITY_TM_ONLY_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } let mut n = 1; let b = { n = n * 2; Option::Some(n) } == { n = n + 1; Option::Some(2) }; (n, b)",
];

/// `llvm_and_cranelift_fault_alike_on_named_equality` compares their text.
const NAMED_EQUALITY_FAULT_DEMOS: &[&str] =
    &["enum Option<T> { None, Some(T) } Option::Some(head([])) == Option::Some(1)"];

/// λ alone skips the fault; both codegens fault as the reference does.
const NAMED_EQUALITY_SKIPPED_FAULTS: &[&str] =
    &["enum Option<T> { None, Some(T) } Option::Some(head([])) == Option::None"];

#[test]
fn reference_cranelift_llvm_agree_on_named_equality() {
    for src in NAMED_EQUALITY_DEMOS.iter().chain(NAMED_EQUALITY_TM_ONLY_DEMOS) {
        assert_cross_backend_agree(src);
    }
    for currying in Currying::ALL {
        for src in ML_NAMED_EQUALITY_DEMOS {
            assert_cross_backend_agree_with(Language::Ml, Options { currying }, src);
        }
    }
}

/// Each codegen at each level faults with Cranelift's text, as `llvm_faults_and_caps_match` checks the others.
#[test]
fn llvm_and_cranelift_fault_alike_on_named_equality() {
    for src in NAMED_EQUALITY_FAULT_DEMOS.iter().chain(NAMED_EQUALITY_SKIPPED_FAULTS) {
        let core = core_of(src);
        assert!(matches!(run(src), Err(RunError::Runtime(_))), "the reference must fault on `{src}`");
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            let NativeRun::Fault(cl_msg) = &cl else { panic!("cranelift {opt:?} `{src}`: {cl:?}") };
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            let NativeRun::Fault(llvm_msg) = &llvm else { panic!("llvm {opt:?} `{src}`: {llvm:?}") };
            assert_eq!(llvm_msg, cl_msg, "llvm {opt:?} vs cranelift {opt:?} fault message for `{src}`");
        }
    }
}

/// The library's `Option` and the new list methods. Copies of `redextape-core`'s `three_way_oracle.rs`
/// `OPTION_DEMOS`, `OPTION_LAMBDA_CAPPED_DEMOS`, `OPTION_NESTED_CLOSURE_DEMOS` and `OPTION_FAULT_DEMOS`, kept
/// equal to them by that file's `option_demos_stay_synced_with_every_copy`. λ caps on the second
/// list, which both codegens run, as they run the third.
const OPTION_DEMOS: &[&str] = &[
    "([4, 5, 6].take(2), [4, 5].take(9), [4, 5].take(0))",
    "([4, 5, 6].skip(2), [4, 5].skip(9))",
    "[[1], [], [2, 3]].concat()",
    "([3, 1, 4, 1, 5].sort(), [].sort())",
    "let xs = [4, 5, 6]; [xs.get(0), xs.get(2), xs.get(3)]",
    "[[4, 5].first(), [4, 5].last(), [].first(), [].last()]",
    "[[1, 5, 7].find(|x| x > 4), [1, 5].find(|x| x > 9)]",
    "([1, 0].any(|x| 4 / x > 3), [1, 0].find(|x| 4 / x > 3), [9, 0].all(|x| 4 / x > 3))",
    "let o = [4, 5].first(); (o.unwrap_or(9), o.is_some(), o.is_none())",
    "let o = [].first(); (o.unwrap_or(9), o.is_some(), o.is_none())",
    "[[1, 5].first().and_then(|x| Option::Some(x + 1)), [0, 5].get(1).and_then(|x| [7, 8].get(x))]",
    "let x: Option<Nat> = Option::None; x",
    "[1, 2].map(Option::Some)",
    "[[1], []].map(|xs| xs.first())",
    "let x = 5; [1, 5, 2].any(|y| y == x)",
    "enum Option<A> { None, Some(A) } [1, 5].find(|x| x > 4).unwrap_or(0)",
    "enum Option<T> { Some(T), None } ([1, 5].any(|x| x > 4), Option::Some(1))",
    "struct Option { x: Nat } ([3, 1].sort(), Option { x: 3 }.x)",
    "fn first(x) { x + 10 } fn skip(a) { a } fn reverse(x) { x } [4, 5, 6].get(1)",
    "fn insert(a, b) { 0 } ([3, 1, 2].sort(), insert(1, 2))",
    "Option::Some(1) == Option::None",
    "[[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12], [13, 14, 15, 16]].concat()",
];
const OPTION_LAMBDA_CAPPED_DEMOS: &[&str] = &["[1, 2, 3, 4, 5, 6, 7, 8].sort()"];
const OPTION_NESTED_CLOSURE_DEMOS: &[&str] = &["[[1, 2], [3]].map(|xs| xs.any(|x| x > 2))"];
const OPTION_FAULT_DEMOS: &[&str] = &["[1, 0].any(|x| 4 / x > 5)"];

#[test]
fn reference_cranelift_llvm_agree_on_option_and_the_new_list_methods() {
    for src in OPTION_DEMOS.iter().chain(OPTION_LAMBDA_CAPPED_DEMOS).chain(OPTION_NESTED_CLOSURE_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// Both codegens fault at every level, with the reference's words.
#[test]
fn cranelift_and_llvm_fault_on_an_option_fault_demo() {
    for src in OPTION_FAULT_DEMOS {
        let Err(RunError::Runtime(fault)) = run(src) else { panic!("the reference must fault on `{src}`") };
        let core = core_of(src);
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
            let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
        }
    }
}

/// Loops whose body tests what an earlier turn set. A copy of `redextape-core`'s `three_way_oracle.rs`
/// `LAMBDA_LOOP_DEMOS`, kept equal to it by that file's `lambda_loop_demos_stay_synced_with_every_copy`.
const LAMBDA_LOOP_DEMOS: &[&str] = &[
    "fn count(n: Nat) -> Nat { let mut t: Nat = 0; for i in 1..=n { t = t + 1; } t } count(16)",
    "let mut s: Nat = 0; for i in 0..16 { if i == 1 { continue; } s += 1; } s",
    "let mut xs: List<Nat> = [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]; let mut s: Nat = 0; \
     while let [h, t @ ..] = xs { xs = t; s += h; } s",
    "let mut s: Nat = 0; for i in 0..16 { let 1..=30 = i else { continue; }; s += 1; } s",
    "let mut s: Nat = 0; for i in 0..16 { let n @ 1..=30 = s else { s = 1; continue; }; s = n + 1; } s",
];

#[test]
fn reference_cranelift_llvm_agree_on_loops_that_reread_a_turn() {
    for src in LAMBDA_LOOP_DEMOS {
        assert_cross_backend_agree(src);
    }
}

/// The list, number and `Option` methods. Copies of `redextape-core`'s `three_way_oracle.rs`
/// `LIST_METHOD_DEMOS`, `LIST_METHOD_CAPPED_DEMOS` and `LIST_METHOD_LETTER_DEMOS`, kept equal to them by that
/// file's `list_method_demos_stay_synced_with_every_copy`. Both codegens run all three.
const LIST_METHOD_DEMOS: &[&str] = &[
    "[1, 2, 3].flat_map(|x| [x, x * 10])",
    "([[1, 2], [], [3]].flat_map(|xs| xs), [].flat_map(|x| [x]))",
    "[[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12], [13, 14, 15, 16]].flat_map(|xs| xs)",
    "[7, 8, 9].enumerate()",
    "(3.min(4), 3.max(4), (-3).min(2), (-3).max(2), 5.max(5))",
    "let n: Nat = 5; (3.max(n) - 9, 3.max(n), n.max(3), n.min(2), 3.min(n))",
    "fn clamp(n, lo, hi) { n.max(lo).min(hi) } [clamp(-5, 0, 9), clamp(12, 0, 9)]",
    "[(2, 1), (1, 2), (2, 3), (1, 4)].sort_by(|a, b| a.0 < b.0)",
    "([3, -1, 2].contains(-1), [3, -1, 2].contains(1), [].contains(0))",
    "let n: Nat = 2; ([1, 2].contains(n), [1, 3].contains(n), ['1', '2'].contains('3'))",
    "([\"1\", \"23\"].contains(\"23\"), [\"1\", \"23\"].contains(\"2\"), [\"1\"].contains(\"\"))",
    "([4, 5].first().map(|x| x + 1), [].first().map(|x| x + 1))",
    "[Option::Some(1), Option::None].map(|o| o.map(|x| x + 1))",
    "fn max(a, b) { 7 } fn g(a) { a.max(1) } (g(2), 3.max(4))",
    "fn g(xs) { xs.contains(3) } fn contains(xs, x) { 5 } (g([3]), [1].contains(2))",
    "let i = 3; ([1].map(|x| x + i), [1].enumerate(), [4].get(0))",
    "fn f(xs, count) { xs.enumerate().map(|p| p.0 + count) } f([5, 6], 2)",
    "let mut f = 1; f = f + 1; [f, 1].sort_by(|a, b| a < b)",
    "type Nums = List<Int>; fn best(xs: Nums) -> Option<Int> { let x = xs.first().map(|x| x + 1)?; Option::Some(x.max(3)) } (best([1]), best([5]), best([]))",
    "let mut s = 0; 'rows: for (i, row) in [[1, 2], [3, 4], [5]].enumerate() { for x in row { if x == 4 { continue 'rows; } if i > 1 { break 'rows; } s += x; } } s",
    "fn f(xs) { let n @ 2..=9 = xs.fold(0, |a, b| a.max(b)) else { return -1; }; n.min(5) } (f([1]), f([7, 3]), f([4]))",
];
const LIST_METHOD_CAPPED_DEMOS: &[&str] = &["[1, 2, 3, 4, 5, 6, 7, 8].sort_by(|a, b| a < b)"];
const LIST_METHOD_LETTER_DEMOS: &[&str] = &[
    "[\"pear\", \"fig\", \"apple\"].sort_by(|a, b| a.len() < b.len())",
    "(['a', 'z'].contains('z'), ['a', 'z'].contains('b'))",
];

#[test]
fn reference_cranelift_llvm_agree_on_the_list_and_option_methods() {
    for src in LIST_METHOD_DEMOS.iter().chain(LIST_METHOD_CAPPED_DEMOS).chain(LIST_METHOD_LETTER_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// The string methods. Copies of `redextape-core`'s `three_way_oracle.rs` lists of these names, kept equal to
/// them by that file's `string_method_demos_stay_synced_with_every_copy`, which says what each does on each leg.
const STRING_METHOD_DEMOS: &[&str] = &[
    "\"1,,2,\".split(',')",
    "\"\".split(',')",
    "\",\".split(',')",
    "(\"123\".starts_with(\"12\"), \"12\".starts_with(\"123\"), \"12\".starts_with(\"\"), \"12\".starts_with(\"2\"))",
    "\"  1 2 \".trim_ascii()",
    "\" 1\\t2 \".trim_ascii()",
    "(\"\\t\\n\".trim_ascii(), \"\".trim_ascii(), \"12\".trim_ascii())",
    "\"\\u{b}1\\u{b}\".trim_ascii()",
    "[\"1\", \"\", \"23\"].join(\", \")",
    "([].join(\",\"), [\"1\"].join(\",\"))",
    "\"1,2,3\".split(',').join(\"-\")",
    "[\"3\", \"12\", \"1\", \"\", \"2\"].sort()",
    "\"1,2\".split(',').map(|piece| [\"2\"].any(|w| w == piece))",
    "fn f(xs) { (xs.contains(\"2\"), xs.sort()) } f(\"2,1\".split(','))",
    "type Parts = List<String>; fn second(s: String) -> Option<String> { let parts: Parts = s.split(','); Option::Some(parts.get(1)?) } (second(\"1,2\"), second(\"1\"))",
    "let mut n = 0; 'parts: for p in \"1,,2\".split(',') { for c in chars(p) { if c == '2' { break 'parts; } n += 1; } if p.starts_with(\"1\") { continue 'parts; } n += 5; } n",
];
const STRING_METHOD_LETTER_DEMOS: &[&str] = &[
    "\"a,,b,\".split(',')",
    "\"one two three\".split(' ')",
    "(\"redextape\".starts_with(\"red\"), \"redextape\".starts_with(\"tape\"))",
    "\"  hello, world  \".trim_ascii()",
    "[\"one\", \"two\", \"three\"].join(\", \")",
    "[\"one\", \"two\", \"three\", \"four\", \"five\"].join(\", \")",
    "[\"pear\", \"fig\", \"apple\", \"figs\"].sort()",
    "([\"zz\", \"z\", \"a\", \"Z\"].sort(), \"Z\" < \"a\")",
];
const STRING_METHOD_LAMBDA_CAPPED_DEMOS: &[&str] = &["[\"7\", \"6\", \"5\", \"4\", \"3\", \"2\", \"1\", \"0\"].sort()"];
const STRING_METHOD_UNARY_CAPPED_DEMOS: &[&str] = &["\"1,20,3\".split(',').map(|p| p.parse_nat()).sum()"];

#[test]
fn reference_cranelift_llvm_agree_on_string_methods() {
    let lists = STRING_METHOD_DEMOS.iter().chain(STRING_METHOD_LETTER_DEMOS);
    for src in lists.chain(STRING_METHOD_LAMBDA_CAPPED_DEMOS).chain(STRING_METHOD_UNARY_CAPPED_DEMOS) {
        assert_cross_backend_agree(src);
    }
}

/// Copies of `redextape-core`'s `three_way_oracle.rs` rxML library lists, kept equal to them by that
/// file's `ml_library_demos_stay_synced_with_every_copy`. That file says what each list does on each leg.
/// Every leg in both modes.
const ML_LIBRARY_DEMOS: &[&str] = &[
    "let main = List.length [1; 2; 3]",
    "let main = List.rev [1; 2; 3]",
    "let main = List.append [1; 2] [3]",
    "let add a b = a + b let main = List.map (add 1) [3; 1; 2]",
    "let main = List.filter (fun n -> n > 1) [3; 1; 2]",
    "let main = List.exists (fun n -> n > 2) [1; 3]",
    "let main = List.for_all (fun n -> n > 0) [1; 0]",
    "let main = List.concat [[1]; []; [2; 3]]",
    "let main = List.nth [5; 6; 7] 1",
    "let main = List.hd (List.tl [1; 2])",
    "let main = let g = List.length in g [1; 2] + g []",
    "let main = List.map List.length [[1]; []; [2; 3]]",
    "type box = List of int | Empty let get b = match b with List n -> n | Empty -> 0 \
     let main = get (List 4) + List.length [1; 2]",
    "let rec map f xs = match xs with [] -> [] | x :: rest -> f x + 1 :: List.map f rest \
     let main = map (fun n -> n * 2) [1; 2; 3]",
    "let main = List.map fst [(1, true); (2, false)]",
];

/// The folds: curried, the unary TM stops at `TM_DEFAULT_CAPS` while every other leg answers; all at
/// once, every leg answers. The `11` and `1` folds give `13` and `4` run from the wrong end.
const ML_LIBRARY_UNARY_CAPPED_DEMOS: &[&str] = &[
    "let add a b = a + b let main = List.fold_left add 0 [1; 2; 3]",
    "let main = List.fold_left (fun acc x -> acc * 2 + x) 0 [1; 0; 1; 1]",
    "let main = List.fold_right (fun x acc -> acc * 2 + x) [1; 0; 0] 0",
    "let add a b = a + b let main = let g = List.fold_left in let s = g add 0 in s [1; 2; 3]",
];

/// A fold over a map: curried, both char TMs stop at `TM_DEFAULT_CAPS` while every other leg answers; all at
/// once, every leg answers.
const ML_LIBRARY_TM_CAPPED_DEMOS: &[&str] =
    &["let add a b = a + b let main = List.fold_left add 0 (List.map (add 1) [3; 1; 2])"];

/// A library function partially applied to a closure and called later, and one mapped over a list:
/// every leg answers in both modes. All at once, the call graph through `List.map`'s dispatchers is a
/// cycle, which `defunc` emits as one binding group, as it does redextape's `ys.map(…)` inside a closure.
const ML_LIBRARY_PARTIAL_CLOSURE_DEMOS: &[&str] = &[
    "let main = let g = List.map (fun n -> n + 1) in g [1; 2]",
    "let main = List.map (List.map (fun n -> n + 1)) [[1]; [2]]",
];

/// A function that calls itself in a closure it passes to `List.fold_left`: in both modes the function
/// and the fold's dispatcher are a cycle, which `defunc` emits as one binding group. Curried, the unary TM
/// caps as it does on the folds; every other leg answers in both modes.
const ML_LIBRARY_FOLD_RECURSION_DEMOS: &[&str] =
    &["let rec tri n = List.fold_left (fun acc k -> acc + tri k) n (if n = 0 then [] else [n - 1]) let main = tri 3"];

/// The library's faults, which are its builtins': `head of empty list` and `tail of empty list`.
const ML_LIBRARY_FAULT_DEMOS: &[&str] =
    &["let main = List.hd []", "let main = List.tl []", "let main = List.nth [1] 3"];

/// Every rxML library list that lowers agrees on the reference and both codegens at every level, in
/// both modes.
#[test]
fn reference_cranelift_llvm_agree_on_the_ml_library_demos() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_LIBRARY_DEMOS
            .iter()
            .chain(ML_LIBRARY_UNARY_CAPPED_DEMOS)
            .chain(ML_LIBRARY_TM_CAPPED_DEMOS)
            .chain(ML_LIBRARY_PARTIAL_CLOSURE_DEMOS)
            .chain(ML_LIBRARY_FOLD_RECURSION_DEMOS)
        {
            assert_cross_backend_agree_with(Language::Ml, options, src);
        }
    }
}

/// The library's faults: both codegens fault at every level, with the reference's words, in each mode.
#[test]
fn cranelift_and_llvm_fault_on_the_ml_library_fault_demos() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_LIBRARY_FAULT_DEMOS {
            let reference = run_with(Language::Ml, options, src);
            let core = desugar(&parsed_with(Language::Ml, options, src, &reference));
            let Err(RunError::Runtime(fault)) = reference else { panic!("the reference must fault on `{src}`") };
            for opt in OPT_LEVELS {
                let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
                assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
                let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
                assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
            }
        }
    }
}

/// Copies of `redextape-core`'s `three_way_oracle.rs` rxML option, pipe and `as` lists, kept equal to them
/// by that file's `ml_option_pipe_as_demos_stay_synced_with_every_copy`. That file says what each list
/// does on each leg.
const ML_OPTION_PIPE_AS_DEMOS: &[&str] = &[
    "let main = Some 3",
    "let main = None",
    "let none (u : nat) : nat option = None let main = none 0",
    "let main = Some 1 = None",
    "let main = Some 2 = Some 2",
    "type 'a option = None | Some of 'a let main = Option.value 0 (Some 4)",
    "type 'a option = Some of 'a | None let main = (List.length [1; 2], Some 3)",
    "type choice = None | One of nat \
     let main = (Option.is_none (List.find_opt (fun x -> x > 9) [1; 2]), None)",
    "let main = Option.map (fun x -> x + 1) (Some 4)",
    "let main = Option.map (fun x -> x + 1) None",
    "let main = Option.bind (Some 3) (fun x -> if x > 2 then Some (x * 2) else None)",
    "let main = Option.value 9 None",
    "let main = (Some 4 |> Option.value 0, None |> Option.value 9)",
    "let main = (Option.is_some (Some 1), Option.is_none None, Option.to_list (Some 2), Option.join (Some (Some 3)))",
    "let main = List.find_opt (fun x -> x > 3) [1; 4; 6]",
    "let main = List.find_opt (fun x -> x > 9) [1; 4]",
    "let main = (List.nth_opt [5; 6] 1, List.nth_opt [5; 6] 5)",
    "let main = List.combine [1; 2] [3; 4]",
    "let main = List.split [(1, true); (2, false)]",
    "let main = List.partition (fun x -> x > 2) [1; 3; 2; 4]",
    "let main = String.length \"123\"",
    "let main = String.cat \"12\" \"3\"",
    "let main = String.concat \"-\" []",
    "let main = String.make 3 '1'",
    "let main = [1; 2; 3] |> List.map (fun x -> x + 1) |> List.length",
    "let main = 1 + 2 |> (fun x -> x * 3)",
    "let add a b = a + b let main = 1 |> add 2",
    "let inc x = x + 1 let dbl x = x * 2 let main = inc @@ dbl @@ 3 + 1",
    "let main = List.length @@ List.map (fun x -> x + 1) [1; 2]",
    "let main = 2 |> fun n -> n * 5",
    "let main = [1; 2] |> List.length = 2",
    "let apply (f : nat -> (nat -> nat)) x = x |> f 2 let main = apply (fun a -> fun b -> a * 10 + b) 3",
    "let main = match [1; 2; 3] with h :: _ as all -> (h, List.length all) | [] -> (0, 0)",
    "let main = match (2, 5) with (a, _) as p -> a + snd p",
    "let main = match Some [3; 4] with Some (h :: _ as xs) -> h + List.length xs | _ -> 0",
    "let main = (function 1 | 2 as n -> n * 10 | _ -> 0) 2",
    "let main = match [1; 9] with (1 :: _ as xs) | (2 :: _ as xs) -> List.length xs | _ -> 0",
    "let main = match (1, 7) with (1, (_ as a)) | (_ as a, 1) -> a | _ -> 0",
    "let main = match (1, 7) with (x, _ as a) -> fst a + x",
    "let main = match (Some 3, 4) with (Some _ as o, _) -> o | _ -> None",
    "let main = let (a, ((b, _) as q)) = (1, (2, 3)) in a + b + snd q",
    "let main = let (a, (b, _) as p) = (1, (2, 3)) in a + b + fst p",
    "let g (a, b as p) (x as y) c = a + b + fst p + x + y + c let main = g (1, 2) 3 4",
    "let main = (fun ((a, b) as p) -> snd p + a) (1, 2)",
    "type point = { x : nat; y : nat } \
     let main = Some { x = 3; y = 4 } |> Option.map (fun p -> p.x) |> Option.value 0",
    "type point = { x : nat; y : nat } let main = match { x = 2; y = 5 } with p as q -> p.x + q.y",
    "type point = { x : nat; y : nat } let inc n = n + 1 \
     let main = let p = { x = 4; y = 1 } in (p.x |> inc, inc @@ p.y)",
];

const ML_OPTION_PIPE_AS_UNARY_CAPPED_DEMOS: &[&str] =
    &["let main = List.mapi (fun i x -> i * 10 + x) [4; 5; 6]", "let main = String.concat \"-\" [\"1\"; \"2\"; \"3\"]"];

const ML_OPTION_PIPE_AS_LETTER_DEMOS: &[&str] = &["let main = String.cat \"hi\" \"!\""];

const ML_OPTION_PIPE_AS_FAULT_DEMOS: &[&str] = &["let main = List.combine [1] [2; 3]", "let main = (1 / 0) |> head []"];

/// Every option, pipe and `as` demo agrees on the reference and both codegens at every level, in each mode.
#[test]
fn reference_cranelift_llvm_agree_on_the_ml_option_pipe_as_demos() {
    for currying in Currying::ALL {
        let options = Options { currying };
        let lists = ML_OPTION_PIPE_AS_DEMOS.iter().chain(ML_OPTION_PIPE_AS_UNARY_CAPPED_DEMOS);
        for src in lists.chain(ML_OPTION_PIPE_AS_LETTER_DEMOS) {
            assert_cross_backend_agree_with(Language::Ml, options, src);
        }
    }
}

/// The option, pipe and `as` faults: both codegens fault at every level, with the reference's words, in
/// each mode.
#[test]
fn cranelift_and_llvm_fault_on_the_ml_option_pipe_as_fault_demos() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_OPTION_PIPE_AS_FAULT_DEMOS {
            let reference = run_with(Language::Ml, options, src);
            let core = desugar(&parsed_with(Language::Ml, options, src, &reference));
            let Err(RunError::Runtime(fault)) = reference else { panic!("the reference must fault on `{src}`") };
            for opt in OPT_LEVELS {
                let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
                assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
                let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
                assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
            }
        }
    }
}

/// Copies of `redextape-core`'s `three_way_oracle.rs` rxML record pattern, abbreviation and annotation lists,
/// kept equal to them by that file's `ml_record_pattern_demos_stay_synced_with_every_copy`.
const ML_RECORD_PATTERN_DEMOS: &[&str] = &[
    "type point = { x : int; y : int } let dist { x; y } = x * x + y * y let main = dist { x = 3; y = 4 }",
    "type point = { x : int; y : int } type seg = { a : point; b : point } let f s = match s with \
     | { b = { x = 0; _ }; _ } -> 1 | { a = { y }; b = { x; _ } } when x > y -> x - y | { a; _ } -> a.x \
     let main = f { a = { x = 5; y = 6 }; b = { x = 9; y = 7 } }",
    "type point = { x : int; y : int } let main = let ({ y = b; _ } as p) = { x = 3; y = 4 } in let { x } = p in \
     (x, b, p.y)",
    "type bag = { tag : int option; items : int list } let pick = function | { tag = Some n; _ } -> n \
     | { items = h :: _; tag = None } -> h | _ -> 0 \
     let main = (pick { tag = Some 7; items = [] }, pick { tag = None; items = [3; 4] }, pick { tag = None; items \
     = [] })",
    "type point = { x : int; y : int } let main = List.map (fun { x; _ } -> x) [{ x = 1; y = 2 }; { x = 3; y = 4 }]",
    "type 'a box = { value : 'a } let unbox { value } = value \
     let main = (unbox { value = 5 }, unbox { value = true })",
    "type point = { x : int; y : int } let add { x; _ } { y; _ } = x + y let g = add { x = 1; y = 2 } \
     let main = g { x = 3; y = 4 }",
    "type st = { n : int; acc : int } \
     let rec run { n; acc } = if n = 0 then acc else run { n = n - 1; acc = acc + n } \
     let main = run { n = 3; acc = 0 }",
    "type point = { x : int; y : int } let f p = match p with { x = 1; y } | { x = y; _ } -> y \
     let main = (f { x = 1; y = 8 }, f { x = 5; y = 8 })",
    "type point = { x : int; y : int } let f { x; y } x = x + y let main = f { x = 1; y = 2 } 10",
];

const ML_ABBREVIATION_DEMOS: &[&str] = &[
    "type pair = int * int let swap ((a, b) : pair) : pair = (b, a) let main = swap (3, 4)",
    "type row = cell list and cell = int * bool let rec total (r : row) = match r with | [] -> 0 \
     | (n, true) :: t -> n + total t | _ :: t -> total t let main = total [(4, true); (5, false); (6, true)]",
    "type tree = Node of int * kids and kids = tree list let rec sum t = match t with Node (v, ks) -> v + sums ks \
     and sums (ks : kids) = match ks with [] -> 0 | k :: r -> sum k + sums r \
     let main = sum (Node (1, [Node (2, []); Node (4, [])]))",
    "type op = int -> int -> int let apply (f : op) x y = f x y let main = apply (fun a b -> a * b) 3 4",
    "type unop = int -> int let add : int -> unop = fun a -> fun b -> a + b let main = (add 1) 2",
    "type point = { x : int; y : int } type p = point let right (q : p) : p = { q with x = q.x + 1 } \
     let main = right { x = 5; y = 1 }",
    "type found = int option let or_nine (f : found) = match f with Some n -> n | None -> 9 \
     let main = (or_nine (Some 2), or_nine None)",
    "type size = nat let less (n : size) : size = n - 5 let main = less 3",
    "type option = int let next (x : option) = x + 1 let main = next 3",
];

const ML_ANNOTATED_DEMOS: &[&str] = &[
    "let main = ((None : int option), (3 - 5 : nat), 3 - 5)",
    "let add x y = x + y let g = (add : int -> int -> int) let h = g 1 let main = h 2",
    "type point = { x : int; y : int } let up p = (p : point).y let main = up { x = 1; y = 7 }",
    "let main = List.map (fun x -> x + 1 : int -> int) [1; 2]",
    "let main = Some (1, 2 : int * int)",
    "let main = ([] : int list) = []",
    "let add x y = x + y let main = (3 : int) |> (add 1 : int -> int)",
];

const ML_RECORD_PATTERN_FAULT_DEMOS: &[&str] = &[
    "type point = { x : int; y : int } let main = let { x; _ } = { x = 1; y = 1 / 0 } in x",
    "let main = (1 / 0 : int)",
];

/// Every record pattern, abbreviation and annotation demo agrees on the reference and both codegens at every
/// level, in each mode.
#[test]
fn reference_cranelift_llvm_agree_on_the_ml_record_pattern_and_abbreviation_demos() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_RECORD_PATTERN_DEMOS.iter().chain(ML_ABBREVIATION_DEMOS).chain(ML_ANNOTATED_DEMOS) {
            assert_cross_backend_agree_with(Language::Ml, options, src);
        }
    }
}

/// The two divisions by zero: both codegens fault at every level, with the reference's words, in each mode.
#[test]
fn cranelift_and_llvm_fault_on_the_ml_record_pattern_fault_demos() {
    for currying in Currying::ALL {
        let options = Options { currying };
        for src in ML_RECORD_PATTERN_FAULT_DEMOS {
            let reference = run_with(Language::Ml, options, src);
            let core = desugar(&parsed_with(Language::Ml, options, src, &reference));
            let Err(RunError::Runtime(fault)) = reference else { panic!("the reference must fault on `{src}`") };
            for opt in OPT_LEVELS {
                let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
                assert!(matches!(&cl, NativeRun::Fault(m) if *m == fault.message), "cranelift {opt:?} `{src}`: {cl:?}");
                let llvm = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
                assert!(matches!(&llvm, NativeRun::Fault(m) if *m == fault.message), "llvm {opt:?} `{src}`: {llvm:?}");
            }
        }
    }
}

#[test]
fn llvm_signed_frontends_agree_and_fault() {
    let value_cases = [
        (Language::Redextape, "3 - 5", Value::Int(-2)),
        (Language::Redextape, "-9223372036854775808", Value::Int(i64::MIN)),
        (Language::Redextape, "\"-9223372036854775808\".parse_int()", Value::Int(i64::MIN)),
        (Language::Redextape, "(-7 / 2, -7 % 2)", Value::list_of_ints(&[-3, -1])),
        (Language::Redextape, "match -2 { -1 => 1, -2 => 2, _ => 3 }", Value::Int(2)),
        (Language::C, "int main() { return 3 - 5; }", Value::Int(-2)),
        (Language::C, "int main() { return -9223372036854775808; }", Value::Int(i64::MIN)),
        (Language::C, "int main() { return (-7 / 2) * 10 + (-7 % 2); }", Value::Int(-31)),
        (
            Language::C,
            "int main() { int x = -2; switch (x) { case -1: return 1; case -2: return 2; default: return 3; } }",
            Value::Int(2),
        ),
        (Language::Ml, "let main = 3 - 5", Value::Int(-2)),
        (Language::Ml, "let main = -9223372036854775808", Value::Int(i64::MIN)),
        (Language::Ml, "let main = (-7 / 2, -7 mod 2)", Value::list_of_ints(&[-3, -1])),
        (Language::Ml, "let main = match -2 with -1 -> 1 | -2 -> 2 | _ -> 3", Value::Int(2)),
    ];
    for (language, src, want) in value_cases {
        assert_eq!(run_in(language, src).ok(), Some(want), "{language:?}: {src}");
        assert_cross_backend_agree_in(language, src);
    }

    let fault_cases = [
        (Language::Redextape, "9223372036854775807 + 1", "integer overflow"),
        (Language::Redextape, "7 / 0", "division by zero"),
        (Language::Redextape, "7 % 0", "remainder by zero"),
        (Language::Redextape, "nat(-1)", "cannot convert a negative integer to a natural number"),
        (Language::Redextape, "\"9223372036854775808\".parse_int()", "integer overflow"),
        (Language::Redextape, "\"-9223372036854775809\".parse_int()", "integer overflow"),
        (Language::Redextape, "\"99999999999999999999\".parse_int()", "integer overflow"),
        (Language::C, "int main() { return 9223372036854775807 + 1; }", "integer overflow"),
        (Language::C, "int main() { return 7 / 0; }", "division by zero"),
        (Language::C, "int main() { return 7 % 0; }", "remainder by zero"),
        (Language::C, "nat main() { return (nat)(-1); }", "cannot convert a negative integer to a natural number"),
        (Language::Ml, "let main = 9223372036854775807 + 1", "integer overflow"),
        (Language::Ml, "let main = 7 / 0", "division by zero"),
        (Language::Ml, "let main = 7 mod 0", "remainder by zero"),
        (Language::Ml, "let main = nat (-1)", "cannot convert a negative integer to a natural number"),
    ];
    for (language, src, want) in fault_cases {
        let reference = run_in(language, src);
        let core = desugar(&parsed_with(language, Options::default(), src, &reference));
        let Err(RunError::Runtime(fault)) = reference else {
            panic!("the reference must fault on {language:?} `{src}`: {reference:?}");
        };
        assert_eq!(fault.message, want, "{language:?} `{src}`");
        for opt in OPT_LEVELS {
            let cl = run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt });
            assert!(matches!(&cl, NativeRun::Fault(m) if *m == want), "cranelift {opt:?} {language:?} `{src}`: {cl:?}");
            let ll = run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt });
            assert!(matches!(&ll, NativeRun::Fault(m) if *m == want), "llvm {opt:?} {language:?} `{src}`: {ll:?}");
        }
    }
}
