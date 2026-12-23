//! The symbolic text form's round trip over generated machines, beside the lowered ones
//! `tests/symbolic_text.rs` sweeps: the lowering never emits some operators, orders of tapes and odd state
//! names that the format allows.

// Test target: a fixture that fails to build is the failure this file reports, so it panics on purpose.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use proptest::prelude::*;
use proptest::sample::{select, subsequence};
use redextape_core::tm::symbolic::{
    Expr, FIXED_TAPES, Machine, OPERATORS, Pat, Rule, State, TapeRole, Write, parse_symbolic_nav, print_symbolic,
};
use redextape_core::tm::{Move, Reg};
use redextape_core::ty::Ty;

/// State names, among them ones spelled as a tape, a keyword or punctuation of the format.
const NAMES: [&str; 12] =
    ["pc0", "ret.pop", "overflow", "r0", "shared", "if", "goto", "->", "f(x)", "a,b", "_", "naïve"];

/// `rr` and any other registers, each on a tape of its own or on the shared one, with any of the fixed tapes,
/// in any order.
fn arb_tapes() -> impl Strategy<Value = Vec<TapeRole>> {
    let others = vec![Reg::Loc(0), Reg::Loc(1), Reg::Loc(u32::MAX), Reg::Arg(0), Reg::Arg(12)];
    let regs = subsequence(others, 0..=5).prop_flat_map(|mut regs| {
        regs.push(Reg::Rr);
        let n = regs.len();
        (Just(regs).prop_shuffle(), prop::collection::vec(any::<bool>(), n))
    });
    (regs, subsequence(FIXED_TAPES.to_vec(), 0..=FIXED_TAPES.len())).prop_flat_map(|((regs, shares), fixed)| {
        let (shared, own): (Vec<_>, Vec<_>) = regs.into_iter().zip(shares).partition(|&(_, share)| share);
        let shared: Vec<Reg> = shared.into_iter().map(|(r, _)| r).collect();
        let shared = (!shared.is_empty()).then_some(TapeRole::Shared(shared));
        let own = own.into_iter().map(|(r, _)| TapeRole::Reg(r));
        Just(own.chain(shared).chain(fixed).collect::<Vec<_>>()).prop_shuffle()
    })
}

/// An expression at most four operations deep over `tapes` tapes.
fn arb_expr(tapes: usize) -> impl Strategy<Value = Expr> {
    let leaf = prop_oneof![
        any::<u64>().prop_map(Expr::Lit),
        select(vec![0, 1, u64::MAX]).prop_map(Expr::Lit),
        (i64::MIN..0).prop_map(Expr::IntLit),
        select(vec![-1, i64::MIN]).prop_map(Expr::IntLit),
        (0..tapes).prop_map(Expr::At),
    ];
    leaf.prop_recursive(4, 24, 2, |e| {
        prop_oneof![
            4 => (select(OPERATORS.to_vec()), e.clone(), e.clone())
                .prop_map(|(op, a, b)| Expr::Bin(op, Box::new(a), Box::new(b))),
            1 => e.clone().prop_map(|e| Expr::NatToInt(Box::new(e))),
            1 => e.prop_map(|e| Expr::IntToNat(Box::new(e))),
        ]
    })
}

/// A rule over `roles` that goes to one of `states` states and writes and moves no tape twice.
fn arb_rule(roles: &[TapeRole], states: u32) -> impl Strategy<Value = Rule> + use<> {
    let n = roles.len();
    let moving: Vec<usize> = (0..n).filter(|&t| roles[t].moves()).collect();
    let most = moving.len();
    let pat = select(vec![Pat::Blank, Pat::Mark, Pat::Number]);
    let write = prop_oneof![1 => Just(Write::Blank), 3 => arb_expr(n).prop_map(Write::Value)];
    let writes = subsequence((0..n).collect::<Vec<_>>(), 0..=n.min(3)).prop_shuffle().prop_flat_map(move |tapes| {
        let values = prop::collection::vec(write.clone(), tapes.len());
        values.prop_map(move |values| tapes.iter().copied().zip(values).collect::<Vec<_>>())
    });
    let moves = subsequence(moving, 0..=most).prop_shuffle().prop_flat_map(|tapes| {
        let ways = prop::collection::vec(select(vec![Move::L, Move::R]), tapes.len());
        ways.prop_map(move |ways| tapes.iter().copied().zip(ways).collect::<Vec<_>>())
    });
    let tests = prop::collection::vec((0..n, pat), 0..=2);
    (tests, prop::option::of(arb_expr(n)), writes, moves, 0..states)
        .prop_map(|(tests, guard, writes, moves, next)| Rule { tests, guard, writes, moves, next })
}

fn arb_machine() -> impl Strategy<Value = Machine> {
    (arb_tapes(), 1usize..=4).prop_flat_map(|(tapes, n)| {
        let states = u32::try_from(n).unwrap();
        let rules = prop_oneof![
            1 => Just(None),
            3 => prop::collection::vec(arb_rule(&tapes, states), 0..=3).prop_map(Some),
        ];
        let names = subsequence(NAMES.to_vec(), n).prop_shuffle();
        (Just(tapes), names, prop::collection::vec(rules, n), 0..states).prop_map(|(tapes, names, rules, start)| {
            let states = names
                .into_iter()
                .zip(rules)
                .map(|(name, rules)| State {
                    name: name.to_string(),
                    accept: rules.is_none(),
                    rules: rules.unwrap_or_default(),
                })
                .collect();
            Machine { tapes, states, start }
        })
    })
}

fn arb_result() -> impl Strategy<Value = Ty> {
    select(vec![
        Ty::Nat,
        Ty::Int,
        Ty::Bool,
        Ty::Unit,
        Ty::String,
        Ty::List(Box::new(Ty::Int)),
        Ty::Tuple(vec![Ty::Char, Ty::List(Box::new(Ty::Bool))]),
        Ty::Fun(vec![Ty::Nat], Box::new(Ty::Int)),
    ])
}

proptest! {
    #[test]
    fn print_then_parse_is_the_same_machine(m in arb_machine(), ty in arb_result()) {
        prop_assert_eq!(m.validate(), Vec::<String>::new(), "the generator must build valid machines");
        let text = print_symbolic(&m, &ty);
        let (d, _) = parse_symbolic_nav(&text);
        prop_assert_eq!((d.machine, d.result, d.diagnostics), (Some(m), Some(ty), Vec::new()), "over:\n{}", text);
    }
}
