//! `let … else` and the `?` operator on `Option`, through the public entry points: what each demo runs to,
//! every message with the text it points at, the names each half sees, what navigation lists, and the
//! formatter's round trips. `three_way_oracle.rs`'s `LET_ELSE_DEMOS` run the same programs on every leg.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::binder::nav_rxt;
use redextape_core::parser::parse;
use redextape_core::ty::Ty;
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{RunError, Severity, analyze, format, run};

/// `src`'s value as the reference prints it, or the message it faults with.
fn value(src: &str) -> String {
    let v = match run(src) {
        Ok(v) => v,
        Err(RunError::Runtime(e)) => return e.message,
        Err(e) => panic!("{src} did not run: {e:?}"),
    };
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

/// `src` has one diagnostic, an error with this message, and the byte `at` marks starts what it points at.
fn refused(src: &str, at: (usize, &str), message: &str) {
    let ds = analyze(src).diagnostics;
    let got: Vec<_> =
        ds.iter().map(|d| (d.severity, d.message.as_str(), (d.span.start, &src[d.span.start..d.span.end]))).collect();
    assert_eq!(got, [(Severity::Error, message, at)], "{src}");
}

/// The first `text` in `src`, for `refused`.
fn first<'a>(src: &str, text: &'a str) -> (usize, &'a str) {
    (src.find(text).unwrap_or_else(|| panic!("no {text} in {src}")), text)
}

const ELSE_MUST_LEAVE: &str = "the `else` block must leave: end it with `return`, `break`, `continue` or `panic`";
const FOLLOWS: &str = "nothing may follow the exit here: remove this, or end the statement with `;`";
const LOOP_FOLLOWS: &str = "nothing may follow the exit here: remove this";
const HOLDS: &str = "the `else` block cannot end in a value: end the statement with `;`";
const DEAD_ARM: &str = "every arm must leave here, one that is never reached too: remove this one, or end it with `return`, \
                        `break`, `continue` or `panic`";
const BRACED_VALUE: &str = "put a value that ends in `}` in parentheses before `else`";
const BARE_LAZY_VALUE: &str = "put a value with `&&` or `||` in parentheses here";
const NO_MUT: &str = "a pattern takes no `mut`: `let mut` binds a name alone";
const ALTERNATIVES: &str = "a `let` takes alternatives only in parentheses, as `let (A | B) = …`";
const NO_MUT_OR_TYPE: &str = "`let … else` takes a pattern, with no `mut` or type";
const ALWAYS: &str = "this pattern always matches, so the `else` branch never runs";
const OUTSIDE: &str = "`?` outside a function";

fn gives(ty: &str) -> String {
    format!("`?` needs a function or closure that gives an `Option`, and this one gives `{ty}`")
}

/// The oracles' demos, in their order, each with what the reference prints.
const VALUES: &[(&str, &str)] = &[
    ("fn first(xs) { let Option::Some(x) = xs.get(0) else { return 0; }; x + 1 } (first([4]), first([]))", "(5, 0)"),
    (
        "fn f(o) { let x = 9; let Option::Some(x) = o else { return x; }; x.sum() } (f(Option::Some([3, 4])), f(Option::None))",
        "(7, 9)",
    ),
    (
        "let mut s = 0; let mut i = 0; let xs = [3, 4]; loop { let Option::Some(x) = xs.get(i) else { break; }; s += x; i += 1; } s",
        "7",
    ),
    (
        "let mut s = 0; for t in [(1, 2), (0, 5), (1, 7)] { let (1, n) = t else { s += 10; continue; }; s += n; } s",
        "19",
    ),
    (
        "fn f(o) { let Option::Some(x) = o else { return 0; }; { let Option::Some(y) = x else { return 1; }; if y > 2 { return y; } }; 2 } [f(Option::Some(Option::Some(5))), f(Option::Some(Option::Some(1))), f(Option::Some(Option::None)), f(Option::None)]",
        "[5, 2, 1, 0]",
    ),
    ("let mut n = 1; let [a, r @ ..] = [5, 6, 7] else { panic(\"empty\") }; n += a; n + r.len()", "8"),
    (
        "fn add(a, b) { Option::Some(a? + b?) } (add(Option::Some(2), Option::Some(3)), add(Option::Some(2), Option::None))",
        "(Some(5), None)",
    ),
    (
        "let f = |o: Option<Int>| { let x = o?; Option::Some(x + 1) }; (f(Option::Some(1)), f(Option::None))",
        "(Some(2), None)",
    ),
    (
        "fn sum(xs) { let mut s = 0; for o in xs { s += o?; } Option::Some(s) } (sum([Option::Some(1), Option::Some(2)]), sum([Option::Some(1), Option::None]))",
        "(Some(3), None)",
    ),
    ("fn f(xs) { xs.get(1)?.first() } (f([[1], [2, 3]]), f([[1]]))", "(Some(2), None)"),
    (
        "fn f(o) { Option::Some(o??) } (f(Option::Some(Option::Some(4))), f(Option::Some(Option::None)))",
        "(Some(4), None)",
    ),
    (
        "type Found = Option<Int>; fn f(o: Found) -> Found { let n @ (1 | 5..=9) = o? else { return Option::Some(0); }; Option::Some(n + 1) } (f(Option::Some(7)), f(Option::Some(3)), f(Option::None))",
        "(Some(8), Some(0), None)",
    ),
    ("fn f(s) { let \"go\" = s else { return 0; }; 1 } (f(\"go\"), f(\"no\"))", "(1, 0)"),
    ("let Option::Some(x) = [].first() else { panic(\"nothing\") }; x + 1", "nothing"),
];

#[test]
fn each_demo_comes_to_its_value() {
    for (src, want) in VALUES {
        assert_eq!(value(src), *want, "{src}");
    }
}

/// Every pattern `match` takes, a `|` in parentheses.
#[test]
fn a_let_else_takes_every_pattern_a_match_does() {
    let miss = "else { return 0; }; 1 }";
    for (pattern, hit, missed) in [
        ("7", "7", "8"),
        ("-7", "-7", "8"),
        ("true", "true", "false"),
        ("'a'", "'a'", "'b'"),
        ("\"ab\"", "\"ab\"", "\"a\""),
        ("(1, _)", "(1, 2)", "(2, 2)"),
        ("[]", "[]", "[1]"),
        ("[_, 2, ..]", "[1, 2, 3]", "[1]"),
        ("(1 | 2)", "2", "3"),
        ("P { x: 1, .. }", "P { x: 1, y: 2 }", "P { x: 2, y: 2 }"),
        ("Option::Some((1 | 2, _))", "Option::Some((2, 0))", "Option::Some((3, 0))"),
        ("Option::None", "Option::None", "Option::Some(1)"),
        ("0..=9", "9", "10"),
        ("-5..0", "-5", "0"),
        ("'a'..='f'", "'f'", "'g'"),
        ("_n @ (1 | 5..=9)", "6", "2"),
        ("_n @ Option::Some(_m @ 1..3)", "Option::Some(2)", "Option::Some(3)"),
        ("_p @ (_, 1)", "(4, 1)", "(4, 2)"),
    ] {
        let decl = if pattern.starts_with('P') { "struct P { x: Int, y: Int } " } else { "" };
        let src = format!("{decl}fn f(v) {{ let {pattern} = v {miss} (f({hit}), f({missed}))");
        assert_eq!(value(&src), "(1, 0)", "{src}");
    }
}

/// Under a `name @` a tuple still takes its shape from the value, so a value of another type is reported there.
#[test]
fn a_named_tuples_wrong_value_is_reported_at_the_value() {
    let of = |pattern: &str| diagnostics(&format!("let {pattern} = 5 else {{ panic(\"no\") }}; 0"));
    let bare = of("(_, 1)");
    assert_eq!(bare.iter().map(|d| (d.0, d.2.as_str())).collect::<Vec<_>>(), [(Severity::Error, "5")]);
    assert_eq!(of("_p @ (_, 1)"), bare);
}

/// An alias is what it stands for before a `?`, and one that was refused says no more there.
#[test]
fn a_question_mark_reads_its_operand_through_an_alias() {
    let src = "type N = Int; fn f(n: N) -> Option<N> { Option::Some(n?) } f(1)";
    refused(src, (src.find("n?").unwrap(), "n"), "`?` takes an `Option`, found `Int`");
    let src = "type A = Foo; fn f(o: A) -> Option<Int> { let 1..=3 = o? else { return A::B; }; Option::Some(o?) } 0";
    refused(src, first(src, "Foo"), "unknown type `Foo`");
}

/// Alternatives bind their name from whichever part matched.
#[test]
fn a_let_else_binds_a_name_its_alternatives_share() {
    let src = "enum E { A(Int), B(Int, Int), C } fn f(e) { let (E::A(x) | E::B(_, x)) = e else { return 9; }; x } \
               (f(E::A(3)), f(E::B(1, 2)), f(E::C))";
    assert_eq!(value(src), "(3, 2, 9)");
}

