//! `panic` and `assert` end to end: the parse errors and where they point, the formatter's spacing,
//! the types, the fault texts each backend ends on, and the one place λ differs.
//!
//! A fault's text is the message, verbatim, and a bare `assert` says `assertion failed` without quoting
//! its condition. The reference and the register machine say the text; λ and the Turing machines have
//! no text to say, and end with no value. λ is normal-order, but it walks each statement's value before
//! the rest of the program runs, so a call whose value a `;` drops still faults there:
//! `a_dropped_call_faults_on_lambda_too` holds that. An argument the callee never reads is still skipped
//! on λ and faults everywhere else: `the_lambda_gap_is_pinned` holds that as the ruling says, so a change
//! to it is a visible decision rather than a drift. The `_pinned` tests after it hold the other gaps and the
//! walk's cost the same way.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::core::Core;
use redextape_core::desugar::desugar;
use redextape_core::interp::eval_with_budget;
use redextape_core::lambda::{LambdaRun, MAX_REDUCTION_STEPS, decode_lambda_ty, run_lambda};
use redextape_core::language::{Language, ParseFor};
use redextape_core::parser::parse;
use redextape_core::tm::symbolic::{RegTapes, SymbolicRun, run_symbolic};
use redextape_core::tm::{
    Binary, DEFAULT_CAPS as RXM_CAPS, RxmForm, RxmRun, TmCaps, TmRun, Unary, lower_program, run_rxm, run_tm_fitted,
};
use redextape_core::ty::show;
use redextape_core::typeck::{result_type, typecheck};
use redextape_core::value::Value;
use redextape_core::{RunError, format, run};

