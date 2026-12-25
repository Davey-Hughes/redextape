//! rxML's record patterns, type abbreviations and `(e : t)`, in both currying modes: what each form means,
//! every refusal with the text it points at, and that an annotation changes no Core. The oracles in
//! `three_way_oracle.rs` hold the demos' values to every backend.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use std::fmt::Write as _;

use redextape_core::desugar::desugar;
use redextape_core::language::{Currying, Language, Options, ParseFor};
use redextape_core::nav::NameIndex;
use redextape_core::typeck::result_type;
use redextape_core::value::MAX_PRINT_NODES;
use redextape_core::{Severity, analyze_with, binder, run_with};

const POINT: &str = "type point = { x : int; y : int }\n";

fn both_modes() -> impl Iterator<Item = Options> {
    Currying::ALL.into_iter().map(|currying| Options { currying })
}

/// `src`'s value and type as rxML spells them, the same in both modes.
fn spelled(src: &str) -> (String, String) {
    let mut seen = both_modes().map(|options| {
        let (program, diags) = Language::Ml.parse_with(src, ParseFor::Run, options);
        assert_eq!(diags, Vec::new(), "{src} ({options:?})");
        let ty = result_type(&program.expect("a program")).unwrap_or_else(|e| panic!("{src} ({options:?}): {e:?}"));
        let value = run_with(Language::Ml, options, src).unwrap_or_else(|e| panic!("{src} ({options:?}): {e:?}"));
        let text = Language::Ml.value_text(&value, &ty, MAX_PRINT_NODES).expect("within the budget");
        (text, Language::Ml.type_text(&ty))
    });
    let first = seen.next().expect("a mode");
    assert!(seen.all(|other| other == first), "the two modes disagree on {src}");
    first
}

/// `spelled`'s value alone.
fn value(src: &str) -> String {
    spelled(src).0
}

/// Every error `src` reports in the mode `options` names, each with the text it points at.
fn errors_in(options: Options, src: &str) -> Vec<(String, String)> {
    let analysis = analyze_with(Language::Ml, options, src);
    let errors: Vec<(String, String)> = analysis
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.message.clone(), src[d.span.start..d.span.end].to_string()))
        .collect();
    assert_eq!(analysis.core.is_none(), !errors.is_empty(), "{src} ({options:?}): {errors:?}");
    errors
}

/// `src` reports `want`, each message with its text, and nothing else, in both modes.
#[track_caller]
fn assert_errors(src: &str, want: &[(&str, &str)]) {
    for options in both_modes() {
        let got = errors_in(options, src);
        let got: Vec<(&str, &str)> = got.iter().map(|(m, a)| (m.as_str(), a.as_str())).collect();
        assert_eq!(got, want, "{src} ({options:?})");
    }
}

/// `src`'s Core as text, ids included.
fn core_of(options: Options, src: &str) -> String {
    let (program, diags) = Language::Ml.parse_with(src, ParseFor::Run, options);
    assert_eq!(diags, Vec::new(), "{src} ({options:?})");
    let program = program.expect("a program");
    assert_eq!(errors_in(options, src), Vec::new(), "{src} ({options:?})");
    format!("{:?}", desugar(&program))
}

/// Navigation reads every program in the default mode.
fn nav_of(src: &str) -> NameIndex {
    binder::nav(Language::Ml, src).expect("within the token cap")
}