#[test]
fn a_let_else_tests_its_value_once() {
    let src = "let mut n = 0; let (1, 2 | 3) = ({ n += 1; (n, n + 1) }) else { panic(\"missed\") }; n";
    assert_eq!(value(src), "1");
}

/// An `if`, a `match` and an endless `loop` leave as they do anywhere else.
#[test]
fn an_else_leaves_by_the_rule_every_exit_uses() {
    for body in [
        "return 7;",
        "return 7",
        "panic(\"no\")",
        "if x > 0 { return 7; } else { panic(\"no\") }",
        "match x { 0 => return 6, _ => return 7 }",
        "loop { if x > 0 { return 7; } }",
        "let y = return 7;",
    ] {
        let src = format!(
            "fn f(o, x) {{ let Option::Some(x) = o else {{ {body} }}; x }} (f(Option::Some(1), 1), {})",
            if body.starts_with("panic") { "7".to_string() } else { "f(Option::None, 1)".to_string() }
        );
        assert_eq!(value(&src), "(1, 7)", "{src}");
    }
}

/// The third demo: were the `else` skipped where the loop's `break`s are looked for, the loop would look
/// endless and the `s` after it dead.
#[test]
fn an_else_that_breaks_ends_its_loop() {
    let (src, want) = VALUES[2];
    assert_eq!(diagnostics(src), []);
    assert_eq!(value(src), want);
}

/// The `else`'s `return` leaves the inner block, whose `let … else` is no longer on the function's own
/// path, so the flag it sets must reach the outer block's guard.
#[test]
fn a_nested_else_skips_the_outer_rest() {
    let src = "fn f(o) { { let Option::Some(y) = o else { return 1; }; assert(y < 9, \"big\"); }; 2 } \
               (f(Option::Some(5)), f(Option::None))";
    assert_eq!(value(src), "(2, 1)");
}

#[test]
fn an_else_reads_the_outer_name() {
    let (src, want) = VALUES[1];
    assert_eq!(diagnostics(src), []);
    assert_eq!(value(src), want);
}

#[test]
fn an_else_does_not_see_a_name_only_the_pattern_binds() {
    let src = "fn f(o) { let Option::Some(z) = o else { return z; }; z } f(Option::Some(1))";
    let at = (src.find("return z").unwrap() + 7, "z");
    refused(src, at, "unbound variable `z`");
}

#[test]
fn a_name_a_let_else_binds_is_immutable() {
    let src = "let Option::Some(x) = Option::Some(1) else { panic(\"no\") }; x = 2; x";
    refused(src, first(src, "x = 2;"), "cannot assign to immutable variable `x`");
}

/// As a `let`'s, so a function a pattern binds is used at two types.
#[test]
fn a_name_a_let_else_binds_is_generalised() {
    let src = "let Option::Some(g) = Option::Some(|x| x) else { panic(\"no\") }; (g(1), g(true))";
    assert_eq!(value(src), "(1, true)");
}

#[test]
fn an_else_that_can_run_past_its_end_is_refused() {
    for body in [
        "{ 0 }",
        "{ }",
        "{ if true { return 1; } }",
        "{ while true { return 1; } }",
        "{ x; }",
        "{ if let y = x { return 1; } }",
        "{ if let y = x { return 1; } else { 5 } }",
        "{ if let y = x { return 1; }; }",
    ] {
        let src = format!("fn f(o, x) {{ let Option::Some(y) = o else {body}; y }} f(Option::Some(1), 1)");
        refused(&src, first(&src, body), ELSE_MUST_LEAVE);
    }
}

/// `body` as the `else` block of a function with a `c: Bool`, an `n: Int`, a `g` to call and a `P` to build.
fn with_else(body: &str) -> String {
    format!(
        "struct P {{ x: Int }} fn g(x: Int) -> Int {{ x }} fn f(o: Option<Int>, c: Bool, n: Int) -> Int {{ \
         let Option::Some(x) = o else {{ {body} }}; x }} f(Option::Some(1), true, 1)"
    )
}

/// rustc refuses each, as it asks the block for the type `!`: leaving on the way to a value is not enough. The error is
/// where a `;`, or nothing at all, would end the block with no value.
#[test]
fn an_else_that_leaves_and_has_a_value_is_refused() {
    for (body, at, message) in [
        ("return 0; 5", "5", FOLLOWS),
        ("panic(\"a\"); 5", "5", FOLLOWS),
        ("1 + return 0", "1 + return 0", HOLDS),
        ("g(return 0)", "g(return 0)", HOLDS),
        ("[return 0]", "[return 0]", HOLDS),
        ("(return 0, 1)", "(return 0, 1)", HOLDS),
        ("-(return 0)", "-(return 0)", HOLDS),
        ("if (return 0) { 6 } else { 7 }", "if (return 0) { 6 } else { 7 }", HOLDS),
        ("if (return 0) { return 1; 6 } else { 7 }", "if (return 0) { return 1; 6 } else { 7 }", HOLDS),
        ("let y: Int = return 0; y", "y", FOLLOWS),
        ("if c { return 4; 7 } else { return 2; 8 }", "7", FOLLOWS),
        ("if c { return 4 } else { return 2; 8 }", "8", FOLLOWS),
        ("if c { return 4; 7 } else { return 2 }", "7", FOLLOWS),
        ("match (return 0) { _ => 6 }", "match (return 0) { _ => 6 }", HOLDS),
        ("{ return 0; 5 }", "5", FOLLOWS),
        ("return 0; { 5 }", "{ 5 }", FOLLOWS),
        ("return 0; loop { break; }", "loop { break; }", FOLLOWS),
        ("return 0; { g(4); }", "{ g(4); }", FOLLOWS),
        ("return 0; if c { g(4); } else { return 2; }", "if c { g(4); } else { return 2; }", FOLLOWS),
        ("return 0; |y| y", "|y| y", FOLLOWS),
        ("if c { return 1; if c { }; } else { return 2; 5 }", "5", FOLLOWS),
        ("return 0; (n)", "n", FOLLOWS),
        ("(1 + return 0)", "1 + return 0", HOLDS),
    ] {
        let src = with_else(body);
        let at = (src.find(body).unwrap() + body.rfind(at).unwrap(), at);
        refused(&src, at, message);
    }
}

/// An `if` with no `else`, a `while` or a `for` has the type `()` where it ends a block with no `;` after it, at any
/// depth.
#[test]
fn an_else_that_leaves_and_ends_in_a_statement_with_a_block_is_refused() {
    for (body, at, message) in [
        ("return 0; if n > 1 { }", "if n > 1 { }", FOLLOWS),
        ("return 0; if n > 1 { return 1; }", "if n > 1 { return 1; }", FOLLOWS),
        ("return 0; if let 1 = n { }", "if let 1 = n { }", FOLLOWS),
        ("return 0; if c { } else if n > 1 { }", "if c { } else if n > 1 { }", FOLLOWS),
        ("return 0; while n > 1 { }", "while n > 1 { }", LOOP_FOLLOWS),
        ("return 0; while let 1 = n { }", "while let 1 = n { }", LOOP_FOLLOWS),
        ("return 0; for _i in 0..1 { }", "for _i in 0..1 { }", LOOP_FOLLOWS),
        ("return 0; for _i in [1] { }", "for _i in [1] { }", LOOP_FOLLOWS),
        ("{ return 0; if n > 1 { } }", "if n > 1 { }", FOLLOWS),
        ("{ { return 0; while n > 1 { } } }", "while n > 1 { }", LOOP_FOLLOWS),
        ("if c { return 1; if c { } } else { return 2 }", "if c { }", FOLLOWS),
        ("match n { 1 => return 1, _ => { return 2; for _i in 0..1 { } } }", "for _i in 0..1 { }", LOOP_FOLLOWS),
        ("return 0; { if c { }; }", "{ if c { }; }", FOLLOWS),
    ] {
        let src = with_else(body);
        let at = (src.find(body).unwrap() + body.rfind(at).unwrap(), at);
        refused(&src, at, message);
    }
}

/// rustc types an arm no value reaches as any other, so it has to leave too, in a `match` that ends in `;` as well.
#[test]
fn an_arm_that_is_never_reached_has_to_leave_an_else_too() {
    for (body, at) in [
        ("match n { _ => return 0, 2 => 5 }", "5"),
        ("match n { _ => return 0, 2 => 5 };", "5"),
        ("{ match n { _ => return 0, 2 => 5 }; }", "5"),
        ("match n { _ => return 0, 2 => { g(3); } }", "{ g(3); }"),
        ("let _y: Int = match n { _ => return 0, 2 => 5 };", "5"),
        ("g(match n { _ => return 0, 2 => 5, 3 => 6 });", "5"),
        ("match n { _ => return 0, 2 => match n { _ => return 1, 3 => 7 } };", "7"),
        ("match n { 1 => 5, _ => return 1 }; match n { _ => return 0, 2 => 6 };", "6"),
    ] {
        let src = with_else(body);
        let error: Vec<_> = diagnostics(&src).into_iter().filter(|d| d.0 == Severity::Error).collect();
        assert_eq!(error, [(Severity::Error, DEAD_ARM.to_string(), at.to_string())], "{src}");
    }
}

