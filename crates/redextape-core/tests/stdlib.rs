//! Ranges and the standard library, through the public entry points: how a range parses and prints,
//! what the library files hold and what `Library::build` refuses, how a method call types, which
//! functions desugar includes, and what hover says about a library method.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::ast::{BinOp, Expr, Stmt};
use redextape_core::core::Core;
use redextape_core::library::{File, Kind, Library, Receiver, sources, std_library};
use redextape_core::prelude::{ALIASED_BUILTINS, BUILTIN_NAMES};
use redextape_core::{Severity, analyze, binder::nav_rxt, desugar::desugar, format, hover, parser, ty};
use std::collections::BTreeSet;

/// The tail expression of `src`, which must parse cleanly.
fn tail(src: &str) -> Expr {
    let (program, diags) = parser::parse(src);
    assert!(diags.is_empty(), "{src}: {diags:?}");
    *program.expect("parses").block.tail.expect("has a tail")
}

/// The type `src` runs to, as `ty::show` writes it, or its first error message.
fn type_of(src: &str) -> Result<String, String> {
    let analysis = analyze(src);
    if let Some(d) = analysis.diagnostics.iter().find(|d| d.severity == Severity::Error) {
        return Err(d.message.clone());
    }
    let (program, _) = parser::parse(src);
    redextape_core::typeck::result_type(&program.expect("parses"))
        .map(|t| ty::show(&t))
        .map_err(|ds| ds[0].message.clone())
}

/// Every `LetRec` and `LetRecGroup` name in `src`'s Core.
fn bound_fns(src: &str) -> Vec<String> {
    let (program, _) = parser::parse(src);
    let core = desugar(&program.expect("parses"));
    let mut out = Vec::new();
    let mut work = vec![&core];
    while let Some(node) = work.pop() {
        match node {
            Core::LetRec { name, .. } => out.push(name.clone()),
            Core::LetRecGroup(_, bindings, _) => out.extend(bindings.iter().map(|(n, _)| n.clone())),
            _ => {}
        }
        node.for_each_child(&mut |c| work.push(c));
    }
    out.sort();
    out
}

/// What `Library::build` says of the one file `src`, of `kind`.
fn refusals(src: &str, kind: Kind) -> Vec<String> {
    let file = File::read(src, kind).expect("parses");
    match Library::build(vec![file]) {
        Ok(_) => Vec::new(),
        Err(errors) => errors,
    }
}

const LIST: Kind = Kind::Methods(Receiver::List);
const STRING: Kind = Kind::Methods(Receiver::String);
const NAT: Kind = Kind::Methods(Receiver::Nat);

/// Whether one of `errors` contains `needle`.
fn says(errors: &[String], needle: &str) -> bool {
    errors.iter().any(|e| e.contains(needle))
}

// --- Parsing ---

#[test]
fn a_range_end_runs_over_arithmetic() {
    let range = tail("let n = 1; 0..n + 1");
    let Expr::Range { end, inclusive: false, .. } = &range else { panic!("not a range") };
    assert!(matches!(**end, Expr::Binary { op: BinOp::Add, .. }), "{end:?}");
}

#[test]
fn a_range_binds_below_or() {
    let range = tail("let a = true; let b = 1; let c = 2; a || b..c");
    let Expr::Range { start, .. } = &range else { panic!("not a range") };
    assert!(matches!(**start, Expr::Binary { op: BinOp::Or, .. }), "{start:?}");
}

#[test]
fn an_inclusive_range_parses_as_one() {
    assert!(matches!(tail("1..=3"), Expr::Range { inclusive: true, .. }));
}

#[test]
fn a_range_of_a_range_is_refused_at_the_second_operator() {
    let (_, diags) = parser::parse("0..1..2");
    let first = diags.first().map(|d| (d.message.as_str(), d.span.start));
    assert_eq!(first, Some(("a range bound cannot be a range; add parentheses", 4)), "{diags:?}");
}

#[test]
fn a_parenthesized_range_head_is_a_counting_loop() {
    for (src, inclusive) in [("for i in (0..3) { }", false), ("for i in (0..=3) { }", true)] {
        let (program, diags) = parser::parse(src);
        assert!(diags.is_empty(), "{diags:?}");
        assert!(matches!(program.unwrap().block.stmts[0], Stmt::For { inclusive: i, .. } if i == inclusive));
        assert!(bound_fns(src).is_empty(), "{src} must not build a list");
    }
}

