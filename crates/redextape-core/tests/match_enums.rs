//! Matching on enum variants, `if let` and `while let`, through the public entry points: what each demo
//! runs to, the tag tests its lowering makes, the missing case and the warnings the checker reports at
//! the text they point at, the bare name that binds where a variant was meant, the parse errors, and the
//! formatter's round trip of a mixed chain. `three_way_oracle.rs`'s `MATCH_ENUM_DEMOS` run the same
//! programs on every leg.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::binder::nav_rxt;
use redextape_core::core::{BinOp, Core};
use redextape_core::desugar::desugar;
use redextape_core::parser::parse;
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{RunError, Severity, analyze, format, hover, run};

const OPTION: &str = "enum Option<T> { None, Some(T) } ";
const TREE: &str = "enum Tree { Leaf, Node(Tree, Nat, Tree) } ";

/// `src`'s value as the reference prints it.
fn value(src: &str) -> String {
    let v = run(src).unwrap_or_else(|e| panic!("{src} did not run: {e:?}"));
    let ty = result_type(&parse(src).0.unwrap()).unwrap();
    format_value_capped(&v, &ty, MAX_PRINT_NODES).unwrap()
}

/// Every diagnostic `src` produces, with the text it points at.
fn diagnostics(src: &str) -> Vec<(Severity, String, String)> {
    analyze(src)
        .diagnostics
        .into_iter()
        .map(|d| (d.severity, d.message, src[d.span.start..d.span.end].to_string()))
        .collect()
}

/// The one error `src` produces, with the text it points at.
fn error(src: &str) -> (String, String) {
    let errs: Vec<_> = diagnostics(src).into_iter().filter(|d| d.0 == Severity::Error).collect();
    assert_eq!(errs.len(), 1, "{src} should have exactly one error: {errs:?}");
    let (_, message, at) = errs.into_iter().next().unwrap();
    (message, at)
}

/// The warnings `src` produces, each with the text it points at. Errors are refused.
fn warnings(src: &str) -> Vec<(String, String)> {
    let ds = diagnostics(src);
    assert!(ds.iter().all(|d| d.0 == Severity::Warning), "{src} should have no error: {ds:?}");
    ds.into_iter().map(|(_, message, at)| (message, at)).collect()
}

fn missing(witness: &str) -> String {
    format!("non-exhaustive match: `{witness}` is not covered")
}