/// A name a `let` binds to an exit is an exit's type, until another of the same name hides it.
#[test]
fn an_else_that_ends_in_a_name_has_the_names_type() {
    for body in [
        "let y = return 0; let y = 5; y",
        "let y = return 0; { let y = 5; y }",
        "let y = return 0; match 5 { y => y }",
        "let y = return 0; let (y, _) = (5, 1); y",
        "let y = return 0; fn y() { 5 } y",
        "let (y, z) = (return 0, 1); z",
        "{ let y = return 0; }; n",
        "let y = 5; { let y = return 0; }; y",
        "let y = 5; match n { 1 => { let y = return 0; } _ => return 1 }; y",
    ] {
        name_refused(&with_else(body));
    }
}

/// `src` has one error, that the block ends in a value.
fn name_refused(src: &str) {
    let errors: Vec<_> = diagnostics(src).into_iter().filter(|d| d.0 == Severity::Error).collect();
    assert_eq!(errors.len(), 1, "{src}: {errors:?}");
    assert!([FOLLOWS, HOLDS].contains(&&*errors[0].1), "{src}: {errors:?}");
}

/// A name bound to an exit has an open type in rustc, so to read it is not to leave.
#[test]
fn a_statement_that_reads_a_name_bound_to_an_exit_does_not_leave() {
    for body in [
        "let y = return 1; { y; }",
        "let y = return 1; { { y }; }",
        "let y = return 1; if c { y; } else { return 2; }",
        "let y = return 1; match n { _ => { y; } }",
        "match (return 1) { y => { y; } }",
        "let y = (1, return 1); { y.1; }",
    ] {
        name_refused(&with_else(body));
    }
}

/// Whatever else reads the name, or a name for the same value, may give it another type than `!`.
#[test]
fn an_else_that_ends_in_a_name_reads_it_nowhere_else() {
    for body in [
        "let y = return 1; g(y); y",
        "let y = return 1; let _z: Int = y; y",
        "let y = return 1; [y, 5]; y",
        "let y = return 1; if y { } y",
        "let y = return 1; return y; y",
        "let y = return 1; let z = y; g(z); y",
        "let y = return 1; let z = y; g(z); z",
        "let y = return 1; let z = y; g(y); z",
        "let y = return 1; y == 2; y",
        "let y = return 1; !y",
        "let y = return 1; !(if c { return 2 } else { y })",
        "let y = return 1; let f = |a: Int| a + y; y",
        "let y = return 1; if c { g(y); return 2 } else { y }",
        "let y = return 1; match y { 1 => return 2, z => z }",
        "match (return 1) { 1 => return 2, z => z }",
        "match (return 1) { a if g(a) == 1 => return 2, b => b }",
        "let y @ (a, _b) = (return 1, 1); g(a); y.0",
        "let y @ (a, _b) = (return 1, 1); g(y.0); a",
    ] {
        name_refused(&with_else(body));
    }
}

/// An assignment may decide the name's type, and only a `let mut` is assigned.
#[test]
fn an_else_that_ends_in_a_mut_name_is_refused() {
    name_refused(&with_else("let mut y = return 1; y = 5; y"));
}

/// rustc takes each of these. A statement may leave on the way to a value it then drops.
#[test]
fn an_else_that_leaves_with_no_value_is_taken() {
    for body in [
        "return 0",
        "return 0;",
        "g(return 0);",
        "[return 0];",
        "let _y: Int = return 0;",
        "if c { return 1 } else { return 2 }",
        "if c { return 1; } else { return 2; }",
        "if c { return 1 } else { return 2 };",
        "if c { return 1 } else if n > 1 { return 2 } else { panic(\"a\") }",
        "match n { 1 => return 1, _ => { return 2; } }",
        "if let 1 = n { return 1 } else { return 2 }",
        "{ return 1 }",
        "{ { return 1; } }",
        "loop { }",
        "loop { return 1; }",
        "'a: loop { loop { continue 'a; } }",
        "g(1); panic(\"a\")",
        "let y = return 0; y",
        "let y = return 0; let z = y; { z }",
        "let (y, _) = (return 0, 1); y",
        "let y = (1, return 0); y.1",
        "let y = return 0; if c { y } else { return 1 }",
        "!(return 0)",
        "!panic(\"a\")",
        "match (return 0) { y => y }",
        "return 0; 5;",
        "return 0; if c { };",
        "return 0; if c { return 1; };",
        "return 0; if let 1 = n { };",
        "{ return 0; if c { }; }",
        "if c { return 1; if c { }; } else { return 2 }",
        "if c { return 1; if c { }; } else { let 1 = n else { return 2; }; return 3 }",
        "return 0; while c { } 5;",
        "return 0; if c { } let _y = 5;",
        "{ return 0; if c { } }; return 1;",
        "(return 0, 1);",
        "match (return 0) { _ => 6 };",
        "match (return 0) { y => y, _ => return 1 }",
        "let y = return 0; { let z = y; }; return 1",
        "let y = { return 0; if c { }; }; y",
        "if (return 0) { };",
        "let 1 = (return 0) else { return 2; };",
        "let mut _m = 0; _m = return 0;",
        "assert(return 0);",
        "[1].get(return 0);",
        "P { x: return 0 };",
        "P { x: return 0 }.x;",
        "(return 0) && c;",
        "(return 0) || c;",
        "let y = { return 0; if c { }; }; let z = { return 1; if c { }; }; if c { y } else { z }",
    ] {
        let src = with_else(body);
        for src in [&src, &redextape_core::format(&src).unwrap()] {
            assert!(diagnostics(src).iter().all(|d| d.0 != Severity::Error), "{src}: {:?}", diagnostics(src));
            assert_eq!(value(src), "1", "{src}");
        }
    }
}

/// Each `let` puts the last tuple in another, and the parser follows their parts before any limit on a type's size.
#[test]
fn a_long_run_of_nested_tuples_in_an_else_parses_in_time_with_its_length() {
    let lets: String = (1..10_000).map(|i| format!("let t{i} = (t{}, 1); ", i - 1)).collect();
    let src = format!("let 1 = 1 else {{ let t0 = (panic(\"a\"), 1); {lets} if c {{ }}; }}; 0");
    let start = std::time::Instant::now();
    assert!(parse(&src).0.is_some());
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}

#[test]
fn an_else_with_an_error_of_its_own_is_not_told_to_leave() {
    let src = with_else("nope");
    refused(&src, first(&src, "nope"), "unbound variable `nope`");
    let src = with_else("return nope; 5");
    refused(&src, first(&src, "nope"), "unbound variable `nope`");
}

#[test]
fn a_return_from_an_else_at_the_top_level_keeps_its_message() {
    let src = "let Option::Some(x) = Option::Some(1) else { return 1; }; x";
    refused(src, first(src, "return 1"), "`return` outside a function");
}

#[test]
fn a_pattern_that_always_matches_before_else_is_a_warning() {
    for (pattern, v) in [
        ("_x", "1"),
        ("_", "1"),
        ("(_a, _b)", "(1, 2)"),
        ("(true | false)", "true"),
        ("[..]", "[1]"),
        ("_n @ _m", "1"),
        ("_p @ (_a, _b)", "(1, 2)"),
    ] {
        let src = format!("let {pattern} = {v} else {{ panic(\"no\") }}; 3");
        let at = pattern.trim_start_matches("(t").trim_end_matches("e)");
        let at = if at == pattern { pattern.to_string() } else { "true | false".to_string() };
        assert_eq!(diagnostics(&src), [(Severity::Warning, ALWAYS.to_string(), at)], "{src}");
        assert_eq!(value(&src), "3", "{src}");
    }
    let src = "fn f(n: Nat) { let 0..=18446744073709551615 = n else { return 1; }; 2 } f(0)";
    let always = (Severity::Warning, ALWAYS.to_string(), "0..=18446744073709551615".to_string());
    assert_eq!(diagnostics(src), [always]);
    assert_eq!(value(src), "2");
}

#[test]
fn a_let_else_takes_no_mut_and_no_type() {
    for head in ["mut x", "x: Int", "mut x: Int"] {
        let src = format!("let {head} = 1 else {{ panic(\"no\") }}; x");
        refused(&src, first(&src, "else"), NO_MUT_OR_TYPE);
    }
}

#[test]
fn let_mut_before_a_pattern_keeps_its_errors() {
    for (pattern, at, message) in [
        ("(a, b)", "(", "`let mut` cannot destructure a tuple"),
        ("P { x }", "P", "`let mut` cannot destructure a struct"),
        ("n @ (a, b)", "n", "`let mut` cannot bind with `@`"),
        ("Option::Some(x)", "Option", NO_MUT),
        ("[x]", "[", NO_MUT),
        ("7", "7", NO_MUT),
        ("(1 | 2)", "(", NO_MUT),
        ("(x)", "(", NO_MUT),
        ("((1 | 2))", "(", NO_MUT),
        ("(P::A(a, _) | P::B(a))", "(", NO_MUT),
        ("(1 | 2, b)", "(", "`let mut` cannot destructure a tuple"),
        ("'a", "'a", "unterminated character literal"),
    ] {
        for rest in ["", " else { panic(\"no\") }"] {
            let src = format!("let mut {pattern} = v{rest}; 0");
            refused(&src, first(&src, at), message);
        }
    }
}

