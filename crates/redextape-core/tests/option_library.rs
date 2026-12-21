//! The library's `Option` and the list methods that answer one: what each demo prints, how a program's own
//! `Option` meets the library's, the one Core a program that uses none of it keeps, what the library build
//! refuses, and how the methods walk a list. `three_way_oracle.rs`'s `OPTION_DEMOS` runs the same programs
//! on every leg.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::core::Core;
use redextape_core::desugar::desugar;
use redextape_core::language::Language;
use redextape_core::library::{File, Kind, Library, Receiver, types};
use redextape_core::parser::parse;
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{Diagnostic, RunError, Severity, analyze, run};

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

/// What `Library::build` says of one file `src` of `kind`.
fn refusals(src: &str, kind: Kind) -> Vec<String> {
    match Library::build(vec![File::read(src, kind).expect("parses")]) {
        Ok(_) => Vec::new(),
        Err(errors) => errors,
    }
}

/// Each of `OPTION_DEMOS`, in the same order, with what the reference prints for it.
const VALUES: &[(&str, &str)] = &[
    ("([4, 5, 6].take(2), [4, 5].take(9), [4, 5].take(0))", "([4, 5], [4, 5], [])"),
    ("([4, 5, 6].skip(2), [4, 5].skip(9))", "([6], [])"),
    ("[[1], [], [2, 3]].concat()", "[1, 2, 3]"),
    ("([3, 1, 4, 1, 5].sort(), [].sort())", "([1, 1, 3, 4, 5], [])"),
    ("let xs = [4, 5, 6]; [xs.get(0), xs.get(2), xs.get(3)]", "[Some(4), Some(6), None]"),
    ("[[4, 5].first(), [4, 5].last(), [].first(), [].last()]", "[Some(4), Some(5), None, None]"),
    ("[[1, 5, 7].find(|x| x > 4), [1, 5].find(|x| x > 9)]", "[Some(5), None]"),
    ("([1, 0].any(|x| 4 / x > 3), [1, 0].find(|x| 4 / x > 3), [9, 0].all(|x| 4 / x > 3))", "(true, Some(1), false)"),
    ("let o = [4, 5].first(); (o.unwrap_or(9), o.is_some(), o.is_none())", "(4, true, false)"),
    ("let o = [].first(); (o.unwrap_or(9), o.is_some(), o.is_none())", "(9, false, true)"),
    (
        "[[1, 5].first().and_then(|x| Option::Some(x + 1)), [0, 5].get(1).and_then(|x| [7, 8].get(x))]",
        "[Some(2), None]",
    ),
    ("let x: Option<Nat> = Option::None; x", "None"),
    ("[1, 2].map(Option::Some)", "[Some(1), Some(2)]"),
    ("[[1], []].map(|xs| xs.first())", "[Some(1), None]"),
    ("let x = 5; [1, 5, 2].any(|y| y == x)", "true"),
    ("enum Option<A> { None, Some(A) } [1, 5].find(|x| x > 4).unwrap_or(0)", "5"),
    ("enum Option<T> { Some(T), None } ([1, 5].any(|x| x > 4), Option::Some(1))", "(true, Some(1))"),
    ("struct Option { x: Nat } ([3, 1].sort(), Option { x: 3 }.x)", "([1, 3], 3)"),
    ("fn first(x) { x + 10 } fn skip(a) { a } fn reverse(x) { x } [4, 5, 6].get(1)", "Some(5)"),
    ("fn insert(a, b) { 0 } ([3, 1, 2].sort(), insert(1, 2))", "([1, 2, 3], 0)"),
    ("Option::Some(1) == Option::None", "false"),
];

#[test]
fn each_option_demo_prints_its_value() {
    for (src, want) in VALUES {
        assert_eq!(printed(src).as_deref(), Ok(*want), "{src}");
    }
}

