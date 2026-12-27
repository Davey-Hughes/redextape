//! `flat_map`, `enumerate`, `sort_by` and `contains` on lists, `min` and `max` on numbers and `map` on
//! `Option`: what each demo prints, what each refusal says, how a call on a value of unknown type is read,
//! whose function a name reaches, and how the library's loops run. `three_way_oracle.rs`'s
//! `LIST_METHOD_DEMOS` and the two lists after it run the same programs on every leg.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::core::Core;
use redextape_core::desugar::desugar;
use redextape_core::lambda::{LambdaRun, MAX_REDUCTION_STEPS, decode, run_lambda};
use redextape_core::library::{Kind, std_library};
use redextape_core::parser::parse;
use redextape_core::tm::{Binary, TM_DEFAULT_CAPS, TmRun, decode_tape_reason, run_tm_fitted};
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{Diagnostic, RunError, Severity, analyze, binder::nav_rxt, hover, run};

/// `src`'s value as the reference prints it, or its first error's message.
fn printed(src: &str) -> Result<String, String> {
    let value = match run(src) {
        Ok(value) => value,
        Err(RunError::Static(ds)) => return Err(ds[0].message.clone()),
        Err(RunError::Runtime(e)) => return Err(e.message),
    };
    let ty = result_type(&parse(src).0.unwrap()).unwrap();
    Ok(format_value_capped(&value, &ty, MAX_PRINT_NODES).expect("prints"))
}

