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
use redextape_core::parser::parse;
use redextape_core::tm::{DEFAULT_CAPS, RxmRun, decode_rxm_reason, decode_rxm_ty_opaque, lower_program, run_rxm};
use redextape_core::ty::Ty;
use redextape_core::typeck::result_type;
use redextape_core::value::Value;
use redextape_core::{RunError, run};
use redextape_native::{Codegen, NativeRun, OptLevel, run_native_with};
use redextape_test_support::arb_expr_below;

mod common;
use common::core_of;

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

/// `src`'s result type, which `decode_rxm_ty_opaque` reads a machine outcome by.
fn result_ty(src: &str) -> Ty {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors for `{src}`: {ds:?}");
    result_type(&prog.unwrap()).unwrap_or_else(|e| panic!("type errors in `{src}`: {e:?}"))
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
    let witness = run(src).unwrap_or_else(|e| panic!("reference run failed for `{src}`: {e:?}"));
    let reference = witness.observable();
    let ty = result_ty(src);
    let core = core_of(src);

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

/// `/` and `%` on `Nat`. A copy of `redextape-core`'s `three_way_oracle.rs` `DIV_MOD_DEMOS`, kept equal
/// to it by that file's `div_mod_demos_stay_synced_with_every_copy`, and run as `CASES` is.
const DIV_MOD_DEMOS: &[&str] = &[
    "17 / 5",
    "17 % 5",
    // Euclid by `%`, through three calls: gcd(9, 6), gcd(6, 3), gcd(3, 0).
    "fn gcd(a, b) { if b == 0 { a } else { gcd(b, a % b) } } gcd(9, 6)",
    // The caller reads `a` after the call, so a gadget that leaves the STACK other than it found it
    // shifts the caller's frame and the sum comes out wrong.
    "fn f(n) { n % 3 + n / 2 } let a = 7; f(a) + a",
];

/// A zero divisor, faulting as `head(nil)` does. A copy of `three_way_oracle.rs`'s `DIV_MOD_FAULT_DEMOS`,
/// kept equal the same way, and run in `llvm_faults_and_caps_match`.
const DIV_MOD_FAULT_DEMOS: &[&str] = &["7 / 0", "7 % 0"];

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
    // `head(nil)`/`tail(nil)`: the reference faults at runtime, and every codegen backend, at every
    // opt level, must report `Fault` -- not a value, not a crash, not a spurious `HitCap`.
    //
    // The message TEXT is compared too, beyond the same outcome CLASS. It costs nothing -- both
    // backends route every fault through the same `rt_*` host functions, so the text is the
    // runtime's, not either codegen's -- and it catches a whole "right class, wrong message"
    // regression class: a backend synthesizing its own fault, or tripping a DIFFERENT fault
    // condition than the other while landing in the same class.
    for src in ["head(nil)", "tail(nil)"].iter().chain(DIV_MOD_FAULT_DEMOS) {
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

    /// The literal cross-backend leg on randomized first-order programs: `cranelift == llvm` at
    /// every opt level, AND both against `reference`. Bounded to 12 cases (rather than the 64 the
    /// single-backend generator in `native_oracle.rs` uses) because each case here JIT-compiles
    /// thirteen times: one Cranelift pivot run (which establishes the reference/native outcome
    /// pairing the match below is built on), then BOTH backends at all six opt levels.
    #[test]
    fn cranelift_and_llvm_agree_on_random_first_order_programs(src in arb_expr_below(1000)) {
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
            // emits only `+`, monus `-`, comparisons and `if` over `0..1000` literals, none of which
            // can error in the reference or fault/cap natively, so `(Ok, Ran)` is the only legitimate
            // pairing. If the generator ever gains a PARTIAL operation (`head`/`tail`, division, a
            // recursive `fn`), a "reference errors AND the backend faults" pairing becomes a legitimate
            // agreement and this arm must grow a case for it rather than staying a blanket failure.
            (r, n) => prop_assert!(false, "mismatch for {}:\n  reference={:?}\n  cranelift={:?}", src, r, n),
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