#[test]
fn nested_let_conditions_report_depth_instead_of_aborting() {
    const CHILD: &str = "REDEXTAPE_TEST_NESTED_LET_CONDITIONS";
    if std::env::var_os(CHILD).is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "nested_let_conditions_report_depth_instead_of_aborting", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}: {}", out.status, String::from_utf8_lossy(&out.stderr));
        return;
    }
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(|| {
            for head in ["while let true = false {", "if let true = false {"] {
                let src = format!("{}{}0", head.repeat(46), "}".repeat(46));
                let errors = format(&src).unwrap_err();
                assert!(errors.iter().any(|d| d.message.contains("nested too deeply") && d.span.start < d.span.end));
                assert!(diagnostics(&src).iter().any(|(severity, message, at)| {
                    *severity == Severity::Error && message.contains("nested too deeply") && !at.is_empty()
                }));
                let depth = if head.starts_with("while") { 22 } else { 11 };
                let shallow = format!("{}{}0", head.repeat(depth), "}".repeat(depth));
                assert!(format(&shallow).is_ok());
                assert!(diagnostics(&shallow).is_empty());
            }
            let plain = format!("{}{}0", "while false {".repeat(46), "}".repeat(46));
            assert!(format(&plain).is_ok());
            assert!(diagnostics(&plain).is_empty());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn a_wide_constructor_witness_can_be_written_as_a_pattern() {
    let fields = vec!["Nat"; 65].join(", ");
    let args = vec!["0"; 65].join(", ");
    let fields_pattern = vec!["_"; 65].join(", ");
    let src = format!("enum E {{ Other, Wide({fields}) }} match E::Wide({args})");
    let witness = format!("E::Wide({fields_pattern})");
    assert_eq!(error(&format!("{src} {{ E::Other => 0 }}")).0, missing(&witness));
    assert_eq!(value(&format!("{src} {{ E::Other => 0, {witness} => 1 }}")), "1");
}

#[test]
fn a_missing_variant_too_wide_to_match_hits_the_coverage_limit() {
    let fields = vec!["Nat"; 128].join(", ");
    let args = vec!["0"; 128].join(", ");
    let fields_pattern = vec!["_"; 128].join(", ");
    let src = format!("enum E {{ Other, Wide({fields}) }} match E::Wide({args})");
    assert!(error(&format!("{src} {{ E::Other => 0 }}")).0.contains("too complex"));
    assert!(error(&format!("{src} {{ E::Wide({fields_pattern}) => 1 }}")).0.contains("at most 127 fields"));
    assert_eq!(value(&format!("{src} {{ E::Other => 0, _ => 1 }}")), "1");
}

#[test]
fn a_nested_match_witness_must_fit_as_one_pattern() {
    for width in [126, 127] {
        let fields = vec!["Nat"; width].join(", ");
        let part = vec!["_"; width].join(", ");
        let src = format!("enum E {{ Other, Wide({fields}) }} enum O {{ Wrap(E) }} match O::Wrap(E::Other)");
        let incomplete = format!("{src} {{ O::Wrap(E::Other) => 0 }}");
        let witness = format!("O::Wrap(E::Wide({part}))");
        let completed = format!("{src} {{ O::Wrap(E::Other) => 0, {witness} => 1 }}");
        if width == 126 {
            assert_eq!(error(&incomplete).0, missing(&witness));
            assert_eq!(value(&completed), "0");
        } else {
            assert_eq!(error(&completed).0, "pattern too large to check");
            assert_eq!(error(&incomplete).0, "this `match` is too complex to check");
        }
    }
}

#[test]
fn a_tuple_let_witness_counts_the_whole_tuple() {
    for width in [126, 127] {
        let fields = vec!["Nat"; width].join(", ");
        let part = vec!["_"; width].join(", ");
        let decl = format!("enum E {{ Other, Wide({fields}) }} ");
        let src = format!("{decl}let (E::Other, _, _) = (E::Other, 0, 0); 0");
        let witness = format!("(E::Wide({part}), _, _)");
        if width == 126 {
            assert_eq!(error(&src).0, format!("refutable pattern in `let`: `{witness}` is not covered"));
            let with_coverage = format!("{decl}match (E::Other, 0, 0) {{ (E::Other, _, _) => 0, {witness} => 1 }}");
            assert_eq!(value(&with_coverage), "0");
        } else {
            assert_eq!(error(&src).0, "this `match` is too complex to check");
        }
    }
}

#[test]
fn a_missing_payload_precedes_a_later_absent_variant() {
    let src = "enum E { A(Bool), B } match E::A(true) { E::A(true) => 1 }";
    assert_eq!(error(src).0, missing("E::A(false)"));
    let src = "enum E { A, B(Bool) } match E::B(true) { E::B(true) => 1 }";
    assert_eq!(error(src).0, missing("E::A"));
    let src = "enum E { Again(E), Done } match E::Done { E::Again(E::Done) => 1 }";
    assert_eq!(error(src).0, missing("E::Again(E::Again(_))"));
}

const SPELLED_NONE: &str = "`None` binds a new name here; to match the variant, write `Option::None`";

// ---- Values -------------------------------------------------------------------------------------------

#[test]
fn a_payload_is_read_and_a_missing_one_falls_back() {
    let src = "fn head(x) { x } fn tail(x) { x } fn or_else(o, d) { match o { Option::Some(x) => x, Option::None => d } } \
               or_else(Option::Some(3), 0) + or_else(Option::None, 4)";
    assert_eq!(value(&format!("{OPTION}{src}")), "7");
}

#[test]
fn variants_in_a_tuple_and_an_alternative_that_binds_from_either_side() {
    let src = "fn add(a, b) { match (a, b) { (Option::Some(x), Option::Some(y)) => x + y, \
               (Option::Some(x), _) | (_, Option::Some(x)) => x, _ => 0, } } \
               [add(Option::Some(1), Option::Some(2)), add(Option::None, Option::Some(5))]";
    assert_eq!(value(&format!("{OPTION}{src}")), "[3, 5]");
}

/// Field `i` is the `$head` after `i + 1` `$tail`s; one tail fewer reads the tag as `l` and the sum
/// goes wrong.
#[test]
fn a_tree_is_summed_and_measured() {
    let src = "fn sum(t) { match t { Tree::Leaf => 0, Tree::Node(l, v, r) => sum(l) + v + sum(r) } } \
               fn depth(t) { match t { Tree::Leaf => 0, Tree::Node(l, _, r) => { let a = depth(l); let b = depth(r); \
               if a > b { a + 1 } else { b + 1 } } } } let e = Tree::Leaf; \
               let t = Tree::Node(Tree::Node(e, 1, e), 2, Tree::Node(Tree::Node(e, 3, e), 4, e)); (sum(t), depth(t))";
    assert_eq!(value(&format!("{TREE}{src}")), "(10, 3)");
}

#[test]
fn if_let_and_else_if_let_mix_with_plain_ifs() {
    for (n, want) in [("99", "[1, 20, 99]"), ("9", "[1, 20, 9]")] {
        let src = format!(
            "{OPTION}fn f(a, b) {{ let mut n = 0; if let Option::Some(x) = a {{ n = x; }} \
             if let Option::Some(y) = b {{ n = n + y * 10; }} else if let Option::None = a {{ n = {n}; }} n }} \
             [f(Option::Some(1), Option::None), f(Option::None, Option::Some(2)), f(Option::None, Option::None)]"
        );
        assert_eq!(value(&src), want);
    }
}

/// `continue` rechecks the head; a loop that lost its context would refuse the `continue`.
#[test]
fn while_let_walks_a_list_and_continue_rechecks_the_head() {
    let src = "let mut q = [Option::Some(1), Option::Some(2), Option::Some(4), Option::None, Option::Some(9)]; \
               let mut s = 0; while let [Option::Some(x), r @ ..] = q { q = r; if x == 2 { continue; } s = s + x; } s";
    assert_eq!(value(&format!("{OPTION}{src}")), "5");
}

#[test]
fn an_expression_evaluator() {
    let src = "enum E { Lit(Nat), Add(E, E), Mul(E, E) } fn ev(e) { match e { E::Lit(n) => n, \
               E::Add(a, b) => ev(a) + ev(b), E::Mul(a, b) => ev(a) * ev(b), } } \
               ev(E::Add(E::Lit(2), E::Mul(E::Lit(3), E::Lit(4))))";
    assert_eq!(value(src), "14");
}

const REDUCER: &str = "enum Tm { Var(Nat), Lam(Tm), App(Tm, Tm) } \
    fn up(t, c) { match t { Tm::Var(k) => if k < c { t } else { Tm::Var(k + 1) }, Tm::Lam(b) => Tm::Lam(up(b, c + 1)), \
    Tm::App(f, a) => Tm::App(up(f, c), up(a, c)), } } \
    fn sub(t, j, s) { match t { Tm::Var(k) => if k == j { s } else if k > j { Tm::Var(k - 1) } else { t }, \
    Tm::Lam(b) => Tm::Lam(sub(b, j + 1, up(s, 0))), Tm::App(f, a) => Tm::App(sub(f, j, s), sub(a, j, s)), } } \
    fn step(t) { match t { Tm::App(Tm::Lam(b), a) => Option::Some(sub(b, 0, a)), \
    Tm::App(f, a) => if let Option::Some(g) = step(f) { Option::Some(Tm::App(g, a)) } else { Option::None }, \
    _ => Option::None, } } \
    fn norm(t, n) { if n == 0 { t } else if let Option::Some(u) = step(t) { norm(u, n - 1) } else { t } } ";

#[test]
fn a_de_bruijn_reducer_normalizes_two_redexes() {
    let src =
        format!("{OPTION}{REDUCER}norm(Tm::App(Tm::App(Tm::Lam(Tm::Lam(Tm::Var(1))), Tm::Var(5)), Tm::Var(3)), 5)");
    assert_eq!(value(&src), "Var(5)");
}

#[test]
fn a_de_bruijn_reducer_normalizes_one_redex() {
    let src = format!("{OPTION}{REDUCER}norm(Tm::App(Tm::Lam(Tm::Var(0)), Tm::Var(5)), 2)");
    assert_eq!(value(&src), "Var(5)");
}

#[test]
fn a_taken_arm_that_panics_faults_with_its_text() {
    let src = format!(
        "{OPTION}fn un(o) {{ match o {{ Option::Some(x) => x, Option::None => panic(\"empty\") }} }} un(Option::None)"
    );
    let Err(RunError::Runtime(fault)) = run(&src) else { panic!("{src} must fault") };
    assert_eq!(fault.message, "empty");
}

const GUARDED: &str = "fn g(o) { match o { Option::Some(x) if x > 0 => x, Option::Some(_) => 9, Option::None => 0 } } ";

#[test]
fn a_failing_guard_falls_through_to_the_next_arm() {
    let src = format!("{OPTION}{GUARDED}[g(Option::Some(3)), g(Option::Some(0)), g(Option::None)]");
    assert_eq!(value(&src), "[3, 9, 0]");
}

/// `A::X` is tag 0 and `B::X` tag 1: tags resolved by the variant's name alone would read one of them
/// with the other's.
#[test]
fn tags_come_from_the_type_and_the_variant_together() {
    let src = "enum A { X, Y } enum B { Y, X } enum One { Value(Nat) } fn a(v) { match v { A::X => 2, A::Y => 0 } } \
               fn b(v) { match v { B::X => 3, B::Y => 0 } } fn one(v) -> Nat { match v { One::Value(n) => n } } \
               a(A::X) + b(B::X) + int(one(One::Value(4)))";
    assert_eq!(value(src), "9");
}

/// The last arm's own tag test is dropped as exhaustive, but the alternative's test that picks which
/// field binds `x` is not: always reading the first field gives `[3, 1]`.
#[test]
fn an_alternative_binds_from_the_variant_that_matched() {
    let src =
        "enum E { A(Nat), B(Nat, Nat) } fn f(e) { match e { E::A(x) | E::B(_, x) => x } } [f(E::A(3)), f(E::B(1, 5))]";
    assert_eq!(value(src), "[3, 5]");
}

/// The head of a `while let` runs once per turn, three that match and the miss that ends the loop, and
/// the head of an `if let` runs once.
#[test]
fn each_head_is_evaluated_once_per_test() {
    let src = "let mut n = 0; let mut c = 0; while let true = { c = c + 1; n < 3 } { n = n + 1; } c";
    assert_eq!(value(src), "4");
    let src = "let mut c = 0; let r = if let true = { c = c + 1; true } { 5 } else { 0 }; r * 10 + c";
    assert_eq!(value(src), "51");
}

/// A `break` inside a nested `for` leaves only the `for`; the `while let` runs its three turns.
#[test]
fn break_in_a_nested_loop_leaves_only_that_loop() {
    let src = "let mut q = [1, 2, 3]; let mut s = 0; while let [x, r @ ..] = q { q = r; \
               for i in 0..5 { if i == x { break; } s = s + 1; } } s";
    assert_eq!(value(src), "6");
}

#[test]
fn continue_cannot_leave_a_closure_inside_while_let() {
    let src = "let mut q = [1, 2, 3]; let mut s = 0; while let [x, r @ ..] = q { q = r; let g = |y| { continue; y }; s = s + x; } s";
    assert_eq!(error(src), ("`continue` cannot leave a closure or `fn`".into(), "continue".into()));
}

/// The binder shadows the outer `x` in the then-branch alone.
#[test]
fn an_if_let_binder_is_seen_in_then_and_not_in_else() {
    assert_eq!(value("let x = 7; let o = [1]; if let [x] = o { x } else { x }"), "1");
    assert_eq!(value("let x = 7; let o = [2, 3]; if let [x] = o { x } else { x }"), "7");
}

#[test]
fn an_arm_after_full_variant_coverage_adds_no_dependency_between_generic_functions() {
    // The `_` arm is unreachable, so `first` does not call `second`: the two type on their own, as
    // they do when the scrutinee is a `Bool`. Grouping them would give `T` the `Int` of `first(1, …)`.
    let src = format!(
        "{OPTION}fn first<T>(x: T, o: Option<Nat>) -> T {{ match o {{ Option::Some(_) => x, Option::None => x, _ => second(x) }} }} \
         fn second<U>(y: U) -> U {{ let a = first(1, Option::None); first(y, Option::None) }} second(true)"
    );
    assert_eq!(value(&src), "true");
}

#[test]
fn a_match_that_returns_from_every_variant_cuts_the_call_after_it() {
    let src = format!(
        "{OPTION}fn first<T>(x: T, o: Option<Nat>) -> T {{ match o {{ Option::Some(_) => return x, Option::None => return x }}; second(x) }} \
         fn second<U>(y: U) -> U {{ let a = first(1, Option::None); first(y, Option::None) }} second(true)"
    );
    assert_eq!(value(&src), "true");
}

#[test]
fn a_variant_chain_past_the_node_cap_is_refused_on_a_small_stack() {
    // A variant's field costs two nodes, as a list item does, so this chain is as deep as a list or a
    // tuple may nest and no deeper.
    let deep = |n: usize| {
        let pattern = format!("{}x{}", "Option::Some(".repeat(n), ")".repeat(n));
        format!("{OPTION}fn f(t) {{ match t {{ {pattern} => x, _ => 0 }} }} 0")
    };
    let worker = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || [deep(127), deep(128), deep(200)].map(|src| diagnostics(&src)))
        .expect("spawn");
    let [at_cap, over, far_over] = worker.join().expect("no stack overflow");
    assert_eq!(at_cap, Vec::new());
    for ds in [over, far_over] {
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!((ds[0].0, ds[0].1.as_str()), (Severity::Error, "pattern too large to check"));
    }
}

// ---- The lowering's tag tests -------------------------------------------------------------------------

/// The `$head(v) == tag` tests in the body of the `fn` named `name`.
fn tag_tests(src: &str, name: &str) -> usize {
    fn find<'a>(core: &'a Core, name: &str) -> Option<&'a Core> {
        if let Core::LetRec { name: n, value, .. } = core
            && n == name
        {
            return Some(value);
        }
        let mut found = None;
        core.for_each_child(&mut |c| found = found.or_else(|| find(c, name)));
        found
    }
    fn count(core: &Core) -> usize {
        let here = match core {
            Core::BinOp(_, BinOp::Eq, a, b) => {
                matches!((&**a, &**b), (Core::Apply(_, f, _), Core::Nat(..)) if matches!(&**f, Core::Var(_, h) if h == "$head"))
            }
            _ => false,
        };
        let mut n = usize::from(here);
        core.for_each_child(&mut |c| n += count(c));
        n
    }
    let core = desugar(&parse(src).0.unwrap());
    count(find(&core, name).unwrap_or_else(|| panic!("no fn {name} in {src}")))
}