#[test]
fn a_value_that_ends_in_a_brace_is_refused_before_else() {
    for v in ["if true { 1 } else { 2 }", "match 1 { x => x }", "{ 1 }", "loop { break 1; }", "1 + { 2 }"] {
        let src = format!("let 1 = {v} else {{ panic(\"no\") }}; 0");
        refused(&src, first(&src, v), BRACED_VALUE);
        let grouped = format!("let 3 = 3 * ({v}) else {{ panic(\"no\") }}; 0");
        assert!(diagnostics(&grouped).is_empty(), "{grouped}");
        assert!(diagnostics(&src.replace(v, &format!("({v})"))).is_empty(), "{src}");
    }
}

#[test]
fn an_if_with_else_keeps_its_meaning_as_a_let_value() {
    assert_eq!(value("let x = if false { 1 } else { 2 }; x"), "2");
    assert_eq!(value("let x = if false { 1 } else if true { 3 } else { 2 }; x"), "3");
}

/// As in an `if let`, and as Rust asks. One inside brackets, or under another operator, is not the value itself.
#[test]
fn a_lazy_value_needs_parentheses_before_else() {
    let with = |v: &str| {
        format!(
            "fn i(x) {{ x }} fn f(a, b) {{ let true = {v} else {{ return 0; }}; 1 }} (f(true, true), f(false, false))"
        )
    };
    for (v, op) in
        [("a && b", "&&"), ("a || b", "||"), ("(a) || (b)", "||"), ("i(a && b) && b", "&& b e"), ("a && { b }", "&&")]
    {
        let src = with(v);
        let at = (first(&src, op).0, &op[..2]);
        refused(&src, at, BARE_LAZY_VALUE);
    }
    for v in ["(a && b)", "(a || b)", "((a) || (b))", "i(a && b)", "[a || b] == [true]", "true == (a && b)"] {
        let src = with(v);
        assert_eq!(value(&src), "(1, 0)", "{src}");
    }
    let exit = "fn f(a, b) { let 1 = return a && b else { return false; }; false } f(true, true)";
    assert_eq!(value(exit), "true");
}

#[test]
fn each_malformed_let_else_is_one_error() {
    for (src, at, message) in [
        ("let 1 = 1 else if true { panic(\"no\") }; 0", "if", "expected `{`"),
        ("let 1 = else { panic(\"no\") }; 0", "else", "expected an expression"),
        ("let 1 = 1 else { panic(\"no\") } 0", "0", "expected `;`"),
        ("let 1 | 2 = 1 else { panic(\"no\") }; 0", "|", ALTERNATIVES),
        ("let (x) = 1 else { panic(\"no\") }; 0", "(x)", "a tuple pattern needs two or more names"),
        ("let Some(x) = v else { return 1; }; 0", "Some", "a variant pattern names its type, as `Option::Some(…)`"),
        ("let _ @ 1 = v else { return 1; }; 0", "_ @", "`_` binds nothing: write the pattern without `_ @`"),
        ("let 9..=0 = v else { return 1; }; 0", "9..=0", "the range `9..=0` is empty"),
        ("let ..=9 = v else { return 1; }; 0", "..=", "a range pattern needs both ends"),
    ] {
        refused(src, first(src, at), message);
    }
}

#[test]
fn a_let_says_that_alternatives_take_parentheses() {
    for src in [
        "let 1 | 2 = 1; 0",
        "let a | b = 1; 0",
        "let mut a | b = 1; 0",
        "let [a] | [a, _] | [] = v; 0",
        "let 1 | 2: Int = 1; 0",
    ] {
        refused(src, first(src, "|"), ALTERNATIVES);
    }
}

#[test]
fn a_let_reads_on_past_what_follows_its_pattern() {
    let src = "enum P { Q } let P::Q { x } = P::Q; 0";
    refused(src, (src.find("{ x").unwrap(), "{"), "expected `=`");
}

/// A variant starts with a capital, so a lower-case name before a `(` is a function's.
#[test]
fn a_let_of_a_function_suggests_fn() {
    let long = "(first: Int, second: Int, third: String, x)";
    assert!(long.len() > 40);
    for (src, name, message) in [
        ("let f(x) = 1; 0", "f", "to declare a function, write `fn f(x) { … }`"),
        ("let mut f(x) = 1; 0", "f", "to declare a function, write `fn f(x) { … }`"),
        ("let f() = 1; 0", "f", "to declare a function, write `fn f() { … }`"),
        ("let _add(x: Int, y) = x; 0", "_add", "to declare a function, write `fn _add(x: Int, y) { … }`"),
        ("let __(x) = 1; 0", "__", "to declare a function, write `fn __(x) { … }`"),
        ("let f(\nx) = 1; 0", "f", "to declare a function, write `fn f(…) { … }`"),
        ("let f(x + 1) = 1; 0", "f", "to declare a function, write `fn f(…) { … }`"),
        ("let f(1, x) = 1; 0", "f", "to declare a function, write `fn f(…) { … }`"),
        ("let f(x = 1) = 1; 0", "f", "to declare a function, write `fn f(…) { … }`"),
        ("let f(x) = if x { 1 } else { 2 }; 0", "f", "to declare a function, write `fn f(x) { … }`"),
        ("let f(x) = 1; let 1 = 1 else { panic(\"no\") }; 0", "f", "to declare a function, write `fn f(x) { … }`"),
        (&format!("let f{long} = 1; 0"), "f", "to declare a function, write `fn f(…) { … }`"),
    ] {
        refused(src, first(src, name), message);
    }
}

/// The `else` of the `let` after it is not its own, though no `;` stands between them.
#[test]
fn a_let_of_a_function_reads_no_further_than_the_next_let() {
    let ds = diagnostics("let f(x) = 1 let 1 = 1 else { panic(\"no\") }; 0");
    assert_eq!(ds[0].1, "to declare a function, write `fn f(x) { … }`", "{ds:?}");
}

/// What the program shows to be a pattern is told how a variant is written, whatever its name starts with.
#[test]
fn a_let_of_a_bare_variant_is_told_to_name_its_type() {
    for (src, name) in [
        ("let Some(x) = 1; 0", "Some"),
        ("let some(x) = v else { panic(\"no\") }; 0", "some"),
        ("let some(x) = v.f({ 1 }) else { panic(\"no\") }; 0", "some"),
        ("enum T { leaf(Int), node(List<T>) } let node(x) = v; 0", "node"),
        ("enum T { node(List<T>), leaf(Int) } let leaf(x) = v; 0", "leaf"),
        ("let leaf(x) = v; enum T { leaf(Int) } 0", "leaf"),
    ] {
        let at = (src.find(&format!("let {name}(")).unwrap() + 4, name);
        refused(src, at, "a variant pattern names its type, as `Option::Some(…)`");
    }
}

#[test]
fn an_underscore_takes_no_parentheses() {
    refused("let _(x) = 1; 0", (4, "_"), "`_` takes nothing in parentheses: write `let _ = …`");
}

#[test]
fn an_assignment_to_what_is_no_variable_names_the_target() {
    let no_variable = "only a variable or a field of one can be assigned";
    let grouped = "an assignment takes no parentheses around its target";
    let part = "a tuple part cannot be assigned";
    let braces = "put an assignment here in braces, as `{ x = 1; }`";
    let before = "put an assignment here before the `break`, as `{ x = 1; break; }`";
    for (src, at, message) in [
        ("fn f(o) { o?.x = 1; Option::Some(1) } 0", "o?.x", no_variable),
        ("fn f(o) { o? += 1; Option::Some(1) } 0", "o?", no_variable),
        ("f(1).x = 2; 0", "f(1).x", no_variable),
        ("(a, b) = (1, 2); 0", "(a, b)", no_variable),
        ("{ 1 = 2 }", "1", no_variable),
        ("1 = ; 0", "1", no_variable),
        ("{ 1 = }", "1", no_variable),
        ("1 = 2 = 3; 0", "1", no_variable),
        ("1 += 2 = 3; 0", "1", no_variable),
        ("let mut x = 1; (x) = 2; x", "x", grouped),
        ("let mut p = P { x: 1 }; (p.x) = 2; 0", "p.x", grouped),
        ("let mut p = P { x: 1 }; (p).x += 2; 0", "p).x", grouped),
        ("let mut t = (1, 2); (t.0) = 5; 0", "t.0", part),
        ("let mut t = (1, 2); (t).0 = 5; 0", "t).0", part),
        ("fn f(x) { return x = 1; } 0", "return x", braces),
        ("loop { break x.y = 1; }", "break x.y", before),
        ("'a: loop { break 'a x += 1; }", "break 'a x", before),
        ("loop { |y| break x = y; }", "|y| break x", before),
        ("loop { break |y| x = y; }", "break |y| x", braces),
        ("let mut x = 0; |y| x = y; 0", "|y| x", braces),
        ("return 1 = 2; 0", "return 1", no_variable),
    ] {
        assert_eq!(diagnostics(src), [(Severity::Error, message.to_string(), at.to_string())], "{src}");
    }
    assert_eq!(value("let mut x = 0; let f = || { x = 1; }; f(); x"), "1");
}