/// The error diagnostics `src` gets.
fn errors(src: &str) -> Vec<Diagnostic> {
    analyze(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect()
}

fn core_of(src: &str) -> Core {
    desugar(&parse(src).0.unwrap())
}

/// λ runs `src` to the reference's value within its step cap.
fn assert_lambda_runs(src: &str) {
    let want = run(src).unwrap();
    let LambdaRun::Reduced(nf) = run_lambda(&core_of(src), MAX_REDUCTION_STEPS) else {
        panic!("λ did not finish {src}")
    };
    assert_eq!(decode(&nf, &want), Some(want.clone()), "{src}");
}

/// The binary Turing machine runs `src` to the reference's value.
fn assert_machine_runs(src: &str) {
    let want = run(src).unwrap();
    let (ran, width) = run_tm_fitted(&core_of(src), &Binary::default(), TM_DEFAULT_CAPS);
    let TmRun::Ran { tapes } = ran else { panic!("the machine did not run {src}: {ran:?}") };
    assert_eq!(decode_tape_reason(&tapes, &want, &Binary::at(width.unwrap())).ok(), Some(want.clone()), "{src}");
}

/// Each of `LIST_METHOD_DEMOS`, then `LIST_METHOD_CAPPED_DEMOS`, then `LIST_METHOD_LETTER_DEMOS`, in the
/// same order, with what the reference prints for it.
const VALUES: &[(&str, &str)] = &[
    ("[1, 2, 3].flat_map(|x| [x, x * 10])", "[1, 10, 2, 20, 3, 30]"),
    ("([[1, 2], [], [3]].flat_map(|xs| xs), [].flat_map(|x| [x]))", "([1, 2, 3], [])"),
    (
        "[[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12], [13, 14, 15, 16]].flat_map(|xs| xs)",
        "[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]",
    ),
    ("[7, 8, 9].enumerate()", "[(0, 7), (1, 8), (2, 9)]"),
    ("(3.min(4), 3.max(4), (-3).min(2), (-3).max(2), 5.max(5))", "(3, 4, -3, 2, 5)"),
    ("let n: Nat = 5; (3.max(n) - 9, 3.max(n), n.max(3), n.min(2), 3.min(n))", "(0, 5, 5, 2, 3)"),
    ("fn clamp(n, lo, hi) { n.max(lo).min(hi) } [clamp(-5, 0, 9), clamp(12, 0, 9)]", "[0, 9]"),
    ("[(2, 1), (1, 2), (2, 3), (1, 4)].sort_by(|a, b| a.0 < b.0)", "[(1, 2), (1, 4), (2, 1), (2, 3)]"),
    ("([3, -1, 2].contains(-1), [3, -1, 2].contains(1), [].contains(0))", "(true, false, false)"),
    ("let n: Nat = 2; ([1, 2].contains(n), [1, 3].contains(n), ['1', '2'].contains('3'))", "(true, false, false)"),
    (r#"(["1", "23"].contains("23"), ["1", "23"].contains("2"), ["1"].contains(""))"#, "(true, false, false)"),
    ("([4, 5].first().map(|x| x + 1), [].first().map(|x| x + 1))", "(Some(5), None)"),
    ("[Option::Some(1), Option::None].map(|o| o.map(|x| x + 1))", "[Some(2), None]"),
    ("fn max(a, b) { 7 } fn g(a) { a.max(1) } (g(2), 3.max(4))", "(7, 7)"),
    ("fn g(xs) { xs.contains(3) } fn contains(xs, x) { 5 } (g([3]), [1].contains(2))", "(5, 5)"),
    ("let i = 3; ([1].map(|x| x + i), [1].enumerate(), [4].get(0))", "([4], [(0, 1)], Some(4))"),
    ("fn f(xs, count) { xs.enumerate().map(|p| p.0 + count) } f([5, 6], 2)", "[2, 3]"),
    ("let mut f = 1; f = f + 1; [f, 1].sort_by(|a, b| a < b)", "[1, 2]"),
    (
        "type Nums = List<Int>; fn best(xs: Nums) -> Option<Int> { let x = xs.first().map(|x| x + 1)?; Option::Some(x.max(3)) } (best([1]), best([5]), best([]))",
        "(Some(3), Some(6), None)",
    ),
    (
        "let mut s = 0; 'rows: for (i, row) in [[1, 2], [3, 4], [5]].enumerate() { for x in row { if x == 4 { continue 'rows; } if i > 1 { break 'rows; } s += x; } } s",
        "6",
    ),
    (
        "fn f(xs) { let n @ 2..=9 = xs.fold(0, |a, b| a.max(b)) else { return -1; }; n.min(5) } (f([1]), f([7, 3]), f([4]))",
        "(-1, 5, 4)",
    ),
    ("[1, 2, 3, 4, 5, 6, 7, 8].sort_by(|a, b| a < b)", "[1, 2, 3, 4, 5, 6, 7, 8]"),
    (r#"["pear", "fig", "apple"].sort_by(|a, b| a.len() < b.len())"#, r#"["fig", "pear", "apple"]"#),
    ("(['a', 'z'].contains('z'), ['a', 'z'].contains('b'))", "(true, false)"),
];

#[test]
fn each_demo_prints_its_value() {
    for (src, want) in VALUES {
        assert_eq!(printed(src).as_deref(), Ok(*want), "{src}");
    }
}

/// `VALUES` holds `three_way_oracle.rs`'s three lists, in order, read as that file's sync tests read them.
#[test]
fn the_values_are_the_oracles_demos() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let oracle = std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).unwrap();
    let mut demos = Vec::new();
    for list in ["LIST_METHOD_DEMOS", "LIST_METHOD_CAPPED_DEMOS", "LIST_METHOD_LETTER_DEMOS"] {
        let start = oracle.find(&format!("const {list}: &[&str] =")).expect("the list");
        let end = start + oracle[start..].find("];").expect("its end");
        let mut quoted = oracle[start..end].split('"').map(str::to_string).collect::<Vec<_>>();
        // A `\"` inside a demo splits it; join each piece ending in the backslash to the next.
        let mut i = 0;
        while i + 1 < quoted.len() {
            if quoted[i].ends_with('\\') {
                quoted[i].pop();
                let next = quoted.remove(i + 1);
                quoted[i] = format!("{}\"{next}", quoted[i]);
            } else {
                i += 1;
            }
        }
        demos.extend(quoted.into_iter().skip(1).step_by(2));
    }
    let ours: Vec<&str> = VALUES.iter().map(|(src, _)| *src).collect();
    assert_eq!(demos, ours);
}

// --- What is refused ---

/// Each program's one error.
const REFUSED: &[(&str, &str)] = &[
    ("[true].contains(true)", "no method `contains` on `List<Bool>`"),
    ("[(1, 2)].contains((1, 2))", "no method `contains` on `List<({integer}, {integer})>`"),
    ("[[1]].contains([1])", "no method `contains` on `List<List<{integer}>>`"),
    ("[Option::Some(1)].contains(Option::None)", "no method `contains` on `List<Option<{integer}>>`"),
    ("fn f<T>(xs: List<T>, x: T) -> Bool { xs.contains(x) } f([1], 1)", "no method `contains` on `List<T>`"),
    // The argument alone fixes the item, to a type no version holds.
    ("[].contains(true)", "no method `contains` on `List<Bool>`"),
    ("fn f<T>(xs, x: T) -> Bool { xs.contains(x) } f([1], 1)", "no method `contains` on `List<T>`"),
    ("fn f(a) { a.max('b') } 0", "no method `max` on `Char`"),
    // Reading the argument settles the receiver.
    ("fn f(a, b) { a.max({ let c: Char = a; b }) } 0", "no method `max` on `Char`"),
    ("fn f(a) { a.max(a > 3) } f(1)", "type mismatch: expected `{integer}`, found `Bool`"),
    ("fn f(a) { a.max((a + 1).to_string()) } f(1)", "type mismatch: expected `{integer}`, found `String`"),
    ("fn f(xs) { xs.contains({ let c: List<Int> = xs; true }) } f([1])", "type mismatch: expected `Int`, found `Bool`"),
    // A written type parameter is no list, whatever a caller passes.
    ("fn f<T>(x: T) { x.contains(1) } 0", "no method `contains` on `T`"),
    ("fn f<T>(x: T) { x.map(|y| y) } 0", "no method `map` on `T`"),
    ("3.contains(3)", "no method `contains` on `{integer}`"),
    ("[1, 2].contains('a')", "type mismatch: expected `{integer}`, found `Char`"),
    ("3.max('b')", "type mismatch: expected `{integer}`, found `Char`"),
    ("let n: Nat = 3; let i: Int = 4; n.max(i)", "type mismatch: expected `Nat`, found `Int`"),
    ("'a'.max('b')", "no method `max` on `Char`"),
    ("[1].max(2)", "no method `max` on `List<{integer}>`"),
    ("3.max()", "this function takes 2 argument(s) but 1 were supplied"),
    ("3.min(1, 2)", "this function takes 2 argument(s) but 3 were supplied"),
    ("[1].contains()", "this function takes 2 argument(s) but 1 were supplied"),
    ("let n: Nat = 3; n.max()", "this function takes 2 argument(s) but 1 were supplied"),
    ("3.map(|x| x)", "no method `map` on `{integer}`"),
    ("[1, 2].sort_by(|a, b| a - b)", "type mismatch: expected `Bool`, found `{integer}`"),
    (
        "enum Option<T> { Some(T), None } Option::Some(1).map(|x| x)",
        "`map` uses the library's `Option`, and this program declares a different `Option`",
    ),
];

/// Panics unless `src` has one error, `want`.
fn refused(src: &str, want: &str) {
    let found: Vec<String> = errors(src).into_iter().map(|d| d.message).collect();
    assert_eq!(found, [want], "{src}");
}

#[test]
fn each_refusal_is_one_error() {
    for (src, want) in REFUSED {
        refused(src, want);
    }
}

/// Every method's name, and one no type has.
fn method_names() -> Vec<&'static str> {
    let methods = std_library().functions().iter().filter(|f| matches!(f.kind, Kind::Methods(_)));
    let mut names: Vec<&str> = methods.map(|f| f.name.as_str()).chain(["own"]).collect();
    names.sort_unstable();
    names.dedup();
    names
}