/// Two variants and two arms: the first arm tests the tag, the second, the only one left, does not.
#[test]
fn or_else_tests_one_tag() {
    let src = format!(
        "{OPTION}fn or_else(o, d) {{ match o {{ Option::Some(x) => x, Option::None => d }} }} or_else(Option::None, 4)"
    );
    assert_eq!(tag_tests(&src, "or_else"), 1);
}

/// A single-variant type's value is always that variant.
#[test]
fn a_single_variant_type_tests_no_tag() {
    let src = "enum One { Value(Nat) } fn one(v) { match v { One::Value(n) => n } } one(One::Value(4))";
    assert_eq!(tag_tests(src, "one"), 0);
}

// ---- Coverage ----------------------------------------------------------------------------------------

#[test]
fn a_missing_field_less_variant_is_named_qualified() {
    let src = format!("{OPTION}fn f(o) {{ match o {{ Option::Some(x) => x }} }} f(Option::Some(1))");
    assert_eq!(error(&src), (missing("Option::None"), "o".into()));
}

#[test]
fn a_missing_nested_variant_is_named_with_its_fields() {
    let src =
        format!("{TREE}fn f(t) {{ match t {{ Tree::Leaf => 0, Tree::Node(Tree::Leaf, v, _) => v }} }} f(Tree::Leaf)");
    assert_eq!(error(&src), (missing("Tree::Node(Tree::Node(_, _, _), _, _)"), "t".into()));
}