#[test]
fn a_method_on_a_range_is_a_list_loop_head() {
    let src = "let mut total = 0; for i in (1..=3).map(|x| x + 1) { total += i; } total";
    let (program, diags) = parser::parse(src);
    assert!(diags.is_empty(), "{diags:?}");
    assert!(matches!(program.unwrap().block.stmts[1], Stmt::ForEach { .. }));
    assert_eq!(redextape_core::run(src).unwrap(), redextape_core::value::Value::Int(9));
    assert_eq!(bound_fns(src), ["$list_map", "$range_inclusive_int"]);
}

#[test]
fn exits_can_leave_either_list_range_bound() {
    for src in ["fn f() { { return [7]; 0 }..2 } f()", "fn f() { 0..={ return [7]; 2 } } f()"] {
        let want = redextape_core::run("[7]").unwrap();
        assert_eq!(redextape_core::run(src).unwrap(), want, "{src}");
    }
}

#[test]
fn a_parenthesized_inclusive_counter_steps_on_continue() {
    let src = "let mut n = 0; for i in (1..=3) { if i == 2 { continue; } n += i; } n";
    assert_eq!(redextape_core::run(src).unwrap(), redextape_core::value::Value::Int(4));
}

#[test]
fn methods_instantiate_on_annotated_and_generic_receivers() {
    let src = "fn rev<T>(xs: List<T>) -> List<T> { xs.map(|x| x).reverse() }\n\
               let ns: List<Nat> = 1..=3;\n\
               (rev(ns), rev([true, false]))";
    let expected = redextape_core::run("({ let ns: List<Nat> = [3, 2, 1]; ns }, [false, true])").unwrap();
    assert_eq!(redextape_core::run(src).unwrap(), expected);
    assert_eq!(redextape_core::run(&formatted(src)).unwrap(), expected);
}

#[test]
fn a_match_binding_shadows_a_library_method_only_in_its_arm() {
    let src = "match (|xs| 4, [2]) { (len, xs) if xs.len() == 4 => xs.len(), (_, xs) => xs.len() }";
    assert_eq!(redextape_core::run(src).unwrap(), redextape_core::value::Value::Nat(4));
    assert_eq!(bound_fns(src), ["$list_len"]);
}

// --- Printing ---

/// What `format` writes for `src`, which must parse.
fn formatted(src: &str) -> String {
    format(src).unwrap_or_else(|ds| panic!("{src}: {ds:?}"))
}

#[test]
fn a_method_on_a_range_keeps_its_parentheses() {
    assert_eq!(formatted("(0..n).map(f)"), "(0..n).map(f)\n");
}

#[test]
fn a_range_prints_unspaced_and_its_operands_bare() {
    assert_eq!(formatted("a || b ..= c + 1"), "a || b..=c + 1\n");
}

#[test]
fn a_range_as_an_operand_keeps_its_parentheses() {
    assert_eq!(formatted("(0..2) == [0, 1]"), "(0..2) == [0, 1]\n");
}

/// A parenthesized range head leaves no node, so the counting loop prints its head bare.
#[test]
fn a_for_head_prints_as_the_range_it_is() {
    assert_eq!(formatted("for i in (0..3) { }"), "for i in 0..3 {\n}\n");
}

/// Every stdlib demo formats to a fixed point, and that text runs to the same value.
#[test]
fn the_demos_format_to_themselves() {
    for src in STDLIB_DEMOS {
        let once = formatted(src);
        assert_eq!(formatted(&once), once, "{src}");
        assert_eq!(redextape_core::run(&once).ok(), redextape_core::run(src).ok(), "{src}");
    }
}

/// A copy of `three_way_oracle.rs`'s value demos, which `stdlib_demos_stay_synced_with_every_copy`
/// holds equal; `the_demos_format_to_themselves` holds the printer to them.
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

// --- The library ---

