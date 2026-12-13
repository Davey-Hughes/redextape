//! Optionality property 2 over GENERATED machines and headers, alongside the `tm_bank_invariant` and
//! `tm_width_equivalence` proptests.
//!
//! The generator must produce headers in the normal form `TmHeader::new` maintains — empty tapes
//! dropped, indices ascending, no duplicates — because a header outside that form is not a value the
//! type can hold, and asserting a round-trip over one would be asserting a property `TmHeader` does
//! not have.

// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use proptest::prelude::*;
use redextape_core::tm::{
    EncodingKind, MIN_FIELD_WIDTH, Machine, Move, PINNED_FIELD_WIDTHS, Rule, State, StateId, TmHeader, parse_tm_full,
    print_tm_with,
};
use redextape_core::ty::Ty;

/// The tape alphabet `['_', '#', '1', '0', '@']` (spec D4 / this project's own encodings), also used
/// for rule read/write symbols: every member is representable (never `* ; [ ]` or whitespace), so a
/// machine built from it always clears `Machine::validate()`.
fn arb_symbol() -> impl Strategy<Value = char> {
    prop_oneof![Just('_'), Just('#'), Just('1'), Just('0'), Just('@')]
}

fn arb_move() -> impl Strategy<Value = Move> {
    prop_oneof![Just(Move::L), Just(Move::R), Just(Move::S)]
}

/// One rule at a fixed tape `arity`, with `next` in range for a machine of `n_states` states. Reads and
/// writes are sometimes the wildcard (`None`), otherwise a representable symbol — both print/parse
/// cleanly, so every generated machine clears `Machine::validate()`.
fn arb_rule(arity: usize, n_states: u32) -> impl Strategy<Value = Rule> {
    (
        prop::collection::vec(prop::option::of(arb_symbol()), arity),
        prop::collection::vec(prop::option::of(arb_symbol()), arity),
        prop::collection::vec(arb_move(), arity),
        0..n_states,
    )
        .prop_map(|(read, write, moves, next)| Rule { read, write, moves, next })
}

/// A state's shape (accept flag + rules), WITHOUT a name — `arb_machine` assigns names by position so
/// every generated machine has unique, validate()-clean state names by construction. An accept state
/// carries no rules (`Machine::validate()` requires this); otherwise 0..3 rules at the machine's arity.
fn arb_state_shape(arity: usize, n_states: u32) -> impl Strategy<Value = (bool, Vec<Rule>)> {
    prop_oneof![
        Just((true, Vec::new())),
        prop::collection::vec(arb_rule(arity, n_states), 0..3).prop_map(|rules| (false, rules)),
    ]
}

/// A validate()-clean machine: 1..=3 tapes, 1..=4 states, every rule's arity == tapes, every `next` and
/// `start` in range, unique identifier-ish state names (`s0`, `s1`, ...).
fn arb_machine(tapes: usize, n_states: u32) -> impl Strategy<Value = Machine> {
    (0..n_states, prop::collection::vec(arb_state_shape(tapes, n_states), n_states as usize)).prop_map(
        move |(start, shapes)| {
            let states = shapes
                .into_iter()
                .enumerate()
                .map(|(i, (accept, rules))| State { name: format!("s{i}"), accept, rules })
                .collect();
            Machine { states, start: start as StateId, tapes }
        },
    )
}

fn arb_encoding() -> impl Strategy<Value = EncodingKind> {
    // Derived from `EncodingKind::ALL`, not written out: a hand-listed strategy would keep generating
    // only the encodings someone remembered, and the generator is exactly where that goes unnoticed.
    proptest::sample::select(EncodingKind::ALL)
}

fn arb_result_ty() -> impl Strategy<Value = Ty> {
    let fun = |ps: Vec<Ty>, r: Ty| Ty::Fun(ps, Box::new(r));
    let succ = fun(vec![Ty::Nat], Ty::Nat);
    prop_oneof![
        Just(Ty::Nat),
        Just(Ty::Bool),
        Just(Ty::Unit),
        Just(Ty::List(Box::new(Ty::Nat))),
        Just(succ.clone()),
        Just(fun(Vec::new(), Ty::Nat)),
        Just(fun(vec![succ.clone(), Ty::List(Box::new(Ty::Bool))], succ.clone())),
        Just(Ty::List(Box::new(fun(vec![succ.clone()], Ty::Unit)))),
        Just(Ty::Char),
        Just(Ty::String),
        Just(Ty::List(Box::new(Ty::String))),
        Just(fun(vec![Ty::String], Ty::List(Box::new(Ty::Char)))),
        Just(Ty::Tuple(vec![Ty::Nat, Ty::List(Box::new(Ty::Bool))])),
        Just(Ty::List(Box::new(Ty::Tuple(vec![Ty::Nat, Ty::Bool, Ty::Unit])))),
        Just(fun(vec![Ty::Tuple(vec![Ty::Nat, Ty::Nat])], Ty::Tuple(vec![succ, Ty::Bool]))),
    ]
}