/// A record pattern stands in an arm, a `function`, a constructor, a tuple, a list, a `::`, an alternative and
/// another record; in a parameter, bare, annotated, named whole or in more parentheses; and in a `let`.
#[test]
fn a_record_pattern_stands_wherever_a_pattern_does() {
    for (rest, want) in [
        ("let main = match { x = 1; y = 2 } with { x; y } -> x + y * 10", "21"),
        ("let main = match { x = 1; y = 2 } with { y = b; x = a } -> a + b * 10", "21"),
        ("let main = (function { x = 1; y } -> y | { x; _ } -> x) { x = 1; y = 7 }", "7"),
        ("type r = Yes of point | No\nlet main = match Yes { x = 1; y = 2 } with Yes { x; y } -> x + y | No -> 0", "3"),
        ("let main = match ({ x = 1; y = 2 }, 3) with ({ x; _ }, z) -> x + z", "4"),
        ("let main = match [{ x = 4; y = 2 }] with [{ x; _ }] -> x | _ -> 0", "4"),
        ("let main = match [{ x = 4; y = 2 }] with { y; _ } :: _ -> y | [] -> 0", "2"),
        ("let main = match { x = 4; y = 2 } with { x = 0; y = n } | { x = n; _ } -> n", "4"),
        ("let main = match { x = 4; y = 2 } with { x; _ } as p -> x + p.y", "6"),
        ("let main = match { x = 4; y = 2 } with { x = 1 | 4 as n; y = (m) } when m > 1 -> n | _ -> 0", "4"),
        ("let f { x; y } = x - y\nlet main = f { x = 3; y = 1 }", "2"),
        ("let f ({ x; y } : point) = x - y\nlet main = f { x = 3; y = 1 }", "2"),
        ("let f ({ x; _ } as p) = x - p.y\nlet main = f { x = 3; y = 1 }", "2"),
        ("let f ({ x; _ } as p : point) = x - p.y\nlet main = f { x = 3; y = 1 }", "2"),
        ("let f (({ x; y })) = x - y\nlet main = f { x = 3; y = 1 }", "2"),
        ("let f (a, { x; _ }) = a + x\nlet main = f (1, { x = 3; y = 1 })", "4"),
        ("let rec f { x; y } = if x = 0 then y else f { x = x - 1; y = y + 2 }\nlet main = f { x = 3; y = 1 }", "7"),
        ("let rec f p = g p\nand g { x; _ } = x\nlet main = f { x = 3; y = 1 }", "3"),
        ("let main = (fun { x; _ } { y; _ } -> x + y) { x = 3; y = 1 } { x = 5; y = 4 }", "7"),
        ("let { x; y } = { x = 1; y = 2 }\nlet main = x + y", "3"),
        ("let main = let { x; y } = { x = 1; y = 2 } in x + y", "3"),
        ("let main = let ({ x; y }) = { x = 1; y = 2 } in x + y", "3"),
        ("let main = let ({ x; _ } as p) = { x = 1; y = 2 } in x + p.y", "3"),
        ("let main = let (a, { x; y }) = (1, { x = 1; y = 2 }) in a + x + y", "4"),
    ] {
        assert_eq!(value(&format!("{POINT}{rest}")), want, "{rest}");
    }
}

/// A field belongs to one record type, so the pattern alone types what it matches.
#[test]
fn a_record_pattern_gives_the_type() {
    let src = format!("{POINT}let f = fun {{ x; _ }} -> x\nlet main = f true");
    for options in both_modes() {
        let [(message, _)] = &errors_in(options, &src)[..] else { panic!("one error: {src}") };
        assert_eq!(message, "type mismatch: expected `point`, found `bool`", "{options:?}");
    }
    let src = "type 'a box = { value : 'a }\nlet unbox { value } = value\nlet main = (unbox { value = 1 }, unbox { value = 'c' })";
    assert_eq!(spelled(src), ("(1, 'c')".to_string(), "int * char".to_string()));
}

/// Fields not written match anything, however the pattern ends.
#[test]
fn left_out_fields_are_ignored() {
    for pattern in ["{ x }", "{ x; }", "{ x; _ }", "{ x; _; }", "{ x = x }"] {
        for program in [
            format!("let f {pattern} = x\nlet main = f {{ x = 5; y = 6 }}"),
            format!("let main = let {pattern} = {{ x = 5; y = 6 }} in x"),
            format!("let main = match {{ x = 5; y = 6 }} with {pattern} -> x"),
        ] {
            assert_eq!(value(&format!("{POINT}{program}")), "5", "{program}");
        }
    }
}