#[test]
fn a_let_without_else_says_what_its_pattern_misses() {
    for (src, at, witness) in [
        ("let Option::Some(x) = Option::Some(1); x", "Option::Some(x)", "Option::None"),
        ("let 1 = 1; 0", "1", "0"),
        ("let (1 | 2) = 1; 0", "1 | 2", "0"),
        ("let [x] = [1]; x", "[x]", "[]"),
        ("let 'a' = 'a'; 0", "'a'", "_"),
        ("let 0..=9 = 3; 0", "0..=9", "10"),
        ("let n @ 0 = 0; n", "n @ 0", "1"),
    ] {
        refused(src, first(src, at), &format!("refutable pattern in `let`: `{witness}` is not covered"));
    }
}

/// A pattern that cannot fail needs no `else`.
#[test]
fn a_let_without_else_takes_a_pattern_that_cannot_fail() {
    assert_eq!(value("enum W { W(Int) } let W::W(x) = W::W(4); x"), "4");
    assert_eq!(value("let [xs @ ..] = [1, 2]; xs"), "[1, 2]");
    assert_eq!(value("enum E { A(Int), B(Int) } let (E::A(x) | E::B(x)) = E::B(6); x"), "6");
}

#[test]
fn a_let_else_pattern_past_the_size_limit_is_refused() {
    let pattern = format!("[{}]", vec!["1"; 300].join(", "));
    let src = format!("let {pattern} = [1] else {{ panic(\"no\") }}; 0");
    refused(&src, first(&src, &pattern), "pattern too large to check");
}

// `?`

/// Each position an operand can stand in, and each operand `?` binds to.
#[test]
fn a_question_mark_works_wherever_an_operand_stands() {
    let (s, n) = ("Option::Some", "Option::None");
    for (body, hit, missed) in [
        ("Option::Some(-o?)", "Some(-1)", "None"),
        ("Option::Some([o?, 2])", "Some([1, 2])", "None"),
        ("Option::Some((|x| x + 1)(o?))", "Some(2)", "None"),
        ("let mut x = 0; x += o?; Option::Some(x)", "Some(1)", "None"),
        ("if o? > 0 { Option::Some(5) } else { Option::Some(6) }", "Some(5)", "None"),
        ("match o? { 1 => Option::Some(7), _ => Option::Some(8) }", "Some(7)", "None"),
        ("let mut k = 0; while k < o? { k += 1; } Option::Some(k)", "Some(1)", "None"),
        ("let 1 = o? else { return Option::Some(9); }; Option::Some(3)", "Some(3)", "None"),
        ("o?; Option::Some(4)", "Some(4)", "None"),
        ("return Option::Some(o?);", "Some(1)", "None"),
        ("loop { break Option::Some(o?); }", "Some(1)", "None"),
        ("Option::Some(match 1 { _ if o? == 1 => 1, _ => 2 })", "Some(1)", "None"),
    ] {
        let src = format!("fn f(o) {{ {body} }} (f({s}(1)), f({n}))");
        assert_eq!(value(&src), format!("({hit}, {missed})"), "{src}");
    }
}

#[test]
fn a_question_mark_binds_as_a_field_read_does() {
    let src = "struct P { f: Option<Int> } fn g(p: P) { Option::Some(p.f? * 2) } g(P { f: Option::Some(3) })";
    assert_eq!(value(src), "Some(6)");
    let src = "fn f(o: Option<(Int, Int)>) { Option::Some(o?.1) } f(Option::Some((3, 4)))";
    assert_eq!(value(src), "Some(4)");
}

/// `b`'s fault is reached only when `a` holds a value: the `?` on its left has left by then.
#[test]
fn what_is_left_of_a_question_mark_has_already_run() {
    let f = "fn f(a, b) { Option::Some(a? + { assert(b, \"ran\"); 1 }) }";
    assert_eq!(value(&format!("{f} f(Option::None, false)")), "None");
    assert_eq!(value(&format!("{f} f(Option::Some(1), false)")), "ran");
    assert_eq!(value("fn f(b, o) { Option::Some({ assert(b, \"ran\"); 1 } + o?) } f(false, Option::None)"), "ran");
}

#[test]
fn a_question_mark_leaves_the_nearest_function_or_closure() {
    let src = "fn f(o) { let g = |p| { Option::Some(p? + 1) }; let r = g(o); Option::Some(r.is_none()) } \
               (f(Option::Some(1)), f(Option::None))";
    assert_eq!(value(src), "(Some(false), Some(true))");
}

/// The made `return` would report itself too, were it checked.
#[test]
fn a_question_mark_outside_a_function_says_so_once() {
    for src in ["Option::Some(1)?", "let x = Option::Some(1)?; x", "loop { Option::Some(1)?; }"] {
        refused(src, first(src, "?"), OUTSIDE);
    }
}

#[test]
fn a_question_mark_on_another_type_names_it_at_the_operand() {
    for (operand, ty) in [("x", "Int"), ("1", "Int"), ("[x]", "List<Int>"), ("\"a\"", "String")] {
        let src = format!("fn f(x: Int) {{ {operand}?; Option::Some(1) }} f(1)");
        let at = (src.find(&format!("{operand}?")).unwrap(), operand);
        refused(&src, at, &format!("`?` takes an `Option`, found `{ty}`"));
    }
    let src = "fn f(x: Int) { while true { }? } f(1)";
    assert!(!diagnostics(src).is_empty());
}

#[test]
fn a_question_mark_in_a_function_that_gives_something_else_is_refused_once() {
    for (src, ty) in [
        ("fn f(o) { let x = o?; x + 1 } f(Option::Some(1))", "Int"),
        ("fn f(o) -> Bool { o?; o?; true } f(Option::Some(1))", "Bool"),
        ("fn f(o) { o?; o?; [1] } f(Option::Some(1))", "List<Int>"),
        ("fn f(o) { let x = o?; return x > 1; } f(Option::Some(1))", "Bool"),
        ("fn f(o) { if true { return 'a'; } o?; Option::Some(1) } f(Option::Some(1))", "Char"),
        ("fn f(o) -> Int { o?; Option::Some(1) } f(Option::Some(1))", "Int"),
        ("fn f(o) { o?; } f(Option::Some(1));", "Unit"),
        ("let f = |o| o? + 1; f(Option::Some(1))", "Int"),
        ("fn f<T>(o: Option<Int>, t: T) -> T { o?; t } f(Option::Some(1), 1)", "T"),
    ] {
        refused(src, first(src, "?"), &gives(ty));
    }
}

/// Each body answers for its own `?`, and a caller sees what the body gives.
#[test]
fn two_functions_are_each_told() {
    let src = "fn f(o) { o?; 1 } fn g(o) { o?; 2 } f(Option::Some(1)) + g(Option::Some(1))";
    let told = (Severity::Error, gives("Int"), "?".to_string());
    assert_eq!(diagnostics(src), [told.clone(), told]);
}