/// `VALUES` holds `three_way_oracle.rs`'s `OPTION_DEMOS`, in order, read as that file's sync tests read it.
#[test]
fn the_values_are_the_oracles_demos() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let oracle = std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).unwrap();
    let start = oracle.find("const OPTION_DEMOS: &[&str] = &[").expect("the list");
    let end = start + oracle[start..].find("\n];").expect("its end");
    let demos: Vec<String> = oracle[start..end]
        .lines()
        .filter_map(|l| l.trim().strip_prefix('"').and_then(|l| l.strip_suffix("\",")))
        .map(|l| l.replace("\\\"", "\""))
        .collect();
    let ours: Vec<&str> = VALUES.iter().map(|(src, _)| *src).collect();
    assert_eq!(demos, ours);
}

// --- The declaration ---

#[test]
fn redextape_and_rxml_ship_option_with_its_doc_line() {
    let doc = "A value that may be missing: `None`, or `Some` of it.";
    let shipped: Vec<(&str, &str)> = types(Language::Redextape).iter().map(|t| (t.name(), t.doc.as_str())).collect();
    assert_eq!(shipped, [("Option", doc)]);
    assert!(types(Language::C).is_empty());
    let shipped: Vec<(&str, &str)> = types(Language::Ml).iter().map(|t| (t.name(), t.doc.as_str())).collect();
    assert_eq!(shipped, [("option", doc)]);
}

#[test]
fn the_library_option_prints_and_types_as_a_declared_one() {
    assert_eq!(printed("Option::Some(3)").as_deref(), Ok("Some(3)"));
    let ty = result_type(&parse("[Option::Some(3), Option::None]").0.unwrap()).unwrap();
    assert_eq!(redextape_core::ty::show(&ty), "List<Option<Int>>");
}

#[test]
fn a_match_on_the_library_option_must_cover_none() {
    let src = "match [1].first() { Option::Some(x) => x }";
    let messages: Vec<String> = errors(src).into_iter().map(|d| d.message).collect();
    assert_eq!(messages, ["non-exhaustive match: `Option::None` is not covered"]);
}

#[test]
fn a_bare_none_pattern_still_names_the_path() {
    let messages: Vec<String> =
        errors("match [1].first() { None => 0, _ => 1 }").into_iter().map(|d| d.message).collect();
    assert_eq!(messages, ["`None` binds a new name here; to match the variant, write `Option::None`"]);
}

#[test]
fn if_let_reads_the_library_option() {
    assert_eq!(printed("if let Option::Some(x) = [4].last() { x } else { 0 }").as_deref(), Ok("4"));
}

/// A program's own `Option` of the library's shape is the library's type, whatever its parameter is called;
/// one of another shape, or a `struct`, keeps its own meaning, and a type parameter named `Option` still
/// shadows the type in an annotation.
#[test]
fn a_programs_own_option_wins() {
    for src in [
        "enum Option<A> { None, Some(A) } [1, 5].find(|x| x > 4).unwrap_or(0)",
        "enum Option<T> { Some(T), None } ([1, 5].any(|x| x > 4), Option::Some(1))",
        "struct Option { x: Nat } ([3, 1].sort(), Option { x: 3 }.x)",
        "fn id<Option>(x: Option) -> Option { x } id(3)",
    ] {
        assert_eq!(errors(src), [], "{src}");
    }
    assert_eq!(printed("fn id<Option>(x: Option) -> Option { x } id(3)").as_deref(), Ok("3"));
}

/// Under an `Option` of another shape, each method whose type mentions the library's is refused at its call.
/// Types match by name and library code lowers against the program's declaration, so `first` would
/// otherwise build a two-field `Some` with one field, and the reference would fault reading it.
#[test]
fn a_different_option_refuses_the_methods_that_use_the_librarys() {
    for (src, call, name) in [
        ("enum Option<T> { None, Some(T, T) } [1].first()", "[1].first()", "first"),
        ("enum Option<T> { Some(T), None } Option::Some(3).unwrap_or(0)", "Option::Some(3).unwrap_or(0)", "unwrap_or"),
        ("enum Option<T> { Some(T), None } [1].get(0)", "[1].get(0)", "get"),
        ("struct Option { x: Nat } Option { x: 3 }.is_some()", "Option { x: 3 }.is_some()", "is_some"),
    ] {
        let at = src.find(call).unwrap();
        let found: Vec<(String, usize, usize)> =
            errors(src).into_iter().map(|d| (d.message, d.span.start, d.span.end)).collect();
        assert_eq!(
            found,
            [(
                format!("`{name}` uses the library's `Option`, and this program declares a different `Option`"),
                at,
                at + call.len()
            )],
            "{src} runs to {:?}",
            printed(src)
        );
    }
}