#[test]
fn each_refused_record_pattern_is_reported_where_it_is_written() {
    let least = "a record pattern needs at least one field";
    let annotated = "a pattern cannot be annotated";
    let twice = "field `x` is given twice";
    for (rest, want) in [
        ("let f {} = 1", &[(least, "{}")][..]),
        ("let f { _ } = 1", &[(least, "{ _ }")]),
        ("let f { _; } = 1", &[(least, "{ _; }")]),
        ("let f { _; x } = 1", &[("expected `}`, found `x`", "x")]),
        ("let f { x; _; y } = 1", &[("expected `}`, found `y`", "y")]),
        ("let f { x : int } = 1", &[(annotated, ":")]),
        ("let f { x : int; y } = 1", &[(annotated, ":")]),
        ("let f { x = a : int } = 1", &[(annotated, ":")]),
        ("let { x } : point = { x = 1; y = 2 }", &[(annotated, ":")]),
        ("let f { x y } = 1", &[("expected `;` or `}`, found `y`", "y")]),
        ("let f { 1 } = 1", &[("expected a field name, found `1`", "1")]),
        ("let f { x; z } = 1", &[("unbound record field `z`", "z")]),
        ("let f { z; w } = 1", &[("unbound record field `z`", "z"), ("unbound record field `w`", "w")]),
        ("type q = { z : int }\nlet f { x; z } = 1", &[("`point` has no field `z`", "z")]),
        ("let f { x = a; x = b } = a + b", &[(twice, "x")]),
        ("let f { x; x } = 1", &[(twice, "x")]),
        ("let f { x = a; x = a } = 1", &[(twice, "x")]),
        ("let f { x; x = (a, x) } = 1", &[(twice, "x")]),
        ("let f { x = a; y = b; x = b } = 1", &[(twice, "x")]),
        ("let f { x = a; x = b; y = b } = 1", &[(twice, "x")]),
        ("let f { x = a; x; y = x } = 1", &[(twice, "x")]),
        ("let f p = match p with { x; x } | { x; _ } -> x", &[(twice, "x")]),
        ("let f { x; y = x } = 1", &[("the name `x` is bound more than once in this pattern", "x")]),
        (
            "let p = { x = 1; y = 2 }\nlet { x = 0; _ } = p",
            &[("refutable pattern in `let`: `{ x = 1; y = _ }` is not covered", "{ x = 0; _ }")],
        ),
        ("let f { x = 0; _ } = 1", &[("non-exhaustive match: `{ x = 1; y = _ }` is not covered", "{ x = 0; _ }")]),
        ("let p = { x = 1; y = 2 }\nlet { x } as q = p", &[("expected `=`, found `as`", "as")]),
        ("let p = { x = 1; y = 2 }\nlet rec { x } = p", &[("expected a name, found `{`", "{")]),
        ("let f 0 = 1", &[("a parameter is a name, `_`, or a tuple or record pattern", "0")]),
        ("let (x) = 1", &[("only a name, a tuple or a record pattern can stand here", "x")]),
    ] {
        assert_errors(&format!("{POINT}{rest}\nlet main = 0"), want);
    }
}

/// The pattern's type is written nowhere, so the caret on its `{` is on no name, the one after a space
/// included, while each label and each binding is.
#[test]
fn a_record_patterns_brace_names_nothing() {
    let src = format!("{POINT}let f {{ x = a; y }} = a + y\nlet main = let {{ x }} = {{ x = 1; y = 2 }} in x");
    let nav = nav_of(&src);
    for brace in [src.find("{ x = a").unwrap(), src.find("{ x } =").unwrap()] {
        assert_eq!(nav.at(brace), None, "the `{{` at {brace}");
    }
    let label = src.find("x = a").unwrap();
    let (at, _) = nav.at(label).expect("the label is a name");
    let def = nav.get(nav.definition_of(at).expect("defined")).expect("an occurrence");
    assert_eq!(def.span.start, src.find("x : int").unwrap(), "the label is `point`'s `x`");
    // A shorthand field is the variable it binds.
    let bound = src.find("y } =").unwrap();
    let (at, _) = nav.at(bound).expect("the binding is a name");
    let read = src.find("a + y").unwrap() + "a + ".len();
    assert_eq!(nav.references_to(at).map(|o| o.span.start).collect::<Vec<_>>(), [read]);
}

/// An abbreviation stands for its type wherever a type is written, and results and errors show that type.
#[test]
fn an_abbreviation_is_the_type_it_stands_for() {
    for (src, value, ty) in [
        ("type pair = int * int\nlet p : pair = (1, 2)\nlet main = p", "(1, 2)", "int * int"),
        ("type pair = int * int\nlet main = ([(1, 2)] : pair list)", "[(1, 2)]", "(int * int) list"),
        ("type pair = int * int\ntype t = A of pair\nlet main = A (1, 2)", "A (1, 2)", "t"),
        (
            "type pair = int * int\ntype t = A of pair\nlet main = let p = (1, 2) in match A p with A (a, b) -> a + b",
            "3",
            "int",
        ),
        (
            "type pair = int * int\ntype t = A of pair * int\nlet main = match A ((1, 2), 3) with A ((a, _), c) -> a + c",
            "4",
            "int",
        ),
        (
            "type name = string\ntype r = { n : name; w : pair } and pair = name * int\nlet main = { n = \"a\"; w = (\"b\", 1) }",
            "{ n = \"a\"; w = (\"b\", 1) }",
            "r",
        ),
        (
            "type ('a, 'b) either = L of 'a | R of 'b\ntype e = (int, bool) either\nlet f (x : e) = x\nlet main = f (R true)",
            "R true",
            "(int, bool) either",
        ),
        (
            "type 'a box = { value : 'a }\ntype b = int box\nlet f (b : b) = b.value\nlet main = f { value = 3 }",
            "3",
            "int",
        ),
        ("type a = b and b = c and c = int\nlet main = (3 : a)", "3", "int"),
        ("type pair = (int * int)\nlet main = ((1, 2) : pair)", "(1, 2)", "int * int"),
        ("type t = int type u = t list let main = ([1] : u)", "[1]", "int list"),
    ] {
        assert_eq!(spelled(src), (value.to_string(), ty.to_string()), "{src}");
    }
    assert_errors(
        "type pair = int * int\nlet main = (true : pair)",
        &[("type mismatch: expected `int * int`, found `bool`", "true")],
    );
}