#[test]
fn the_shipped_library_builds_clean() {
    let kinds = [
        LIST,
        Kind::DesugarOnly,
        STRING,
        NAT,
        Kind::Methods(Receiver::Option),
        Kind::Methods(Receiver::Int),
        Kind::Methods(Receiver::ListInt),
        Kind::Methods(Receiver::ListNat),
        Kind::Methods(Receiver::ListChar),
        Kind::Methods(Receiver::ListString),
    ];
    // `zip` would skip a file with no kind, unseen.
    assert_eq!(sources().len(), kinds.len());
    let files = sources().iter().zip(kinds).map(|(src, kind)| File::read(src, kind).unwrap()).collect();
    assert_eq!(Library::build(files).err(), None);
    let names: Vec<&str> = std_library().functions().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "len",
            "append",
            "reverse",
            "map",
            "filter",
            "fold",
            "zip",
            "take",
            "skip",
            "any",
            "all",
            "find",
            "get",
            "first",
            "last",
            "concat",
            "flat_map",
            "enumerate",
            "sort_by",
            "range",
            "range_inclusive",
            "range_int",
            "range_inclusive_int",
            "len",
            "parse_nat",
            "parse_int",
            "split",
            "starts_with",
            "trim_ascii",
            "to_string",
            "to_int",
            "min",
            "max",
            "unwrap_or",
            "is_some",
            "is_none",
            "and_then",
            "map",
            "to_string",
            "to_nat",
            "try_to_nat",
            "abs",
            "unsigned_abs",
            "min",
            "max",
            "sum",
            "sort",
            "contains",
            "sum",
            "sort",
            "contains",
            "contains",
            "contains",
            "join",
            "sort",
        ]
    );
}

#[test]
fn the_library_files_format_to_themselves() {
    for src in sources() {
        assert_eq!(formatted(src), src);
    }
}

#[test]
fn the_library_schemes_are_pinned() {
    let got: Vec<String> =
        std_library().functions().iter().map(|f| format!("{} : {}", f.name, ty::show(&f.scheme.ty))).collect();
    assert_eq!(
        got,
        [
            "len : (List<t0>) -> Nat",
            "append : (List<t0>, List<t0>) -> List<t0>",
            "reverse : (List<t0>) -> List<t0>",
            "map : (List<t0>, (t0) -> t1) -> List<t1>",
            "filter : (List<t0>, (t0) -> Bool) -> List<t0>",
            "fold : (List<t0>, t1, (t1, t0) -> t1) -> t1",
            "zip : (List<t0>, List<t1>) -> List<(t0, t1)>",
            "take : (List<t0>, Nat) -> List<t0>",
            "skip : (List<t0>, Nat) -> List<t0>",
            "any : (List<t0>, (t0) -> Bool) -> Bool",
            "all : (List<t0>, (t0) -> Bool) -> Bool",
            "find : (List<t0>, (t0) -> Bool) -> Option<t0>",
            "get : (List<t0>, Nat) -> Option<t0>",
            "first : (List<t0>) -> Option<t0>",
            "last : (List<t0>) -> Option<t0>",
            "concat : (List<List<t0>>) -> List<t0>",
            "flat_map : (List<t0>, (t0) -> List<t1>) -> List<t1>",
            "enumerate : (List<t0>) -> List<(Nat, t0)>",
            "sort_by : (List<t0>, (t0, t0) -> Bool) -> List<t0>",
            "range : (Nat, Nat) -> List<Nat>",
            "range_inclusive : (Nat, Nat) -> List<Nat>",
            "range_int : (Int, Int) -> List<Int>",
            "range_inclusive_int : (Int, Int) -> List<Int>",
            "len : (String) -> Nat",
            "parse_nat : (String) -> Nat",
            "parse_int : (String) -> Int",
            "split : (String, Char) -> List<String>",
            "starts_with : (String, String) -> Bool",
            "trim_ascii : (String) -> String",
            "to_string : (Nat) -> String",
            "to_int : (Nat) -> Int",
            "min : (Nat, Nat) -> Nat",
            "max : (Nat, Nat) -> Nat",
            "unwrap_or : (Option<t0>, t0) -> t0",
            "is_some : (Option<t0>) -> Bool",
            "is_none : (Option<t0>) -> Bool",
            "and_then : (Option<t0>, (t0) -> Option<t1>) -> Option<t1>",
            "map : (Option<t0>, (t0) -> t1) -> Option<t1>",
            "to_string : (Int) -> String",
            "to_nat : (Int) -> Nat",
            "try_to_nat : (Int) -> Option<Nat>",
            "abs : (Int) -> Int",
            "unsigned_abs : (Int) -> Nat",
            "min : (Int, Int) -> Int",
            "max : (Int, Int) -> Int",
            "sum : (List<Int>) -> Int",
            "sort : (List<Int>) -> List<Int>",
            "contains : (List<Int>, Int) -> Bool",
            "sum : (List<Nat>) -> Nat",
            "sort : (List<Nat>) -> List<Nat>",
            "contains : (List<Nat>, Nat) -> Bool",
            "contains : (List<Char>, Char) -> Bool",
            "contains : (List<String>, String) -> Bool",
            "join : (List<String>, String) -> String",
            "sort : (List<String>) -> List<String>",
        ]
    );
}