/// The mistake may be the `?` or the result, so a caller may use the call as an `Option` or as what the body gives.
#[test]
fn a_refused_question_mark_is_the_only_error_at_its_callers_too() {
    for src in [
        "let g = |o: Option<Int>| { o? }; g(Option::Some(1)) * 2",
        "fn f(xs: List<Option<Int>>) -> List<Int> { xs.map(|x| x?) } f([Option::Some(1)])",
        "fn g(o) { o? + 1 } fn f(o) { g(o) + 1 } f(Option::Some(1)) + 1",
        "fn f(o) { let x = o?; if x > 1 { return 5; } x } f(Option::Some(1)) + 1",
        "fn f<T>(o: Option<Int>, _t: T) { o?; 1 } f(Option::Some(1), true) + 1",
        "fn a(o) { b(o) } fn b(o: Option<Int>) { o?; 1 } a(Option::Some(1)).is_some()",
        "fn f(o: Option<Int>, xs, c) { for x in xs { return x; } o?; 1 } f(Option::None, [1], true).is_some()",
        "fn f(o: Option<Int>, x) { let y = o?; if y > 1 { return x; } y } f(Option::None, 1)",
        "fn f(o: Option<Int>, x, c) { o?; if c { return x; } if c { return Option::Some(2); } 1 } f(Option::None, Option::Some(3), true)",
        "fn f(o: Option<Int>, x) { let y = o?; if y > 1 { return x; } y } f(Option::None, 1).is_some()",
        "fn f(o: Option<Int>, x) { let h = |p: Option<Int>| { p?; if true { return x; } 1 }; h(o); 1 } f(Option::None, 3)",
        "fn f(o: Option<Int>, x, c: Bool) { let g = || { let h = |p: Option<Int>| { p?; if c { return x; } 1 }; h(o); 1 }; g() } f(Option::None, 1, true)",
    ] {
        refused(src, first(src, "?"), &gives("Int"));
    }
    for body in ["let x = o?; x + 1", "if o == Option::None { return 3; } o?; Option::Some(1)", "o?; return 3;"] {
        for caller in [
            "v.is_some()",
            "v.unwrap_or(3)",
            "v == Option::Some(2)",
            "v == 2",
            "v + 1",
            "v.to_string()",
            "v.map(|x| x + 1).unwrap_or(3)",
            "v.map(|x| x.to_string().len())",
            "v.max(2) + 1",
            "2.max(v) + 1",
            "[v].contains(2)",
            "if let Option::Some(y) = v { y + 1 } else { 0 }",
            "let Option::Some(y) = v else { panic(\"no\") }; y + 1",
            "let y: Option<Int> = v; y.is_some()",
            "let y: Int = v; y + 1",
            "match v { Option::Some(y) => y, Option::None => 0 }",
            "match v { 1 => 2, _ => 0 }",
            "fn g(o: Option<Int>) -> Option<Int> { v } g(o)",
            "fn g(o: Option<Int>) { v? + 1; Option::Some(2) } g(o)",
            "fn g(o: Option<Int>) { v + 1 } g(o)",
        ] {
            let src =
                format!("let o = Option::Some(1); fn f(o: Option<Int>) {{ {body} }} {}", caller.replace('v', "f(o)"));
            refused(&src, first(&src, "?"), &gives("Int"));
        }
    }
}

/// A lookup needs a known type, and says no more where it is unknown only for the refused `?`.
#[test]
fn a_lookup_on_the_result_of_a_refused_question_mark_adds_nothing() {
    for (gives_what, result, uses) in [
        ("(Int, List<Int>)", "(1, [2])", &["v.0 + 1", "let t = v; t.1.len()", "v.1.map(|x| x.0)"][..]),
        ("P", "P { x: 1, y: (2, 3) }", &["v.x", "v.y.0", "let mut p = v; p.x = 2; p.x", "v.x.to_string()"]),
        ("String", "\"ab\"", &["v.len()", "v.chars().len()", "let s = v; s.len() + s.len()"]),
        (
            "String",
            "\"ab\"",
            &["[v].sort().join(\"-\")", "[v].contains(\"ab\")", "[v].map(|s| ([s].contains(s), s.starts_with(\"a\")))"],
        ),
        ("List<String>", "[\"b\", \"a\"]", &["v.sort().join(\"-\")", "v.contains(\"a\")", "v.map(|s| s.len()).sum()"]),
        ("List<Int>", "[1]", &["v.len()", "v.map(|x| x.y).len()", "v.sort()", "v.sum()", "v.get(0).unwrap_or(1)"]),
    ] {
        for caller in uses {
            let src = format!(
                "struct P {{ x: Int, y: (Int, Int) }} fn f(o: Option<Int>) {{ o?; {result} }} {}",
                caller.replace('v', "f(Option::Some(1))")
            );
            refused(&src, first(&src, "?"), &gives(gives_what));
        }
    }
    // `h` is checked before `k` gives it its argument, since the generic `g` calls it.
    let later =
        "fn g<T>(_t: T, p) { h(p) } fn h(p) { p.0 } fn f(o) { o?; (1, 2) } fn k(o) { h(f(o)) } k(Option::Some(1))";
    refused(later, first(later, "?"), &gives("(Int, Int)"));
    let dead = "fn f(o) { o?; (1, 2) } fn k(o) { let v = f(o); return 1; v.0 } k(Option::Some(1))";
    refused(dead, first(dead, "?"), &gives("(Int, Int)"));
    let closure = "fn f(o) { let h = |p: Option<Int>| { p?; 1 }; o?; h } f(Option::Some(1))";
    let told: Vec<_> = diagnostics(closure).into_iter().map(|d| d.1).collect();
    assert_eq!(told, [gives("Int"), gives("(Option<Int>) -> _")], "a type left open has no name");
    let list = "fn f(o: Option<Int>, x) { o?; [x] } 0";
    refused(list, first(list, "?"), &gives("List<_>"));
    // A `?` on a call that was refused itself is told of no more, and what it gives is as unknown.
    for used in ["y.len()", "y.0.len()", "y.x.len()"] {
        let src = format!("fn h() -> Option<Int> {{ let y = \"a\".nope()?; Option::Some({used}) }} 0");
        refused(&src, first(&src, "\"a\".nope()"), "unbound variable `nope`");
    }
}

/// A `?` on a value that no refusal left open gives one that is not either: `o` still needs a type once `oops` is
/// mended.
#[test]
fn a_lookup_on_the_result_of_a_question_mark_on_an_unknown_value_is_told() {
    let src = "fn h(o) -> Option<Int> { let y = { oops; o }?; Option::Some(y.len()) } 0";
    let told: Vec<_> = diagnostics(src).into_iter().map(|d| d.1).collect();
    let needs = "the type of this value must be known here to call `len`; add a type annotation";
    assert_eq!(told, ["unbound variable `oops`", needs]);
}

/// Nothing is known of what a `?` on no `Option` gives, so no use of it adds an error.
#[test]
fn what_a_question_mark_on_another_type_gives_has_no_type_to_disagree_with() {
    for src in ["fn f() { let v = 5?; (v == 1, v == true) } f()", "fn f() { 5?.len() } f()"] {
        refused(src, first(src, "5"), "`?` takes an `Option`, found `Int`");
    }
    let unknown = "fn h() -> Option<Int> { let y = oops?; Option::Some(y.len()) } 0";
    refused(unknown, first(unknown, "oops"), "unbound variable `oops`");
    let src = "enum Option { A, B(Int) } fn f(o: Option) { let v = o?; (v == 1, v == true) } f(Option::A)";
    refused(src, first(src, "?"), "`?` uses the library's `Option`, and this program declares a different `Option`");
}

/// `f` and `g` are checked together, and a `let` in `f` has read the type of `f` before the `?` is refused. That gives
/// `f` another type, whose variable the `let` of `h` must find in scope and leave open.
#[test]
fn a_function_with_a_refused_question_mark_has_one_type_for_the_functions_beside_it() {
    let src = "fn f(o: Option<Int>) { o?; let a = 1; g(o); a } \
               fn g(o: Option<Int>) { let h = || f(o); let n: Int = h(); let s: String = h(); n + s.len().to_int() } \
               f(Option::None)";
    let told: Vec<_> = diagnostics(src).into_iter().map(|d| (d.1, d.2)).collect();
    let mismatch = "type mismatch: expected `String`, found `Int`".to_string();
    assert_eq!(told, [(gives("Int"), "?".to_string()), (mismatch, "h()".to_string())]);
}

/// An error that does not rest on what the function gives is still told, and so is what disagrees within the body.
#[test]
fn a_refused_question_mark_hides_no_other_error() {
    let f = "fn f(o: Option<Int>) { o?; 1 }";
    // `x` has the type of the body, which returns it too.
    let x = "fn f(o: Option<Int>, c, x) { if c { return x; } o?; 1 }";
    let no_string = "type mismatch: expected `Int`, found `String`";
    let errors = |src: &str| -> Vec<_> {
        diagnostics(src).into_iter().filter(|d| d.0 == Severity::Error).map(|d| (d.1, d.2)).collect()
    };
    for (src, message, at) in [
        (format!("{f} f(1)"), "type mismatch: expected `Option<Int>`, found `{integer}`", "f(1)"),
        (format!("{f} f(Option::None).nope()"), "unbound variable `nope`", "f(Option::None).nope()"),
        (format!("{f} f(Option::None).len(nope)"), "unbound variable `nope`", "nope"),
        (format!("{f} let x = f(Option::None); x + true"), "expected `Int`, found `Bool`", "true"),
        (
            "fn f(o, c) { o?; if c { return 1; } true } 0".into(),
            "type mismatch: expected `Bool`, found `{integer}`",
            "1",
        ),
        (
            "fn f(o) { for _i in f(o)..f(o) { } o?; true } 0".into(),
            "type mismatch: expected `{integer}`, found `Bool`",
            "fn f(o) { for _i in f(o)..f(o) { } o?; true }",
        ),
        (
            "fn f(o, c) -> Int { o?; if c { return true; } 1 } 0".into(),
            "type mismatch: expected `Int`, found `Bool`",
            "true",
        ),
        (
            format!("{x} f(Option::None, true, 1); f(Option::None, true, \"s\")"),
            no_string,
            "f(Option::None, true, \"s\")",
        ),
        (format!("{x} fn k(x) {{ f(Option::None, true, x) }} k(\"s\")"), no_string, "k(\"s\")"),
        (
            "let f = |o: Option<Int>, c, x| { if c { return x; } o?; 1 }; f(Option::None, true, \"s\")".into(),
            "type mismatch: expected `{integer}`, found `String`",
            "f(Option::None, true, \"s\")",
        ),
        (
            "let h = |p: Option<Int>| { p?; 1 }; let k: Int = h; k".into(),
            "type mismatch: expected `Int`, found `(Option<Int>) -> _`",
            "h",
        ),
    ] {
        let ds = errors(&src);
        assert_eq!(ds.len(), 2, "{src}: {ds:?}");
        assert!(ds.contains(&(message.to_string(), at.to_string())), "{src}: {ds:?}");
    }
    for (params, body, args) in [
        ("xs", "for x in xs { return x; } o?; 1", "[\"s\"]"),
        ("xs", "if c { return 1; } for x in xs { return x; } o?; 1", "[\"s\"]"),
        ("xs, ys", "for x in xs { return x; } [xs, ys]; o?; 1", "[1], [\"s\"]"),
        ("(a, b)", "if c { return a; } o?; 1", "(\"s\", 1)"),
        ("p: (_, Int)", "if c { return p.0; } o?; 1", "(\"s\", 1)"),
        ("x", "o?; if c { return x; } 1", "\"s\""),
        ("xs", "o?; for x in xs { return x; } 1", "[\"s\"]"),
        ("x", "let h = |p: Option<Int>| { if c { return x; } p?; 1 }; h(o); 1", "\"s\""),
    ] {
        let call = format!("f(Option::None, {args}, true)");
        let src = format!("fn f(o: Option<Int>, {params}, c) {{ {body} }} {call}");
        assert_eq!(errors(&src), [(gives("Int"), "?".to_string()), (no_string.to_string(), call)], "{src}");
    }
}