#[test]
fn a_function_in_a_field_is_told_how_to_be_called() {
    for name in method_names() {
        let src = format!("struct R {{ {name}: fn(Nat) -> Nat }} let r = R {{ {name}: |x| x }}; r.{name}(2)");
        let how = format!("to call the function in field `{name}`, write `(r.{name})(…)`");
        refused(&src, &format!("no method `{name}` on `R`; {how}"));
        assert_eq!(printed(&src.replace(&format!("r.{name}(2)"), &format!("(r.{name})(2)"))).as_deref(), Ok("2"));
    }
}

#[test]
fn a_field_that_holds_no_function_is_told_to_be_read() {
    for name in method_names() {
        let src = format!("struct P {{ x: Int, {name}: Int }} let p = P {{ x: 1, {name}: 2 }}; p.{name}()");
        refused(&src, &format!("no method `{name}` on `P`; `{name}` is a field, so write `p.{name}`"));
        assert_eq!(printed(&src.replace("()", "")).as_deref(), Ok("2"));
    }
}

/// The field's type is read through the struct's type arguments, and an `Option` of a function is no function.
#[test]
fn a_called_fields_type_is_the_one_it_has_in_this_struct() {
    let call = "to call the function in field `max`, write `(b.max)(…)`";
    let read = "`max` is a field, so write `b.max`";
    for (decl, value, how) in [
        ("struct B<T> { max: T }", "|x: Nat| x", format!("no method `max` on `B<(Nat) -> Nat>`; {call}")),
        ("struct B<T> { max: T }", "'a'", format!("no method `max` on `B<Char>`; {read}")),
        ("struct B { max: Option<fn(Nat) -> Nat> }", "Option::None", format!("no method `max` on `B`; {read}")),
    ] {
        refused(&format!("{decl} let b = B {{ max: {value} }}; b.max(1)"), &how);
    }
}

/// A field whose type is not settled at the call may hold a function, unless it is a number or a written `T`.
#[test]
fn an_open_field_is_told_how_to_be_called() {
    let apply = "struct R<T> { own: T } fn apply(f, x) { let r = R { own: f }; r.own(x) } apply(|q| q + 1, 2)";
    refused(apply, "no method `own` on `R<t1>`; to call the function in field `own`, write `(r.own)(…)`");
    assert_eq!(printed(&apply.replace("r.own(x)", "(r.own)(x)")).as_deref(), Ok("3"));
    let read = "`own` is a field, so write `r.own`";
    refused(
        "struct R<T> { own: T } let r = R { own: 3 }; r.own()",
        &format!("no method `own` on `R<{{integer}}>`; {read}"),
    );
    refused(
        "struct R<T> { own: T } fn f<T>(x: T) { let r = R { own: x }; r.own() } 0",
        &format!("no method `own` on `R<T>`; {read}"),
    );
}

