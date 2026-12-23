//! §10.4: every Core node maps into BOTH backends — with the exclusions the module doc of
//! `sourcemap.rs` spells out, each pinned here rather than papered over.
//!
//! The TM half's claim is deliberately NOT "every node has a state block". `lower_rxm` emits no
//! instruction at all for a transparent binder, so demanding a block for one can only be satisfied by
//! inventing an owner — which is exactly the fallback this suite exists to forbid. The claim is
//! "every node OF A KIND THAT EMITS CODE has a non-empty block", and its complement
//! (`transparent_nodes_map_to_none`) is asserted just as hard: an empty map would fail the first test
//! and a nearest-ancestor fallback would fail the second, so neither half can go vacuous alone.

// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::core::{Core, NodeId};
use redextape_core::sourcemap::SourceMap;
use redextape_core::tm::{
    EncodingKind, LowerError, MIN_FIELD_WIDTH, Program, Unary, defunc, lower_rxm, lower_tm_mapped, print_rxm_mapped,
};

mod common;
use common::core_of;

/// First-order demos, copied from `examples/tm_demo.rs`'s `first_order` array, plus four programs
/// that array does not contain: a `Let`-bound lambda and a mutually recursive group, each nested under
/// an outer `let` so the construct itself is NOT the root (the root always emits regardless of what
/// `classify` says about its kind — see `classify`'s doc — so a root example cannot pin these arms);
/// a self-assigning `Var` that exercises `lower_rxm`'s `src == dst` short-circuit through an `If`;
/// `else if`, `&&`, `||` and `!` together, whose desugar makes up `If`s and `Bool`s; a tuple; two nested
/// `for` loops, `EXIT_DEMOS`' fifth, two `match`es, a `panic`, an `assert`, two enums, a variant `match`,
/// `if let` beside `while let`, and a `String` join. Both backends accept these, so both halves must cover them.
const BOTH_BACKENDS: &[&str] = &[
    "1 + 2 * 3",
    "3 - 5",
    "if 2 > 1 { 10 } else { 20 }",
    "let x = 1; let y = x + x; y * 3",
    "let mut x = 1; x = x + 10; x = x * 2; x",
    "let mut n = 4; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc",
    "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)",
    "[1, 2, 3]",
    "head(cons(1, cons(2, nil)))",
    "let a = 1; let f = |x| x + 1; f(2) + a",
    "let a = 1; fn even(n) { if n == 0 { 1 } else { odd(n - 1) } } \
     fn odd(n) { if n == 0 { 0 } else { even(n - 1) } } even(4) + a",
    "let mut x = 1; x = if x > 0 { x } else { 0 }; x",
    "let a = 3; if !(a > 5) && a > 1 || a == 0 { 1 } else if a > 2 { 2 } else { 0 }",
    "let mut s = 0; for i in 0..3 { for j in 0..2 { s = s + i + j; } } s",
    // A string literal: a cons chain whose every character is a node of its own.
    "let s = \"ab\"; string(chars(s))",
    // `continue` and an `if` without `else`: the flags, guards and loop tests desugar makes up.
    "let mut s = 0; let mut i = 0; while i < 5 { i = i + 1; if i > 1 { if i == 3 { continue; } s = s + 2; } else { s = s + 1; } s = s + 5; } s",
    // A tuple, a projection and a destructuring `let`, which desugar to `$cons`, `$head` and `$tail`.
    "let t = (1, (2, 3)); let (a, b) = t.1; a + b + t.0",
    "true != false",
    "[[1], []] == [[1], []]",
    "(\"1\", [(2, '3')]) == (\"1\", [(2, '3')])",
    // A list loop around an inclusive range, with compound assignment: three hidden names per loop.
    "let mut s = 0; for x in [1, 2] { for i in 1..=x { s += i; } } s",
    // `match`, which desugars to `$match{n}`, `$part{n}`, `$is_empty` tests and an `If` per tested arm.
    "fn sum(xs) { match xs { [] => 0, [h, t @ ..] => h + sum(t) } } sum([1, 2, 3])",
    "match (0, 5) { (x, 0) | (0, x) => x, _ => 9 }",
    // A `panic` in the arm the recursion never reaches, and an `assert` in a loop: a `Fail` node, and
    // the `If` the desugar builds around the rest of the block, each covered.
    "fn get(xs, i) { if is_empty(xs) { panic(\"index out of range\") } else if i == 0 { head(xs) } else { get(tail(xs), i - 1) } } get([4, 5, 6], 2)",
    "let mut n = 3; let mut acc = 0; while n > 0 { assert(n <= 3, \"n grew\"); acc = acc + n; n = n - 1; } acc",
    // Enum variants, called and bare, whose tag and cells desugar makes up and points at the path.
    "enum Tree { Leaf, Node(Tree, Nat, Tree) } fn build(n: Nat) -> Tree { if n == 0 { Tree::Leaf } else { Tree::Node(build(n - 1), n, Tree::Leaf) } } build(3)",
    "enum Option<T> { None, Some(T) } [Option::None, Option::Some(1)]",
    // A `match` on variants: the tag tests and field reads desugar points at the paths and patterns.
    "enum Tree { Leaf, Node(Tree, Nat, Tree) } fn sum(t) { match t { Tree::Leaf => 0, Tree::Node(l, v, r) => sum(l) + v + sum(r) } } \
     fn depth(t) { match t { Tree::Leaf => 0, Tree::Node(l, _, r) => { let a = depth(l); let b = depth(r); if a > b { a + 1 } else { b + 1 } } } } \
     let e = Tree::Leaf; let t = Tree::Node(Tree::Node(e, 1, e), 2, Tree::Node(Tree::Node(e, 3, e), 4, e)); (sum(t), depth(t))",
    // `if let` and `while let`, whose fallback arms point at `else` and `while`.
    "enum Option<T> { None, Some(T) } fn f(a, b) { let mut n = 0; if let Option::Some(x) = a { n = x; } \
     if let Option::Some(y) = b { n = n + y * 10; } else if let Option::None = a { n = 9; } n } \
     let mut q = [Option::Some(1), Option::None]; let mut s = 0; while let [Option::Some(x), r @ ..] = q { q = r; s = s + x; } \
     f(Option::None, Option::Some(2)) + s",
    // `String` joins and orderings, whose root helpers desugar makes up and points at the operator.
    "let mut s = \"1\" + \"2\"; s += \"3\"; s < \"2\" && \"0\" <= s",
    // `==` on a struct holding a list of itself: its helper and its list's call each other, so they share
    // one root `LetRecGroup`, and every node of both points at the comparison.
    "struct T { v: Nat, kids: List<T> } let t = T { v: 1, kids: [T { v: 2, kids: [] }] }; t == T { v: 1, kids: [] }",
];

/// Higher-order demos, from `examples/tm_demo.rs`'s `higher_order` array. EVERY ONE of these is
/// rejected by `lower_rxm` and reaches the TM half only through `defunc` — which is the point: a
/// corpus that is entirely first-order never runs `lower_program_mapped`'s defunc branch, and an
/// invariant that holds only on the direct path (such as "the root is always covered") looks true
/// forever. The λ backend accepts every one, so the λ half is still exhaustive for them; the TM half is
/// NOT, because `defunc` rewrites the tree and a node it dissolves has no lowering left to point at.
const HIGHER_ORDER: &[&str] = &[
    "fn apply2(f, x) { f(x) } fn add1(x) { x + 1 } apply2(add1, 5)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } \
     fn add1(x) { x + 1 } [3, 1, 2].map(add1)",
    "let n = 5; fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } \
     [1, 2, 3].map(|x| x + n)",
    "fn ap(f, x) { f(x) } let add = |y| |z| y + z; ap(ap(add, 4), 5)",
    // A variant passed as a function: the constructor lambda desugar builds at the path.
    "enum Option<T> { None, Some(T) } fn ap(f, x) { f(x) } ap(Option::Some, 3)",
    // A root `let` a function used as a value reads, which `defunc` passes as an extra.
    "let base = 10; fn f(x) { x + base } fn ap(g, x) { g(x) } ap(f, 5)",
    // A cycle through `t`'s own dispatcher, which `defunc` emits as one binding group.
    "fn inc(x) { x + 1 } fn t(g) { g(3) } fn ap(h, y) { h(y) } t(inc) + ap(t, inc)",
];

/// Every `NodeId` appearing anywhere in the tree. Iterative on purpose — see the note below.
fn all_ids(core: &redextape_core::core::Core) -> Vec<u32> {
    let mut out = Vec::new();
    let mut stack = vec![core];
    while let Some(n) = stack.pop() {
        out.push(n.id());
        n.for_each_child(&mut |c| stack.push(c));
    }
    out
}

/// The first node (in an unspecified but deterministic order) matching `pred`, for the hand-checked
/// span fixtures below. Iterative, like every other `Core` walk in this suite.
fn find_first<'a>(core: &'a Core, pred: &dyn Fn(&Core) -> bool) -> Option<&'a Core> {
    let mut stack = vec![core];
    while let Some(n) = stack.pop() {
        if pred(n) {
            return Some(n);
        }
        n.for_each_child(&mut |c| stack.push(c));
    }
    None
}