/// A non-empty cell run over the tape alphabet — empty runs are excluded on purpose, since
/// `TmHeader::new` drops an empty entry and a generator that produced one would be exercising the "no
/// tape line at all" case, which the indices strategy already covers by sometimes choosing zero
/// entries, rather than the "a tape line survives" case.
fn arb_tape_cells() -> impl Strategy<Value = Vec<char>> {
    prop::collection::vec(arb_symbol(), 1..8)
}

/// 0..3 DISTINCT tape indices, all `< tapes`, in ASCENDING order — exactly the normal form
/// `TmHeader::new` maintains, so the header this produces is already in the one shape a round-trip can
/// hold. Generating an out-of-order or duplicate-laden `Vec` and asserting the round-trip over it would
/// be asserting a property `TmHeader` does not have (see the module doc).
fn arb_tape_indices(tapes: usize) -> impl Strategy<Value = Vec<usize>> {
    prop::collection::vec(0..tapes, 0..=3usize.min(tapes)).prop_map(|mut v| {
        v.sort_unstable();
        v.dedup();
        v
    })
}

/// A `(Machine, TmHeader)` pair whose header's tape indices are always `< machine.tapes` — the
/// constraint `TmHeader::finish`'s out-of-range check enforces on a real file, and without which the
/// generated header could never legitimately describe the generated machine. The header's field width
/// is drawn from `widths`.
fn arb_machine_and_header(
    widths: impl Strategy<Value = usize> + Clone + 'static,
) -> impl Strategy<Value = (Machine, TmHeader)> {
    (1usize..=3, 1u32..=4).prop_flat_map(move |(tapes, n_states)| {
        (
            arb_machine(tapes, n_states),
            arb_encoding(),
            widths.clone(),
            0u32..8,
            arb_result_ty(),
            arb_tape_indices(tapes),
        )
            .prop_flat_map(move |(machine, encoding, width, slots, result, indices)| {
                let n = indices.len();
                prop::collection::vec(arb_tape_cells(), n).prop_map(move |cells| {
                    let tape_entries: Vec<(usize, Vec<char>)> = indices.iter().copied().zip(cells).collect();
                    let header = TmHeader::new(encoding, width, slots, result.clone(), tape_entries);
                    (machine.clone(), header)
                })
            })
    })
}

/// The pinned widths under the auto-fit search's floor, which a generator that keeps to the search's
/// range never draws.
fn narrow_widths() -> std::ops::Range<usize> {
    *PINNED_FIELD_WIDTHS.start()..MIN_FIELD_WIDTH
}

/// One `(Machine, TmHeader)` pair at EACH narrow width, then one at a width drawn from all of
/// `PINNED_FIELD_WIDTHS`. Each narrow width is a pair of its own in every case rather than a value the
/// draw might land on, because a draw from 64 widths misses one of the three in some runs.
fn arb_pairs_at_every_narrow_width() -> impl Strategy<Value = Vec<(Machine, TmHeader)>> {
    let mut pairs: Vec<BoxedStrategy<(Machine, TmHeader)>> =
        narrow_widths().map(|w| arb_machine_and_header(Just(w)).boxed()).collect();
    pairs.push(arb_machine_and_header(PINNED_FIELD_WIDTHS).boxed());
    pairs
}

proptest! {
    /// PROPERTY 2, over generated machines and headers rather than the hand-built/corpus ones
    /// `tests/tm_header.rs` and `tm/syntax.rs` already pin: a header printed alongside its machine is a
    /// header (and machine) parsed back, equal, with no diagnostics. Every case covers the pinned
    /// widths 1, 2 and 3, under the auto-fit floor, and one width from the whole pinned range.
    #[test]
    fn a_generated_header_round_trips_through_the_text_form(pairs in arb_pairs_at_every_narrow_width()) {
        let widths: Vec<usize> = pairs.iter().map(|(_, h)| h.width).collect();
        // Written out, not read from `narrow_widths()`: a check derived from the generator would follow
        // it to any floor and could never fail.
        prop_assert!(
            [1, 2, 3].iter().all(|w| widths.contains(w)),
            "every case must hold a header at each of the widths 1, 2 and 3; got {:?}",
            widths
        );
        for (m, h) in pairs {
            prop_assert!(m.validate().is_empty(), "generated machine must be validate()-clean: {:?}", m.validate());
            let text = print_tm_with(&m, &h);
            let doc = parse_tm_full(&text);
            prop_assert_eq!(
                (doc.machine, doc.header, doc.diagnostics),
                (Some(m), Some(h), Vec::new()),
                "round-trip over:\n{}",
                text
            );
        }
    }
}