#[test]
fn the_aliases_are_the_type_and_name() {
    let aliases: Vec<&str> = std_library().functions().iter().map(|f| f.alias.as_str()).collect();
    assert_eq!(aliases[3], "$list_map");
    assert_eq!(
        aliases[16..],
        [
            "$list_flat_map",
            "$list_enumerate",
            "$list_sort_by",
            "$range",
            "$range_inclusive",
            "$range_int",
            "$range_inclusive_int",
            "$string_len",
            "$string_parse_nat",
            "$string_parse_int",
            "$string_split",
            "$string_starts_with",
            "$string_trim_ascii",
            "$nat_to_string",
            "$nat_to_int",
            "$nat_min",
            "$nat_max",
            "$option_unwrap_or",
            "$option_is_some",
            "$option_is_none",
            "$option_and_then",
            "$option_map",
            "$int_to_string",
            "$int_to_nat",
            "$int_try_to_nat",
            "$int_abs",
            "$int_unsigned_abs",
            "$int_min",
            "$int_max",
            "$list_int_sum",
            "$list_int_sort",
            "$list_int_contains",
            "$list_nat_sum",
            "$list_nat_sort",
            "$list_nat_contains",
            "$list_char_contains",
            "$list_string_contains",
            "$list_string_join",
            "$list_string_sort",
        ]
    );
}

#[test]
fn naming_a_includes_what_a_calls() {
    let src = "// a\nfn a(xs) { b(xs) }\n// b\nfn b(xs) { xs }\n// c\nfn c(xs) { xs }\n";
    let library = Library::build(vec![File::read(src, Kind::DesugarOnly).unwrap()]).unwrap();
    let a = library.index_of_name("a").unwrap();
    let reached: Vec<&str> = library.reach(&[a]).iter().map(|&i| library.functions()[i].name.as_str()).collect();
    assert_eq!(reached, ["a", "b"]);
}

#[test]
fn library_inclusion_ignores_discarded_sibling_references() {
    let prefix = File::read("// prefix\nfn prefix() { 0 }\n", Kind::DesugarOnly).unwrap();
    let src = "// a\nfn a(x) { return match x { _ => live, false => arm }(x); suffix(x) }\n\
               // live\nfn live(x) { x }\n\
               // arm\nfn arm(x) { x }\n\
               // suffix\nfn suffix(x) { x }\n";
    let library = Library::build(vec![prefix, File::read(src, Kind::DesugarOnly).unwrap()]).unwrap();
    let a = library.index_of_name("a").unwrap();
    let reached: Vec<_> = library.reach(&[a]).iter().map(|&i| library.functions()[i].name.as_str()).collect();
    assert_eq!(reached, ["a", "live"]);
}

#[test]
fn library_inclusion_keeps_live_assertion_condition_references() {
    let src = r#"// a
fn a() { assert({ let _x = live(); panic("stop"); dead() }); dead(); }
// live
fn live() { true }
// dead
fn dead() { false }
"#;
    let library = Library::build(vec![File::read(src, Kind::DesugarOnly).unwrap()]).unwrap();
    let a = library.index_of_name("a").unwrap();
    let reached: Vec<_> = library.reach(&[a]).iter().map(|&i| library.functions()[i].name.as_str()).collect();
    assert_eq!(reached, ["a", "live"]);
}

#[test]
fn build_refuses_a_tail() {
    assert!(says(&refusals("// f\nfn f(xs) { xs }\n1", LIST), "ends in an expression"));
}

#[test]
fn build_refuses_another_statement() {
    assert!(says(&refusals("let x = 1;\n", LIST), "another statement"));
}

#[test]
fn build_refuses_a_duplicate_across_files() {
    let file = || File::read("// f\nfn f(xs) { xs }\n", LIST).unwrap();
    let errors = Library::build(vec![file(), file()]).err().unwrap();
    assert!(says(&errors, "defined twice"), "{errors:?}");
}