/// The four conversions, the identity at run time: `lower_builtin_apply` lowers an `Apply` of one straight
/// into `dst`, so the call emits nothing of its own and `classify` counts it transparent. No `BOTH_BACKENDS`
/// program defines a function of one of these names, which would make its call a `Call`.
const CONVERSIONS: [&str; 4] = ["chars", "string", "code", "char"];

fn is_conversion(callee: &Core) -> bool {
    matches!(callee, Core::Var(_, f) if CONVERSIONS.contains(&f.as_str()))
}

/// Split every node into (emits at least one instruction of its own, emits none), by the rule
/// `lower_rxm::lower_inner` actually follows: an instruction is billed to `ctx.current`, which each
/// `lower_into` sets to the node it is lowering, so a node "emits code" iff its own arm calls
/// `ctx.emit`/`lower_function*` outside of a nested `lower_into`. Reading it off that function:
///
/// * `Lambda` — never reaches `lower_into` at all in a program that lowers. The `Let`/`LetRec` arms
///   destructure its params and body and lower the BODY under its own id; a `Lambda` that does reach
///   `lower_into` is a function-as-a-value, i.e. `Unsupported`, i.e. no lowering to map.
/// * `Seq` and `Demand` — `lower_into` calls (two, and one in the value's place) and nothing else.
/// * `Let` with a non-`Lambda` value (mutable or not) — a register allocation, then two `lower_into`
///   calls. The binder itself is free. A `Let` whose value IS a `Lambda` takes the
///   `lower_function` path instead and emits that subroutine's `jmp`/`mov`/`ret` under the LET's id.
/// * the callee `Var` of an `Apply` — read off as a label by the `Apply` arm (user function OR
///   builtin), never lowered into a register.
/// * a non-callee `Var` whose resolved register is the SAME register `lower_into` is asked to fill
///   (the `if src != dst` in `lower_rxm.rs`'s `lower_inner`, in its `Core::Var` arm) — emits nothing,
///   not even a `Mov`. `dst` only ever equals a variable's own slot while lowering the value of an
///   `Assign` to that same name (`Assign` looks the slot up and lowers its value straight into it),
///   and that identity survives being handed down through `If`'s branches, a non-shadowing
///   `Let`/`LetRec`/`LetRecGroup` body, or `Seq`'s second half — every other position (a
///   `BinOp`/`Apply`/`While` operand, an `Assign`'s own destination, a fresh `Let` binder's value slot)
///   always lowers into a brand-new register, so the identity cannot survive into it. `target_name`
///   below tracks exactly this propagation; every other `Var` emits `Mov`/`Nil`.
///
/// Everything else emits: `Nat`/`Bool`/`Unit` (`Li`), `BinOp` (`Bin`), `If` (`Jz`+`Jmp`), `While`
/// (`Jz`+`Jmp`+`Li`), `Assign` (`Li`), `Apply` (`Call` or a builtin instruction), `LetRec` /
/// `LetRecGroup` (the group's `jmp skip` and each body's `ret`), `Fail` (`Fail`).
///
/// THE ROOT ALWAYS EMITS, whatever its kind: `lower_rxm_mapped` sets `ctx.current = core.id()` and
/// emits the program's terminating `Halt` itself, so a transparent construct at top level still owns
/// that one block.
///
/// Iterative, like every other `Core` walk — see `Core::for_each_child`'s doc.
fn classify(core: &Core) -> (Vec<NodeId>, Vec<NodeId>) {
    let (mut emits, mut transparent) = (Vec::new(), Vec::new());
    // Third field: `target_name`, `Some(x)` iff this node is lowered with `dst` == the register
    // `Assign(x, ..)` resolved for `x` — see `classify`'s doc's `Var` bullet. Only `Assign`'s `value`
    // starts a chain, and only `If`'s branches / a non-shadowing `Let`/`LetRec`/`LetRecGroup` body /
    // `Seq`'s second half carry it further; every other position resets it to `None` because that
    // position always lowers into a freshly allocated register instead.
    let mut stack: Vec<(&Core, bool, Option<&str>)> = vec![(core, false, None)];
    while let Some((n, is_callee, target_name)) = stack.pop() {
        let emits_here = n.id() == core.id()
            || match n {
                Core::Lambda(..) | Core::Seq(..) | Core::Demand(..) => false,
                Core::Apply(_, callee, _) if is_conversion(callee) => false,
                Core::Var(_, name) => !is_callee && target_name != Some(name.as_str()),
                Core::Let { value, .. } => matches!(value.as_ref(), Core::Lambda(..)),
                _ => true,
            };
        if emits_here {
            emits.push(n.id())
        } else {
            transparent.push(n.id())
        }
        match n {
            // Not `for_each_child`: only here does the callee/argument distinction exist.
            Core::Apply(_, callee, args) => {
                stack.push((callee, true, None));
                stack.extend(args.iter().map(|a| (a, false, None)));
            }
            Core::Assign(_, name, value) => stack.push((value, false, Some(name.as_str()))),
            Core::Demand(_, _, value) => stack.push((value, is_callee, target_name)),
            Core::If(_, c, t, e) => {
                stack.push((c, false, None));
                stack.push((t, false, target_name));
                stack.push((e, false, target_name));
            }
            Core::Seq(_, first, then) => {
                stack.push((first, false, None));
                stack.push((then, false, target_name));
            }
            Core::Let { name, value, body, .. } => {
                // A `Let`-bound lambda's name is a call label (`ctx.fn_scopes`), never a value slot
                // (`ctx.scopes`), so it cannot shadow `target_name` in `ctx.resolve`.
                let is_fn_let = matches!(value.as_ref(), Core::Lambda(..));
                let shadowed = !is_fn_let && target_name == Some(name.as_str());
                stack.push((value, false, None));
                stack.push((body, false, if shadowed { None } else { target_name }));
            }
            Core::LetRec { value, body, .. } => {
                // The bound name is a call label too, same as a `Let`-bound lambda: never shadows.
                stack.push((value, false, None));
                stack.push((body, false, target_name));
            }
            Core::LetRecGroup(_, bindings, body) => {
                stack.extend(bindings.iter().map(|(_, v)| (v, false, None)));
                stack.push((body, false, target_name));
            }
            _ => n.for_each_child(&mut |c| stack.push((c, false, None))),
        }
    }
    (emits, transparent)
}

#[test]
fn every_core_node_maps_into_both_backends() {
    for src in BOTH_BACKENDS {
        let core = core_of(src);
        // `classify` is honest only about the first-order path; a corpus entry that silently routes
        // through defunc would still pass the loop below (its TM keys would just be a subset of
        // `defunc`'s rewritten tree) with a misleading "inherited a TM block" failure mode instead.
        assert!(lower_rxm(&core).is_ok(), "{src:?}: does not lower first-order, so `classify` is not valid for it");
        let map = SourceMap::build(&core, &Unary::default());
        for id in all_ids(&core) {
            assert!(map.node_to_lambda.contains_key(&id), "{src:?}: node {id} has no lambda path");
        }
        let (emits, _) = classify(&core);
        assert!(!emits.is_empty(), "{src:?}: no node emits code — the TM half of this case is vacuous");
        for id in emits {
            let block = map.node_to_tm.get(&id).map(Vec::as_slice).unwrap_or(&[]);
            assert!(!block.is_empty(), "{src:?}: node {id} emits code but has an empty TM block");
        }
    }
}

/// The complement, and the regression guard against a fallback to the enclosing block: a node whose
/// lowering emitted nothing maps to `None`, NOT to the block of whatever encloses it. Deleting the
/// `emits_here` distinction cannot pass both this test and the one above.
#[test]
fn transparent_nodes_map_to_none() {
    let mut seen_kinds: Vec<&str> = Vec::new();
    for src in BOTH_BACKENDS {
        let core = core_of(src);
        let map = SourceMap::build(&core, &Unary::default());
        let (_, transparent) = classify(&core);
        for id in transparent {
            assert!(!map.node_to_tm.contains_key(&id), "{src:?}: transparent node {id} inherited a TM block");
        }
        let mut stack = vec![&core];
        while let Some(n) = stack.pop() {
            let kind = match n {
                Core::Lambda(..) => "Lambda",
                Core::Seq(..) => "Seq",
                Core::Demand(..) => "Demand",
                Core::Let { value, .. } if !matches!(value.as_ref(), Core::Lambda(..)) => "Let",
                Core::Apply(_, callee, _) if matches!(callee.as_ref(), Core::Var(..)) => "callee Var",
                _ => "",
            };
            if !kind.is_empty() && !seen_kinds.contains(&kind) {
                seen_kinds.push(kind);
            }
            n.for_each_child(&mut |c| stack.push(c));
        }
    }
    // Naming the kinds explicitly: if a future lowering starts billing one of these, the assertion
    // above starts failing and this list says which construct changed meaning.
    seen_kinds.sort_unstable();
    assert_eq!(
        seen_kinds,
        ["Demand", "Lambda", "Let", "Seq", "callee Var"],
        "the corpus must exercise every transparent kind"
    );
}