/// A struct named `Option` is not the library's, so its field is what the call is told of.
#[test]
fn a_struct_named_option_is_told_of_its_field() {
    refused(
        "struct Option { map: fn(Nat) -> Nat } let o = Option { map: |x| x }; o.map(2)",
        "no method `map` on `Option`; to call the function in field `map`, write `(o.map)(…)`",
    );
}

/// A name in scope is what a method call reaches, so a variable that is no function is named as what is in the way.
#[test]
fn a_variable_hides_the_method_of_its_name() {
    for (name, src) in [
        ("max", "let mut max = 0; for x in [1, 3] { max = max.max(x); } max"),
        ("max", "struct P { min: Int, max: Int } let P { min, max } = P { min: 1, max: 4 }; min.max(max)"),
        ("len", "let len = [1].len(); ([2].len() + len).to_string()"),
        ("map", "fn f<T>(xs: List<Int>, map: T) { xs.map(|x| x.y) } 0"),
        // Nothing says what `min` is until it would have to take itself.
        ("min", "fn clamp(x, min, max) { x.max(min).min(max) } 0"),
    ] {
        refused(src, &format!("`{name}` is a variable here, and hides the method `{name}`"));
    }
    refused("let own = 3; 2.own()", "`own` is a value here, not a function");
    refused("[1].nil()", "`nil` is a value here, not a function");
}

#[test]
fn a_variable_that_holds_a_function_is_called_as_a_method() {
    assert_eq!(printed("let max = |a, b| 7; 3.max(4)").as_deref(), Ok("7"));
    assert_eq!(printed("fn f(x, max) { x.max(1) } f(2, |a, b| a + b)").as_deref(), Ok("3"));
}

/// A call refused for its count, or for an argument no version takes, does not say what a receiver still open is, or
/// the items of one, so a caller's own type is no second mistake.
#[test]
fn a_refused_call_adds_no_error_at_its_callers() {
    let supplied = |takes, given| format!("this function takes {takes} argument(s) but {given} were supplied");
    for (src, want) in [
        ("fn f(xs) { xs.contains('a', 1) } f(['b'])", supplied(2, 3)),
        ("fn f(xs) { xs.contains(oops) } f(['c'])", "unbound variable `oops`".to_string()),
        ("fn f(a) { a.max() } f('c')", supplied(2, 1)),
        ("fn f(a) { a.max(oops) } f('c')", "unbound variable `oops`".to_string()),
        ("fn f(xs) { xs.sort(1) } f(['c'])", supplied(1, 2)),
        ("fn f(xs) { xs.sum(1) } f(['c'])", supplied(1, 2)),
        ("fn f(a) { a.min(true) } (f(1), f(2))", "no method `min` on `Bool`".to_string()),
        ("fn f(xs) { xs.contains(true) } f([1])", "no method `contains` on `List<Bool>`".to_string()),
        // The argument has a type here, which no version takes, and a mistake in it.
        ("fn f(a) { a.max({ oops; true }) } f(1)", "unbound variable `oops`".to_string()),
        ("fn f(xs) { xs.contains([oops]) } f([1])", "unbound variable `oops`".to_string()),
        ("fn f(a) { a.max(|x| x.len()) } f(1)", NEEDS_TYPE.replace("NAME", "len")),
        // Nor does a literal in a later call make `a` an `Int`.
        ("let n: Nat = 3; fn f(a) { a.max(1, 2); a.max(3) } f(n)", supplied(2, 3)),
        // That call still gives what `a` is, so a `Nat` wanted of it makes `a` one.
        (
            "fn raise(w, by) -> Nat { w.max(oops); w.max(w + 1) } raise(\"ab\".len(), 4)",
            "unbound variable `oops`".to_string(),
        ),
        ("let n: Nat = 3; fn f(a) { a.max(); let x: Nat = a.max(3); a + 1 } f(n)", supplied(2, 1)),
        ("let n: Nat = 3; fn f(a, lo) -> Nat { a.max(lo, 1); (a + 1).min(9) } f(n, n)", supplied(2, 3)),
        ("let n: Nat = 3; fn f(a, b) -> Nat { a.max(1, 2); a + 1; a.max(b + 1) } f(n, n)", supplied(2, 3)),
    ] {
        refused(src, &want);
    }
}