/// All at once, an abbreviated arrow is one in parentheses, `int -> (int -> int)`: a function of one argument
/// that returns one, where `int -> int -> int` is a function of two.
#[test]
fn an_abbreviated_arrow_counts_as_one_in_parentheses() {
    let unop = "type unop = int -> int\n";
    assert_eq!(value(&format!("{unop}let add : int -> unop = fun a -> fun b -> a + b\nlet main = (add 1) 2")), "3");
    let two = format!("{unop}let add : int -> unop = fun a b -> a + b\nlet main = 0");
    let all_at_once = errors_in(Options { currying: Currying::AllAtOnce }, &two);
    assert!(matches!(&all_at_once[..], [(_, at)] if at == "fun a b -> a + b"), "{all_at_once:?}");
    assert_eq!(errors_in(Options { currying: Currying::Curried }, &two), Vec::new());
    assert_eq!(value("type op = int -> int -> int\nlet add : op = fun a b -> a + b\nlet main = add 1 2"), "3");
}

/// A program's own `option` hides the library's type and both its constructors, as one of its variants does.
#[test]
fn an_abbreviation_may_hide_the_librarys_option() {
    assert_eq!(value("type option = int\nlet main = (3 : option) + 1"), "4");
    let src = "type option = int\nlet main = None";
    assert_errors(src, &[("unbound constructor `None`", "None")]);
    let src = "type option = int\nlet main = Option.value 0";
    assert_errors(
        src,
        &[(
            "`Option.value` uses the library's `option`, and this program declares a different `option`",
            "Option.value",
        )],
    );
}

/// The program's own `option` takes the library's place above its declaration too, so a `Some` there is a
/// constructor its type lacks, whatever kind of type it is.
#[test]
fn a_constructor_above_a_type_that_hides_its_own_is_refused_where_it_stands() {
    let lacks = "`option` has no variant `Some`";
    for decl in ["type option = Z", "type option = int", "type option = { v : int }"] {
        for used in ["let a = Some 3", "let f o = match o with Some x -> x | _ -> 0"] {
            assert_errors(&format!("{used}\n{decl}\nlet main = 0"), &[(lacks, "Some")]);
        }
    }
}

#[test]
fn each_refused_abbreviation_is_reported_once_where_it_is_written() {
    let no_params = "a type abbreviation takes no type parameters";
    let hole = "a type abbreviation must be written out in full: `_` is not allowed here";
    for (decl, want) in [
        ("type 'a pair = 'a * 'a", (no_params, "'a")),
        ("type ('a, 'b) pair = 'a * 'b", (no_params, "'a")),
        ("type 'a pair = _ * 'a", (no_params, "'a")),
        // What a refused target names is neither looked up nor a step of a cycle.
        ("type 'a t = foo * 'a", (no_params, "'a")),
        ("type 'a t = 'a t", (no_params, "'a")),
        ("type pair = _ list", (hole, "_")),
        ("type pair = _", (hole, "_")),
        ("type a = b list and b = a", ("the type abbreviation `a` stands for itself: `a` → `b` → `a`", "a")),
        ("type pair = pair", ("the type abbreviation `pair` stands for itself: `pair` → `pair`", "pair")),
        (
            "type option = int option",
            ("the type abbreviation `option` stands for itself: `option` → `option`", "option"),
        ),
        ("type c = a and b = a list and a = b", ("the type abbreviation `b` stands for itself: `b` → `a` → `b`", "b")),
        (
            "type a = b and b = a * c and c = d and d = c * b",
            ("the type abbreviation `a` stands for itself: `a` → `b` → `a`", "a"),
        ),
        ("type t = foo", ("unbound type constructor `foo`", "foo")),
        ("type t = 'a", ("the type variable `'a` is unbound in this type declaration", "'a")),
        ("type t = int and t = nat", ("the type `t` is declared twice", "t")),
        ("type t = A type t = nat", ("the type `t` is declared twice", "t")),
        ("type int = nat", ("`int` is a built-in type and cannot be declared", "int")),
        ("type t = int | A", ("expected the end of a type declaration, found `|`", "|")),
        ("type t = of int", ("expected a type or a constructor, found `of`", "of")),
        ("type t =", ("expected a type or a constructor, found `let`", "let")),
        ("type t = 3", ("expected a type or a constructor, found `3`", "3")),
        ("type t = * int", ("expected a type or a constructor, found `*`", "*")),
        // Only a constructor can follow a `|`, and an abbreviation takes no parameters.
        ("type t = | 3", ("expected a constructor, found `3`", "3")),
        ("type t = A | 3", ("expected a constructor, found `3`", "3")),
        ("type 'a t = 3", ("expected a constructor, found `3`", "3")),
    ] {
        assert_errors(&format!("{decl}\nlet main = 0"), &[want]);
    }
    // A refused abbreviation still names a type, so its uses are no errors of their own.
    for decl in ["type 'a p = 'a * 'a", "type p = _ list", "type p = q and q = p"] {
        let src = format!("{decl}\ntype r = {{ v : p }}\nlet f (x : p list) = (x : _)\nlet main = 0");
        for options in both_modes() {
            assert_eq!(errors_in(options, &src).len(), 1, "{src} ({options:?})");
        }
    }
}