/// The defunc branch of `lower_program_mapped`, which a first-order corpus never reaches, and the TM
/// half built through it. The two halves are asserted SEPARATELY here — see `HIGHER_ORDER`'s doc for
/// why the TM half cannot be exhaustive.
#[test]
fn higher_order_programs_exercise_the_defunc_branch() {
    for src in HIGHER_ORDER {
        let core = core_of(src);
        assert!(lower_rxm(&core).is_err(), "{src:?}: lowers first-order, so it does not test the defunc branch");
        let map = SourceMap::build(&core, &Unary::default());
        let ids = all_ids(&core);
        for id in &ids {
            assert!(map.node_to_lambda.contains_key(id), "{src:?}: node {id} has no lambda path");
        }
        assert!(!map.node_to_tm.is_empty(), "{src:?}: the TM half must be usable through defunc");
        for id in map.node_to_tm.keys() {
            // Every key is a node of the ORIGINAL program: the ids `defunc` minted are excluded, so a
            // consumer never gets a key it cannot resolve back to source. (Not asserting the block is
            // non-empty here: every value in `node_to_tm` is built by `or_default().push(..)`, so it
            // cannot be empty — that would be an assertion with no way to fail.)
            assert!(ids.contains(id), "{src:?}: TM key {id} is not a node of the source program");
        }
    }
}

/// A golden that pins the actual composition, not just its non-emptiness. Everything else
/// here checks *whether* a node has a block; this checks *which states* it has, so an off-by-one in
/// `origins.get(*code_index)` — the exact inversion this module exists to perform — fails a test.
///
/// `3 - 5` lowers to `LiInt(l0,3); LiInt(l1,5); Bin(ISub,rr,l0,l1); Halt`, so `origins` is
/// `[Int(3), Int(5), BinOp, BinOp]` and shifting the lookup by one silently re-bills every state to
/// the next instruction's node (and drops `Int(3)` from the map entirely).
#[test]
fn a_known_node_maps_to_its_exact_state_block() {
    let core = core_of("3 - 5");
    let map = SourceMap::build(&core, &Unary::default());
    // Ids are minted left to right by `desugar`: 0 = `3`, 1 = `5`, 2 = the `BinOp` (the root).
    assert!(matches!(&core, Core::BinOp(2, ..)), "the golden assumes this exact id assignment");
    assert_eq!(
        map.node_to_tm.get(&0).map(Vec::as_slice),
        Some([2, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18].as_slice()),
        "the `3` literal"
    );
    assert_eq!(
        map.node_to_tm.get(&1).map(Vec::as_slice),
        Some([3, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37].as_slice()),
        "the `5` literal"
    );
    // The root's block starts with the two states that decode the operands and ends at the `Halt`.
    let root = map.node_to_tm.get(&2).map(Vec::as_slice).expect("the BinOp emits `Bin` and the program's `Halt`");
    assert_eq!(root.first(), Some(&4), "the `Bin` instruction's first state");
    assert_eq!(root.last(), Some(&439), "the trailing `Halt`");
    assert_eq!(root.len(), 404, "the `Bin` block plus the `Halt` block");
}

/// Every node the desugar mints resolves to a span, and every span is inside the source. Synthesized
/// nodes — the `Core::Unit` of a tail-less block, `LetRecGroup` scaffolding — inherit the nearest
/// enclosing expression's span rather than mapping to nothing: a highlighter wants the construct that
/// CAUSED the lowering, and `None` would leave holes exactly where the interesting lowering happened.
#[test]
fn every_core_node_resolves_to_an_in_bounds_source_span() {
    for src in BOTH_BACKENDS {
        let (program, _) = redextape_core::parser::parse(src);
        let Some(program) = program else { continue };
        let (core, spans) = redextape_core::desugar::desugar_mapped(&program);
        let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();

        for id in all_ids(&core) {
            let span = by_id.get(&id).unwrap_or_else(|| panic!("{src:?}: node {id} has no source span"));
            assert!(span.end <= src.len(), "{src:?}: node {id} span {span:?} past end of {} bytes", src.len());
            assert!(span.start <= span.end, "{src:?}: node {id} span {span:?} is inverted");
        }
    }
}

/// The source leg comes only from `build_prepared` (over a `Prepared`), which owns both sides so
/// they cannot disagree. `build` stays total and simply has no source leg — the same shape it already
/// uses for a λ backend that declines.
#[test]
fn build_prepared_populates_the_source_leg_and_build_does_not() {
    let src = "let x = 40; x + 2";
    let (program, _) = redextape_core::parser::parse(src);
    let program = program.expect("parses");
    let enc = redextape_core::tm::encoding::Unary::at(64);

    let prepared = redextape_core::sourcemap::Prepared::new(&program);
    let mapped = redextape_core::sourcemap::SourceMap::build_prepared(&prepared, &enc);
    let core = prepared.into_parts().0;
    assert!(!mapped.node_to_source.is_empty(), "build_prepared must fill the source leg");
    assert!(mapped.source_span(core.id()).is_some(), "the root must resolve");

    let plain = redextape_core::sourcemap::SourceMap::build(&core, &enc);
    assert!(plain.node_to_source.is_empty(), "build has no Program and must leave the leg empty");
    assert_eq!(plain.node_to_lambda, mapped.node_to_lambda, "the other legs must be identical");
    assert_eq!(plain.node_to_tm, mapped.node_to_tm, "the other legs must be identical");
}

/// Hand-checked, because "every node has SOME in-bounds span" (the test above) cannot catch a
/// plausible-but-wrong attribution — only a pinned example can. This one exercises the two synthesized
/// constructs where "the nearest enclosing expression" was a genuine judgment call rather than a
/// mechanical read of an AST field:
///
/// * `LetRecGroup`'s own id has no single member that owns it, so it inherits the HULL of the cycle's
///   own members' spans (the smallest `Span` covering both), not the whole block. This fixture puts the
///   unrelated `fn indep` BEFORE the cycle, which is the one arrangement where that hull happens to be
///   exactly the two members and nothing more — see
///   `letrecgroup_span_is_the_hull_and_can_cover_an_interleaved_non_member` below for the arrangement
///   where it is not.
/// * The `Seq` folded onto an `Assign`/`While` statement has no `Expr` of its own either — it is glue
///   between "do this statement" and "then do the rest" — so it is taken to mean the STATEMENT's span,
///   which is strictly more precise than falling all the way back to the enclosing block.
#[test]
fn letrecgroup_and_statement_seq_spans_are_precise_not_block_wide() {
    let src = "fn indep(n) { n } fn a(m) { b(m) } fn b(m) { a(m) } n = 1; while n < 3 { n = n + 1; } indep(1) + a(2)";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();

    // `a` and `b` call each other and sit back-to-back in the run, right after the unrelated `indep`.
    let ab = "fn a(m) { b(m) } fn b(m) { a(m) }";
    let ab_start = src.find(ab).expect("fixture contains a and b back to back");
    let group = find_first(&core, &|n| matches!(n, Core::LetRecGroup(..))).expect("expected a LetRecGroup");
    let group_span = by_id.get(&group.id()).copied().expect("the group has a span");
    assert_eq!(
        (group_span.start, group_span.end),
        (ab_start, ab_start + ab.len()),
        "the LetRecGroup must span exactly its own two members ({ab:?}), not the preceding `fn indep` \
         and not the trailing tail"
    );

    let assign_seq =
        find_first(&core, &|n| matches!(n, Core::Seq(_, first, _) if matches!(first.as_ref(), Core::Assign(..))))
            .expect("expected the Seq wrapping the assign statement");
    let assign_span = by_id.get(&assign_seq.id()).copied().expect("the assign's Seq has a span");
    assert_eq!(&src[assign_span.start..assign_span.end], "n = 1;", "the assign's Seq must span just that statement");

    let while_seq =
        find_first(&core, &|n| matches!(n, Core::Seq(_, first, _) if matches!(first.as_ref(), Core::While(..))))
            .expect("expected the Seq wrapping the while statement");
    let while_span = by_id.get(&while_seq.id()).copied().expect("the while's Seq has a span");
    assert_eq!(
        &src[while_span.start..while_span.end],
        "while n < 3 { n = n + 1; }",
        "the while's Seq must span just that statement, not the rest of the block"
    );
}