#[test]
fn a_missing_payload_value_stays_bare() {
    let src = format!("{OPTION}fn f(o) {{ match o {{ Option::Some(true) => 1, Option::None => 0 }} }} f(Option::None)");
    assert_eq!(error(&src), (missing("Option::Some(false)"), "o".into()));
}

/// Without `Option::Some(_) => 9`, only a guarded arm covers `Some`, and a guard can fail.
#[test]
fn a_guarded_arm_does_not_cover_its_variant() {
    let src =
        format!("{OPTION}fn g(o) {{ match o {{ Option::Some(x) if x > 0 => x, Option::None => 0 }} }} g(Option::None)");
    assert_eq!(error(&src), (missing("Option::Some(_)"), "o".into()));
}

#[test]
fn an_arm_after_full_coverage_is_unreachable() {
    let src = format!(
        "{OPTION}fn g(o) {{ match o {{ Option::Some(x) if x > 0 => x, Option::Some(_) => 9, Option::None => 0, \
         Option::Some(2) => 5 }} }} g(Option::None)"
    );
    assert_eq!(warnings(&src), [("unreachable pattern".into(), "Option::Some(2)".into())]);
}

/// The fallback arms the lowering adds to `if let` and `while let` are never reported, though each
/// follows a pattern that may already cover everything.
#[test]
fn a_synthetic_fallback_arm_is_never_reported() {
    for src in [
        "let o = [1]; if let [x] = o { x } else { 0 }",
        "let o = [1]; if let [x, ..] = o { x } else if let [] = o { 1 } else { 0 }",
        "let mut q = [1]; while let [_, r @ ..] = q { q = r; } 0",
    ] {
        assert_eq!(warnings(src), [], "{src}");
    }
}