/// What an unknown type stands for is not known, so nothing is said of what the function gives.
#[test]
fn a_question_mark_under_an_unknown_result_type_adds_nothing() {
    for src in [
        "fn f(o: Option<Int>) -> Result { o? } f(Option::Some(1))",
        "fn f(o: Option<Int>) -> Result { o? } f(Option::Some(1)) + 1",
        "type R = Result; fn f(o: Option<Int>) -> R { o? } f(Option::Some(1))",
        "type R = Result; type S = R; fn f(o: Option<Int>) -> S { o? } f(Option::Some(1))",
    ] {
        refused(src, first(src, "Result"), "unknown type `Result`");
    }
}

/// `-> _` is a result left to be inferred, as none is.
#[test]
fn a_question_mark_under_a_result_left_open_is_held_to_the_body() {
    let src = "fn f(o: Option<Int>) -> _ { o? } f(Option::Some(1)).is_some()";
    refused(src, first(src, "?"), &gives("Int"));
    assert_eq!(value("fn f(o: Option<Int>) -> _ { Option::Some(o? + 1) } f(Option::Some(1))"), "Some(2)");
}

/// The result's type came from the lone `return`, whatever the `?` after it added, so the error is there.
#[test]
fn a_result_that_disagrees_after_a_question_mark_is_reported_at_the_return() {
    let plain = "fn f(x) { if true { return x; } let _y: Option<Bool> = x; Option::Some(1) } 0";
    let asked = "fn f(x, o) { if true { return x; } o?; let _y: Option<Bool> = x; Option::Some(1) } 0";
    let message = "type mismatch: expected `{integer}`, found `Bool`";
    for src in [plain, asked] {
        refused(src, (src.find("x; }").unwrap(), "x"), message);
    }
}

// What each pass reads of a `let … else`

#[test]
fn a_let_else_needs_a_value() {
    let src = "fn g() { } let _ = g() else { panic(\"no\") }; 0";
    let ds = diagnostics(src);
    assert_eq!(ds.iter().filter(|d| d.0 == Severity::Error).count(), 1, "{ds:?}");
    assert_eq!((ds[0].1.as_str(), ds[0].2.as_str()), ("expected a value, found a statement (`Unit`)", "g()"));
}

/// Its value always leaves, so nothing after it runs.
#[test]
fn code_after_a_let_else_whose_value_leaves_is_unreachable() {
    let src = "fn f() { let 1 = (return 3) else { return 4; }; 5 } f()";
    let unreachable = diagnostics(src).into_iter().filter(|d| d.1 == "unreachable code").map(|d| d.2);
    assert_eq!(unreachable.collect::<Vec<_>>(), ["5"]);
    assert_eq!(value(src), "3");
}

#[test]
fn a_mut_only_an_else_assigns_is_needed() {
    let src = "let mut n = 1; for i in 0..3 { let 1 = i else { n += 1; continue; }; } n";
    assert_eq!(diagnostics(src), []);
    assert_eq!(value(src), "3");
}

/// `g` is reached only through the `else`, and calls back, so the two are one recursive group.
#[test]
fn functions_that_call_each_other_from_an_else_are_one_group() {
    let src = "fn f(n) { let 0 = n else { return g(n - 1); }; 7 } fn g(n) { f(n) } f(3)";
    assert_eq!(diagnostics(src), []);
    assert_eq!(value(src), "7");
}

/// `h` is read before its argument runs, so the argument's `else` does not change which function is called.
#[test]
fn a_called_name_an_else_assigns_is_read_first() {
    let src = "fn f(c) { let mut h = |x| x; h({ let mut i = 0; \
               loop { let 1 = i else { h = |x| x + 10; i = 1; continue; }; break; } if c { return 0; } 1 }) } \
               (f(true), f(false))";
    assert_eq!(value(src), "(0, 1)");
}

#[test]
fn an_open_operand_and_an_open_result_become_options() {
    let ty = result_type(&parse("fn f(o) { o?; panic(\"no\") } f").0.unwrap()).unwrap();
    let open = |ty: &Ty| matches!(ty, Ty::Named(name, of) if name == "Option" && matches!(of[..], [Ty::Var(_)]));
    let Ty::WithDefs(_, ty) = &ty else { panic!("{ty:?}") };
    let Ty::Fun(params, result) = &**ty else { panic!("{ty:?}") };
    assert!(params.len() == 1 && open(&params[0]) && open(result), "{ty:?}");
}

#[test]
fn a_programs_own_option_of_the_librarys_shape_works() {
    let src = "enum Option<T> { None, Some(T) } fn f(o) { Option::Some(o? + 1) } (f(Option::Some(1)), f(Option::None))";
    assert_eq!(value(src), "(Some(2), None)");
}

#[test]
fn a_programs_own_option_of_another_shape_is_refused_by_name() {
    let src = "enum Option { A, B(Int) } fn f(o: Option) { o? } f(Option::A)";
    refused(src, first(src, "?"), "`?` uses the library's `Option`, and this program declares a different `Option`");
}

#[test]
fn an_operands_own_error_is_the_only_one() {
    let src = "fn f() { nope?; Option::Some(1) } f()";
    refused(src, first(src, "nope"), "unbound variable `nope`");
}

/// A `match` ends a statement without `;` and an arm without `,`. A `?` is one in the tree alone.
#[test]
fn a_question_mark_is_not_a_braced_body() {
    let src = "fn f(o) { o? 1 } f(Option::Some(1))";
    assert_eq!(diagnostics(src)[0], (Severity::Error, "expected `}`".to_string(), "1".to_string()));
    let src = "fn f(o) { match 1 { 1 => o? 2 => 1 } } f(Option::Some(1))";
    refused(src, (src.rfind("2 =>").unwrap(), "2"), "expected `,` or `}` after a `match` arm");
}

/// The variant paths of the arms the parser makes would be references at the `?`.
#[test]
fn a_question_mark_names_nothing() {
    let src = "enum Option<T> { None, Some(T) } fn f(o) { Option::Some(o?) } f(Option::None)";
    let nav = nav_rxt(src).unwrap();
    let references = |name: &str| -> Vec<usize> {
        let (def, _) = nav.at(src.find(name).unwrap()).unwrap();
        nav.references_to(def).map(|o| o.span.start).collect()
    };
    let paths: Vec<usize> = src.match_indices("Option::").map(|(at, _)| at).collect();
    assert_eq!(references("None"), [paths[1] + "Option::".len()]);
    assert_eq!(references("Some"), [paths[0] + "Option::".len()]);
    assert_eq!(references("Option"), paths);
    let mark = src.find('?').unwrap();
    let mut names = (0..).map_while(|i| nav.get(i)).filter(|o| o.span.start <= mark && mark < o.span.end);
    assert_eq!(names.next(), None, "nothing is named at the `?`");
}

/// Definition, from the rest of the block and from the `else`, where the same name is the outer one's.
#[test]
fn navigation_tells_the_rest_of_the_block_from_the_else() {
    let src = "fn f(o) { let x = 9; let Option::Some(x) = o else { return x; }; x + 1 } f(Option::Some(1))";
    let nav = nav_rxt(src).unwrap();
    let definition = |at: usize| {
        let (i, _) = nav.at(at).unwrap();
        nav.get(nav.definition_of(i).unwrap()).unwrap().span.start
    };
    assert_eq!(definition(src.find("return x").unwrap() + 7), src.find("x = 9").unwrap());
    assert_eq!(definition(src.find("x + 1").unwrap()), src.find("x) = o").unwrap());
}