/// Each faulting program and the text every backend that has one ends on.
const FAULTS: &[(&str, &str)] = &[
    (r#"panic("boom")"#, "boom"),
    (
        r#"fn get(xs, i) { if is_empty(xs) { panic("index out of range") } else if i == 0 { head(xs) } else { get(tail(xs), i - 1) } } get([4, 5, 6], 3)"#,
        "index out of range",
    ),
    ("let x = 2; assert(x > 3); x", "assertion failed"),
    (r#"let mut n = 3; while n > 0 { n = n - 1; assert(n != 1, "n reached 1"); } n"#, "n reached 1"),
    (r#"fn pick(n) { if n == 0 { panic("zero") } else if n == 1 { panic("one") } else { n } } pick(1)"#, "one"),
    (r#"panic("first"); 5"#, "first"),
    (
        r#"fn total(xs: List<Nat>) -> Nat { assert(xs.len() > 0, "empty input"); match xs { [] => panic("wrong site"), [h, t @ ..] => h + t.sum() } } total([])"#,
        "empty input",
    ),
    // Quotes, a backslash and a non-ASCII letter come out as the text holds them, not as written.
    (r#"panic("say \"hi\" \\ é")"#, "say \"hi\" \\ é"),
];

/// Each program that never faults and the value it ends on.
const NEVER_FIRES: &[(&str, i64)] = &[
    (
        r#"fn get(xs, i) { if is_empty(xs) { panic("index out of range") } else if i == 0 { head(xs) } else { get(tail(xs), i - 1) } } get([4, 5, 6], 2)"#,
        6,
    ),
    (r#"let mut n = 3; let mut acc = 0; while n > 0 { assert(n <= 3, "n grew"); acc = acc + n; n = n - 1; } acc"#, 6),
    (r#"let xs = if false { panic("no list") } else { [1, 2] }; head(tail(xs))"#, 2),
];

#[test]
fn the_reference_and_the_register_machine_say_each_faults_text_verbatim() {
    for &(src, text) in FAULTS {
        match run(src) {
            Err(RunError::Runtime(e)) => assert_eq!(e.message, text, "the reference's text for {src}"),
            other => panic!("the reference must fault on {src}, got {other:?}"),
        }
        let prog = lower_program(&desugar(&parse(src).0.unwrap())).unwrap();
        match run_rxm(&prog, RXM_CAPS) {
            RxmRun::Fault(t) => assert_eq!(t, text, "the register machine's text for {src}"),
            other => panic!("the register machine must fault on {src}, got {other:?}"),
        }
    }
}

#[test]
fn a_program_whose_fault_never_fires_runs_to_its_value() {
    for &(src, want) in NEVER_FIRES {
        assert_eq!(run(src).map_err(|e| format!("{e:?}")), Ok(Value::Int(want)), "{src}");
    }
}

/// `check(0)`'s value is dropped by the `;`, so normal order alone would never reduce it: λ walks the
/// statement's value first and faults, as the reference and every TM do.
#[test]
fn a_dropped_call_faults_on_lambda_too() {
    let src = "fn check(x) { assert(x > 0); } check(0); 5";
    match run(src) {
        Err(RunError::Runtime(e)) => assert_eq!(e.message, "assertion failed"),
        other => panic!("the reference must fault, got {other:?}"),
    }
    let core = desugar(&parse(src).0.unwrap());
    assert!(
        matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::HitCap),
        "λ walks the dropped value and faults"
    );
    let caps = TmCaps { steps: 20_000, cells: 20_000 };
    assert!(matches!(run_tm_fitted(&core, &Unary::default(), caps).0, TmRun::HitCap), "unary TM faults");
    assert!(matches!(run_tm_fitted(&core, &Binary::default(), caps).0, TmRun::HitCap), "binary TM faults");
    assert!(
        matches!(run_symbolic(&core, RxmForm::AsBuilt, RegTapes::Auto, caps), Ok(SymbolicRun::HitCap)),
        "symbolic TM faults"
    );
    let prog = lower_program(&core).unwrap();
    assert!(matches!(run_rxm(&prog, RXM_CAPS), RxmRun::Fault(ref t) if t == "assertion failed"));
}

/// λ passes an argument unworked, as normal order does: walking each one at every call would cost each
/// recursive call over a list the whole list again. So one the callee never reads never faults there,
/// while the reference and every TM are strict and fault. Pinned, not fixed: the ruling allows it.
#[test]
fn the_lambda_gap_is_pinned() {
    let src = r#"fn k(x, y) { x } k(5, panic("b"))"#;
    match run(src) {
        Err(RunError::Runtime(e)) => assert_eq!(e.message, "b"),
        other => panic!("the reference must fault, got {other:?}"),
    }
    let core = desugar(&parse(src).0.unwrap());
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("λ reduces to a value") };
    assert_eq!(
        redextape_core::lambda::decode(&nf, &Value::Int(0)),
        Some(Value::Int(5)),
        "λ skips the unread argument and answers 5"
    );
    let caps = TmCaps { steps: 20_000, cells: 20_000 };
    assert!(matches!(run_tm_fitted(&core, &Unary::default(), caps).0, TmRun::HitCap), "unary TM faults");
    assert!(matches!(run_tm_fitted(&core, &Binary::default(), caps).0, TmRun::HitCap), "binary TM faults");
    assert!(
        matches!(run_symbolic(&core, RxmForm::AsBuilt, RegTapes::Auto, caps), Ok(SymbolicRun::HitCap)),
        "symbolic TM faults"
    );
    let prog = lower_program(&core).unwrap();
    assert!(matches!(run_rxm(&prog, RXM_CAPS), RxmRun::Fault(ref t) if t == "b"));
}

/// The reference, rxm and every TM stop at `src`'s fault, and λ runs past it to `want`.
fn assert_lambda_skips(src: &str, message: &str, want: Value) {
    match run(src) {
        Err(RunError::Runtime(e)) => assert_eq!(e.message, message, "{src}"),
        other => panic!("{src}: the reference must fault, got {other:?}"),
    }
    let core = desugar(&parse(src).0.unwrap());
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("{src}: λ reduces") };
    let got = redextape_core::lambda::decode(&nf, &want);
    assert_eq!(got, Some(want), "{src}: λ skips the fault");
    let caps = TmCaps { steps: 20_000, cells: 20_000 };
    assert!(matches!(run_tm_fitted(&core, &Unary::default(), caps).0, TmRun::HitCap), "{src}: unary TM");
    assert!(matches!(run_tm_fitted(&core, &Binary::default(), caps).0, TmRun::HitCap), "{src}: binary TM");
    assert!(
        matches!(run_symbolic(&core, RxmForm::AsBuilt, RegTapes::Auto, caps), Ok(SymbolicRun::HitCap)),
        "{src}: symbolic TM"
    );
    let prog = lower_program(&core).unwrap();
    assert!(matches!(run_rxm(&prog, RXM_CAPS), RxmRun::Fault(ref t) if t == message), "{src}");
}

/// Statements λ still runs past. Two are blocks whose store it threads in place, one that assigns a variable
/// from outside itself and one with a variable of its own that reads such a one: the value the block ends
/// with goes unwalked, and so does what follows a `fn` in it or in a loop's body. A call whose argument is
/// the second kind of block is skipped whole. The last can `return`, and desugar threads that exit through
/// flags. Pinned, not fixed: walking them is a later lane's.
#[test]
fn the_unwalked_statements_are_pinned() {
    for (src, message, want) in [
        ("let mut x = 0; { x = 1; head([]) }; x", "head of empty list", Value::Int(1)),
        ("let mut n = 3; n += 1; { let mut m = n; m += 1; head([]) }; n", "head of empty list", Value::Int(4)),
        ("let mut x = 0; if true { x = 1; fn g() { 1 } head([]); } x", "head of empty list", Value::Int(1)),
        ("for i in 0..2 { fn g(a) { a } let z = head([]); } 5", "head of empty list", Value::Int(5)),
        (
            "fn chk(a) { assert(a > 9); } let mut x = 1; x = 2; chk({ let mut y = x; y += 1; y }); x",
            "assertion failed",
            Value::Int(2),
        ),
        ("fn f(n) -> Nat { if n > 5 { return 1; } else { head([]) }; 7 } f(0)", "head of empty list", Value::Nat(7)),
    ] {
        assert_lambda_skips(src, message, want);
    }
}

/// Parts of a value the answer does not need, and a bound value λ has no shape to walk by: a function, and
/// one whose type the function leaves open. Pinned as `the_lambda_gap_is_pinned` is.
#[test]
fn the_unread_parts_and_the_shapeless_values_are_pinned() {
    for (src, message, want) in [
        ("(1, head([])).0", "head of empty list", Value::Int(1)),
        ("let z: Nat = 0; z * head([])", "head of empty list", Value::Nat(0)),
        ("fn f<T>(xs: List<T>) -> Nat { let y = head(xs); 3 } f([])", "head of empty list", Value::Nat(3)),
        (r#"fn g(n) { if n == 0 { panic("no") } else { |x| x + n } } let h = g(0); 5"#, "no", Value::Int(5)),
        ("fn f() { let e = [].reverse(); let y = head(e); e } let w = f(); 5", "head of empty list", Value::Int(5)),
        (
            "fn f() { let e = [].reverse(); let g = || { let y = head(e); 7 }; let z = g(); e } let w = f(); 5",
            "head of empty list",
            Value::Int(5),
        ),
    ] {
        assert_lambda_skips(src, message, want);
    }
}

/// A `let` of a call leaves its type open. Where no function around it gives a value of that type back or takes one,
/// an unread value of it can only fault: λ finds the fault as the others do.
#[test]
fn an_unread_fault_of_a_type_a_let_of_a_call_left_open_is_found_on_lambda() {
    for src in [
        "fn mk() { [] } let e = mk(); let y = head(e); 5",
        "fn mk() { [] } let e = mk(); let g = || { let y = head(e); 7 }; let z = g(); 5",
        "fn f() { let e = [].reverse(); let y = head(e); 5 } f()",
        "fn f() { let Option::Some(e) = Option::Some([].reverse()) else { panic(\"no\") }; let y = head(e); 5 } f()",
    ] {
        match run(src) {
            Err(RunError::Runtime(e)) => assert_eq!(e.message, "head of empty list", "{src}"),
            other => panic!("the reference must fault on {src}, got {other:?}"),
        }
        let core = desugar(&parse(src).0.unwrap());
        assert!(matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::HitCap), "λ must fault on {src}");
    }
}

/// A caller gives each of these functions, or a closure it gives back, a value of the type a `let` of a call left
/// open. λ has no shape to walk it by: as a `Nat` it would run the closures here and read each list as empty.
#[test]
fn a_callers_value_of_a_type_a_let_left_open_is_not_walked_on_lambda() {
    let fns = "fn id(x) { x } fn empty() { [] } fn none() { Option::None } let apart = 0;";
    let never = "|x| { panic(\"walked\"); 0 }";
    for (src, want) in [
        (format!("fn f(xs) {{ let o = none(); let y = o.unwrap_or(head(xs)); 7 }} f([{never}])"), Value::Int(7)),
        (format!("fn f(xs) {{ let e = empty(); let y = head(e.append(xs)); 7 }} f([{never}])"), Value::Int(7)),
        (
            format!(
                "fn f() {{ let h = id(id); let g = |p| {{ let y = h(p); 7 }}; \
                 let k = |xs| {{ let i = id(id); let y = i(head(xs)); 7 }}; (g, k, h) }} \
                 let (g, k, h) = f(); g({never}); k([{never}])"
            ),
            Value::Int(7),
        ),
        (
            format!(
                "fn f() {{ let h = id(id); let g = |p| {{ let q = || {{ let y = h(p); 7 }}; q() }}; \
                 let k = |xs| {{ let q = || {{ let i = id(id); let y = i(head(xs)); 7 }}; q() }}; (g, k, h) }} \
                 let (g, k, h) = f(); g({never}); k([{never}])"
            ),
            Value::Int(7),
        ),
        ("fn f(xs) { let e = [].reverse(); let y = e.append(xs); y.len() } f([[1], [2]])".into(), Value::Nat(2)),
        ("fn f(xs) { let e = empty(); let y = xs.fold(e, |a, x| cons(x, a)); y.len() } f([\"a\", \"b\"])".into(), Value::Nat(2)),
        (
            "fn join(a, b) { let start = empty(); let one = start.append(a); let two = one.append(b); two.len() } \
             join([(1, true)], [(2, false)])"
                .into(),
            Value::Nat(2),
        ),
        (
            "fn f(mk) { let e = empty(); let g = || { let y = e.append(mk()); y }; let r = g(); r.len() } f(|| [[1], [2]])"
                .into(),
            Value::Nat(2),
        ),
        ("let g = |xs| { let e = empty(); let y = e.append(xs); y.len() }; g([[1], [2]])".into(), Value::Nat(2)),
        ("fn f(xs) { let e = [].flat_map(|x| [x]); let y = e.append(xs); y.len() } f([[1], [2]])".into(), Value::Nat(2)),
        (
            format!("fn f(xs) {{ let o = Option::None.map(|x| x); let y = o.unwrap_or(head(xs)); 7 }} f([{never}])"),
            Value::Int(7),
        ),
        (
            "fn f(xs) { let e = [].sort_by(|a, b| true); let y = xs.fold(e, |a, x| cons(x, a)); y.len() } f([\"a\", \"b\"])"
                .into(),
            Value::Nat(2),
        ),
        (
            "fn f(xs) { let e = [].enumerate(); let y = e.append(xs.enumerate()); y.len() } f([[1], [2]])".into(),
            Value::Nat(2),
        ),
    ] {
        let src = format!("{fns} {src}");
        assert_eq!(run(&src).map_err(|e| format!("{e:?}")), Ok(want.clone()), "{src}");
        let core = desugar(&parse(&src).0.unwrap());
        let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("{src}: λ reduces") };
        assert_eq!(redextape_core::lambda::decode(&nf, &want), Some(want), "{src}");
    }
}

/// The caller's value comes to `get` through `cell`'s `let mut`, and no parameter in `f` has its type. λ refuses such
/// a closure, so only the shapes show that `y` would not be walked as a `Nat`.
#[test]
fn a_callers_value_kept_in_a_let_mut_has_no_shape() {
    let src = "fn cell() { let mut c = []; (|x| { c = cons(x, c); 0 }, || c) } let apart = 0; \
               fn f() { let (put, get) = cell(); let read = || { let y = head(get()); 7 }; (put, read) } \
               let (put, read) = f(); put(true); read()";
    assert_eq!(run(src).map_err(|e| format!("{e:?}")), Ok(Value::Int(7)));
    let core = format!("{:?}", desugar(&parse(src).0.unwrap()));
    let shapes: Vec<&str> = core.split("Demand(").skip(1).filter_map(|d| d.split_once(", ")).map(|(_, s)| s).collect();
    assert!(!shapes.is_empty() && shapes.iter().all(|s| !s.starts_with("Nat")), "{core}");
}

/// λ walks the first 64 nodes of a type and hands the rest of the value on. The record is one node and each
/// field another, so the last of 64 fields is the first one past it.
#[test]
fn a_fault_past_the_shape_cap_is_pinned() {
    let record = |at: usize, part: &str| {
        let fields: Vec<String> = (0..64).map(|i| format!("f{i}: Nat")).collect();
        let parts: Vec<String> = (0..64).map(|i| format!("f{i}: {}", if i == at { part } else { "1" })).collect();
        format!("struct P {{ {} }} let p = P {{ {} }}; 3", fields.join(", "), parts.join(", "))
    };
    let lambda = |src: &str| run_lambda(&desugar(&parse(src).0.unwrap()), MAX_REDUCTION_STEPS);
    assert!(matches!(lambda(&record(62, "head([1])")), LambdaRun::Reduced(_)), "λ walks 64 fields in its steps");
    assert!(matches!(lambda(&record(62, "head([])")), LambdaRun::HitCap), "λ walks the last field but one");
    assert_lambda_skips(&record(63, "head([])"), "head of empty list", Value::Int(3));
}

/// A loop that never ends is no fault, and λ runs past one when nothing reads what it assigns and nothing
/// around it may fault. Where something may, its body or its test included, the region works each statement's
/// store out, so λ stays in it.
#[test]
fn an_unread_endless_loop_is_pinned() {
    let lambda = |src: &str| {
        assert!(matches!(run(src), Err(RunError::Runtime(_))), "{src}: the reference runs out of steps");
        run_lambda(&desugar(&parse(src).0.unwrap()), 20_000)
    };
    let LambdaRun::Reduced(nf) = lambda("let mut x = 0; while true { x = 1; } 3") else { panic!("λ answers 3") };
    assert_eq!(redextape_core::lambda::decode(&nf, &Value::Int(0)), Some(Value::Int(3)));
    assert!(matches!(lambda("let mut x = 0; while true { x = head([1]); } 3"), LambdaRun::HitCap));
    assert!(matches!(lambda("let mut x = 0; while head([true]) { x = 1; } 3"), LambdaRun::HitCap));
}

/// Programs whose loops never end, or whose bound faults, though nothing certain to run reads what they set:
/// λ's value, then the program. A store is worked out only where a read of it is certain, and each of these
/// has one that a looser rule would take for that: a comparison or a product that never reads the operand; a
/// `fn` that takes a value and drops it, or rebinds it; a closure, a parameter or a `fn` of the program's own
/// that has the name of one that would read it; two parameters of one name, of which only the last is read; an
/// assignment that replaces it, in a later loop included; and a loop's next test that may stop short of it,
/// because an `&&` does or because the turn set the bound, itself a `let mut` or a parameter.
const UNREAD_LOOPS: &[(Language, &str, &str)] = &[
    (Language::Redextape, "false", "let mut x: Nat = 0; while true { x = 1; } x < 0 || x < 0"),
    (
        Language::Redextape,
        "3",
        "fn g(s: Nat) -> Nat { s + 1 } let g = |s: Nat| 3; let mut s: Nat = 0; while true { s = 1; } g(s)",
    ),
    (Language::Redextape, "3", "let mut x = 0; while true { x = 1; } 3"),
    (Language::Redextape, "3", "let mut x: Nat = 0; for i in 0..3 { x = i; } while true { x = 1; } 3"),
    (Language::Redextape, "0", "let mut x: Nat = 0; while true { x = 1; } 0 * x + 0 * x"),
    (Language::Redextape, "3", "let mut x: Nat = 0; for i in 0..3 { while true { x = 1; } } 3"),
    (
        Language::Redextape,
        "1",
        "let mut p: Nat = 0; let mut x: Nat = 1; while p == 0 && x > 0 { while x > 0 { x = 1; } p = 1; } p",
    ),
    (Language::Redextape, "3", "let mut x: Nat = 0; while true { x = 1; } x = 3; x"),
    (
        Language::Redextape,
        "true",
        "fn is_empty(xs: List<Nat>) -> Bool { true } let mut xs: List<Nat> = [1]; while true { xs = [2]; } is_empty(xs) && is_empty(xs)",
    ),
    (
        Language::Redextape,
        "3",
        "fn g(s: Nat) -> Nat { s + 1 } fn h(g: fn(Nat) -> Nat) -> Nat { let mut s: Nat = 0; while true { s = 1; } g(s) } h(|x: Nat| 3)",
    ),
    (
        Language::Redextape,
        "3",
        "fn g(s: Nat) -> Nat { let s: Nat = 3; s } let mut s: Nat = 0; while true { s = 1; } g(s)",
    ),
    (
        Language::C,
        "3",
        "nat main() { nat p = 0; nat q = 0; nat x = 0; for (; x < 3; x = 3) { while (p == 0) { p = 0; } if (p == 1) continue; q = 1; } return x; }",
    ),
    (Language::Redextape, "3", "fn f(n: Nat) -> Nat { let mut s: Nat = 0; for i in 0..n { s += i; } 3 } f(head([]))"),
    (Language::Redextape, "3", "fn g(s: Nat) -> Nat { 3 } let mut s: Nat = 0; while true { s = 1; } g(s)"),
    (Language::Redextape, "3", "let mut x: Nat = 0; 'a: while true { while true { x = 1; continue 'a; } } 3"),
    (
        Language::Redextape,
        "0",
        "let mut x: Nat = 0; 'a: while true { for i in 0..3 { if x > 1 { continue 'a; } x = i; } } 0 * x",
    ),
    (Language::Redextape, "3", "let mut x: Nat = 0; while true { let 1..=9 = x else { x = 1; continue; }; x = 2; } 3"),
    (
        Language::C,
        "3",
        "nat f(nat a, nat a) { return a; } nat main() { nat s = 0; while (true) { s = 1; } return f(s, 3); }",
    ),
    (Language::Redextape, "3", "fn f(_: Nat, _: Nat) -> Nat { _ } let mut s: Nat = 0; while true { s = 1; } f(s, 3)"),
    (Language::Redextape, "4", "let mut x: Nat = 0; while true { x = 1; } for i in 0..3 { x = i; } x + x"),
    (
        Language::Redextape,
        "0",
        "let mut n: Nat = 1; let mut i: Nat = 0; let mut s: Nat = 0; while i < n { while s > 5 { s = 0; } s = s + 1; while true { i = 1; } n = 0; } n",
    ),
    (
        Language::Redextape,
        "0",
        "let mut n: Nat = 1; let mut i: Nat = 0; let mut s: Nat = 0; while n > i { while s > 5 { s = 0; } s = s + 1; while true { i = 1; } n = 0; } n",
    ),
    (
        Language::Redextape,
        "0",
        "fn f(n: Nat) -> Nat { let mut i: Nat = 0; let mut s: Nat = 0; while i < n { while s > 5 { s = 0; } s = s + 1; while true { i = 1; } n = 0; } n } f(1)",
    ),
    // Loops whose turns are worked out, statement by statement. In the first five, a parameter that never ends or
    // faults goes to a slot that nothing reads: by a `let mut`, by an assignment, in an `if` and in an inner loop. In
    // the last four, what is set in each of those places reads nothing of the store before it, which an endless loop
    // left.
    (
        Language::Redextape,
        "3",
        "fn spin(n: Nat) -> Nat { spin(n) } fn f(p: Nat) -> Nat { let mut s: Nat = 0; let mut i: Nat = 0; while i < 3 { while s > 5 { s = 0; } let mut d: Nat = p; s = s + 1; d = s; i = i + 1; } s } f(spin(0))",
    ),
    (
        Language::Redextape,
        "3",
        "fn spin(n: Nat) -> Nat { spin(n) } fn f(p: Nat) -> Nat { let mut s: Nat = 0; let mut i: Nat = 0; let mut d: Nat = 0; while i < 3 { while s > 5 { s = 0; } d = p; s = s + 1; i = i + 1; } s } f(spin(0))",
    ),
    (
        Language::Redextape,
        "2",
        "fn spin(n: Nat) -> Nat { spin(n) } fn f(p: Nat) -> Nat { let mut s: Nat = 0; let mut i: Nat = 0; let mut d: Nat = 0; while i < 3 { if s > 1 { d = p; i = i + 1; continue; } s = s + 1; i = i + 1; } s } f(spin(0))",
    ),
    (
        Language::Redextape,
        "6",
        "fn spin(n: Nat) -> Nat { spin(n) } fn f(p: Nat) -> Nat { let mut s: Nat = 0; let mut i: Nat = 0; let mut d: Nat = 0; while i < 3 { let mut j: Nat = 0; while j < 2 { while s > 9 { s = 0; } d = p; s = s + 1; j = j + 1; } i = i + 1; } s } f(spin(0))",
    ),
    (
        Language::Redextape,
        "3",
        "fn f(p: Nat) -> Nat { let mut s: Nat = 0; let mut i: Nat = 0; let mut d: Nat = 0; while i < 3 { while s > 5 { s = 0; } d = p; s = s + 1; i = i + 1; } s } f(head([]))",
    ),
    (
        Language::Redextape,
        "3",
        "let mut x: Nat = 0; let mut s: Nat = 0; while x < 3 { while s > 5 { s = 0; } s = s + 1; while true { s = s + 1; } x = 3; } x",
    ),
    (
        Language::Redextape,
        "3",
        "let mut x: Nat = 0; let mut s: Nat = 0; while x < 3 { while s > 5 { s = 0; } s = s + 1; while true { s = s + 1; } let mut y: Nat = 4; y = 3; x = y; } x",
    ),
    (
        Language::Redextape,
        "3",
        "let b = true; let mut x: Nat = 0; let mut s: Nat = 0; while x < 3 { while s > 5 { s = 0; } if b { while true { s = s + 1; } x = 3; continue; } x = 4; } x",
    ),
    (
        Language::Redextape,
        "3",
        "let mut x: Nat = 0; let mut s: Nat = 0; while x < 3 { while s > 5 { s = 0; } s = s + 1; while x < 3 { while s > 5 { s = 0; } while true { s = s + 1; } x = 3; } } x",
    ),
];

/// λ answers each of `UNREAD_LOOPS`, and each program of the fixture, found at random, in a few steps, where the
/// reference stays in the loop or faults.
#[test]
fn unread_loops_still_answer() {
    let found = include_str!("fixtures/unread-loops.tsv").lines().map(|row| {
        let (value, src) = row.split_once('\t').expect("a value, a tab and the program");
        (Language::Redextape, value, src)
    });
    let mut run = 0;
    for (language, want, src) in UNREAD_LOOPS.iter().copied().chain(found) {
        let program = language.parse(src, ParseFor::Run).0.unwrap();
        let core = desugar(&program);
        assert!(eval_with_budget(&core, 20_000).is_err(), "{src}: the reference gives a value");
        let LambdaRun::Reduced(nf) = run_lambda(&core, 20_000) else { panic!("{src}: λ stopped at a cap") };
        let ty = result_type(&program).unwrap();
        let value = decode_lambda_ty(&nf, &ty).and_then(|v| language.value_text(&v, &ty, 100));
        assert_eq!(value.as_deref(), Some(want), "{src}");
        run += 1;
    }
    assert_eq!(run, UNREAD_LOOPS.len() + 40);
}

/// λ refuses this program for the second `c`, and the fault in the skipped statement must not change that:
/// answering 2 would be wrong, since every other leg faults.
#[test]
fn a_statement_lambda_cannot_lower_is_refused_not_skipped() {
    let src = "let mut c = 1; c = 2; if true { let c = head([]); } c";
    assert!(matches!(run(src), Err(RunError::Runtime(_))), "the reference faults");
    let refused = redextape_core::lambda::lower(&desugar(&parse(src).0.unwrap()));
    assert!(refused.is_err_and(|e| e.to_string().contains("shadows a mutable variable")), "{src}");
}

/// Walking a value costs λ all of its work again, since λ shares nothing: a list of 200 counted-down
/// numbers stops at the step cap where the reference answers 200, while 30 still answer. Pinned so the
/// cost the ruling accepts stays visible.
#[test]
fn the_walk_cost_cap_is_pinned() {
    let mk = "fn mk(n) { if n == 0 { [] } else { cons(n, mk(n - 1)) } }";
    let big = format!("{mk} let xs = mk(200); head(xs)");
    assert_eq!(run(&big).unwrap(), Value::Int(200));
    let core = desugar(&parse(&big).0.unwrap());
    assert!(matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::HitCap), "λ stops at the cap");
    let small = format!("{mk} let xs = mk(30); head(xs)");
    let core = desugar(&parse(&small).0.unwrap());
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("λ answers mk(30)") };
    assert_eq!(redextape_core::lambda::decode(&nf, &Value::Int(0)), Some(Value::Int(30)));
}

/// Each malformed fault, the error, and the text its span covers.
#[test]
fn each_malformed_fault_is_refused_where_it_is_wrong() {
    let cases: &[(&str, &str, &str)] = &[
        ("panic(); 1", "`panic` takes one string literal", "panic()"),
        (r#"panic("a", "b")"#, "`panic` takes one string literal", r#"panic("a", "b")"#),
        ("panic(1)", "a fault message is a string literal", "1"),
        ("let m = \"x\"; panic(m)", "a fault message is a string literal", "m"),
        (r#"panic!("boom")"#, "redextape has no macros: drop the `!` after `panic`", "!"),
        ("assert!(true);", "redextape has no macros: drop the `!` after `assert`", "!"),
        ("assert(); 1", "`assert` takes a condition and an optional message", "assert()"),
        (
            r#"assert(true, "a", "b"); 1"#,
            "`assert` takes a condition and an optional message",
            r#"assert(true, "a", "b")"#,
        ),
        ("assert(true, 7); 1", "a fault message is a string literal", "7"),
        ("let x = assert(true); x", "`assert` is a statement", "assert"),
        ("1 + assert(true)", "`assert` is a statement", "assert"),
        (r#"while true { continue panic("unused"); }"#, "`continue` takes no value", "panic"),
    ];
    for &(src, message, at) in cases {
        let (_, ds) = parse(src);
        let d = ds.iter().find(|d| d.message == message).unwrap_or_else(|| panic!("{src}: {message:?} not in {ds:?}"));
        assert_eq!(&src[d.span.start..d.span.end], at, "{src}: where {message:?} points");
    }
}

/// `panic` and `assert` are keywords, so neither can name a binding.
#[test]
fn panic_and_assert_name_nothing() {
    for src in ["let panic = 1; panic", "let assert = 1; assert", "fn panic(x) { x } 1"] {
        assert!(!parse(src).1.is_empty(), "{src} must not parse");
    }
}

/// The formatter spaces a fault as a call and is idempotent on it; an `assert` too long for a line
/// breaks its arguments one to a line, as a call's are.
#[test]
fn faults_format_as_calls_and_stay_put() {
    let cases: &[(&str, &str)] = &[
        (r#"panic(  "boom"  )"#, "panic(\"boom\")\n"),
        ("let x=2;assert(x>1);x", "let x = 2;\nassert(x > 1);\nx\n"),
        ("let x=2;assert(x>1,\"m\");x", "let x = 2;\nassert(x > 1, \"m\");\nx\n"),
        (
            "fn f(x){if x==0{panic(\"zero\")}else{x}}f(1)",
            "fn f(x) {\n    if x == 0 {\n        panic(\"zero\")\n    } else {\n        x\n    }\n}\nf(1)\n",
        ),
    ];
    for &(src, want) in cases {
        assert_eq!(format(src).as_deref(), Ok(want), "{src}");
        assert_eq!(format(want).as_deref(), Ok(want), "{want} formats to itself");
    }
    let long = format!("let x = 1;\nassert(x > 0, \"{}\");\nx\n", "m".repeat(120));
    let printed = format(&long).unwrap();
    assert!(printed.lines().all(|l| l.chars().count() <= 120 || l.trim_start().starts_with('"')), "{printed}");
    assert!(printed.contains("assert(\n"), "a long assert breaks after its `(`:\n{printed}");
    assert_eq!(format(&printed).as_deref(), Ok(printed.as_str()), "the broken form formats to itself");
}

/// A `panic` has any type its place asks for; an `assert`'s condition is a `Bool`, refused at the
/// condition otherwise.
#[test]
fn a_panic_takes_any_type_and_an_assert_wants_a_bool() {
    for (src, ty) in [
        (r#"if true { 1 } else { panic("n") }"#, "Int"),
        (r#"if true { false } else { panic("b") }"#, "Bool"),
        (r#"if true { [1] } else { panic("l") }"#, "List<Int>"),
        (r#"if true { |x| x + 1 } else { panic("f") }"#, "(Int) -> Int"),
    ] {
        let prog = parse(src).0.unwrap();
        assert_eq!(show(&result_type(&prog).unwrap()), ty, "{src}");
    }
    let src = "assert(1); 5";
    let ds = typecheck(&parse(src).0.unwrap());
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(&src[ds[0].span.start..ds[0].span.end], "1", "the error points at the condition: {ds:?}");
}

#[test]
fn a_panicking_statement_ends_its_block_even_with_a_semicolon() {
    let src = r#"fn stop() -> Bool { panic("first"); 5 } stop()"#;
    let diagnostics = redextape_core::analyze(src).diagnostics;
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.message, "unreachable code");
    assert_eq!(&src[diagnostic.span.start..diagnostic.span.end], "5");
    let prog = parse(src).0.unwrap();
    assert_eq!(show(&result_type(&prog).unwrap()), "Bool");
    let core = desugar(&prog);
    let rxm = lower_program(&core).unwrap();
    assert!(!rxm.code.iter().any(|i| matches!(i, redextape_core::tm::Instr::Li(_, 5))));
    assert!(matches!(run(src), Err(RunError::Runtime(e)) if e.message == "first"));
}

#[test]
fn assert_conditions_can_exit_and_can_panic() {
    assert!(matches!(run("fn f() { assert({ return true; }); false } f()"), Ok(Value::Bool(true))));
    let src = r#"fn f() { assert({ panic("condition"); return true; }); } f()"#;
    assert!(matches!(run(src), Err(RunError::Runtime(e)) if e.message == "condition"));
    assert!(matches!(run("let mut n = 0; while true { n += 1; assert({ break; }); } n"), Ok(Value::Int(1))));
    let src = "let mut n = 0; while true { n += 1; if n < 3 { assert({ continue; }); } break; } n";
    assert!(matches!(run(src), Ok(Value::Int(3))));
    let src = r#"assert(panic("condition"), "assertion"); 5"#;
    assert!(matches!(run(src), Err(RunError::Runtime(e)) if e.message == "condition"));
    let diagnostics = redextape_core::analyze(src).diagnostics;
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].message, "unreachable code");
}

#[test]
fn references_after_a_panic_do_not_create_live_recursion() {
    let g = "fn g<U>(_x: U) -> Nat { f(1) }";
    for body in
        [r#"panic("stop"); g(x); panic("suffix")"#, r#"assert({ panic("stop"); g(x) == 1 }); g(x); panic("suffix")"#]
    {
        let f = format!("fn f<T>(x: T) -> T {{ {body} }}");
        for src in [format!("{f} {g} f(true)"), format!("{g} {f} f(true)")] {
            let prog = parse(&src).0.unwrap();
            assert_eq!(show(&result_type(&prog).unwrap()), "Bool", "{src}");
            assert!(matches!(run(&src), Err(RunError::Runtime(e)) if e.message == "stop"), "{src}");
            let rxm = lower_program(&desugar(&prog)).unwrap();
            assert!(!rxm.fail_messages().iter().any(|text| text == "suffix"), "{src}");
            assert!(matches!(run_rxm(&rxm, RXM_CAPS), RxmRun::Fault(text) if text == "stop"), "{src}");
        }
    }
}

#[test]
fn code_discarded_after_panic_still_reports_local_errors() {
    for src in [
        r#"fn stop(x: Bool) -> Nat { panic("stop"); x + 1; } stop(true)"#,
        r#"fn stop(x: Bool) -> Nat { assert({ panic("stop"); x + 1 }); } stop(true)"#,
        r#"fn stop(x: Bool) -> Nat { assert(panic("stop")); x + 1; } stop(true)"#,
    ] {
        let diagnostics = typecheck(&parse(src).0.unwrap());
        assert_eq!(diagnostics.len(), 1, "{src}: {diagnostics:?}");
        let d = &diagnostics[0];
        assert_eq!(d.message, "expected `Int`, found `Bool`", "{src}");
        assert_eq!(d.span.start, src.find("x + 1").unwrap(), "{src}");
        assert_eq!(&src[d.span.start..d.span.end], "x");
    }
}

#[test]
fn only_reachable_match_arms_decide_if_a_panic_discards_the_rest() {
    let f = r#"fn f(n: Nat) -> Nat {
        match n { 0 => panic("live"), 0 => false, _ => return 7 }
        panic("suffix")
    }"#;
    for (arg, expected) in [(0, Err("live")), (1, Ok(Value::Nat(7)))] {
        let src = format!("{f} f({arg})");
        let rxm = lower_program(&desugar(&parse(&src).0.unwrap())).unwrap();
        assert_eq!(rxm.fail_messages(), ["live"]);
        assert_eq!(
            run(&src).map_err(|e| match e {
                RunError::Runtime(err) if err.message == "live" => "live",
                other => panic!("{src}: {other:?}"),
            }),
            expected
        );
    }
    for src in [
        r#"fn f() -> Nat { match 0 { _ => {}, 0 => panic("shadowed") } 7 } f()"#,
        r#"fn f() -> Nat { match 0 { n if n > 0 => panic("guarded"), _ => {} } 7 } f()"#,
    ] {
        assert_eq!(run(src).unwrap(), Value::Nat(7), "{src}");
    }
}

#[test]
fn lambda_does_not_drop_a_fail_at_the_head_of_a_core_sequence() {
    let core = Core::Seq(0, Box::new(Core::Fail(1, "first".to_string())), Box::new(Core::Nat(2, 5)));
    assert!(matches!(run_lambda(&core, 100), LambdaRun::HitCap));
}