#[test]
fn the_first_part_of_a_tuple_let_must_cover_its_enum() {
    let src = format!("{OPTION}let (Option::Some(x), y) = (Option::Some(1), 2); x + y");
    assert_eq!(
        error(&src),
        ("refutable pattern in `let`: `(Option::None, _)` is not covered".into(), "Option::Some(x), y".into())
    );
    let src = format!("{OPTION}let (Option::None | Option::Some(_), y) = (Option::Some(1), 2); y");
    assert_eq!(value(&src), "2");
}

// ---- Paths and arity ---------------------------------------------------------------------------------

#[test]
fn a_pattern_with_the_wrong_number_of_fields() {
    let src = format!("{OPTION}match Option::Some(1) {{ Option::Some(a, b) => a, _ => 0 }}");
    assert_eq!(
        error(&src),
        ("the variant `Option::Some` has 1 field, but the pattern has 2".into(), "Option::Some(a, b)".into())
    );
}

#[test]
fn a_pattern_of_an_unknown_type() {
    let src = format!("{OPTION}match Option::Some(1) {{ Other::None => 0, _ => 0 }}");
    assert_eq!(error(&src), ("unknown type `Other`".into(), "Other".into()));
}

#[test]
fn a_pattern_of_an_unknown_variant() {
    let src = format!("{OPTION}match Option::Some(1) {{ Option::Neither => 0, _ => 0 }}");
    assert_eq!(error(&src), ("`Option` has no variant `Neither`".into(), "Neither".into()));
}

