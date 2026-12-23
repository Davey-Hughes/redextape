//! The self-describing TM text form, end to end: a `.tm` file that any simulator can RUN and that this
//! project can INTERPRET, with nothing but the file.

// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use std::rc::Rc;

use redextape_core::core::{BinOp, Core, NodeGen};
use redextape_core::tm::{
    DescribedRun, EncodingKind, TM_DEFAULT_CAPS, TmRun, TmStatus, decode_tape_ty, parse_tm_full, print_tm_with,
    run_tm_described, simulate_final,
};
use redextape_core::ty::Ty;
use redextape_core::value::Value;

mod common;
use common::core_and_ty;

/// Programs small enough to print in full and varied enough to reach REG, WORK, HEAP and the stack.
const CORPUS: &[&str] = &[
    "1 + 2 * 3",
    "if 1 == 2 { 10 } else { 20 }",
    "cons(1, cons(2, nil))",
    "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)",
];

fn described(src: &str, kind: EncodingKind) -> DescribedRun {
    let (core, ty) = core_and_ty(src);
    run_tm_described(&core, kind, ty, TM_DEFAULT_CAPS).unwrap_or_else(|r| panic!("{src} did not run: {r:?}"))
}

/// THE CONSISTENCY CHECK. The header carries the initial tapes LITERALLY, so any simulator
/// can run the file, AND the recipe needed to decode the result. The two are redundant by
/// construction — and that redundancy is turned into a checked invariant, which is the move this
/// project makes everywhere else: the oracle IS redundancy, checked.
///
/// It runs THROUGH THE TEXT, so serialization is inside the loop being checked rather than beside it.
///
/// This is only a real check because the literal tapes were CAPTURED from the configuration
/// `simulate_final` was actually handed (see `attempt` in `tm.rs`), not regenerated from the header's own
/// fields. Regenerating them would compare `init_reg(slots)` with a copy of itself.
#[test]
fn the_headers_recipe_reproduces_its_literal_tapes() {
    for &src in CORPUS {
        // A symbolic file's header lists no initial tapes, so it has no recipe to hold to them;
        // `tests/symbolic_text.rs` reads its machine and header back.
        for &kind in EncodingKind::ALL {
            let d = described(src, kind);
            let file = print_tm_with(&d.machine, &d.header);
            let doc = parse_tm_full(&file);
            assert!(doc.diagnostics.is_empty(), "{src} under {kind:?}: {:?}", doc.diagnostics);
            let h = doc.header.expect("a header");

            // Optionality property 2, on the combination with the most moving parts — which is
            // `cons(1, cons(2, nil))` under `Binary`: a 5-tape COMPILED machine (every compiled
            // machine is 5-tape, since `build::TAPES` is fixed), a header with a NON-EMPTY WORK tape
            // line (only `Binary` has one — `Unary::init_work()` is empty), `result List<Int>`, at a
            // fitted width. Property 2's own test uses a hand-built 2-state machine with one 6-cell
            // unary tape, so the two assertions below hold compiled machines of both encodings, at their
            // fitted widths, to the property.
            //
            // Naming the program matters: this comment describes `cons(1, cons(2, nil))`, not a
            // different corpus entry such as `sum(5)` (which is `result Int`); an unnamed
            // "combination" invites exactly that misreading.
            assert_eq!(doc.machine.as_ref(), Some(&d.machine), "{src} under {kind:?}: machine must round-trip");
            assert_eq!(h, d.header, "{src} under {kind:?}: header must round-trip");

            let enc = h.encoding();
            let init = h.init(d.machine.tapes);
            assert_eq!(init[0], enc.init_reg(h.slots), "{src} under {kind:?}: REG recipe != literal");
            // This does NOT check anything under Unary: `Unary::init_work()` unconditionally returns
            // `Vec::new()` (unary.rs), and `TmHeader::new` drops empty tapes, so under `Unary` the
            // header carries no WORK entry and `init[1]` is `Vec::new()` by construction — the
            // assertion reduces to `Vec::new() == Vec::new()` and cannot fail regardless of whether the
            // capture is genuine. It is real only under `Binary`, where WORK is a structured, nonempty
            // recipe. The REG equation above is meaningful for both.
            assert_eq!(init[1], enc.init_work(), "{src} under {kind:?}: WORK recipe != literal");
        }
    }
}