#[test]
fn private_library_names_do_not_overlap_method_names() {
    let list = File::read("// f\nfn f(xs) { tail(xs) }\n", LIST).unwrap();
    let other = File::read("// list_f\nfn list_f(n) { n + 1 }\n", Kind::DesugarOnly).unwrap();
    let library = Library::build(vec![list, other]).unwrap();
    let aliases: Vec<_> = library.functions().iter().map(|f| f.alias.as_str()).collect();
    assert_eq!(aliases, ["$list_f", "$stdlib_list_f"]);
}

#[test]
fn build_refuses_a_function_named_like_a_builtin() {
    assert!(says(&refusals("// h\nfn head(xs) { xs }\n", LIST), "named like a builtin"));
}

#[test]
fn build_refuses_a_parameter_named_like_a_builtin() {
    assert!(says(&refusals("// f\nfn f(nil) { nil }\n", LIST), "parameter or local named `nil`"));
}

#[test]
fn build_refuses_a_local_named_like_a_same_file_function() {
    let src = "// f\nfn f(xs) { let g = xs; g }\n// g\nfn g(xs) { xs }\n";
    assert!(says(&refusals(src, LIST), "parameter or local named `g`"));
}

/// `desugar` renames every library function's name in included code, so a local named like one in
/// another file would be renamed too: `let range = xs; range` would read the library's `$range`.
#[test]
fn build_refuses_a_local_named_like_a_function_in_another_file() {
    let list = File::read("// f\nfn f(xs) { let range = xs; range }\n", LIST).expect("parses");
    let range = File::read("// range\nfn range(a, b) { nil }\n", Kind::DesugarOnly).expect("parses");
    let errors = Library::build(vec![list, range]).err().unwrap_or_default();
    assert!(says(&errors, "parameter or local named `range`"), "{errors:?}");
}

#[test]
fn build_refuses_a_method_not_on_its_type() {
    assert!(says(&refusals("// f\nfn f(n) { n + 1 }\n", LIST), "first parameter must be a `List`"));
}

/// Library code may call a builtin only by an alias `desugar` renames it to, so every builtin needs one.
#[test]
fn every_builtin_has_an_alias() {
    let aliased: BTreeSet<&str> = ALIASED_BUILTINS.iter().map(|(bare, _)| *bare).collect();
    assert_eq!(aliased, BUILTIN_NAMES.into_iter().collect());
}

#[test]
fn library_code_calls_the_conversions() {
    let src = "// f\nfn f(s: String) { string(chars(s)) }\n// g\nfn g(s: String) { char(code(head(chars(s)))) }\n";
    assert_eq!(refusals(src, STRING), Vec::<String>::new());
}

#[test]
fn build_refuses_a_method_twice_on_one_receiver() {
    let string = || File::read("// len\nfn len(s: String) { 0 }\n", STRING).unwrap();
    let errors = Library::build(vec![string(), string()]).err().unwrap();
    assert!(says(&errors, "defined twice"), "{errors:?}");
}

/// A method call picks between same-named methods by its receiver, so two receivers may share a name.
#[test]
fn two_receivers_share_a_method_name() {
    let list = File::read("// len\nfn len(xs) { if is_empty(xs) { 0 } else { 1 } }\n", LIST).unwrap();
    let string = File::read("// len\nfn len(s: String) { 1 }\n", STRING).unwrap();
    let library = Library::build(vec![list, string]).unwrap();
    let aliases: Vec<_> = library.functions().iter().map(|f| f.alias.as_str()).collect();
    assert_eq!(aliases, ["$list_len", "$string_len"]);
}

#[test]
fn build_refuses_a_desugar_only_function_named_like_a_method() {
    let list = File::read("// len\nfn len(xs) { if is_empty(xs) { 0 } else { 1 } }\n", LIST).unwrap();
    let other = File::read("// len\nfn len(n) { n }\n", Kind::DesugarOnly).unwrap();
    assert!(says(&Library::build(vec![list, other]).err().unwrap(), "defined twice"));
}