#[test]
fn an_unused_name_warns_and_the_made_arms_do_not() {
    let src =
        "fn f(o) { let Option::Some(x) = o else { return Option::None; }; o?; Option::Some(1) } f(Option::Some(1))";
    assert_eq!(diagnostics(src), [(Severity::Warning, "unused variable: `x`".to_string(), "x".to_string())]);
}

// The formatter

/// `src` formats to `want`, which formats to itself and means what `src` does.
fn formats_to(src: &str, want: &str) {
    let got = format(src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
    assert_eq!(got, want, "{src}");
    assert_eq!(format(&got).unwrap_or_else(|e| panic!("{got}: {e:?}")), want, "not a fixed point: {src}");
}

#[test]
fn let_else_and_question_mark_format_and_read_back() {
    formats_to(
        "fn f(o){let Option::Some( x )=o else{return Option::None;};Option::Some(x  ?.first( )? +1)}0",
        "fn f(o) {\n    let Option::Some(x) = o else {\n        return Option::None;\n    };\n    Option::Some(x?.first()? + 1)\n}\n0\n",
    );
    formats_to(
        "let (1|2)=n else{panic(\"no\")};let (true|false)=b;0",
        "let (1 | 2) = n else {\n    panic(\"no\")\n};\nlet (true | false) = b;\n0\n",
    );
    formats_to(
        "let n@(1|5..= 9)=x else{panic(\"no\")};n",
        "let n @ (1 | 5..=9) = x else {\n    panic(\"no\")\n};\nn\n",
    );
    formats_to(
        "let (a,_)=t else{\n// why\npanic(\"no\") // so\n};a",
        "let (a, _) = t else {\n    // why\n    panic(\"no\") // so\n};\na\n",
    );
    formats_to(
        "fn f(o) { match o { x => x?, }; (-o)?; -o?; (|x| x)?; o??; }",
        "fn f(o) {\n    match o {\n        x => x?,\n    };\n    (-o)?;\n    -o?;\n    (|x| x)?;\n    o??;\n}\n",
    );
}

/// An exit with no value ends before the `else`, in parentheses or not.
#[test]
fn an_exit_as_the_value_reads_back() {
    for (exit, src) in [
        ("return", "fn f() { let 1 = EXIT else { return; }; } 0"),
        ("break", "loop { let 1 = EXIT else { break; }; } 0"),
        ("break 'a", "'a: loop { let 1 = EXIT else { break; }; } 0"),
        ("continue", "loop { let 1 = EXIT else { break; }; } 0"),
        ("continue 'a", "'a: loop { let 1 = EXIT else { break; }; } 0"),
    ] {
        for written in [exit.to_string(), format!("({exit})")] {
            let src = src.replace("EXIT", &written);
            assert!(diagnostics(&src).iter().all(|d| d.0 != Severity::Error), "{src}: {:?}", diagnostics(&src));
            let once = format(&src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
            assert!(once.contains(&format!("let 1 = {exit} else {{\n")), "{once}");
            assert_eq!(format(&once).unwrap_or_else(|e| panic!("{once}: {e:?}")), once);
        }
    }
}

/// The `;` after an `if` with no `else` prints only where an `else` block would be refused without it.
#[test]
fn an_else_keeps_the_semicolon_it_rests_on() {
    let whole = |body: &str| {
        format!(
            "fn f(o, c) {{\n    let Option::Some(x) = o else {{\n{body}    }};\n    x\n}}\nf(Option::Some(1), true)\n"
        )
    };
    for (written, printed) in [
        ("return 1; if c { };", "        return 1;\n        if c {\n        };\n"),
        ("return 1; if let 1 = 2 { };", "        return 1;\n        if let 1 = 2 {\n        };\n"),
        (
            "{ return 1; if c { }; }",
            "        {\n            return 1;\n            if c {\n            };\n        }\n",
        ),
        (
            "return 1; if c { if c { }; };",
            "        return 1;\n        if c {\n            if c {\n            }\n        };\n",
        ),
        ("if c { }; return 1;", "        if c {\n        }\n        return 1;\n"),
        ("return 1; if c { }; if c { };", "        return 1;\n        if c {\n        }\n        if c {\n        };\n"),
        (
            "{ return 1; if c { }; }; return 2;",
            "        {\n            return 1;\n            if c {\n            }\n        };\n        return 2;\n",
        ),
    ] {
        let src = whole(&format!("{written}\n"));
        formats_to(&src, &whole(printed));
        for src in [&src, &whole(printed)] {
            assert!(diagnostics(src).iter().all(|d| d.0 != Severity::Error), "{src}: {:?}", diagnostics(src));
        }
    }
    formats_to("fn f(c) { return 1; if c { }; } 0", "fn f(c) {\n    return 1;\n    if c {\n    }\n}\n0\n");
}

#[test]
fn a_lazy_value_keeps_its_parentheses() {
    for op in ["&&", "||"] {
        formats_to(
            &format!("let true=(a{op}b)else{{panic(\"no\")}};0"),
            &format!("let true = (a {op} b) else {{\n    panic(\"no\")\n}};\n0\n"),
        );
    }
    formats_to(
        "let true=x==(a&&b)else{panic(\"no\")};0",
        "let true = x == (a && b) else {\n    panic(\"no\")\n};\n0\n",
    );
}

#[test]
fn a_value_that_ends_in_a_brace_keeps_its_parentheses() {
    formats_to(
        "let 1=(match o{x=>x})else{panic(\"no\")};0",
        "let 1 = (match o {\n    x => x,\n}) else {\n    panic(\"no\")\n};\n0\n",
    );
    for (v, parenthesized) in [
        ("(if a { b } else { c })", true),
        ("({ a })", true),
        ("(loop { break; })", true),
        ("(P { x: 1 })", true),
        ("(|x| { x })", true),
        ("(a + { b })", true),
        ("(!{ a })", true),
        ("(-{ a })", true),
        ("(a..{ b })", true),
        ("(return { a })", true),
        ("-(-{ a })", true),
        ("a * (b + { c })", false),
        ("[{ a }]", false),
        ("f({ a })", false),
        ("({ a })?", false),
        ("(match a { x => x })?.f", false),
        ("|x| x", false),
        ("'}'", false),
    ] {
        let src = format!("let 1 = {v} else {{ panic(\"no\") }}; 0");
        let once = format(&src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        assert_eq!(once.starts_with("let 1 = (") && once.contains(") else {"), parenthesized, "{src}\n{once}");
        assert_eq!(format(&once).unwrap_or_else(|e| panic!("{once}: {e:?}")), once);
    }
}

/// A tuple of names breaks over lines as a tuple `let`'s does.
#[test]
fn a_long_tuple_of_names_breaks_before_else() {
    let names: Vec<String> = (0..20).map(|i| format!("name_{i:02}")).collect();
    let src = format!("let ({}) = t else {{ panic(\"no\") }}; 0", names.join(", "));
    let once = format(&src).unwrap();
    assert!(once.starts_with("let (\n    name_00, "), "{once}");
    assert_eq!(format(&once).unwrap(), once);
}

/// The longest chain the parser takes, and the longest under a let condition, where a level is dearer, each
/// check and format on a 1 MiB stack; one `?` more is an error at that `?`.
#[test]
fn the_longest_question_chain_checks_and_formats_on_a_small_stack() {
    const CHILD: &str = "REDEXTAPE_TEST_QUESTION_CHAIN";
    if std::env::var_os(CHILD).is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "the_longest_question_chain_checks_and_formats_on_a_small_stack", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}: {}", out.status, String::from_utf8_lossy(&out.stderr));
        return;
    }
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(|| {
            let plain = |n: usize| format!("fn f(o) {{ o{} }} 0", "?".repeat(n));
            let conditional = |n: usize| {
                format!("fn f(o, b) {{ if let true = b {{ o{} }} else {{ Option::None }} }} 0", "?".repeat(n))
            };
            for (chain, least) in [(&plain as &dyn Fn(usize) -> String, 50), (&conditional, 15)] {
                let longest = (1..400).take_while(|&n| format(&chain(n)).is_ok()).last().unwrap();
                assert!(longest >= least, "{longest}");
                let src = chain(longest);
                assert!(diagnostics(&src).is_empty(), "{:?}", diagnostics(&src));
                assert!(matches!(run(&src), Ok(redextape_core::value::Value::Int(0))));
                assert_eq!(format(&src).unwrap().matches('?').count(), longest);
                let over = chain(longest + 1);
                let last = over.rfind('?').unwrap();
                let error = &format(&over).unwrap_err()[0];
                assert_eq!((error.message.as_str(), error.span.start), ("`?` chain nested too deeply", last));
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