/// THE POINT OF THE HEADER: a file, and only a file, becomes a value.
///
/// No `Core`, no `lower_rxm`, no `lower_tm`, no reference run — the input is a checked-in `.tm` file
/// read off disk. If any piece of the header were insufficient, this is the test that could not be
/// written.
#[test]
fn a_tm_file_becomes_a_value_with_nothing_but_the_file() {
    let file = include_str!("fixtures/list_1_2.tm");

    let doc = parse_tm_full(file);
    assert!(doc.diagnostics.is_empty(), "diagnostics: {:?}", doc.diagnostics);
    let (m, h) = (doc.machine.expect("a machine"), doc.header.expect("a header"));

    // 1. Build the initial configuration from the file and simulate. A generic simulator can do this
    //    much with no knowledge of this project.
    let (tapes, _, status, _) = simulate_final(&m, &h.init(m.tapes), TM_DEFAULT_CAPS);
    assert_eq!(status, TmStatus::Halted);

    // 2. Interpret the answer. THIS half needs the encoding's semantics, which the header NAMES but
    //    cannot inline — the gap the spec states rather than pretends to close.
    let got = decode_tape_ty(&tapes, &h.result, &*h.encoding());
    assert_eq!(
        got,
        Some(Value::Cons(Rc::new(Value::Int(1)), Rc::new(Value::Cons(Rc::new(Value::Int(2)), Rc::new(Value::Nil)))))
    );
}

/// The binary twin of the test above — the only fixture whose header carries a `tape 1` (WORK) line, so
/// this is the one that actually exercises a multi-tape-line file being read back with nothing but the
/// file itself.
#[test]
fn a_binary_tm_file_becomes_a_value_with_nothing_but_the_file() {
    let file = include_str!("fixtures/list_1_2_binary.tm");

    let doc = parse_tm_full(file);
    assert!(doc.diagnostics.is_empty(), "diagnostics: {:?}", doc.diagnostics);
    let (m, h) = (doc.machine.expect("a machine"), doc.header.expect("a header"));

    let (tapes, _, status, _) = simulate_final(&m, &h.init(m.tapes), TM_DEFAULT_CAPS);
    assert_eq!(status, TmStatus::Halted);

    let got = decode_tape_ty(&tapes, &h.result, &*h.encoding());
    assert_eq!(
        got,
        Some(Value::Cons(Rc::new(Value::Int(1)), Rc::new(Value::Cons(Rc::new(Value::Int(2)), Rc::new(Value::Nil)))))
    );
}

/// The signed twin of `a_tm_file_becomes_a_value_with_nothing_but_the_file`: exercises `List<Int>`
/// with ZigZag-encoded elements (`[-1, 2]`) decoded from nothing but the checked-in `.tm` file.
#[test]
fn a_signed_tm_file_becomes_a_value_with_nothing_but_the_file() {
    let file = include_str!("fixtures/list_neg1_2.tm");

    let doc = parse_tm_full(file);
    assert!(doc.diagnostics.is_empty(), "diagnostics: {:?}", doc.diagnostics);
    let (m, h) = (doc.machine.expect("a machine"), doc.header.expect("a header"));

    let (tapes, _, status, _) = simulate_final(&m, &h.init(m.tapes), TM_DEFAULT_CAPS);
    assert_eq!(status, TmStatus::Halted);

    let got = decode_tape_ty(&tapes, &h.result, &*h.encoding());
    let expected =
        Value::Cons(Rc::new(Value::Int(-1)), Rc::new(Value::Cons(Rc::new(Value::Int(2)), Rc::new(Value::Nil))));
    assert_eq!(got, Some(expected));
}

/// The fixture is a real artifact of today's compiler, not a hand-tuned file that drifted from it.
/// A codegen change updates the fixture deliberately, with this test as the prompt.
#[test]
fn the_fixture_is_what_the_compiler_emits() {
    let d = described("cons(1, cons(2, nil))", EncodingKind::Unary);
    assert_eq!(
        print_tm_with(&d.machine, &d.header),
        include_str!("fixtures/list_1_2.tm"),
        "regenerate with: cargo run --example regen_fixtures -p redextape-core"
    );
}