/// A `LetRecGroup`'s span is the hull of its members' own spans, but that is a HULL, not a SET — `Span`
/// is one contiguous `[start, end)` range, so it cannot exclude anything sitting inside that range. Put
/// an unrelated `fn indep` BETWEEN the two cycle members instead of before them (the arrangement the
/// test above uses, where the hull happens to be tight) and the hull has no choice but to cover it: the
/// group's span becomes exactly the whole three-`fn` run, `indep` included. That is a direct,
/// unavoidable consequence of representing the attribution as a single `Span` rather than a set of
/// spans — not a bug in the merge.
#[test]
fn letrecgroup_span_is_the_hull_and_can_cover_an_interleaved_non_member() {
    let src = "fn a(m) { b(m) } fn indep(n) { n } fn b(m) { a(m) } indep(1) + a(2)";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();

    // The whole run: `a`, then the unrelated `indep`, then `b` — `a` and `b` still call each other.
    let whole_run = "fn a(m) { b(m) } fn indep(n) { n } fn b(m) { a(m) }";
    let run_start = src.find(whole_run).expect("fixture contains the three-fn run");
    let group = find_first(&core, &|n| matches!(n, Core::LetRecGroup(..))).expect("expected a LetRecGroup");
    let group_span = by_id.get(&group.id()).copied().expect("the group has a span");
    assert_eq!(
        &src[group_span.start..group_span.end],
        whole_run,
        "the hull of `a` and `b`'s spans covers the interleaved `fn indep` sitting between them, so it \
         IS the whole run here — not because the group grew to include `indep`, but because a single \
         Span cannot express the hole `indep` would need"
    );
    assert_eq!((group_span.start, group_span.end), (run_start, run_start + whole_run.len()));
}

/// The span of every node `src`'s desugar made, keyed by id.
fn spans_of(src: &str) -> (Core, std::collections::BTreeMap<redextape_core::core::NodeId, redextape_core::span::Span>) {
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    (core, spans.into_iter().collect())
}

/// `&&`, `||` and `!` lower to a `Core::If` holding `Bool`s no source text wrote. The `If` and each
/// made-up `Bool` answer for the whole operator expression, by `desugar_mapped`'s rule; the operands
/// keep their own spans.
#[test]
fn short_circuit_and_bang_lowerings_point_at_the_operator_expression() {
    let text = |src: &str, s: redextape_core::span::Span| src[s.start..s.end].to_string();
    for (src, made_up_is_then) in [("1 > 0 && 2 > 1", false), ("1 > 0 || 2 > 1", true)] {
        let (core, by_id) = spans_of(src);
        let Core::If(id, cond, then, els) = &core else { panic!("{src}: expected an If, got {core:?}") };
        assert_eq!(text(src, by_id[id]), src, "{src}: the If");
        assert_eq!(text(src, by_id[&cond.id()]), "1 > 0", "{src}: the condition is the left operand");
        let (made_up, rhs) = if made_up_is_then { (then, els) } else { (els, then) };
        assert!(matches!(made_up.as_ref(), Core::Bool(..)), "{src}: expected a made-up Bool, got {made_up:?}");
        assert_eq!(text(src, by_id[&made_up.id()]), src, "{src}: the made-up Bool");
        assert_eq!(text(src, by_id[&rhs.id()]), "2 > 1", "{src}: the right operand");
    }
    let src = "!(1 > 0)";
    let (core, by_id) = spans_of(src);
    let Core::If(id, cond, then, els) = &core else { panic!("expected an If, got {core:?}") };
    assert_eq!(text(src, by_id[id]), src, "the If");
    assert_eq!(text(src, by_id[&cond.id()]), "1 > 0", "the condition is the operand");
    assert!(matches!((then.as_ref(), els.as_ref()), (Core::Bool(_, false), Core::Bool(_, true))));
    assert_eq!(text(src, by_id[&then.id()]), src, "the made-up false");
    assert_eq!(text(src, by_id[&els.id()]), src, "the made-up true");
}

/// A `for` loop's synthesized nodes, by `lower_for_at`'s rule: the `While` (and the hidden `let`s
/// around it) answer the whole statement, the test and the step answer the range they come from,
/// and the per-iteration `let i = $for` answers the loop variable.
#[test]
fn a_for_loops_synthesized_nodes_point_at_the_statement_the_range_and_the_variable() {
    let src = "let mut s = 0; for i in 0..3 { s = s + i; } s";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();
    let text = |n: &Core| {
        let sp = by_id.get(&n.id()).copied().unwrap_or_else(|| panic!("no span for {n:?}"));
        &src[sp.start..sp.end]
    };
    let node = |pred: &dyn Fn(&Core) -> bool, what: &str| {
        find_first(&core, pred).unwrap_or_else(|| panic!("no {what} in {core:?}"))
    };
    let while_ = node(&|n| matches!(n, Core::While(..)), "While");
    let lt = node(&|n| matches!(n, Core::BinOp(_, redextape_core::core::BinOp::ILt, ..)), "ILt");
    let step = node(&|n| matches!(n, Core::Assign(_, name, _) if name.starts_with("$for")), "step");
    let each = node(&|n| matches!(n, Core::Let { name, .. } if name == "i"), "let i");
    let counter = node(&|n| matches!(n, Core::Let { name, .. } if name.starts_with("$for")), "let $for");
    assert_eq!(text(while_), "for i in 0..3 { s = s + i; }");
    assert_eq!(text(counter), "for i in 0..3 { s = s + i; }");
    assert_eq!(text(lt), "0..3");
    assert_eq!(text(step), "0..3");
    assert_eq!(text(each), "i");
}

/// The rest of a `for` loop's synthesized nodes, by the same rule: the hidden `let $end` and the
/// `Seq` that places the loop before the block's rest answer the statement; the `Seq` that places
/// the step after the body, the step's `1` and the test's `$end` answer the range; the per-iteration
/// `let`'s value answers the loop variable.
#[test]
fn a_for_loops_other_synthesized_nodes_point_at_the_statement_the_range_and_the_variable() {
    let src = "let mut s = 0; for i in 0..3 { s = s + i; } s";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();
    let text = |n: &Core| {
        let sp = by_id.get(&n.id()).copied().unwrap_or_else(|| panic!("no span for {n:?}"));
        &src[sp.start..sp.end]
    };
    let node = |pred: &dyn Fn(&Core) -> bool, what: &str| {
        find_first(&core, pred).unwrap_or_else(|| panic!("no {what} in {core:?}"))
    };
    let hidden = |c: &Core, prefix: &str| matches!(c, Core::Let { name, .. } if name.starts_with(prefix));
    let end = node(&|n| hidden(n, "$end"), "let $end");
    let outer = node(&|n| matches!(n, Core::Seq(_, a, _) if hidden(a, "$for")), "outer Seq");
    let body_step = node(&|n| matches!(n, Core::Seq(_, _, b) if matches!(b.as_ref(), Core::Assign(..))), "body Seq");
    let one = node(&|n| matches!(n, Core::Int(_, 1)), "the step's 1");
    let end_var = node(&|n| matches!(n, Core::Var(_, name) if name.starts_with("$end")), "Var $end");
    let Core::Let { value: each_value, .. } = node(&|n| matches!(n, Core::Let { name, .. } if name == "i"), "let i")
    else {
        unreachable!("the predicate matched a Let")
    };
    assert_eq!(text(end), "for i in 0..3 { s = s + i; }", "let $end");
    assert_eq!(text(outer), "for i in 0..3 { s = s + i; }", "outer Seq");
    assert_eq!(text(body_step), "0..3", "body Seq");
    assert_eq!(text(one), "0..3", "the step's 1");
    assert_eq!(text(end_var), "0..3", "Var $end");
    assert_eq!(text(each_value), "i", "let i's value");
}

/// A list loop's synthesized nodes, by `lower_for_at`'s rule with the list standing for the range: the
/// `While` and the hidden `let $rest` answer the statement, the test and the step answer the list, and
/// the per-iteration `let x = $head($rest)` answers the loop variable.
#[test]
fn a_list_loops_synthesized_nodes_point_at_the_statement_the_list_and_the_variable() {
    let src = "let mut s = 0; for x in [1, 2] { s += x; } s";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();
    let text = |n: &Core| {
        let sp = by_id.get(&n.id()).copied().unwrap_or_else(|| panic!("no span for {n:?}"));
        &src[sp.start..sp.end]
    };
    let node = |pred: &dyn Fn(&Core) -> bool, what: &str| {
        find_first(&core, pred).unwrap_or_else(|| panic!("no {what} in {core:?}"))
    };
    let while_ = node(&|n| matches!(n, Core::While(..)), "While");
    let Core::While(_, test, _) = while_ else { unreachable!("the predicate matched a While") };
    let rest = node(&|n| matches!(n, Core::Let { name, .. } if name.starts_with("$rest")), "let $rest");
    let step = node(&|n| matches!(n, Core::Assign(_, name, _) if name.starts_with("$rest")), "step");
    let Core::Let { value: each_value, .. } = node(&|n| matches!(n, Core::Let { name, .. } if name == "x"), "let x")
    else {
        unreachable!("the predicate matched a Let")
    };
    let each = node(&|n| matches!(n, Core::Let { name, .. } if name == "x"), "let x");
    let stmt = "for x in [1, 2] { s += x; }";
    assert_eq!(text(while_), stmt, "While");
    assert_eq!(text(rest), stmt, "let $rest");
    assert_eq!(text(test), "[1, 2]", "the test");
    assert_eq!(text(step), "[1, 2]", "the step");
    assert_eq!(text(each), "x", "let x");
    assert_eq!(text(each_value), "x", "let x's value");
}