/// Nor does the next call in the chain ask for the type the refused one never had.
#[test]
fn a_refused_call_adds_no_error_later_in_its_chain() {
    let supplied = |takes, given| format!("this function takes {takes} argument(s) but {given} were supplied");
    let hidden = "`len` is a variable here, and hides the method `len`".to_string();
    let field = "no method `split` on `R`; `split` is a field, so write `r.split`".to_string();
    for (src, want) in [
        ("\"a\".max(\"b\").len()", "no method `max` on `String`".to_string()),
        ("[true].contains(true).to_string()", "no method `contains` on `List<Bool>`".to_string()),
        ("\"a\".nope().len()", "unbound variable `nope`".to_string()),
        ("fn f(x) { x.len().to_string() } 0", NEEDS_TYPE.replace("NAME", "len")),
        ("fn f(a) { a.max('b').len() } 0", "no method `max` on `Char`".to_string()),
        ("3.max(1, 2).len()", supplied(2, 3)),
        ("fn f(x, y) { x } 1.f().len()", supplied(2, 1)),
        ("let n: Nat = 3; n.max(1, 2).to_string()", supplied(2, 3)),
        ("[1].enumerate(2).len()", supplied(1, 2)),
        ("3.to_string(1).len()", supplied(1, 2)),
        ("fn f(xs) { xs.sort(1).len() } 0", supplied(1, 2)),
        ("fn f(xs) { xs.sum(1).to_string() } 0", supplied(1, 2)),
        ("let len = 3; [1].len().to_string()", hidden),
        ("struct R { split: Nat } let r = R { split: 1 }; r.split('a').len()", field),
        ("\"a\".max(\"b\").0.len()", "no method `max` on `String`".to_string()),
        ("\"a\".max(\"b\").x.len()", "no method `max` on `String`".to_string()),
        ("\"a\".nope().0.map(|x| x.len())", "unbound variable `nope`".to_string()),
        ("fn f(x, max) { x.max(max).len() } 0", "`max` is a variable here, and hides the method `max`".to_string()),
    ] {
        refused(src, &want);
    }
}

/// Nor does another call on a receiver, or on the items of one, that the refused call left open.
#[test]
fn a_refused_call_adds_no_error_on_its_receiver() {
    let supplied = |takes, given| format!("this function takes {takes} argument(s) but {given} were supplied");
    let oops = "unbound variable `oops`".to_string();
    for (src, want) in [
        ("fn f(a) { a.max(1, 2); a.to_string() } f(1)", supplied(2, 3)),
        ("fn f(a) { let m = a.min(\"1\"); a.to_string() } f(1)", "no method `min` on `String`".to_string()),
        ("fn f(a) { a.max(oops); a.len() } f(\"a\")", oops.clone()),
        // `b` has the type of `a`.
        ("fn f(a, b) { a.max({ oops; b }); b.to_string() } f(1, 2)", oops.clone()),
        ("fn f(a, b) { a.max(1, 2); a.max(b); b.to_string() } f(1, 2)", supplied(2, 3)),
        ("fn f(xs) { xs.sort(1); xs.map(|x| x.to_string()) } f([1])", supplied(1, 2)),
        ("fn f(xs) { xs.sum(1); xs.map(|x| x.to_string()) } f([1])", supplied(1, 2)),
        ("fn f(xs) { xs.contains(1, 2); xs.map(|x| x.to_string()) } f([1])", supplied(2, 3)),
        ("fn f(xs) { xs.contains(oops); xs.map(|x| x.len()) } f([\"a\"])", oops),
    ] {
        refused(src, &want);
    }
}

/// A receiver known to be a number or a written `T` is one after a refused call too, so a method it has not is still an
/// error.
#[test]
fn a_refused_call_hides_no_error_on_a_known_receiver() {
    for (src, takes, given) in [
        ("let n = 3; n.max(1, 2); n.len()", 2, 3),
        ("let n = 3; n.to_string(1); n.len()", 1, 2),
        ("let xs = [1]; xs.sort(1); xs.map(|x| x.len())", 1, 2),
        ("let xs = [1]; xs.contains(1, 2); xs.map(|x| x.len())", 2, 3),
        ("fn f(a) { a + 1; a.max(1, 2); a.len() } 0", 2, 3),
    ] {
        let found: Vec<String> = errors(src).into_iter().map(|d| d.message).collect();
        let supplied = format!("this function takes {takes} argument(s) but {given} were supplied");
        assert_eq!(found, [supplied.as_str(), "no method `len` on `{integer}`"], "{src}");
    }
    for body in ["a.max({ let c: T = a; oops }); x.len()", "a.max(oops); let c: T = a; x.len()"] {
        let src = format!("fn f<T>(a, x: T) {{ {body} }} 0");
        let found: Vec<String> = errors(&src).into_iter().map(|d| d.message).collect();
        assert_eq!(found, ["unbound variable `oops`", "no method `len` on `T`"], "{src}");
    }
    refused("fn f<T>(a, x: T) { a.max({ let c: T = a; 'c' }) } 0", "type mismatch: expected `T`, found `Char`");
}

/// Where nothing in the refused call says `Nat`, `a + 1` makes the receiver an `Int`, and a caller's `Nat` is a second
/// error.
#[test]
fn a_number_a_refused_call_left_open_is_an_int_at_its_callers() {
    let src = "let n: Nat = 3; fn f(a) { a.max(oops); a + 1 } f(n)";
    let found: Vec<String> = errors(src).into_iter().map(|d| d.message).collect();
    assert_eq!(found, ["unbound variable `oops`", "type mismatch: expected `Int`, found `Nat`"]);
}