// ---- A bare name where a variant was meant --------------------------------------------------------------

/// Live inference sees `o` as a fresh type at `None`; the later `Option::Some(x)` arm tells it `Option`.
#[test]
fn a_bare_variant_name_is_caught_by_a_later_arm() {
    let src = format!("{OPTION}fn f(o) {{ match o {{ None => 0, Option::Some(x) => x }} }} f(Option::None)");
    assert_eq!(error(&src), (SPELLED_NONE.into(), "None".into()));
}

/// Nothing says what `o` is, so `None` is an ordinary binder.
#[test]
fn a_bare_name_over_an_unknown_type_binds() {
    assert_eq!(warnings("fn f(o) { match o { None => 1 } } f(3)"), [("unused variable: `None`".into(), "None".into())]);
}

#[test]
fn an_unknown_variant_does_not_hint_a_bare_binding() {
    let src = format!("{OPTION}fn f(o) {{ match o {{ None => 0, Option::Missing => 1 }} }}");
    assert_eq!(diagnostics(&src), [(Severity::Error, "`Option` has no variant `Missing`".into(), "Missing".into())]);
}

/// The closure's parameter takes its type from the list `map` is called on.
#[test]
fn a_bare_variant_name_in_a_closure_is_caught() {
    let src = format!("{OPTION}[Option::Some(1)].map(|o| match o {{ None => 0 }})");
    assert_eq!(error(&src), (SPELLED_NONE.into(), "None".into()));
}