/// An inclusive range's synthesized nodes: `$more`'s `let` answers the statement, as the counter's does,
/// and both comparisons and both assignments of the step answer the range.
#[test]
fn an_inclusive_ranges_synthesized_nodes_point_at_the_statement_and_the_range() {
    let src = "let mut s = 0; for i in 1..=3 { s += i; } s";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();
    let text = |n: &Core| {
        let sp = by_id.get(&n.id()).copied().unwrap_or_else(|| panic!("no span for {n:?}"));
        &src[sp.start..sp.end]
    };
    let node = |pred: &dyn Fn(&Core) -> bool, what: &str| {
        find_first(&core, pred).unwrap_or_else(|| panic!("no {what} in {core:?}"))
    };
    use redextape_core::core::BinOp;
    let more = node(&|n| matches!(n, Core::Let { name, .. } if name.starts_with("$more")), "let $more");
    let le = node(&|n| matches!(n, Core::BinOp(_, BinOp::ILe, ..)), "ILe");
    let lt = node(&|n| matches!(n, Core::BinOp(_, BinOp::ILt, ..)), "ILt");
    let recheck = node(&|n| matches!(n, Core::Assign(_, name, _) if name.starts_with("$more")), "recheck");
    let advance = node(&|n| matches!(n, Core::Assign(_, name, _) if name.starts_with("$for")), "advance");
    assert_eq!(text(more), "for i in 1..=3 { s += i; }", "let $more");
    assert_eq!(text(le), "1..=3", "the first test");
    assert_eq!(text(lt), "1..=3", "the recheck's test");
    assert_eq!(text(recheck), "1..=3", "the recheck");
    assert_eq!(text(advance), "1..=3", "the advance");
}

/// A compound assignment's synthesized nodes all answer the statement; its value keeps its own span.
#[test]
fn a_compound_assignments_synthesized_nodes_point_at_the_statement() {
    let src = "let mut x = 1; x += 2 * 3; x";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();
    let text = |n: &Core| {
        let sp = by_id.get(&n.id()).copied().unwrap_or_else(|| panic!("no span for {n:?}"));
        &src[sp.start..sp.end]
    };
    let node = |pred: &dyn Fn(&Core) -> bool, what: &str| {
        find_first(&core, pred).unwrap_or_else(|| panic!("no {what} in {core:?}"))
    };
    use redextape_core::core::BinOp;
    let Core::Let { value, .. } =
        node(&|n| matches!(n, Core::Let { name, .. } if name.starts_with("$rhs")), "let $rhs")
    else {
        unreachable!("the predicate matched a Let")
    };
    let rhs = node(&|n| matches!(n, Core::Let { name, .. } if name.starts_with("$rhs")), "let $rhs");
    let store = node(&|n| matches!(n, Core::Assign(_, name, _) if name == "x"), "store");
    let add = node(&|n| matches!(n, Core::BinOp(_, BinOp::IAdd, ..)), "IAdd");
    assert_eq!(text(rhs), "x += 2 * 3;", "let $rhs");
    assert_eq!(text(store), "x += 2 * 3;", "the store");
    assert_eq!(text(add), "x += 2 * 3;", "x + $rhs");
    assert_eq!(text(value), "2 * 3", "the value");
}