/// A nested declaration is refused wherever it stands, even at the very offsets the library's `Option` has
/// in its own file.
#[test]
fn a_nested_enum_at_the_library_enums_span_is_still_refused() {
    let shipped = &types(Language::Redextape)[0];
    let span = shipped.stmt.span();
    let head = "fn f() {";
    let src = format!("{head}{}{} 0 }} f()", " ".repeat(span.start - head.len()), shipped.text);
    let program = parse(&src).0.unwrap();
    let redextape_core::ast::Stmt::Fn { body, .. } = &program.block.stmts[0] else { panic!("{src}") };
    assert_eq!(body.stmts[0].span(), span, "the fixture puts the nested enum at the library's offsets");
    let messages: Vec<String> = errors(&src).into_iter().map(|d| d.message).collect();
    assert_eq!(messages, ["a type declaration must be at the top level of the program"], "{src}");
}

/// The bindings `core` makes with `fn`s: none for a program that calls no library function.
fn fn_bindings(core: &Core) -> Vec<String> {
    let mut out = Vec::new();
    let mut work = vec![core];
    while let Some(node) = work.pop() {
        match node {
            Core::LetRec { name, .. } => out.push(name.clone()),
            Core::LetRecGroup(_, bindings, _) => out.extend(bindings.iter().map(|(n, _)| n.clone())),
            _ => {}
        }
        node.for_each_child(&mut |c| work.push(c));
    }
    out
}

/// A variant of the library's `Option` lowers as the program's own declaration of it would, to the same
/// Core, ids included, and brings in no library function.
#[test]
fn the_library_option_lowers_as_a_declared_one() {
    let core = |src: &str| desugar(&parse(src).0.unwrap());
    let shipped = core("Option::Some(3)");
    let declared = core("enum Option<T> { None, Some(T) } Option::Some(3)");
    assert_eq!(format!("{shipped:?}"), format!("{declared:?}"));
    assert_eq!(fn_bindings(&shipped), Vec::<String>::new(), "{shipped:?}");
}

/// No `Option::map`: a second `map` would need the receiver's type known at the call.
#[test]
fn map_on_an_unknown_receiver_is_the_lists() {
    assert_eq!(printed("let f = |xs| xs.map(|x| x + 1); f([1])").as_deref(), Ok("[2]"));
}

#[test]
fn map_on_an_option_is_a_type_mismatch() {
    assert_eq!(
        printed("[4].first().map(|x| x + 1)"),
        Err("type mismatch: expected `List<{integer}>`, found `Option<{integer}>`".to_string())
    );
}

/// A function in a struct's field named like a library method meets the method's type, as one named
/// `map` already did, rather than the hint to call the field.
#[test]
fn a_field_named_get_meets_the_library_method() {
    let found = printed("struct B { get: fn(Nat) -> Nat } let b = B { get: |x| x }; b.get(1)");
    assert!(found.as_ref().is_err_and(|e| e.starts_with("type mismatch")), "{found:?}");
}

#[test]
fn sort_takes_numbers_alone() {
    assert_eq!(printed("['b', 'a'].sort()"), Err("no method `sort` on `List<Char>`".to_string()));
    assert_eq!(printed("['b', 'a'].map(|c| code(c)).sort().map(|n| char(n))").as_deref(), Ok("['a', 'b']"));
}

// --- Walking a list ---