/// A long cycle's message names the first eight and stops.
#[test]
fn a_long_cycle_is_named_in_part() {
    let mut src = String::from("type t0 = t1");
    for i in 1..20 {
        write!(src, " and t{i} = t{}", (i + 1) % 20).unwrap();
    }
    let path = (0..8).map(|i| format!("`t{i}`")).collect::<Vec<_>>().join(" → ");
    let message = format!("the type abbreviation `t0` stands for itself: {path} → …");
    assert_errors(&format!("{src}\nlet main = 0"), &[(&message, "t0")]);
}

#[test]
fn a_group_reads_in_any_order() {
    let a2 = "type row = cell list and cell = int * bool\n\
              let rec total (r : row) = match r with [] -> 0 | (n, true) :: t -> n + total t | _ :: t -> total t\n\
              let main = total [(4, true); (5, false); (6, true)]";
    assert_eq!(value(a2), "10");
    let src = "type t = { v : a } and a = b list and u = U of a and b = c * c and c = int\n\
               let main = ({ v = [(1, 2)] }, U [(3, 4)])";
    assert_eq!(spelled(src), ("({ v = [(1, 2)] }, U [(3, 4)])".to_string(), "t * u".to_string()));
}

/// The program's own `option` hides the library's, but an abbreviation stands only for the types above it, so one
/// that names an `option` declared further down as an abbreviation names no type.
#[test]
fn an_abbreviation_names_no_abbreviation_below_it() {
    let unknown = ("unknown type `option`", "option");
    for (src, want) in [
        ("type v = option type option = nat", &[unknown][..]),
        ("type v = nat option type option = nat", &[unknown]),
        ("type v = option list type option = nat", &[unknown]),
        ("type v = option type w = v type option = nat", &[unknown]),
        ("type v = option and w = v type option = nat", &[unknown]),
        ("type v = option * option type option = nat", &[unknown, unknown]),
        ("type a = option type option = a", &[unknown]),
        ("type a = option type option = a list", &[unknown]),
        // Every use shares the part that names no type, so two that disagree about it are an error too.
        (
            "type v = option list type option = nat let a : v = [1] let b : v = [true]",
            &[unknown, ("type mismatch: expected `{integer}`, found `bool`", "[true]")],
        ),
        // Fields and annotations are read after every abbreviation, and a variant's or a record's name is known
        // to all of them.
        ("type r = { x : option } type option = nat", &[]),
        ("type t = A of option type option = nat", &[]),
        ("type v = option type option = Z", &[]),
        ("type v = option type option = { x : nat }", &[]),
        ("type v = nat option type option = Z", &[("`option` takes no type arguments", "option")]),
    ] {
        assert_errors(&format!("{src} let main = 0"), want);
    }
}

/// A variant or a record may hold itself through an abbreviation: its constructor or its fields stand
/// between the two.
#[test]
fn only_abbreviations_make_a_cycle() {
    let a3 = "type tree = Node of int * kids and kids = tree list\n\
              let rec sum t = match t with Node (v, ks) -> v + sums ks\n\
              and sums (ks : kids) = match ks with [] -> 0 | k :: r -> sum k + sums r\n\
              let main = sum (Node (1, [Node (2, []); Node (4, [])]))";
    assert_eq!(value(a3), "7");
    let src = "type rows = row list and row = { v : int; next : rows }\n\
               let main = { v = 1; next = [{ v = 2; next = [] }] }";
    assert_eq!(value(src), "{ v = 1; next = [{ v = 2; next = [] }] }");
}