#[test]
fn a_bare_variant_name_in_a_simple_let() {
    let src = format!("{OPTION}let None = Option::Some(1); 0");
    assert_eq!(error(&src), (SPELLED_NONE.into(), "None".into()));
}

#[test]
fn a_bare_variant_name_in_a_tuple_let() {
    let src = format!("{OPTION}let (None, y) = (Option::Some(1), 2); y");
    assert_eq!(error(&src), (SPELLED_NONE.into(), "None".into()));
}

#[test]
fn a_bare_variant_name_in_while_let() {
    let src = format!("{OPTION}let mut n = 0; while let None = Option::Some(1) {{ n = 1; break; }} n");
    assert_eq!(error(&src), (SPELLED_NONE.into(), "None".into()));
}

/// `Some` has a field, so a bare `Some` is not the field-less variant it could have meant.
#[test]
fn a_bare_payload_variant_name_binds() {
    let src = format!("{OPTION}match Option::Some(1) {{ Some => 0 }}");
    assert_eq!(warnings(&src), [("unused variable: `Some`".into(), "Some".into())]);
}

// ---- `if let` and `while let` -------------------------------------------------------------------------

#[test]
fn the_else_branch_cannot_read_the_binder() {
    let src = format!("{OPTION}let o = Option::Some(1); if let Option::Some(x) = o {{ x }} else {{ x }}");
    assert_eq!(error(&src).0, "unbound variable `x`");
}

#[test]
fn an_open_if_let_has_no_value() {
    let src = "let o = [1]; let v = if let [x] = o { x }; 0";
    let errs: Vec<_> = diagnostics(src).into_iter().map(|(_, m, at)| (m, at)).collect();
    assert_eq!(
        errs,
        [
            ("an `if` without `else` has no value".into(), "x".into()),
            ("expected a value, found a statement (`Unit`)".into(), "if let [x] = o { x }".into()),
        ]
    );
}

#[test]
fn an_irrefutable_if_let_warns_that_its_else_never_runs() {
    assert_eq!(
        warnings("if let (a, b) = (1, 2) { a + b } else { 0 }"),
        [("this pattern always matches, so the `else` branch never runs".into(), "(a, b)".into())]
    );
}

#[test]
fn an_irrefutable_open_if_let_warns() {
    assert_eq!(
        warnings("let mut n = 0; if let x = 1 { n = x; } n"),
        [("this pattern always matches".into(), "x".into())]
    );
}

#[test]
fn an_irrefutable_while_let_warns() {
    let got = warnings("while let x = 1 { break; } 0");
    assert!(
        got.contains(&("this pattern always matches; the loop has no pattern-based exit".into(), "x".into())),
        "{got:?}"
    );
}