/// `desugar` lowers a `String` operator after the library is included, so library code keeps to `Nat`
/// and `Char` operators, including in code that never runs.
#[test]
fn build_refuses_string_operators() {
    for body in [
        "s + s",
        "s < s",
        "s >= s",
        "let mut t = s; t += s; t",
        "return 0; s + s",
        "match true { _ => 0, false => s > s }",
    ] {
        let src = format!("// f\nfn f(s: String) {{ {body} }}\n");
        assert!(says(&refusals(&src, STRING), "joins or orders `String`s"), "{body}: {:?}", refusals(&src, STRING));
    }
}

#[test]
fn library_code_keeps_nat_and_char_operators() {
    let src = "// f\nfn f(s: String) { let c = head(chars(s)); if c < 'a' { code(c) + 1 } else { 2 * 3 } }\n";
    assert_eq!(refusals(src, STRING), Vec::<String>::new());
}

#[test]
fn build_refuses_a_free_name() {
    assert!(says(&refusals("// f\nfn f(xs) { ys }\n", LIST), "refers to `ys`"));
}

#[test]
fn build_refuses_an_equality() {
    assert!(says(&refusals("// f\nfn f(xs) { is_empty(xs) == true }\n", LIST), "`==` or `!=`"));
}

#[test]
fn build_refuses_a_range() {
    assert!(says(&refusals("// f\nfn f(a) { 0..a }\n", Kind::DesugarOnly), "a range"));
}

#[test]
fn build_refuses_a_missing_doc_line() {
    assert!(says(&refusals("fn f(xs) { xs }\n", LIST), "no doc line"));
}

#[test]
fn build_refuses_a_type_error() {
    assert!(says(&refusals("// f\nfn f(xs) { xs + true }\n", LIST), "type error"));
}

#[test]
fn build_refuses_a_type_error_in_discarded_code() {
    for src in ["// f\nfn f() { return 7; true + 1 }\n", "// f\nfn f() { match true { _ => 7, false => true + 1 } }\n"]
    {
        let file = File::read(src, Kind::DesugarOnly).unwrap();
        let errors = Library::build(vec![file]).unwrap_err();
        assert!(says(&errors, "expected `Int`, found `Bool`"), "{errors:?}");
    }
}

#[test]
fn library_schemes_replay_projection_constraints_from_siblings() {
    let src = "// root\nfn root<T>() { let _: (Nat, Bool) = make(); proj() }\n\
               // projection\nfn proj() { let read = make; read().0 }\n\
               // make\nfn make() { head([]) }\n";
    let library = Library::build(vec![File::read(src, Kind::DesugarOnly).unwrap()]).unwrap();
    assert_eq!(ty::show(&library.functions()[0].scheme.ty), "() -> Nat");
}

// --- Typing ---

#[test]
fn a_library_method_types_its_receiver() {
    assert_eq!(type_of("fn f(xs) { xs.sum() } f"), Ok("(List<Int>) -> Int".into()));
}

#[test]
fn a_library_scheme_uses_fresh_variables_even_after_inference_has_bound_its_ids() {
    assert_eq!(type_of("[1, 2].zip([true])"), Ok("List<(Int, Bool)>".into()));
}

#[test]
fn a_library_name_is_not_callable_bare() {
    assert_eq!(type_of("map([1], |x| x)"), Err("unbound variable `map`".into()));
}

#[test]
fn a_user_function_in_scope_wins_over_the_library() {
    assert_eq!(type_of("fn len(xs) { true } [1].len()"), Ok("Bool".into()));
}

#[test]
fn a_range_bound_must_be_a_number() {
    assert_eq!(type_of("true..2"), Err("expected `Int`, found `Bool`".into()));
}

#[test]
fn a_range_is_a_list_of_ints() {
    assert_eq!(type_of("3..=1"), Ok("List<Int>".into()));
}

// --- Desugaring ---

#[test]
fn a_method_call_includes_only_its_method() {
    assert_eq!(bound_fns("[1].map(|x| x)"), ["$list_map"]);
}

#[test]
fn a_counting_loop_includes_nothing() {
    assert!(bound_fns("for i in 0..3 {}").is_empty());
}

#[test]
fn a_range_includes_its_function() {
    assert_eq!(bound_fns("(0..=2).sum()"), ["$list_int_sum", "$range_inclusive_int"]);
}

#[test]
fn a_user_method_includes_nothing() {
    assert_eq!(bound_fns("fn len(xs) { 0 } [1].len()"), ["len"]);
}