/// `type t0 = base * base type t1 = t0 * t0 … type t{last} = …`.
fn doublings(base: &str, last: usize) -> String {
    (1..=last).fold(format!("type t0 = {base} * {base}\n"), |mut src, i| {
        writeln!(src, "type t{i} = t{0} * t{0}", i - 1).unwrap();
        src
    })
}

/// What an abbreviation stands for is bounded before anything copies it, by its nodes, by its depth and by what
/// every use copies between them, each reported once.
#[test]
fn abbreviations_are_priced() {
    let too_large = "the type abbreviation `t13` exceeds the type expansion limit";
    assert_errors(&format!("{}let main = 0", doublings("int", 20)), &[(too_large, "t13")]);
    // In a group the order written does not matter.
    let group =
        (1..=20).fold("type t0 = int * int".to_string(), |src, i| format!("t{i} = t{0} * t{0} and {src}", i - 1));
    let group = format!("type {}\nlet main = 0", group.replace("and type t0", "and t0"));
    assert_errors(&group, &[(too_large, "t13")]);

    let chain =
        (1..400).fold("type t0 = int list\n".to_string(), |src, i| format!("{src}type t{i} = t{} list\n", i - 1));
    for options in both_modes() {
        let errors = errors_in(options, &format!("{chain}let main = 0"));
        let [(message, _)] = &errors[..] else { panic!("one error: {errors:?}") };
        assert_eq!(message, "type nested too deeply", "{options:?}");
    }

    let long = "a_record_type_whose_name_has_forty_chars";
    assert_eq!(long.len(), 40);
    let wide = format!("type {long} = {{ v : int }}\n{}let main = 0", doublings(long, 12));
    assert_errors(&wide, &[]);
    assert_errors(&format!("{}let f (x : t11) = 1\nlet main = 0", doublings("int", 11)), &[]);

    // Each use of `t12` copies 16,383 nodes, in a field, a variant or an annotation alike.
    for uses in [
        (0..40).map(|i| format!("let f{i} (x : t12) = {i}\n")).collect::<String>(),
        format!("type r = {{ {} }}\n", (0..40).map(|i| format!("v{i} : t12; ")).collect::<String>()),
        format!("type v = {}\n", (0..40).map(|i| format!("V{i} of t12 ")).collect::<Vec<_>>().join("| ")),
        format!("let main = [{}]\n;;\n", "(1 : t12); ".repeat(40)),
    ] {
        let src = format!("{}{uses}", doublings("int", 12));
        let src = if uses.contains("let main") { src } else { format!("{src}let main = 0") };
        assert_errors(&src, &[("the type abbreviation `t12` exceeds the type expansion limit", "t12")]);
    }
}

/// Written deeper than a type may nest only once its abbreviation is read through.
#[test]
fn a_use_costs_its_abbreviations_depth() {
    let deep = format!("type t = int{}\n", " list".repeat(290));
    assert_errors(&format!("{deep}let f (x : t list) = 0\nlet main = 0"), &[]);
    for (rest, at) in [
        (format!("let f (x : t{}) = 0", " list".repeat(20)), "list"),
        (format!("let main = ([] : t{})", " list".repeat(20)), "list"),
        (format!("type u = {{ v : t{} }}", " list".repeat(20)), "t list"),
        (format!("type u = U of int * t{}", " list".repeat(20)), "t list"),
        (format!("type u = t{}", " list".repeat(20)), "t list"),
    ] {
        let src = format!("{deep}{rest}{}", if rest.starts_with("let main") { "" } else { "\nlet main = 0" });
        for options in both_modes() {
            let errors = errors_in(options, &src);
            let [(message, text)] = &errors[..] else { panic!("one error: {rest}: {errors:?}") };
            assert_eq!(message, "type nested too deeply", "{rest}");
            assert!(text.starts_with(at), "{rest}: {text}");
        }
    }
}