/// An argument of a type some version takes says what an open receiver is, with a mistake inside it or after a refused
/// call. A caller's `Char` is then a mistake of its own, and a caller's `Nat` none.
#[test]
fn a_right_type_settles_the_receiver_of_a_refused_call() {
    let src = "fn f(a) { a.max({ oops; 1 }) } f('c')";
    let found: Vec<String> = errors(src).into_iter().map(|d| d.message).collect();
    assert_eq!(found, ["unbound variable `oops`", "type mismatch: expected `Int`, found `Char`"]);
    let supplied = "this function takes 2 argument(s) but 3 were supplied";
    let src = "fn f(a, n: Nat) { a.max(1, 2); a.max(n) } f('c', 3)";
    let found: Vec<String> = errors(src).into_iter().map(|d| d.message).collect();
    assert_eq!(found, [supplied, "type mismatch: expected `Nat`, found `Char`"]);
    for (body, want) in [
        ("a.max({ oops; n }); a + 1", "unbound variable `oops`"),
        ("[a].contains({ oops; n }); a + 1", "unbound variable `oops`"),
        ("a.max(1, 2); a.max(n); a + 1", supplied),
        ("a.max(1, 2); a.max(n) + 1", supplied),
    ] {
        refused(&format!("let n: Nat = 3; fn f(a, n: Nat) {{ {body} }} let m: Nat = f(n, n); m"), want);
    }
}

/// Nor are the arguments of a refused call held to anything, or a closure among them asked for the type of what it
/// would be given.
#[test]
fn a_refused_call_adds_no_error_in_its_arguments() {
    refused("'a'.split(1)", "type mismatch: expected `String`, found `Char`");
    refused("'a'.join(1)", "type mismatch: expected `List<String>`, found `Char`");
    refused("fn f<T>(x: T) { x.join(1) } 0", "type mismatch: expected `List<String>`, found `T`");
    refused("fn f(a) { a.max({ oops; true }) } 0", "unbound variable `oops`");
    let supplied = |takes, given| format!("this function takes {takes} argument(s) but {given} were supplied");
    let no_list = "type mismatch: expected `List<t1>`, found `String`".to_string();
    for (src, want) in [
        ("[1].map(|x| x.y, 2)", supplied(2, 3)),
        ("[1].enumerate(|p| p.y)", supplied(1, 2)),
        ("3.max(4, |x| x.y)", supplied(2, 3)),
        ("fn f(xs) { xs.sort(|a| a.y) } 0", supplied(1, 2)),
        ("\"ab\".flat_map(|c| c.len())", no_list.clone()),
        ("\"ab\".sort_by(|a, b| a.len() < b.len())", no_list),
    ] {
        refused(src, &want);
    }
}

/// They are still read: a mistake in one is reported, and a type one settles is known further down.
#[test]
fn a_refused_calls_arguments_are_read() {
    let field = "no method `run` on `R`; `run` is a field, so write `r.run`";
    for (call, want) in [
        (
            "let len = 3; fn f(x) { [1].len(ARG); x.to_string() } 0",
            "`len` is a variable here, and hides the method `len`",
        ),
        ("struct R { run: Nat } let r = R { run: 1 }; fn f(x) { r.run(ARG); x.to_string() } 0", field),
        ("fn f(x) { \"a\".max(ARG); x.to_string() } 0", "no method `max` on `String`"),
        ("fn f(x) { \"a\".nope(ARG); x.to_string() } 0", "unbound variable `nope`"),
    ] {
        refused(&call.replace("ARG", "x + 1"), want);
        let found: Vec<String> =
            errors(&call.replace("ARG", "{ oops; x + 1 }")).into_iter().map(|d| d.message).collect();
        assert_eq!(found, [want, "unbound variable `oops`"], "{call}");
    }
}

const NEEDS_TYPE: &str = "the type of this value must be known here to call `NAME`; add a type annotation";

/// A program's own `Option` leaves the list methods alone, `map` among them.
#[test]
fn lists_keep_map_under_another_option() {
    assert_eq!(printed("enum Option<T> { Some(T), None } [1].map(|x| x + 1)").as_deref(), Ok("[2]"));
}

// --- A receiver whose type is not known yet ---

/// `map` on an open receiver is settled at the call, so the function around it stays general, alone and in
/// a run of functions that call each other.
#[test]
fn map_on_an_open_receiver_still_generalises() {
    for (src, want) in [
        ("fn g(xs) { xs.map(|x| x) } (g([1]), g([true]))", "([1], [true])"),
        ("let g = |xs| xs.map(|x| x); (g([1]), g([true]))", "([1], [true])"),
        (
            "fn a(xs, n) { if n == 0 { xs.map(|x| x) } else { b(xs, n - 1) } } \
             fn b(xs, n) { if n == 0 { xs } else { a(xs, n - 1).map(|x| x) } } (a([1], 2), b([true], 1))",
            "([1], [true])",
        ),
    ] {
        assert_eq!(printed(src).as_deref(), Ok(want), "{src}");
    }
}