/// The binary twin of the check above. `Binary::init_work()` lays out a real `#`-delimited bank (unlike
/// `Unary::init_work()`, which is empty), so this fixture is the only one carrying a `tape 1` line —
/// the WORK-tape path round-trips through an actual file only here.
#[test]
fn the_binary_fixture_is_what_the_compiler_emits() {
    let d = described("cons(1, cons(2, nil))", EncodingKind::Binary);
    assert_eq!(
        print_tm_with(&d.machine, &d.header),
        include_str!("fixtures/list_1_2_binary.tm"),
        "regenerate with: cargo run --example regen_fixtures -p redextape-core"
    );
}

fn signed_list_neg1_2() -> (Core, Ty) {
    let mut g = NodeGen::default();
    let cons = |g: &mut NodeGen, head: Core, tail: Core| {
        let callee = Box::new(Core::Var(g.fresh(), "cons".into()));
        Core::Apply(g.fresh(), callee, vec![head, tail])
    };
    let nil = Core::Var(g.fresh(), "nil".into());
    let lhs = Box::new(Core::Int(g.fresh(), 1));
    let rhs = Box::new(Core::Int(g.fresh(), 2));
    let diff = Core::BinOp(g.fresh(), BinOp::ISub, lhs, rhs);
    let two = Core::Int(g.fresh(), 2);
    let tail = cons(&mut g, two, nil);
    (cons(&mut g, diff, tail), Ty::List(Box::new(Ty::Int)))
}

/// The signed twin of `the_fixture_is_what_the_compiler_emits`: pins `list_neg1_2.tm` to what
/// `run_tm_described` emits for `cons(1 - 2, cons(2, nil))` under `Unary`.
#[test]
fn the_signed_fixture_is_what_the_compiler_emits() {
    let (core, ty) = signed_list_neg1_2();
    let d = run_tm_described(&core, EncodingKind::Unary, ty, TM_DEFAULT_CAPS)
        .unwrap_or_else(|r| panic!("signed list did not run: {r:?}"));
    assert_eq!(
        print_tm_with(&d.machine, &d.header),
        include_str!("fixtures/list_neg1_2.tm"),
        "regenerate with: cargo run --example regen_fixtures -p redextape-core"
    );
}

/// SABOTAGE, each aimed at the check that can actually see it.
///
/// The width row is the one worth reading twice. Structural decode makes both encodings
/// width-independent — `Binary::decode_nat` and `parse_heap_cells` each say outright that
/// `self.width` is never consulted — so a width off by one is INVISIBLE to the end-to-end test and
/// visible only here, where `init_reg` writes `width` cells per field.
#[test]
fn sabotaging_the_recipe_is_caught_by_the_consistency_check() {
    let d = described("1 + 2 * 3", EncodingKind::Binary);
    let h = &d.header;
    let literal_reg = h.init(d.machine.tapes)[0].clone();

    // Baseline: the true recipe reproduces the literal tape.
    assert_eq!(h.encoding().init_reg(h.slots), literal_reg);
    // Width off by one: caught.
    assert_ne!(EncodingKind::Binary.at(h.width + 1).init_reg(h.slots), literal_reg);
    assert_ne!(EncodingKind::Binary.at(h.width - 1).init_reg(h.slots), literal_reg);
    // One field too many: caught.
    assert_ne!(h.encoding().init_reg(h.slots + 1), literal_reg);
    // The wrong encoding at the right width: caught.
    assert_ne!(EncodingKind::Unary.at(h.width).init_reg(h.slots), literal_reg);
}