/// `len` is a method of both lists and strings; each call includes the one its receiver picks.
#[test]
fn a_shared_method_includes_the_one_its_receiver_picks() {
    assert_eq!(bound_fns("\"ab\".len()"), ["$string_len"]);
    assert_eq!(bound_fns("[1].len()"), ["$list_len"]);
    assert_eq!(bound_fns("[1].len() + \"ab\".len()"), ["$list_len", "$string_len"]);
    assert_eq!(bound_fns("let n: Nat = 3; n.to_string().parse_nat()"), ["$nat_to_string", "$string_parse_nat"]);
    assert_eq!(bound_fns("3.to_string().parse_nat()"), ["$int_to_string", "$int_unsigned_abs", "$string_parse_nat"]);
}

#[test]
fn the_string_and_nat_methods_call_builtins_by_their_aliases() {
    let (program, _) = parser::parse("\"12\".parse_nat() + 3.to_string().len()");
    let core = desugar(&program.unwrap());
    let mut work = vec![&core];
    while let Some(node) = work.pop() {
        if let Core::Var(_, name) = node {
            assert!(!BUILTIN_NAMES.contains(&name.as_str()), "bare `{name}` in {core:?}");
        }
        node.for_each_child(&mut |c| work.push(c));
    }
    assert_eq!(
        redextape_core::run("\"12\".parse_nat() + 3.to_string().len()").ok(),
        Some(redextape_core::value::Value::Nat(13))
    );
}

/// Every name included code spells bare is one of the library's own parameters or locals: each
/// library function and builtin is called by its `$` name, so no user binding can capture one.
#[test]
fn included_code_names_only_its_own_parameters_and_locals() {
    let src = "[2, 1].reverse().append([3]).filter(|x| x > 0).map(|y| y).zip([1]).len() \
               + (0..2).fold(0, |a, b| a + b) + (1..=2).sum()";
    let mut allowed: BTreeSet<String> = ["x", "y", "a", "b"].map(String::from).into();
    for f in std_library().functions() {
        let Stmt::Fn { params, body, .. } = &f.stmt else { continue };
        allowed.extend(params.iter().map(|p| p.name.clone()));
        for stmt in &body.stmts {
            if let Stmt::Let { name, .. } = stmt {
                allowed.insert(name.clone());
            }
        }
    }
    let (program, _) = parser::parse(src);
    let core = desugar(&program.unwrap());
    let mut bare = BTreeSet::new();
    let mut work = vec![&core];
    while let Some(node) = work.pop() {
        let names: Vec<&String> = match node {
            Core::Var(_, n) | Core::Assign(_, n, _) | Core::LetRec { name: n, .. } | Core::Let { name: n, .. } => {
                vec![n]
            }
            Core::Lambda(_, ps, _) => ps.iter().collect(),
            Core::LetRecGroup(_, bs, _) => bs.iter().map(|(n, _)| n).collect(),
            _ => Vec::new(),
        };
        bare.extend(names.into_iter().filter(|n| !n.starts_with('$')).cloned());
        node.for_each_child(&mut |c| work.push(c));
    }
    let stray: Vec<&String> = bare.difference(&allowed).collect();
    assert!(stray.is_empty(), "bare names outside the library's own: {stray:?}");
}

// --- Hover ---

/// Hover at the first `needle` in `src`, as `title` then each line.
fn hover_at(src: &str, needle: &str) -> Option<String> {
    let offset = src.find(needle).expect("needle in src");
    let nav = nav_rxt(src);
    let answer = hover::rxt(src, offset, nav.as_ref())?;
    Some(std::iter::once(answer.title).chain(answer.lines).collect::<Vec<_>>().join("\n"))
}

#[test]
fn a_library_method_hovers_its_scheme_and_doc() {
    assert_eq!(
        hover_at("[1].map(|x| x)", "map").as_deref(),
        Some("List::map : (List<t0>, (t0) -> t1) -> List<t1>\nThe list of `f` applied to each item.\nstandard library")
    );
}

#[test]
fn a_user_method_hovers_as_the_users_function() {
    let src = "fn map(xs, f) { xs }\n[1].map(|x| x)";
    let offset = src.find(".map").unwrap() + 1;
    let nav = nav_rxt(src);
    let answer = hover::rxt(src, offset, nav.as_ref()).unwrap();
    assert_eq!(answer.title, "fn map(xs, f)");
}