#[test]
fn map_on_an_open_receiver_given_an_option_is_a_mismatch() {
    assert_eq!(
        printed("fn g(o) { o.map(|x| x + 1) } g(Option::Some(1))"),
        Err("type mismatch: expected `List<Int>`, found `Option<{integer}>`".to_string())
    );
    assert_eq!(printed("fn g(o: Option<Int>) { o.map(|x| x + 1) } g(Option::Some(1))").as_deref(), Ok("Some(2)"));
}

/// The list's `map` gives a list, so a `?` after it asks for the parameter's type as `o.map(…)` alone does.
#[test]
fn a_question_mark_after_map_needs_the_receivers_type() {
    let src = |ty: &str| format!("fn f(o{ty}) {{ Option::Some(o.map(|x| x + 1)?) }} f(Option::Some(1))");
    assert_eq!(printed(&src("")), Err("`?` takes an `Option`, found `List<Int>`".to_string()));
    assert_eq!(printed(&src(": Option<Int>")).as_deref(), Ok("Some(2)"));
}

#[test]
fn an_open_max_is_numeric() {
    assert_eq!(printed("fn f(a, b) { a.max(b).to_string() } f(1, 2)").as_deref(), Ok("\"2\""));
}

/// An open `max` is one number type, `Int` once its function is finished, as an open `a + b` is.
#[test]
fn an_open_max_is_an_int_once_its_function_is_finished() {
    for op in ["a.max(b)", "a + b"] {
        let src = format!("fn f(a, b) {{ {op} }} let n: Nat = 1; f(n, n)");
        assert_eq!(printed(&src), Err("type mismatch: expected `Int`, found `Nat`".to_string()), "{src}");
    }
}

/// A call still waiting takes the type a later use gives it: at zero a `Nat` stops, and an `Int` goes on.
#[test]
fn a_waiting_max_takes_a_later_type() {
    assert_eq!(printed("let m = 3.max(4); let n: Nat = m; (m, m - 9)").as_deref(), Ok("(4, 0)"));
    assert_eq!(printed("let m = 3.max(4); (m, m - 9)").as_deref(), Ok("(4, -5)"));
}

#[test]
fn contains_reads_its_argument_first() {
    assert_eq!(printed("fn has(xs) { xs.contains('a') } has(['a'])").as_deref(), Ok("true"));
    assert_eq!(printed("fn has(xs) { xs.contains(\"a\") } has([\"b\"])").as_deref(), Ok("false"));
}

/// With an argument that is open too, the items are numbers, as `sort`'s are.
#[test]
fn an_open_contains_is_numeric() {
    assert_eq!(printed("fn has(xs, x) { xs.contains(x) } has([1], 1)").as_deref(), Ok("true"));
    assert_eq!(
        printed("fn has(xs, x) { xs.contains(x) } has(['a'], 'a')"),
        Err("type mismatch: expected `Int`, found `Char`".to_string())
    );
}

/// `enumerate`'s written types keep its call of `reverse` from fixing `reverse` to pairs, as the file's
/// functions are typed as one run.
#[test]
fn enumerate_leaves_its_siblings_general() {
    assert_eq!(printed("[1, 2].reverse()").as_deref(), Ok("[2, 1]"));
}

#[test]
fn hover_shows_the_version_the_receiver_picks() {
    let hovered = |src: &str, name: &str| {
        let answer = hover::rxt(src, src.find(name).unwrap(), nav_rxt(src).as_ref()).unwrap();
        answer.title
    };
    assert_eq!(hovered("3.max(4)", "max"), "Int::max : (Int, Int) -> Int");
    assert_eq!(hovered("let n: Nat = 1; 3.max(n)", "max"), "Nat::max : (Nat, Nat) -> Nat");
    assert_eq!(
        hovered("fn f(xs) { xs.contains('a') } 0", "contains"),
        "List<Char>::contains : (List<Char>, Char) -> Bool"
    );
    assert_eq!(hovered("[1].first().map(|x| x)", "map"), "Option::map : (Option<t0>, (t0) -> t1) -> Option<t1>");
    assert_eq!(hovered("fn f(xs) { xs.map(|x| x) } 0", "map"), "List::map : (List<t0>, (t0) -> t1) -> List<t1>");
    assert_eq!(hovered("[\"a\"].sort()", "sort"), "List<String>::sort : (List<String>) -> List<String>");
    // A wrong count hides nothing of what the receiver is.
    assert_eq!(hovered("[1].sort(1)", "sort"), "List<Int>::sort : (List<Int>) -> List<Int>");
    assert_eq!(hovered("3.max(1, 2)", "max"), "Int::max : (Int, Int) -> Int");
}

// --- Whose function a name reaches ---