/// SABOTAGE of the end-to-end path: the three header fields it genuinely depends on.
#[test]
fn sabotaging_the_header_is_caught_by_the_end_to_end_decode() {
    let file = include_str!("fixtures/list_1_2.tm");
    let doc = parse_tm_full(file);
    let (m, h) = (doc.machine.expect("a machine"), doc.header.expect("a header"));
    let (tapes, _, _, _) = simulate_final(&m, &h.init(m.tapes), TM_DEFAULT_CAPS);
    let truth =
        Some(Value::Cons(Rc::new(Value::Int(1)), Rc::new(Value::Cons(Rc::new(Value::Int(2)), Rc::new(Value::Nil)))));
    assert_eq!(decode_tape_ty(&tapes, &h.result, &*h.encoding()), truth);

    // Wrong encoding: a unary mark run read as binary digits is a different number.
    assert_ne!(decode_tape_ty(&tapes, &h.result, &*EncodingKind::Binary.at(h.width)), truth);
    // Wrong result type: the list POINTER decodes as a bare Nat.
    assert_ne!(decode_tape_ty(&tapes, &redextape_core::ty::Ty::Nat, &*h.encoding()), truth);
    // Wrong initial tapes: corrupt the leading delimiter of REG's OWN result field (slot 0, `Rr`).
    //
    // A DELIMITER, deliberately, not a data cell. The DESIGN INTENT is that every register
    // `lower_rxm`/`lower_tm` compiles -- `Rr` included -- is write-before-read (a well-typed program
    // never reads a variable it has not just assigned, and lowering is meant to realize that as an
    // unconditional, absolute write before any read; even `nil` compiles to an explicit `nil rr` rather
    // than relying on `rr` starting blank), so no DATA cell of the literal REG or WORK bank should
    // survive to influence the final decoded value. That is a claim about the whole compiler, which
    // nothing here proves. A delimiter is different: the scanning gadgets that locate field boundaries
    // read it before any register is (re)written, so corrupting one is genuinely visible.
    let mut bad_init = h.init(m.tapes);
    bad_init[0][0] = '_';
    let (bad_tapes, _, _, _) = simulate_final(&m, &bad_init, TM_DEFAULT_CAPS);
    assert_ne!(decode_tape_ty(&bad_tapes, &h.result, &*h.encoding()), truth);
}

/// The `tm_emit` example's exact sequence, in-process (no shelling out): `emit` produces the text via
/// `run_tm_described` + `print_tm_with`; `run` reads it back via `parse_tm_full`, builds `init` from
/// the header, `simulate_final`s, and `decode_tape_ty`s. This is what CI protects — the example itself is
/// only the demo.
///
/// Distinct from `a_described_run_computes_what_an_ordinary_run_computes` below: that test compares
/// `d.run`'s tapes directly, never round-tripping through text. This one goes through the file format
/// on purpose, so serialization is inside the loop being checked rather than beside it.
#[test]
fn emit_then_run_round_trip_matches_the_reference() {
    for &src in CORPUS {
        // `tests/three_way_oracle.rs`'s `read_back_from_files` writes, reads back and runs symbolic files too.
        for &kind in EncodingKind::ALL {
            let (core, ty) = core_and_ty(src);
            let expected =
                redextape_core::interp::eval(&core).unwrap_or_else(|e| panic!("reference failed for {src}: {e:?}"));

            // `emit`: parse -> typecheck -> desugar already happened in `core_and_ty`; compile, run,
            // and write the self-describing text.
            let d = run_tm_described(&core, kind, ty, TM_DEFAULT_CAPS)
                .unwrap_or_else(|r| panic!("{src} under {kind:?} did not run: {r:?}"));
            let text = print_tm_with(&d.machine, &d.header);

            // `run`: read the file (here, the in-memory text) -> parse -> build init from the header
            // -> simulate -> decode.
            let doc = parse_tm_full(&text);
            assert!(doc.diagnostics.is_empty(), "{src} under {kind:?}: {:?}", doc.diagnostics);
            let m = doc.machine.unwrap_or_else(|| panic!("{src} under {kind:?}: file did not parse to a machine"));
            let h = doc.header.unwrap_or_else(|| panic!("{src} under {kind:?}: file has no header"));

            let init = h.init(m.tapes);
            let (tapes, _, status, _) = simulate_final(&m, &init, TM_DEFAULT_CAPS);
            assert_eq!(status, TmStatus::Halted, "{src} under {kind:?}: did not halt");

            let got = decode_tape_ty(&tapes, &h.result, &*h.encoding());
            assert_eq!(got, Some(expected), "{src} under {kind:?}");
        }
    }
}