#[test]
fn hovering_while_in_a_while_let_shows_nothing_it_was_not_written_with() {
    let src = "let mut q = [1];\nwhile let [x, r @ ..] = q {\n    q = r;\n}\n0\n";
    let nav = nav_rxt(src);
    let offset = src.find("while").unwrap();
    assert_eq!(hover::rxt(src, offset, nav.as_ref()).map(|a| a.title), None);
    let plain = "let mut n = 0;\nwhile true { n = 1; break; }\nn\n";
    let offset = plain.find("true").unwrap();
    assert!(hover::rxt(plain, offset, nav_rxt(plain).as_ref()).is_some());
}

// ---- Parsing and printing -----------------------------------------------------------------------------

const CHAIN: &str = "fn f(a, b, o) {\n    if let true = (a && b) {\n        1\n    } else if a {\n        2\n    } else if let Option::Some(x) = o {\n        x\n    } else {\n        0\n    }\n}\n";

/// The formatter keeps every link of a mixed chain as written, the parentheses around `a && b` among
/// them, and the chain runs each of its four outcomes.
#[test]
fn a_mixed_chain_formats_to_itself_and_takes_each_branch() {
    let src = format!("enum Option<T> {{ None, Some(T) }}\n{CHAIN}");
    assert_eq!(format(&src).as_deref(), Ok(src.as_str()));
    assert_eq!(format(&src.replace('\n', " ")).as_deref(), Ok(src.as_str()));
    let calls = "[f(true, true, Option::None), f(true, false, Option::None), f(false, false, Option::Some(3)), f(false, false, Option::None)]";
    assert_eq!(value(&format!("{src}{calls}")), "[1, 2, 3, 0]");
}

#[test]
fn an_unparenthesized_lazy_operator_is_not_a_scrutinee() {
    let src = format!("{OPTION}{}", CHAIN.replace("(a && b)", "a && b"));
    assert_eq!(error(&src), ("put a value with `&&` or `||` in parentheses here".into(), "&&".into()));
}

#[test]
fn let_conditions_report_a_chain_at_its_unparenthesized_operator() {
    let message = "put a value with `&&` or `||` in parentheses here";
    for (head, op) in [("if let", "&&"), ("while let", "||")] {
        let src = format!("{head} x = 1 {op} let y = 2 {{}}");
        assert_eq!(error(&src), (message.into(), op.into()));
    }
    let src = "if let true = (true && false) || false {}";
    assert_eq!(error(src), (message.into(), "||".into()));
    let src = "if let [_, ..] = 1..2 || false {}";
    assert_eq!(error(src), (message.into(), "||".into()));
    assert_eq!(error("if let true = (true || false) && let n = 2 {}"), (message.into(), "&&".into()));
    assert!(diagnostics("if let true = (true && !false) {}").is_empty());
    assert!(diagnostics("if let [_, ..] = (if true || false { 0 } else { 1 })..2 {}").is_empty());
}

#[test]
fn a_comment_in_a_chain_stays_where_it_was_written() {
    let src = "enum Option<T> { None, Some(T) }\nfn f(o) {\n    // before\n    if let Option::Some(x) = o { // then\n        x\n    } else if let Option::None = o { // second\n        1\n    } else {\n        // last\n        2\n    }\n}\nf(Option::None)\n";
    assert_eq!(format(src).as_deref(), Ok(src));
}

#[test]
fn while_let_formats_to_itself() {
    let src = "let mut q = [1, 2];\nwhile let [x, r @ ..] = q {\n    q = r;\n}\n0\n";
    assert_eq!(format(src).as_deref(), Ok(src));
}

#[test]
fn a_bare_variant_pattern_names_its_type() {
    let src = format!("{OPTION}fn f(o) {{ if let Some(x) = o {{ x }} else {{ 0 }} }} 0");
    assert_eq!(error(&src), ("a variant pattern names its type, as `Option::Some(…)`".into(), "Some".into()));
    let src = format!("{OPTION}fn f(o) {{ match o {{ V(x) => x, _ => 0 }} }} 0");
    assert_eq!(error(&src), ("a variant pattern names its type, as `Option::Some(…)`".into(), "V".into()));
}