/// A function of the program's own wins over the library's, wherever it stands in the same run of `fn`s.
#[test]
fn a_programs_own_method_wins() {
    for (src, want) in [
        ("fn max(a, b) { 7 } fn g(a) { a.max(1) } (g(2), 3.max(4))", "(7, 7)"),
        ("fn g(xs) { xs.contains(3) } fn contains(xs, x) { 5 } (g([3]), [1].contains(2))", "(5, 5)"),
        ("fn map(o, f) { 6 } Option::Some(1).map(|x| x)", "6"),
        ("fn max(a, b) { a } 'a'.max('b')", "'a'"),
    ] {
        assert_eq!(printed(src).as_deref(), Ok(want), "{src}");
    }
}

/// A call above the program's own function, with a statement between them, is out of its reach.
#[test]
fn a_function_after_the_call_does_not_reach_it() {
    assert_eq!(printed("let r = 3.max(4); fn max(a, b) { 7 } r").as_deref(), Ok("4"));
}

// --- How the library runs ---

#[test]
fn flat_map_calls_its_function_once_an_item() {
    assert_eq!(
        printed("let mut n = 0; let ys = [4, 5].flat_map(|x| { n = n + 1; [x] }); (ys, n)").as_deref(),
        Ok("([4, 5], 2)")
    );
}

#[test]
fn sort_by_is_stable() {
    assert_eq!(
        printed("[(2, 1), (1, 2), (2, 3), (1, 4)].sort_by(|a, b| a.0 < b.0)").as_deref(),
        Ok("[(1, 2), (1, 4), (2, 1), (2, 3)]")
    );
}

/// The cost of asking `f` a question that is true both ways, which `docs/language.md` warns of.
#[test]
fn sort_by_with_a_test_true_of_equals_reverses_them() {
    assert_eq!(printed("[(1, 1), (1, 2)].sort_by(|a, b| a.0 <= b.0)").as_deref(), Ok("[(1, 2), (1, 1)]"));
}

/// The largest cases λ's step cap leaves room for need `insert` recursive and `push` outside the outer loop.
#[test]
fn lambda_runs_sort_by() {
    assert_lambda_runs("[1, 2, 3, 4].sort_by(|a, b| a < b)");
}

#[test]
fn lambda_runs_flat_map_over_four_lists_of_four() {
    assert_lambda_runs("[[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12], [13, 14, 15, 16]].flat_map(|xs| xs)");
}

/// `insert` captures no `f`, which would leave a program with a `let mut f` no machine.
#[test]
fn a_program_may_have_a_mutable_f_beside_sort_by() {
    assert_machine_runs("let mut f = 1; f = f + 1; [f, 1].sort_by(|a, b| a < b)");
}

/// A list of 1,000 items, 999 first, built in a loop.
const LONG: &str = "let mut xs = nil; let mut i = 0; while i < 1000 { xs = cons(i, xs); i = i + 1; } ";

/// Loops, not recursion, so the reference's depth guard does not stop them. Read with `first` and `last`,
/// as `len` recurses.
#[test]
fn flat_map_enumerate_and_contains_walk_a_long_list_with_loops() {
    for (call, want) in [
        ("xs.flat_map(|x| [x, x]).last()", "Some(0)"),
        ("[xs].flat_map(|ys| ys).first()", "Some(999)"),
        ("xs.enumerate().last()", "Some((999, 0))"),
        ("(xs.contains(0), xs.contains(1000))", "(true, false)"),
        ("let n: Nat = 1000; xs.contains(n)", "false"),
    ] {
        assert_eq!(printed(&format!("{LONG}{call}")).as_deref(), Ok(want), "{call}");
    }
}

#[test]
fn contains_walks_long_strings_with_a_loop() {
    let long = "let mut cs = nil; let mut i = 0; while i < 1000 { cs = cons('a', cs); i = i + 1; } ";
    let src = format!("{long}let s = string(cs); ([s].contains(s), [s].contains(string(cons('a', cs))))");
    assert_eq!(printed(&src).as_deref(), Ok("(true, false)"));
}

/// The library's nested `push` and `insert` are apart from a program's own, on a machine as on the reference.
#[test]
fn a_programs_own_push_and_insert_stay_apart() {
    let src = "fn push(x, y) { 1 } fn insert(x, y, f) { 2 } \
               ([[1], [2]].flat_map(|xs| xs), [2, 1].sort_by(|a, b| a < b), push(0, 0), insert(0, 0, 0))";
    assert_eq!(printed(src).as_deref(), Ok("([1, 2], [1, 2], 1, 2)"));
    assert_machine_runs(src);
}

/// `defunc` goes by name: a closure's captured `i` or `count` meets no `let mut` of that name in `enumerate`,
/// though `get` and `row` take an `i`.
#[test]
fn a_closure_may_capture_i_or_count_beside_enumerate() {
    assert_machine_runs("fn f(xs, count) { xs.enumerate().map(|p| p.0 + count) } f([5, 6], 2)");
    assert_machine_runs("let i = 3; ([1].map(|x| x + i), [1].enumerate(), [4].get(0))");
    assert_machine_runs("fn row(n, i) { (0..n).map(|x| x + i) } (row(2, 3), [1].enumerate())");
}