/// A described run computes what the REFERENCE computes — not merely "something". The producer must
/// not become a second, divergent path to a result.
#[test]
fn a_described_run_computes_what_an_ordinary_run_computes() {
    for &src in CORPUS {
        // `run_tm_described` builds char machines; `tests/symbolic_tm.rs` holds the symbolic one's runs to rxm's.
        for &kind in EncodingKind::ALL {
            let (core, ty) = core_and_ty(src);
            // `interp::eval` is this project's reference interpreter for the mini-language `Core` AST
            // built above from a fixed test corpus — not a dynamic/untrusted code-execution primitive.
            let expected =
                redextape_core::interp::eval(&core).unwrap_or_else(|e| panic!("reference failed for {src}: {e:?}"));
            let d = run_tm_described(&core, kind, ty, TM_DEFAULT_CAPS)
                .unwrap_or_else(|r| panic!("{src} did not run: {r:?}"));
            let TmRun::Ran { tapes } = &d.run else { panic!("{src} under {kind:?}: {:?}", d.run) };
            let got = decode_tape_ty(tapes, &d.header.result, &*d.header.encoding());
            assert_eq!(got, Some(expected), "{src} under {kind:?}");
        }
    }
}

/// `run_tm_described` returns `Ok` for a run that never reached a value.
///
/// THE TRAP THIS PINS: its `Err` arm carries only `LowerError`/`TooLarge`, so `Overflow` and `HitCap`
/// come back as `Ok` with a `machine` and `header` that print as a complete, self-describing `.tm`
/// file. Nothing about that file says the run failed. And the overflow guard is a rule-less non-accept
/// state — which HALTS — so a reader's `status != Halted` check passes too, and it decodes whatever
/// the guard left on the tapes.
///
/// Any consumer of `run_tm_described` must inspect `.run`; this test is what tells the next one that
/// `Ok` is not the same as "produced a value".
#[test]
fn a_described_run_can_be_ok_without_having_produced_a_value() {
    // 100 exceeds `Unary`'s strict `v < width` bound at every width up to `MAX_FIELD_WIDTH` (64).
    let (core, ty) = core_and_ty("50 + 50");
    let d = run_tm_described(&core, EncodingKind::Unary, ty, TM_DEFAULT_CAPS)
        .expect("lowering succeeds — the failure is at RUN time, which is the whole point");
    assert!(matches!(d.run, TmRun::Overflow), "expected Overflow inside an Ok DescribedRun, got {:?}", d.run);
}

/// The same program under `Binary` succeeds — so the refusal above is the ENCODING's limit, not the
/// program's, and the two encodings genuinely disagree on a program a person would plausibly type.
/// That disagreement is why `emit`'s diagnostic points at `--encoding binary` as an actionable fix.
#[test]
fn the_program_unary_refuses_succeeds_under_binary() {
    let (core, ty) = core_and_ty("50 + 50");
    let expected = redextape_core::interp::eval(&core).expect("reference runs");
    let d = run_tm_described(&core, EncodingKind::Binary, ty, TM_DEFAULT_CAPS).expect("runs");
    let TmRun::Ran { tapes } = &d.run else { panic!("expected Ran under Binary, got {:?}", d.run) };
    assert_eq!(decode_tape_ty(tapes, &d.header.result, &*d.header.encoding()), Some(expected));
}

/// The OTHER way an `Ok` `DescribedRun` can carry no value: the machine never halted.
///
/// `head(nil)` dereferences a nil pointer, which the TM resolves by SPINNING to a cap (matching λ's Ω
/// and the reference's `RuntimeError`), so `run_tm_described` returns `Ok` with `TmRun::HitCap`. Like
/// the `Overflow` case above, the `machine` and `header` alongside it still print as a complete,
/// self-describing file that a reader would happily simulate and decode.
///
/// This case is cheap to hold, and it is the second of exactly two ways `Ok` can mean "did not
/// produce a value".
#[test]
fn a_described_run_can_be_ok_because_it_never_halted() {
    let (core, ty) = core_and_ty("head(nil)");
    let d = run_tm_described(&core, EncodingKind::Unary, ty, TM_DEFAULT_CAPS)
        .expect("lowering succeeds — the failure is at RUN time");
    assert!(matches!(d.run, TmRun::HitCap), "expected HitCap inside an Ok DescribedRun, got {:?}", d.run);
}