#[test]
fn a_library_name_called_bare_has_no_library_hover() {
    assert_eq!(hover_at("map([1], |x| x)", "map"), None);
}

#[test]
fn a_shared_method_hovers_as_the_one_its_receiver_picks() {
    assert_eq!(
        hover_at("\"ab\".len()", "len").as_deref(),
        Some(
            "String::len : (String) -> Nat\nThe length of `chars(s)`: one per Unicode scalar in text and one per \
             constructed non-scalar `Char`.\nstandard library"
        )
    );
    assert_eq!(
        hover_at("[1].len()", "len").as_deref(),
        Some("List::len : (List<t0>) -> Nat\nThe number of items in the list.\nstandard library")
    );
}

/// With no receiver type to pick by, hover shows every method of the name, each with its doc.
#[test]
fn a_shared_method_with_an_unknown_receiver_hovers_every_row() {
    assert_eq!(
        hover_at("let f = |s| s.len(); 1", "len").as_deref(),
        Some(
            "List::len : (List<t0>) -> Nat\nString::len : (String) -> Nat\n\
             List::len: The number of items in the list.\n\
             String::len: The length of `chars(s)`: one per Unicode scalar in text and one per constructed \
             non-scalar `Char`.\nstandard library"
        )
    );
}

// --- Signed `Int`, `parse_int`, and `List<Int>`/`List<Nat>` methods ---

#[test]
fn parse_int_handles_valid_negative_min_overflow_empty_and_bare_minus() {
    use redextape_core::RunError;
    use redextape_core::value::Value;
    for (src, want) in [
        ("\"0\".parse_int()", 0i64),
        ("\"42\".parse_int()", 42),
        ("\"-42\".parse_int()", -42),
        ("\"9223372036854775807\".parse_int()", i64::MAX),
        ("\"-9223372036854775808\".parse_int()", i64::MIN),
        ("\"-0\".parse_int()", 0),
        ("\"007\".parse_int()", 7),
    ] {
        assert_eq!(redextape_core::run(src).ok(), Some(Value::Int(want)), "{src}");
    }
    for (src, want) in [
        ("\"9223372036854775808\".parse_int()", "integer overflow"),
        ("\"-9223372036854775809\".parse_int()", "integer overflow"),
        ("\"\".parse_int()", "parse_int: empty string"),
        ("\"-\".parse_int()", "parse_int: missing digits"),
        ("\"12a\".parse_int()", "parse_int: not a digit"),
    ] {
        let got = redextape_core::run(src);
        assert!(matches!(&got, Err(RunError::Runtime(e)) if e.message == want), "{src}: {got:?}");
    }
}

#[test]
fn int_min_methods_handle_magnitude_string_and_abs_overflow() {
    use redextape_core::RunError;
    use redextape_core::value::Value;
    let abs_mag = redextape_core::run("(-9223372036854775808).unsigned_abs()");
    assert_eq!(abs_mag.ok(), Some(Value::Nat(9_223_372_036_854_775_808)));
    let as_str = redextape_core::run("(-9223372036854775808).to_string()");
    let want_str = redextape_core::run("\"-9223372036854775808\"").unwrap();
    assert_eq!(as_str.ok(), Some(want_str));
    let abs_err = redextape_core::run("(-9223372036854775808).abs()");
    assert!(matches!(&abs_err, Err(RunError::Runtime(e)) if e.message.contains("integer overflow")), "{abs_err:?}");
}

#[test]
fn list_int_and_list_nat_sum_and_sort_dispatch_by_element_type() {
    use redextape_core::value::Value;
    assert_eq!(redextape_core::run("[-3, 1, -1, 2].sum()").ok(), Some(Value::Int(-1)));
    assert_eq!(redextape_core::run("[-3, 1, -1, 2].sort()").ok(), redextape_core::run("[-3, -1, 1, 2]").ok());
    let nat_sum = redextape_core::run("let xs: List<Nat> = [3, 1, 2]; xs.sum()");
    assert_eq!(nat_sum.ok(), Some(Value::Nat(6)));
    let nat_sort = redextape_core::run("let xs: List<Nat> = [3, 1, 2]; xs.sort()");
    assert_eq!(nat_sort.ok(), redextape_core::run("let ys: List<Nat> = [1, 2, 3]; ys").ok());
}