/// A group of 12,000 abbreviations, each standing for the next, resolves on a small stack, written first to last
/// or last to first.
#[test]
fn a_long_group_takes_no_stack() {
    let names: Vec<String> = (0..12_000).map(|i| format!("t{i} = t{}", i + 1)).chain(["t12000 = int".into()]).collect();
    let reversed: Vec<String> = names.iter().rev().cloned().collect();
    std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || {
            for group in [names, reversed] {
                let src = format!("type {}\nlet main = (3 : t0)", group.join(" and "));
                assert_errors(&src, &[]);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn an_annotated_expression_is_its_operand() {
    for (src, value, ty) in [
        ("let main = (3 : nat)", "3", "nat"),
        ("let main = (1, 2 : _ * nat)", "(1, 2)", "int * nat"),
        ("let main = ((1, 2) : _)", "(1, 2)", "int * int"),
        ("let main = (([] : _ list) : nat list)", "[]", "nat list"),
        ("let main = (1 : nat) + 2", "3", "nat"),
        ("let main = -(3 : int) + 1", "-2", "int"),
        ("let main = not (true : bool)", "false", "bool"),
        ("let main = (if true then 1 else 2 : nat)", "1", "nat"),
        ("let main = (let x = 1 in x + 1 : nat)", "2", "nat"),
        ("let main = (match [1] with x :: _ -> x | [] -> 0 : nat)", "1", "nat"),
        ("let main = ((fun x -> x + 1 : nat -> nat) 2 : nat)", "3", "nat"),
        ("type p = { x : int }\nlet main = ({ x = 1 } : p).x", "1", "int"),
        ("type r = R of int * nat\nlet main = R ((1 : int), (2 : _))", "R (1, 2)", "r"),
        ("let main = Some (1 : nat)", "Some 1", "nat option"),
        ("let main = [(1 : nat); 2]", "[1; 2]", "nat list"),
    ] {
        assert_eq!(spelled(src), (value.to_string(), ty.to_string()), "{src}");
    }
}

#[test]
fn each_refused_annotation_is_reported_where_it_is_written() {
    for (src, want) in [
        ("let main = (true : int)", ("type mismatch: expected `int`, found `bool`", "true")),
        ("let main = (1, true : int * int)", ("type mismatch: expected `int`, found `bool`", "1, true")),
        ("let main = ((1), true : int * int)", ("type mismatch: expected `int`, found `bool`", "(1), true")),
        ("let main = ((1, true) : int * int)", ("type mismatch: expected `int`, found `bool`", "(1, true)")),
        ("let main = -(3 : nat)", ("expected `int`, found `nat`", "(3 : nat)")),
        ("let main = [1 : int]", ("expected `;` or `]`, found `:`", ":")),
        ("type p = { x : int }\nlet main = { x = 1 : int }", ("expected `;` or `}`, found `:`", ":")),
        ("let main = (1 : int, 2)", ("a tuple is written in parentheses, `(a, b)`", ",")),
        ("let main = (1 : 'a)", ("the type variable `'a` can only be written in a type declaration", "'a")),
        ("let main = (1 : float)", ("unbound type constructor `float`", "float")),
        (
            "type r = Rect of int * int\nlet main = Rect (2, 5 : int * int)",
            ("the constructor `Rect` takes 2 arguments, but is given 1", "Rect (2, 5 : int * int)"),
        ),
        (
            "type r = Rect of int * int\nlet main = Rect ((2, 5) : int * int)",
            ("the constructor `Rect` takes 2 arguments, but is given 1", "Rect ((2, 5) : int * int)"),
        ),
    ] {
        assert_errors(src, &[want]);
    }
}

/// Two members whose only calls to each other are annotated are still one recursive group.
#[test]
fn a_recursive_group_is_found_through_annotations() {
    let src = "let rec even n = (if n = 0 then true else odd (n - 1) : bool)\n\
               and odd n = (if n = 0 then false else even (n - 1) : bool)\n\
               let main = (even 4, odd 4)";
    assert_eq!(value(src), "(true, false)");
}

/// A name read only inside an annotation is read, in an arm that never runs too.
#[test]
fn a_name_read_only_inside_an_annotation_is_used() {
    let src = "let f x y = match x with n -> n + 1 | m -> (y + m : int)\nlet main = f 1 2";
    assert_eq!(value(src), "2");
    for options in both_modes() {
        let analysis = analyze_with(Language::Ml, options, src);
        let messages: Vec<&str> = analysis.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, ["unreachable pattern"], "{options:?}");
    }
}

/// `annotated` lowers to the very Core `plain` does, ids included, so no backend can tell them apart.
#[test]
fn an_annotation_changes_no_core() {
    let add = "let add x y = x + y\n";
    let nat = "let half (n : nat) = ";
    for (annotated, plain) in [
        ("let x = (3 : int)\nlet main = x".to_string(), "let x = 3\nlet main = x".to_string()),
        ("let x = -(3 : int)\nlet main = x".into(), "let x = -3\nlet main = x".into()),
        ("let main = -((3 : int) : _)".into(), "let main = -3".into()),
        (
            format!("{nat}let q = n / (2 : nat) in q\nlet main = half 5"),
            format!("{nat}let q = n / 2 in q\nlet main = half 5"),
        ),
        (
            format!("{nat}let q = (n mod ((2 : nat) : _) : nat) in q\nlet main = half 5"),
            format!("{nat}let q = n mod 2 in q\nlet main = half 5"),
        ),
        (format!("{add}let g = add (1 : int)\nlet main = g 2"), format!("{add}let g = add 1\nlet main = g 2")),
        (format!("{add}let g = (add 1 : int -> int)\nlet main = g 2"), format!("{add}let g = add 1\nlet main = g 2")),
        ("let xs = ((1 : _) :: [] : int list)\nlet main = xs".into(), "let xs = 1 :: []\nlet main = xs".into()),
        (
            "let f x = (if x > (0 : int) then (let y = x in y : int) else (match x with _ -> 1 : int) : int)\nlet main = f 2".into(),
            "let f x = if x > 0 then (let y = x in y) else (match x with _ -> 1)\nlet main = f 2".into(),
        ),
        ("let t = (1, true : int * bool)\nlet main = t".into(), "let t = (1, true)\nlet main = t".into()),
    ] {
        for options in both_modes() {
            assert_eq!(core_of(options, &annotated), core_of(options, &plain), "{annotated} ({options:?})");
        }
    }
    // Only all at once does a name in parentheses take both of a builtin's arguments.
    let all_at_once = Options { currying: Currying::AllAtOnce };
    let binds = |cons: &str| format!("let f n = let xs = {cons} n [] in n\nlet main = f 1");
    assert_eq!(core_of(all_at_once, &binds("(cons : _)")), core_of(all_at_once, &binds("(cons)")));
}

/// All at once, an annotated function owes what it owed: a partial application of its name is a closure over the
/// rest. Applied where it stands, it takes every argument at once, as a name in parentheses does.
#[test]
fn an_annotated_function_keeps_its_arity() {
    let add = "let add x y = x + y\n";
    for g in ["(add : int -> int -> int)", "((add : _) : int -> int -> int)", "(fun x y -> x + y : _)", "(add : _)"] {
        assert_eq!(value(&format!("{add}let g = {g}\nlet h = g 1\nlet main = h 2")), "3", "{g}");
    }
    assert_eq!(value(&format!("{add}let h = (add 1 : int -> int)\nlet main = h 2")), "3");
    let all_at_once = Options { currying: Currying::AllAtOnce };
    for callee in ["(add : int -> int -> int)", "(add)"] {
        let src = format!("{add}let main = {callee} 1");
        assert_eq!(
            errors_in(all_at_once, &src),
            [("this function takes 2 argument(s) but 1 were supplied".to_string(), format!("{callee} 1"))]
        );
        assert_eq!(errors_in(Options { currying: Currying::Curried }, &src), Vec::new());
    }
}

/// Each new form nested as deep as the parser lets it is refused by name or runs through every pass.
#[test]
fn the_new_forms_nest_to_the_parsers_limit() {
    let nest = |open: &str, seed: &str, close: &str, n: usize| format!("{}{seed}{}", open.repeat(n), close.repeat(n));
    let deep = "type d = { inner : d list }\n";
    let add = "let add x y = x + y\n";
    for (before, open, seed, close, after) in [
        ("let main = ", "(", "1", " : int)", ""),
        (&format!("{add}let main = "), "add 1 (", "1", " : int)", ""),
        (&format!("{add}let main = "), "((add 1 : _) (", "1", ") : _)", ""),
        ("let main = ", "(let x = 1 in ", "x", " : int)", ""),
        ("let main = ", "(if true then 0 else ", "1", " : int)", ""),
        ("let main = ", "(match 1 with _ -> ", "1", " : int)", ""),
        (&format!("{deep}let main = match {{ inner = [] }} with "), "{ inner = [", "_", "] }", " -> 1 | _ -> 0"),
    ] {
        for options in both_modes() {
            let mut ran = 0;
            for n in [1, 40, 60, 70, 74, 75, 98, 99, 100, 140, 147, 148, 149, 150, 151, 299, 300, 400] {
                let src = format!("{before}{}{after}", nest(open, seed, close, n));
                let analysis = analyze_with(Language::Ml, options, &src);
                if analysis.core.is_some() {
                    ran = n;
                    let _ = run_with(Language::Ml, options, &src);
                    nav_of(&src);
                } else {
                    assert!(
                        analysis
                            .diagnostics
                            .iter()
                            .any(|d| d.message.contains("nested too deeply")
                                || d.message == "pattern too large to check"),
                        "{open}…{close} × {n} ({options:?}): {:?}",
                        analysis.diagnostics
                    );
                }
            }
            assert!(ran > 0, "{open}…{close} never ran ({options:?})");
        }
    }
}