/// The other synthesized-node judgment calls: a tail-less block's `Core::Unit` is scoped to THAT
/// block, not to whatever encloses it (pinning that "nearest enclosing" means the nearest one, not the
/// outermost one); a list literal's synthetic `$nil` inherits the whole list literal's span (its `$cons`
/// cells instead inherit their own element's span — the one case where "nearest enclosing" and "what
/// produced this node" diverge, pinned separately below by
/// `list_literal_cons_cells_point_at_their_own_elements`); and a UFCS method call's synthesized callee
/// `Var` inherits the whole call's span rather than the method name's own `name_span` — feeding it
/// `name_span` instead would move the sourcemap entry this file pins.
#[test]
fn synthesized_leaves_inherit_the_span_of_what_caused_them() {
    // `fn f(n) { n; }`: the OUTER program block is itself tail-less (just one `fn` statement), and so
    // is `f`'s BODY (it ends in `n;`, not a tail) — two distinct `Core::Unit`s, at two distinct spans,
    // which is exactly the case a program-wide fallback would get wrong.
    let src = "fn f(n) { n; }";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();

    let Core::LetRec { value, body: outer_unit, .. } = &core else {
        panic!("expected an outer LetRec for `f`, got {core:?}")
    };
    assert!(matches!(outer_unit.as_ref(), Core::Unit(..)), "the tail-less program block needs a Unit");
    let outer_span = by_id.get(&outer_unit.id()).copied().expect("the outer Unit has a span");
    assert_eq!(
        (outer_span.start, outer_span.end),
        (0, src.len()),
        "the outer block's Unit must span the whole (tail-less) program"
    );

    let Core::Lambda(_, _, lambda_body) = value.as_ref() else { panic!("expected a Lambda value, got {value:?}") };
    let Core::Seq(_, _, inner_unit) = lambda_body.as_ref() else {
        panic!("expected `f`'s body to lower to a Seq ending in a Unit, got {lambda_body:?}")
    };
    let inner_span = by_id.get(&inner_unit.id()).copied().expect("the inner Unit has a span");
    // The expected string looks odd — it starts mid-statement, past the `{` — because `Block.span` is
    // itself asymmetric: `parse_block_body` (parser.rs) takes `start` from the first token AFTER `{`
    // (never the brace) and `end` from the token the loop stops ON, which for a nested block is `}`
    // itself. So a block's span starts just past its opening brace but ends ON, not past, its closing
    // one. That is a PARSER-side observation, not the highlight this desugar pass intends — this
    // `Core::Unit` is still correctly scoped to `f`'s body, just through a span whose own edges are
    // uneven. Not something to fix here.
    assert_eq!(
        &src[inner_span.start..inner_span.end],
        "n; }",
        "`f`'s body's Unit must span just `f`'s BODY block, not the whole (differently-tail-less) program"
    );

    // `[1, 2]`: `$nil` has no source text of its own — it marks the literal's END, not any element —
    // so it inherits the whole literal. (Its `$cons` cells are the divergent case, and get their own
    // dedicated fixture below rather than being checked here.)
    let list_src = "[1, 2]";
    let (list_program, ds) = redextape_core::parser::parse(list_src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (list_core, list_spans) = redextape_core::desugar::desugar_mapped(&list_program.expect("parses"));
    let list_by_id: std::collections::BTreeMap<_, _> = list_spans.into_iter().collect();
    let nil = find_first(&list_core, &|n| matches!(n, Core::Var(_, name) if name == "$nil")).expect("expected `$nil`");
    let nil_span = list_by_id.get(&nil.id()).copied().expect("`$nil` has a span");
    assert_eq!(&list_src[nil_span.start..nil_span.end], list_src, "`$nil` must inherit the whole list literal");

    // `helper(1).double()`: the synthesized UFCS callee `Var("double")` inherits the whole method-call
    // span. `helper` (a plain `Call`, whose callee `Var` keeps its own real, narrow span) is there so
    // the search below has only one `Var("double")` to find — nothing else in this fixture is named
    // `double`, so there is no ambiguity between a real callee span and a synthesized one to sort out.
    let method_src = "fn helper(x) { x } fn double(x) { x + x } helper(1).double()";
    let (method_program, ds) = redextape_core::parser::parse(method_src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (method_core, method_spans) = redextape_core::desugar::desugar_mapped(&method_program.expect("parses"));
    let method_by_id: std::collections::BTreeMap<_, _> = method_spans.into_iter().collect();
    let whole_call = "helper(1).double()";
    let call_start = method_src.find(whole_call).expect("fixture contains the call");
    let callee =
        find_first(&method_core, &|n| matches!(n, Core::Var(_, name) if name == "double")).expect("expected `double`");
    let callee_span = method_by_id.get(&callee.id()).copied().expect("the callee `Var` has a span");
    assert_eq!(
        (callee_span.start, callee_span.end),
        (call_start, call_start + whole_call.len()),
        "the UFCS callee must inherit the whole method-call span, not just the method name"
    );
}

/// The list-literal `$cons`-cell divergence `desugar_mapped`'s doc calls out: each cell answers "what
/// element produced this node", not "which literal contains it". Attributing every cell to the whole
/// literal would give a three-element list three IDENTICAL spans, which
/// `every_core_node_resolves_to_an_in_bounds_source_span` (only "in bounds") does not check for. So
/// the load-bearing assertion here is that the three spans DIFFER from each other, not merely that each
/// one is valid.
#[test]
fn list_literal_cons_cells_point_at_their_own_elements() {
    let src = "[1, 2, 3]";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();

    // $cons(1, $cons(2, $cons(3, $nil))): walk the spine directly (rather than searching) so which
    // `Apply`/`Var` is cons_1 vs cons_3 is unambiguous — the desugar arm builds it outer-to-inner in
    // first-to-last element order, so the root `Apply` is cons_1.
    let Core::Apply(cons1_id, callee1, args1) = &core else {
        panic!("expected the outermost cons Apply, got {core:?}")
    };
    let Core::Var(callee1_id, name1) = callee1.as_ref() else {
        panic!("expected the outermost cons Var, got {callee1:?}")
    };
    assert_eq!(name1, "$cons");
    let [_, rest1] = args1.as_slice() else { panic!("expected two args, got {args1:?}") };

    let Core::Apply(cons2_id, callee2, args2) = rest1 else { panic!("expected the middle cons Apply, got {rest1:?}") };
    let Core::Var(callee2_id, name2) = callee2.as_ref() else {
        panic!("expected the middle cons Var, got {callee2:?}")
    };
    assert_eq!(name2, "$cons");
    let [_, rest2] = args2.as_slice() else { panic!("expected two args, got {args2:?}") };

    let Core::Apply(cons3_id, callee3, args3) = rest2 else {
        panic!("expected the innermost cons Apply, got {rest2:?}")
    };
    let Core::Var(callee3_id, name3) = callee3.as_ref() else {
        panic!("expected the innermost cons Var, got {callee3:?}")
    };
    assert_eq!(name3, "$cons");
    let [_, nil_node] = args3.as_slice() else { panic!("expected two args, got {args3:?}") };
    let Core::Var(nil_id, nil_name) = nil_node else { panic!("expected the nil Var, got {nil_node:?}") };
    assert_eq!(nil_name, "$nil");

    let span1 = by_id.get(cons1_id).copied().expect("cons_1's Apply has a span");
    let span2 = by_id.get(cons2_id).copied().expect("cons_2's Apply has a span");
    let span3 = by_id.get(cons3_id).copied().expect("cons_3's Apply has a span");
    let nil_span = by_id.get(nil_id).copied().expect("nil has a span");

    assert_eq!(&src[span1.start..span1.end], "1", "cons_1's Apply must point at its own element, `1`");
    assert_eq!(&src[span2.start..span2.end], "2", "cons_2's Apply must point at its own element, `2`");
    assert_eq!(&src[span3.start..span3.end], "3", "cons_3's Apply must point at its own element, `3`");
    assert_eq!(&src[nil_span.start..nil_span.end], src, "`$nil` must still point at the whole literal");

    // Each cell's callee `Var` must match its own `Apply` — both were minted from the same
    // `elem_span`, not just one of the pair.
    assert_eq!(by_id.get(callee1_id).copied(), Some(span1), "cons_1's callee Var must match its Apply's span");
    assert_eq!(by_id.get(callee2_id).copied(), Some(span2), "cons_2's callee Var must match its Apply's span");
    assert_eq!(by_id.get(callee3_id).copied(), Some(span3), "cons_3's callee Var must match its Apply's span");

    // The load-bearing check: three DISTINCT spans, not merely three in-bounds ones.
    assert_ne!(span1, span2, "cons_1 and cons_2 must not share a span");
    assert_ne!(span2, span3, "cons_2 and cons_3 must not share a span");
    assert_ne!(span1, span3, "cons_1 and cons_3 must not share a span");
}

/// A tuple's nodes point at what made them, as a list literal's do: cell `i` of a literal (its `$cons` and the
/// `Apply` of it) at part `i`, its `$nil` at the whole literal, a projection's `$tail`s and `$head` at the
/// projection, and each pattern name's `let`, `$head` and `$tail` step at that name. A click in one view marks
/// these spans in the others, so a node left at its statement or its receiver would mark the wrong text.
#[test]
fn tuple_nodes_point_at_the_part_projection_or_name_that_made_them() {
    let src = "let t = (1, [2]); let (a, b) = t; (a, b, t.1)";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();
    let mut seen: std::collections::BTreeMap<String, Vec<&str>> = std::collections::BTreeMap::new();
    let mut stack = vec![&core];
    while let Some(n) = stack.pop() {
        let label = match n {
            Core::Var(_, name)
                if name.starts_with('$') && !name.starts_with("$match") && !name.starts_with("$part") =>
            {
                Some(name.clone())
            }
            Core::Apply(_, callee, _) => match callee.as_ref() {
                Core::Var(_, name) if name.starts_with('$') => Some(format!("{name}(..)")),
                _ => None,
            },
            Core::Let { name, .. } if name == "a" || name == "b" => Some(format!("let {name}")),
            _ => None,
        };
        if let Some(label) = label {
            let span = by_id.get(&n.id()).copied().expect("every node has a span");
            seen.entry(label).or_default().push(&src[span.start..span.end]);
        }
        n.for_each_child(&mut |c| stack.push(c));
    }
    for texts in seen.values_mut() {
        texts.sort_unstable();
    }
    let cells = vec!["1", "2", "[2]", "a", "b", "t.1"];
    let heads = vec!["a", "b", "t.1"];
    let tails = vec!["b", "t.1"];
    let want: std::collections::BTreeMap<String, Vec<&str>> = [
        ("$cons", cells.clone()),
        ("$cons(..)", cells),
        ("$head", heads.clone()),
        ("$head(..)", heads),
        ("$nil", vec!["(1, [2])", "(a, b, t.1)", "[2]"]),
        ("$tail", tails.clone()),
        ("$tail(..)", tails),
        ("let a", vec!["a"]),
        ("let b", vec!["b"]),
    ]
    .into_iter()
    .map(|(label, texts)| (label.to_string(), texts))
    .collect();
    assert_eq!(seen, want);
}

/// A record's nodes point at what made them, as a tuple's do: each cell of a literal at its field, its
/// `$nil` at the literal, a field read's `$tail`s and `$head` at the read, a kept field's read from an
/// update's base at the base, and an assignment's rebuild at its statement, the kept field read at
/// the path's segment.
#[test]
fn record_nodes_point_at_the_field_read_or_statement_that_made_them() {
    let src = "struct P { x: Nat, y: Nat } let p = P { y: 2, x: 1 }; let mut q = P { x: 3, ..p }; q.y = 4; (p.x, q)";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (core, spans) = redextape_core::desugar::desugar_mapped(&program.expect("parses"));
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();
    let mut seen: std::collections::BTreeMap<String, Vec<&str>> = std::collections::BTreeMap::new();
    let mut stack = vec![&core];
    while let Some(n) = stack.pop() {
        let label = match n {
            Core::Var(_, name) if name == "$nil" => Some(name.clone()),
            Core::Apply(_, callee, _) => match callee.as_ref() {
                Core::Var(_, name) if name.starts_with('$') => Some(format!("{name}(..)")),
                _ => None,
            },
            Core::Let { name, .. } if name.starts_with('$') => {
                Some(format!("let {}", name.trim_end_matches(|c: char| c.is_ascii_digit())))
            }
            _ => None,
        };
        if let Some(label) = label {
            let span = by_id.get(&n.id()).copied().expect("every node has a span");
            seen.entry(label).or_default().push(&src[span.start..span.end]);
        }
        n.for_each_child(&mut |c| stack.push(c));
    }
    for texts in seen.values_mut() {
        texts.sort_unstable();
    }
    let want: std::collections::BTreeMap<String, Vec<&str>> = [
        ("$cons(..)", vec!["p", "p.x", "q", "q.y = 4;", "q.y = 4;", "x: 1", "x: 3", "y: 2"]),
        ("$head(..)", vec!["p", "p.x", "y"]),
        ("$nil", vec!["(p.x, q)", "P { x: 3, ..p }", "P { y: 2, x: 1 }", "q.y = 4;"]),
        ("$tail(..)", vec!["p"]),
        ("let $base", vec!["p"]),
        ("let $field", vec!["x: 1", "x: 3", "y: 2"]),
        ("let $rhs", vec!["q.y = 4;"]),
    ]
    .into_iter()
    .map(|(label, texts)| (label.to_string(), texts))
    .collect();
    assert_eq!(seen, want);
}

/// `desugar.rs` deliberately preserves `NodeId` ALLOCATION ORDER, because ids are the join key
/// `node_to_lambda` and `node_to_tm` resolve through. A site that moved its mint to the other side of
/// lowering its children would produce an equally well-formed `Core` (every id still unique, every tree
/// still shaped the same), just with each affected node's id shifted — silently re-pointing both legs
/// at different constructs while nothing else notices, because nothing else compares ids across two
/// orderings. `a_known_node_maps_to_its_exact_state_block` runs on `"3 - 5"`, which has none of the
/// five order-sensitive sites below, so it does not guard this.
///
/// One fixture exercises all five (see, in `desugar.rs`, the `Stmt::Assign`/`Stmt::While` arms of
/// `lower_stmts_at`, the `[i]` and multi-member arms of `lower_fn_run_at`, and the `Expr::Lambda` arm of
/// `lower_expr_at`) and pins the exact id each one gets. The values below are read off a known-good run
/// of this fixture (`cargo test -p redextape-core --test sourcemap_coverage`), not computed by hand.
#[test]
fn node_id_allocation_order_is_pinned_for_every_order_sensitive_site() {
    let src = "fn helper(x) { x }\nfn a(m) { b(m) }\nfn b(m) { a(m) }\nlet mut n = 0;\nn = 1;\n\
               while n < 3 { n = n + 1; }\nlet f = |y| y + 1;\nf(n)";
    let (program, ds) = redextape_core::parser::parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let core = redextape_core::desugar::desugar(&program.expect("parses"));

    // `fn helper` groups with nothing (no cycle), so it stays a singleton LetRec at the root, wrapping
    // the LetRecGroup for the `a`/`b` cycle that follows it in the same run.
    let Core::LetRec { id: helper_letrec_id, value: helper_value, body: after_helper, .. } = &core else {
        panic!("expected the outer LetRec for `helper`, got {core:?}");
    };
    let Core::Lambda(helper_lam_id, ..) = helper_value.as_ref() else {
        panic!("expected `helper`'s value to be a Lambda, got {helper_value:?}");
    };

    let Core::LetRecGroup(_, bindings, after_group) = after_helper.as_ref() else {
        panic!("expected a LetRecGroup for the `a`/`b` cycle, got {after_helper:?}");
    };
    let [(name_a, lambda_a), (name_b, lambda_b)] = bindings.as_slice() else {
        panic!("expected exactly two group members, got {bindings:?}");
    };
    let Core::Lambda(lam_a_id, ..) = lambda_a else { panic!("expected a Lambda for `a`, got {lambda_a:?}") };
    let Core::Lambda(lam_b_id, ..) = lambda_b else { panic!("expected a Lambda for `b`, got {lambda_b:?}") };

    let Core::Let { body: after_n, .. } = after_group.as_ref() else {
        panic!("expected the `let mut n = 0;` Let, got {after_group:?}");
    };
    let Core::Seq(_, assign_n1, after_assign) = after_n.as_ref() else {
        panic!("expected the Seq wrapping `n = 1;`, got {after_n:?}");
    };
    let Core::Assign(assign_id, ..) = assign_n1.as_ref() else {
        panic!("expected an Assign for `n = 1;`, got {assign_n1:?}");
    };

    let Core::Seq(_, while_node, after_while) = after_assign.as_ref() else {
        panic!("expected the Seq wrapping the while loop, got {after_assign:?}");
    };
    let Core::While(while_id, ..) = while_node.as_ref() else { panic!("expected a While, got {while_node:?}") };

    let Core::Let { value: f_value, .. } = after_while.as_ref() else {
        panic!("expected the Let for `f`, got {after_while:?}");
    };
    let Core::Lambda(expr_lambda_id, ..) = f_value.as_ref() else {
        panic!("expected `f`'s value to be a Lambda, got {f_value:?}");
    };

    assert_eq!(name_a, "a");
    assert_eq!(name_b, "b");
    // Each assertion below stands alone: reordering one mint site changes only ITS OWN id and the ids of
    // the children it wraps (they shift into the numbers the site's own mint vacated) — `NodeGen`'s
    // total call count is unchanged, so every other construct's own id, including ones minted later in
    // program order, keeps its value. Any one of these seven failing already pins the reorder to a
    // specific site.
    assert_eq!(*helper_lam_id, 33, "singleton Stmt::Fn lambda (`helper`)'s id");
    assert_eq!(*helper_letrec_id, 35, "the LetRec wrapping `helper` mints AFTER `helper`'s body lowers");
    assert_eq!(*lam_a_id, 24, "group-member lambda (`a`)'s id");
    assert_eq!(*lam_b_id, 28, "group-member lambda (`b`)'s id");
    assert_eq!(*assign_id, 19, "Stmt::Assign (`n = 1;`)'s id");
    assert_eq!(*while_id, 8, "Stmt::While's id");
    assert_eq!(*expr_lambda_id, 3, "Expr::Lambda (`|y| y + 1`)'s id");
}

/// The rxm program `rxm_half` lowers, and the TM half builds its machine from, reached by the OTHER road:
/// `lower_rxm` and `defunc` rather than their `_mapped` twins, retrying through `defunc` on `Unsupported`
/// as `run_tm_fitted`'s own lowering does. The map's instruction indices are only worth checking against a
/// program the map did not build.
fn rxm_of(core: &Core) -> Program {
    match lower_rxm(core) {
        Ok(p) => p,
        Err(LowerError::Unsupported { .. }) => lower_rxm(&defunc(core).expect("defunc")).expect("lowers after defunc"),
        Err(e) => panic!("the corpus lowers: {e:?}"),
    }
}

/// `tm_instr` answers, for every state of the machine lowered at the map's own width, the instruction
/// `lower_tm_mapped` billed it to — `None` exactly where the lowering billed none. Over both corpora, so
/// the defunc branch is held too, at two encodings and two widths, since names depend on both.
#[test]
fn tm_instr_is_the_instruction_each_state_was_built_for() {
    for src in BOTH_BACKENDS.iter().chain(HIGHER_ORDER) {
        let core = core_of(src);
        let prog = rxm_of(&core);
        // A source map is built at an encoding's width; the symbolic machine's states are in `Lowering::origins`.
        for kind in [EncodingKind::Unary, EncodingKind::Binary] {
            for width in [MIN_FIELD_WIDTH, 64] {
                let enc = kind.at(width);
                let map = SourceMap::build(&core, &*enc);
                let (machine, origins) = lower_tm_mapped(&prog, &*enc).expect("the corpus lays out");
                let mut billed = 0;
                for (state, origin) in machine.states.iter().zip(&origins) {
                    assert_eq!(map.tm_instr(&state.name), *origin, "{src:?} {kind:?} width {width}: {}", state.name);
                    billed += usize::from(origin.is_some());
                }
                assert!(billed > 0, "{src:?}: a machine with no billed state pins nothing");
            }
        }
    }
}

/// The listing is `print_rxm_mapped`'s own instruction lines, in `prog.code` order, without their indentation; and
/// the labels are the program's. A listing that dropped, reordered or re-spelled an instruction would put
/// every state after it on the wrong line.
#[test]
fn the_listing_is_print_rxm_mapped_line_for_line() {
    for src in BOTH_BACKENDS.iter().chain(HIGHER_ORDER) {
        let core = core_of(src);
        let prog = rxm_of(&core);
        let map = SourceMap::build(&core, &Unary::default());
        let printed = print_rxm_mapped(&prog).0;
        let lines: Vec<&str> = printed.lines().filter_map(|l| l.strip_prefix("    ")).collect();
        assert_eq!(lines.len(), prog.code.len(), "{src:?}: one indented line per instruction");
        assert_eq!(map.tm_listing, lines, "{src:?}");
        assert_eq!(map.tm_labels, prog.labels, "{src:?}");
    }
}

/// **NAMES DEPEND ON THE WIDTH, WHICH IS WHY `tm_instr` ANSWERS ONLY FOR THE WIDTH THE MAP WAS BUILT AT.**
/// `let x: Nat = 40; x + 2` fits at width 64 under unary, and its width-64 machine has states whose names no
/// width-4 machine has: a map built at width 4 resolves none of them, and one built at 64 resolves all.
/// This is the premise that makes `compile` build its map at the width the run fitted
/// (Plan 7 part 4 spec amendment 14).
#[test]
fn a_map_built_at_another_width_misses_the_states_only_this_width_names() {
    let core = core_of("let x: Nat = 40; x + 2");
    let prog = rxm_of(&core);
    let (machine, origins) = lower_tm_mapped(&prog, &*EncodingKind::Unary.at(64)).expect("lays out");
    let narrow = SourceMap::build(&core, &*EncodingKind::Unary.at(MIN_FIELD_WIDTH));
    let wide = SourceMap::build(&core, &*EncodingKind::Unary.at(64));
    let billed: Vec<&str> =
        machine.states.iter().zip(&origins).filter(|(_, o)| o.is_some()).map(|(s, _)| s.name.as_str()).collect();
    let missed = billed.iter().filter(|n| narrow.tm_instr(n).is_none()).count();
    assert!(missed > 0, "the width-64 machine must name states the width-4 one does not, or this pins nothing");
    assert!(billed.iter().all(|n| wide.tm_instr(n).is_some()), "the map at the machine's own width resolves all");
    assert!(
        billed.iter().filter(|n| wide.tm_owner(n).is_some()).count()
            > billed.iter().filter(|n| narrow.tm_owner(n).is_some()).count(),
        "`tm_owner` has the same hole, and the same fix"
    );
}

/// A library function's nodes have no source of their own, like `defunc`'s minted ids: no span, so a
/// click in the library never lights the program's text. They keep their rxm links, so the rxm and TM
/// panes still show which instructions `map` ran.
#[test]
fn library_nodes_have_no_span_but_keep_their_rxm_links() {
    let src = "fn add1(x) { x + 1 } [3, 1, 2].map(add1)";
    let program = redextape_core::parser::parse(src).0.expect("parses");
    let enc = redextape_core::tm::encoding::Unary::at(64);
    let prepared = redextape_core::sourcemap::Prepared::new(&program);
    let map = redextape_core::sourcemap::SourceMap::build_prepared(&prepared, &enc);
    let core = prepared.into_parts().0;
    let Some(Core::LetRec { id, value, .. }) =
        find_first(&core, &|n| matches!(n, Core::LetRec { name, .. } if name == "$list_map"))
    else {
        panic!("no `$list_map` in {src}")
    };
    let mut library = all_ids(value);
    library.push(*id);
    for id in &library {
        assert_eq!(map.source_span(*id), None, "library node {id} has a span");
        assert!(!map.node_to_source.contains_key(id), "library node {id} is in the source leg");
    }
    assert!(library.iter().any(|id| map.node_to_rxm.contains_key(id)), "no library node owns an rxm instruction");
    // The root is now the library's own `letrec`, spliced in ahead of the program, so pin a node of
    // the program's instead.
    let add1 = find_first(&core, &|n| matches!(n, Core::LetRec { name, .. } if name == "add1")).unwrap();
    assert!(map.source_span(add1.id()).is_some(), "the program's own `fn add1` keeps its span");
}

/// rxML's twin: `List.map`'s, `Option.map`'s and `String.length`'s nodes, in either mode's library, have
/// no span and keep their rxm links, and the name each program writes keeps the span it is written at.
#[test]
fn rxml_library_nodes_have_no_span_but_keep_their_rxm_links() {
    use redextape_core::language::{Currying, Language, Options, ParseFor};
    for (src, name, alias, currying) in [
        ("let add1 x = x + 1\nlet main = List.map add1 [3; 1; 2]", "List.map", "$list_map"),
        ("let add1 x = x + 1\nlet main = Option.map add1 (Some 3)", "Option.map", "$option_map"),
        ("let add1 x = x + 1\nlet main = add1 (String.length \"ab\")", "String.length", "$string_length"),
    ]
    .into_iter()
    .flat_map(|case| Currying::ALL.map(|currying| (case, currying)))
    .map(|((src, name, alias), currying)| (src, name, alias, currying))
    {
        let program = Language::Ml.parse_with(src, ParseFor::Run, Options { currying }).0.expect("parses");
        let enc = redextape_core::tm::encoding::Unary::at(64);
        let prepared = redextape_core::sourcemap::Prepared::new(&program);
        let map = redextape_core::sourcemap::SourceMap::build_prepared(&prepared, &enc);
        let core = prepared.into_parts().0;
        let Some(Core::LetRec { id, value, .. }) =
            find_first(&core, &|n| matches!(n, Core::LetRec { name, .. } if name == alias))
        else {
            panic!("no `{alias}` in {src} ({currying:?})")
        };
        let mut library = all_ids(value);
        library.push(*id);
        for id in &library {
            assert_eq!(map.source_span(*id), None, "library node {id} has a span ({currying:?})");
            assert!(!map.node_to_source.contains_key(id), "library node {id} is in the source leg ({currying:?})");
        }
        assert!(library.iter().any(|id| map.node_to_rxm.contains_key(id)), "no library node owns an rxm instruction");
        // The library's own recursive call has no span; the program's one reference keeps its own.
        let mut spans = Vec::new();
        let mut stack = vec![&core];
        while let Some(n) = stack.pop() {
            if let Core::Var(id, var) = n
                && var == alias
                && let Some(span) = map.source_span(*id)
            {
                spans.push((span.start, span.end));
            }
            n.for_each_child(&mut |c| stack.push(c));
        }
        let at = src.find(name).unwrap();
        assert_eq!(spans, [(at, at + name.len())], "{src} ({currying:?})");
    }
}

/// `library_nodes_have_no_span_but_keep_their_rxm_links` for rxC, whose library a bare name reaches: one
/// library function calling another, and `nth`, `skip`, `take` and `reverse` reached through each other.
#[test]
fn c_library_nodes_have_no_span_but_keep_their_rxm_links() {
    let cases: [(&str, &[&str]); 2] = [
        (
            "nat twice(nat n) { return n * 2; } nat main() { return twice(strlen(\"ab\")); }",
            &["$c_strlen", "$c_length"],
        ),
        (
            "nat twice(nat n) { return n * 2; } nat main() { return twice(nth(take({4, 5, 6}, 2), 1)); }",
            &["$c_nth", "$c_skip", "$c_take", "$c_reverse"],
        ),
    ];
    for (src, aliases) in cases {
        let (program, diags) =
            redextape_core::language::Language::C.parse(src, redextape_core::language::ParseFor::Run);
        let program = program.unwrap_or_else(|| panic!("{diags:?}"));
        let enc = redextape_core::tm::encoding::Unary::at(64);
        let prepared = redextape_core::sourcemap::Prepared::new(&program);
        let map = redextape_core::sourcemap::SourceMap::build_prepared(&prepared, &enc);
        let core = prepared.into_parts().0;
        let mut library = Vec::new();
        for alias in aliases {
            let Some(Core::LetRec { id, value, .. }) =
                find_first(&core, &|n| matches!(n, Core::LetRec { name, .. } if name == alias))
            else {
                panic!("no `{alias}` in {src}")
            };
            library.extend(all_ids(value));
            library.push(*id);
        }
        for id in &library {
            assert_eq!(map.source_span(*id), None, "library node {id} has a span: {src}");
            assert!(!map.node_to_source.contains_key(id), "library node {id} is in the source leg: {src}");
        }
        assert!(library.iter().any(|id| map.node_to_rxm.contains_key(id)), "no library node owns an rxm instruction");
        let twice = find_first(&core, &|n| matches!(n, Core::LetRec { name, .. } if name == "twice")).unwrap();
        assert!(map.source_span(twice.id()).is_some(), "the program's own `twice` keeps its span: {src}");
    }
}

/// At every optimization level, every rxm instruction is owned by the `Core` node it was lowered from, and by none
/// only where `defunc` minted that node; every TM state's owner is a node of the `Core` `Prepared::from_program`
/// built; and both backends name at least one owner for every program here.
#[test]
fn every_opt_level_maps_rxm_instructions_and_tm_states_to_core_nodes() {
    use std::collections::BTreeSet;

    use redextape_core::sourcemap::Prepared;
    use redextape_core::tm::{OptConfig, OptLevel, TM_DEFAULT_CAPS, run_tm_described_program_with};

    for src in BOTH_BACKENDS.iter().chain(HIGHER_ORDER.iter()) {
        let (program, diags) = redextape_core::parser::parse(src);
        assert!(diags.is_empty(), "parse errors in {src:?}: {diags:?}");
        let program = program.expect("parses");
        let ty = redextape_core::typeck::result_type(&program).expect("types");
        for level in OptLevel::ALL {
            let config = OptConfig::for_level(level);
            let mut prepared = Prepared::from_program(&program);
            let core_nodes: BTreeSet<NodeId> = all_ids(prepared.core()).into_iter().collect();
            let lowered = prepared.lower(config).expect("corpus program lowers").clone();
            let run = run_tm_described_program_with(
                &lowered.program,
                config,
                EncodingKind::Binary,
                ty.clone(),
                TM_DEFAULT_CAPS,
            );
            let width = run.as_ref().map_or(MIN_FIELD_WIDTH, |d| d.header.width);
            let enc = EncodingKind::Binary.at(width);
            let map = SourceMap::build_prepared_with(&mut prepared, config, &*enc);
            assert_eq!(map.rxm_owner.len(), lowered.program.code.len(), "{level:?} {src:?}: an entry per instruction");
            assert!(map.rxm_owner.iter().any(Option::is_some), "{level:?} {src:?}: no rxm instruction has an owner");
            for (i, (owner, origin)) in map.rxm_owner.iter().zip(&lowered.origins).enumerate() {
                match owner {
                    Some(node) => {
                        assert_eq!(node, origin, "{level:?} {src:?}: rxm instruction {i} has another node's owner");
                        assert!(
                            core_nodes.contains(node),
                            "{level:?} {src:?}: rxm instruction {i} owner {node} is not in Core"
                        );
                    }
                    None => assert!(
                        lowered.synthetic.contains(origin),
                        "{level:?} {src:?}: rxm instruction {i} has no owner, and its origin {origin} is a source node"
                    ),
                }
            }
            for (name, node) in &map.tm_name_to_node {
                assert!(core_nodes.contains(node), "{level:?} {src:?}: TM state {name:?} owner {node} is not in Core");
            }
            assert!(!map.node_to_tm.is_empty(), "{level:?} {src:?}: no node owns a TM state at width {width}");
            assert!(!map.tm_name_to_node.is_empty(), "{level:?} {src:?}: no TM state has an owner at width {width}");
        }
    }
}