/// `any` stops at the item that decides, before a division by zero.
#[test]
fn any_stops_at_the_item_that_decides() {
    assert_eq!(printed("[1, 0].any(|x| 4 / x > 3)").as_deref(), Ok("true"));
}

/// `and_then` on `None` skips `f`; `all` and `any` return their fallthrough values on full and empty lists.
#[test]
fn and_then_all_and_any_fallthrough_branches() {
    for (src, want) in [
        ("Option::None.and_then(|x| Option::Some(1 / x))", "None"),
        ("[5, 6].all(|x| x > 3)", "true"),
        ("[].all(|x| x > 0)", "true"),
        ("[1, 2].any(|x| x > 9)", "false"),
        ("[].any(|x| x > 0)", "false"),
    ] {
        assert_eq!(printed(src).as_deref(), Ok(want), "{src}");
    }
}

/// A list of 1,000 items, built in a loop: `len` recurses past the reference's depth guard, while `skip`,
/// `take`, `last` and `any` walk it with loops.
const LONG: &str = "let mut xs = nil; let mut i = 0; while i < 1000 { xs = cons(i, xs); i = i + 1; } ";

#[test]
fn the_new_methods_walk_a_long_list_with_loops() {
    let src = format!("{LONG}(xs.skip(998), xs.take(900).last(), xs.any(|x| x == 0))");
    assert_eq!(printed(&src).as_deref(), Ok("([1, 0], Some(100), true)"));
}

#[test]
fn a_recursive_walk_of_the_long_list_exceeds_the_depth_guard() {
    let found = printed(&format!("{LONG}xs.len()"));
    assert!(found.as_ref().is_err_and(|e| e.contains("maximum depth of 700")), "{found:?}");
}

// --- The build ---

const LIST: Kind = Kind::Methods(Receiver::List);

#[test]
fn a_library_path_into_another_type_is_refused() {
    let found = refusals("// f\nfn f(xs) { Other::A }\n", LIST);
    assert!(found.iter().any(|e| e.contains("a path to an enum variant")), "{found:?}");
}

#[test]
fn a_library_path_into_option_is_allowed() {
    assert_eq!(refusals("// f\nfn f(xs) { Option::Some(tail(xs)) }\n", LIST), Vec::<String>::new());
}

#[test]
fn a_library_enum_other_than_the_shipped_ones_is_refused() {
    let found = refusals("// E\nenum E { A }\n// f\nfn f(xs) { xs }\n", LIST);
    assert!(found.iter().any(|e| e.contains("another statement")), "{found:?}");
}

#[test]
fn the_shipped_declaration_is_read_apart_from_the_functions() {
    let src = redextape_core::library::sources()[4];
    let file = File::read(src, Kind::Methods(Receiver::Option)).unwrap();
    let names: Vec<&str> = file
        .program
        .block
        .stmts
        .iter()
        .map(|s| match s {
            redextape_core::ast::Stmt::Fn { name, .. } => name.as_str(),
            _ => "not a fn",
        })
        .collect();
    assert_eq!(names, ["unwrap_or", "is_some", "is_none", "and_then"]);
    assert_eq!(file.docs.len(), names.len());
    assert_eq!(file.docs[0].as_deref(), Some("The value, or `d` when there is none."));
}

/// A function that touches `Option` must show it in its type, as `typeck` refuses a method under another
/// `Option` by its type alone: by a path in its body, or through a function it calls.
#[test]
fn a_library_function_must_show_the_types_it_uses() {
    let by_path = refusals("// f\nfn f(xs) { let o = Option::Some(xs); tail(xs) }\n", LIST);
    assert_eq!(by_path, ["`f` uses the library's `Option`, so its type must show it"]);
    let by_call =
        refusals("// f\nfn f(xs) { let o = g(xs); tail(xs) }\n// g\nfn g(xs) { Option::Some(tail(xs)) }\n", LIST);
    assert_eq!(by_call, ["`f` uses the library's `Option`, so its type must show it"]);
}
