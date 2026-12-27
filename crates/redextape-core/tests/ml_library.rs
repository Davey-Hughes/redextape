//! rxML's `List`, `Option` and `String` modules through the public entry points: what their files hold in each currying mode,
//! how a `List.f` name types, resolves and runs, what is refused, and that a program's own names never
//! meet the library's.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::core::Core;
use redextape_core::language::{Currying, Language, Options, ParseFor};
use redextape_core::library::{self, File, Kind, Library};
use redextape_core::value::Value;
use redextape_core::{RunError, Severity, analyze_with, desugar::desugar, run_with, ty};
use std::rc::Rc;

/// Both modes, as `Options`.
fn both_modes() -> [Options; 2] {
    Currying::ALL.map(|currying| Options { currying })
}

const ALL_AT_ONCE: Options = Options { currying: Currying::AllAtOnce };

/// `src`'s value under `options`, which must run.
fn value(options: Options, src: &str) -> Value {
    run_with(Language::Ml, options, src).unwrap_or_else(|e| panic!("{src} ({options:?}): {e:?}"))
}

/// The error messages `src` reports under `options`.
fn errors(options: Options, src: &str) -> Vec<String> {
    analyze_with(Language::Ml, options, src)
        .diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect()
}

fn list_int(items: &[i64]) -> Value {
    items.iter().rev().fold(Value::Nil, |acc, &v| Value::Cons(Rc::new(Value::Int(v)), Rc::new(acc)))
}

/// A list of `items`, which may be lists themselves.
fn list_of(items: Vec<Value>) -> Value {
    items.into_iter().rev().fold(Value::Nil, |acc, v| Value::Cons(Rc::new(v), Rc::new(acc)))
}

/// Every `LetRec` and `LetRecGroup` name in `src`'s Core under `options`.
fn bound_fns(options: Options, src: &str) -> Vec<String> {
    let (program, diags) = Language::Ml.parse_with(src, ParseFor::Run, options);
    assert!(diags.is_empty(), "{src}: {diags:?}");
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

// --- The file ---

/// rxML's library files, read and built in `currying`'s mode.
fn built(currying: Currying) -> Result<Library, Vec<String>> {
    let [list, option, string] = library::sources_of(Language::Ml)[..] else {
        panic!("rxML ships three library files")
    };
    let files = [(list, "List"), (option, "Option"), (string, "String")]
        .into_iter()
        .map(|(src, module)| File::read_in(src, Language::Ml, Options { currying }, Kind::Module(module)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| vec![e])?;
    Library::build(files)
}

#[test]
fn ml_library_builds_clean_in_both_modes() {
    for currying in Currying::ALL {
        assert_eq!(built(currying).err(), None, "{currying:?}");
    }
}

/// The names and `$` aliases, then each scheme as `ty::show` writes it, which tells the modes apart
/// where rxML's own type text, the same in both, would hide a swap.
#[test]
fn each_mode_has_its_own_names_aliases_and_schemes() {
    let names = [
        "length",
        "rev_append",
        "rev",
        "append",
        "concat",
        "map",
        "filter",
        "fold_left",
        "fold_right",
        "exists",
        "for_all",
        "hd",
        "tl",
        "nth",
        "find_opt",
        "nth_opt",
        "combine",
        "split",
        "partition",
        "mapi",
    ]
    .map(|n| ("List", n))
    .into_iter()
    .chain(["map", "bind", "value", "is_none", "is_some", "to_list", "join"].map(|n| ("Option", n)))
    .chain(["length", "cat", "concat", "make"].map(|n| ("String", n)))
    .collect::<Vec<_>>();
    let curried = [
        "(List<t0>) -> Int",
        "(List<t0>) -> (List<t0>) -> List<t0>",
        "(List<t0>) -> List<t0>",
        "(List<t0>) -> (List<t0>) -> List<t0>",
        "(List<List<t0>>) -> List<t0>",
        "((t0) -> t1) -> (List<t0>) -> List<t1>",
        "((t0) -> Bool) -> (List<t0>) -> List<t0>",
        "((t0) -> (t1) -> t0) -> (t0) -> (List<t1>) -> t0",
        "((t0) -> (t1) -> t1) -> (List<t0>) -> (t1) -> t1",
        "((t0) -> Bool) -> (List<t0>) -> Bool",
        "((t0) -> Bool) -> (List<t0>) -> Bool",
        "(List<t0>) -> t0",
        "(List<t0>) -> List<t0>",
        "(List<t0>) -> (Int) -> t0",
        "((t0) -> Bool) -> (List<t0>) -> option<t0>",
        "(List<t0>) -> (Int) -> option<t0>",
        "(List<t0>) -> (List<t1>) -> List<(t0, t1)>",
        "(List<(t0, t1)>) -> (List<t0>, List<t1>)",
        "((t0) -> Bool) -> (List<t0>) -> (List<t0>, List<t0>)",
        "((Int) -> (t0) -> t1) -> (List<t0>) -> List<t1>",
        "((t0) -> t1) -> (option<t0>) -> option<t1>",
        "(option<t0>) -> ((t0) -> option<t1>) -> option<t1>",
        "(t0) -> (option<t0>) -> t0",
        "(option<t0>) -> Bool",
        "(option<t0>) -> Bool",
        "(option<t0>) -> List<t0>",
        "(option<option<t0>>) -> option<t0>",
        "(String) -> Int",
        "(String) -> (String) -> String",
        "(String) -> (List<String>) -> String",
        "(Int) -> (Char) -> String",
    ];
    let all_at_once = [
        "(List<t0>) -> Int",
        "(List<t0>, List<t0>) -> List<t0>",
        "(List<t0>) -> List<t0>",
        "(List<t0>, List<t0>) -> List<t0>",
        "(List<List<t0>>) -> List<t0>",
        "((t0) -> t1, List<t0>) -> List<t1>",
        "((t0) -> Bool, List<t0>) -> List<t0>",
        "((t0, t1) -> t0, t0, List<t1>) -> t0",
        "((t0, t1) -> t1, List<t0>, t1) -> t1",
        "((t0) -> Bool, List<t0>) -> Bool",
        "((t0) -> Bool, List<t0>) -> Bool",
        "(List<t0>) -> t0",
        "(List<t0>) -> List<t0>",
        "(List<t0>, Int) -> t0",
        "((t0) -> Bool, List<t0>) -> option<t0>",
        "(List<t0>, Int) -> option<t0>",
        "(List<t0>, List<t1>) -> List<(t0, t1)>",
        "(List<(t0, t1)>) -> (List<t0>, List<t1>)",
        "((t0) -> Bool, List<t0>) -> (List<t0>, List<t0>)",
        "((Int, t0) -> t1, List<t0>) -> List<t1>",
        "((t0) -> t1, option<t0>) -> option<t1>",
        "(option<t0>, (t0) -> option<t1>) -> option<t1>",
        "(t0, option<t0>) -> t0",
        "(option<t0>) -> Bool",
        "(option<t0>) -> Bool",
        "(option<t0>) -> List<t0>",
        "(option<option<t0>>) -> option<t0>",
        "(String) -> Int",
        "(String, String) -> String",
        "(String, List<String>) -> String",
        "(Int, Char) -> String",
    ];
    for (curried_flag, schemes) in [(true, &curried[..]), (false, &all_at_once[..])] {
        let library = library::of(Language::Ml, curried_flag);
        let got: Vec<(&str, &str, String)> =
            library.functions().iter().map(|f| (f.name.as_str(), f.alias.as_str(), ty::show(&f.scheme.ty))).collect();
        let want: Vec<(&str, String, String)> = names
            .iter()
            .zip(schemes)
            .map(|((m, n), s)| (*n, format!("${}_{n}", m.to_lowercase()), (*s).to_string()))
            .collect();
        let got: Vec<(&str, String, String)> = got.into_iter().map(|(n, a, s)| (n, a.to_string(), s)).collect();
        assert_eq!(got, want, "curried = {curried_flag}");
    }
}

/// The two modes' functions are told apart only by their shapes, so a doc line is the same in both.
#[test]
fn every_function_has_its_doc_line() {
    for curried in [true, false] {
        let library = library::of(Language::Ml, curried);
        let length = library.named("List.length").expect("`List.length` is named");
        assert_eq!(length.doc, "The number of items in the list.");
        assert!(library.functions().iter().all(|f| !f.doc.is_empty() && !f.doc.contains("(*")));
    }
}

#[test]
fn a_library_text_naming_a_library_function_is_refused_by_its_reader() {
    let src = "(* r *)\nlet rec r xs = List.rev xs\n";
    for options in both_modes() {
        let refusal = File::read_in(src, Language::Ml, options, Kind::Module("List")).err();
        assert_eq!(refusal.as_deref(), Some("library code may not name a library function, as `List.rev` does"));
    }
}

/// A field read lexes as the same `.`, and is refused as what it is.
#[test]
fn a_library_text_reading_a_field_is_refused_as_a_field_read() {
    let src = "type p = { x : nat }\n(* x *)\nlet rec x (q : p) = q.x\n";
    for options in both_modes() {
        let refusal = File::read_in(src, Language::Ml, options, Kind::Module("List")).err();
        assert_eq!(refusal.as_deref(), Some("library code may not read a field, as `q.x` does"));
    }
}

#[test]
fn a_library_text_may_not_hold_main() {
    let file = File::read_in("let main = 1\n", Language::Ml, Options::default(), Kind::Module("List")).unwrap();
    let errors = Library::build(vec![file]).err().unwrap_or_default();
    assert!(errors.iter().any(|e| e.contains("ends in an expression")), "{errors:?}");
}

#[test]
fn only_a_module_name_is_named() {
    let library = library::of(Language::Ml, true);
    assert!(library.named("List.map").is_some());
    assert!(library.named("map").is_none());
    // redextape's methods are reached as methods only.
    assert!(library::of(Language::Redextape, false).named("map").is_none());
    assert!(library::of(Language::Redextape, false).named("List.map").is_none());
}

// --- Messages ---

/// Each message is reported once, at the name.
#[test]
fn an_unknown_list_function_names_every_function_the_module_has() {
    let src = "let main = List.mem 1 [1]";
    let want = "unbound variable `List.mem`: rxML's `List` has append, combine, concat, exists, filter, find_opt, \
                fold_left, fold_right, for_all, hd, length, map, mapi, nth, nth_opt, partition, rev, rev_append, \
                split, tl";
    for options in both_modes() {
        assert_eq!(errors(options, src), [want], "{options:?}");
    }
}

#[test]
fn an_unknown_module_names_the_ones_there_are() {
    for options in both_modes() {
        let got = errors(options, "let main = Foo.bar 1");
        assert_eq!(
            got,
            ["unbound module `Foo`: rxML has 3 library modules, `List`, `Option`, `String`"],
            "{options:?}"
        );
    }
}

#[test]
fn a_bare_library_name_stays_unbound() {
    for options in both_modes() {
        assert_eq!(errors(options, "let main = map (fun x -> x) [1]"), ["unbound variable `map`"]);
    }
}

#[test]
fn list_stays_a_built_in_type() {
    let errors = errors(Options::default(), "type list = Nil\nlet main = List.length [1]");
    assert!(errors.iter().any(|e| e == "`list` is a built-in type and cannot be declared"), "{errors:?}");
}

// --- Mode and arity ---

/// A library function applied in parentheses, then to its last argument: curried, `split` must
/// pick the curried library even though nothing else in the program splits.
#[test]
fn a_parenthesized_partial_application_runs_in_both_modes() {
    let src = "let main = (List.map List.rev) [[1; 2]; [3]]";
    for options in both_modes() {
        assert_eq!(value(options, src), list_of(vec![list_int(&[2, 1]), list_int(&[3])]), "{options:?}");
    }
}

/// All at once, a library function given fewer arguments than it takes owes the rest.
#[test]
fn a_partial_library_application_owes_the_rest_all_at_once() {
    let src = "let add a b = a + b let main = let s = List.fold_left add 0 in s [1; 2; 3]";
    assert_eq!(value(ALL_AT_ONCE, src), Value::Int(6));
}

/// rxML assigns nothing, so no call can give back a variable to share, and a `let` of one works at every type.
#[test]
fn a_let_of_a_call_works_at_every_type_in_both_modes() {
    let src = "let main = let rev = List.map List.rev in (rev [[1; 2]], rev [[true]])";
    for options in both_modes() {
        assert_eq!(errors(options, src), Vec::<String>::new(), "{options:?}");
    }
}

#[test]
fn a_program_naming_a_library_function_records_its_mode() {
    for (currying, curried) in [(Currying::Curried, true), (Currying::AllAtOnce, false)] {
        let (program, _) = Language::Ml.parse_with("let main = List.length [1]", ParseFor::Run, Options { currying });
        assert_eq!(program.expect("parses").curried, curried);
    }
}

// --- Values ---

/// A library name as a value is renamed wherever it stands, not only as a callee.
#[test]
fn a_library_function_bound_as_a_value_is_its_dollar_name() {
    let src = "let main = let g = List.length in g [1; 2] + g []";
    for options in both_modes() {
        assert_eq!(bound_fns(options, src), ["$list_length"], "{options:?}");
        assert_eq!(value(options, src), Value::Int(2));
    }
}

#[test]
fn a_program_naming_no_library_function_includes_none() {
    for options in both_modes() {
        assert_eq!(bound_fns(options, "let rec f x = x let main = f 1"), ["f"]);
    }
}

#[test]
fn fold_left_runs_left_to_right() {
    let src = "let main = List.fold_left (fun acc x -> acc * 2 + x) 0 [1; 0; 1; 1]";
    for options in both_modes() {
        assert_eq!(value(options, src), Value::Int(11), "{options:?}");
    }
}

#[test]
fn fold_right_runs_right_to_left() {
    let src = "let main = List.fold_right (fun x acc -> acc * 2 + x) [1; 0; 0] 0";
    for options in both_modes() {
        assert_eq!(value(options, src), Value::Int(1), "{options:?}");
    }
}

/// `hd`, `tl` and a too-short `nth` fault with the builtins' own texts.
#[test]
fn the_faults_are_the_builtins() {
    for (src, want) in [
        ("let main = List.hd []", "head of empty list"),
        ("let main = List.nth [1] 3", "head of empty list"),
        ("let main = List.tl []", "tail of empty list"),
    ] {
        for options in both_modes() {
            let Err(RunError::Runtime(fault)) = run_with(Language::Ml, options, src) else { panic!("{src} ran") };
            assert_eq!(fault.message, want, "{src}");
        }
    }
}

// --- A program's own names ---

/// A user `map` calls `List.map`, and each keeps its own meaning.
#[test]
fn a_users_map_can_call_list_map() {
    let src = "let rec map f xs = match xs with [] -> [] | x :: rest -> f x + 1 :: List.map f rest \
               let main = map (fun n -> n * 2) [1; 2; 3]";
    for options in both_modes() {
        assert_eq!(value(options, src), list_int(&[3, 4, 6]), "{options:?}");
    }
}

#[test]
fn a_constructor_named_list_still_works_beside_the_module() {
    let src = "type box = List of int | Empty let get b = match b with List n -> n | Empty -> 0 \
               let main = get (List 4) + List.length [1; 2]";
    for options in both_modes() {
        assert_eq!(value(options, src), Value::Int(6), "{options:?}");
    }
}

#[test]
fn negative_indices_and_counts_guard_in_list_and_string() {
    for options in both_modes() {
        let nth_err = run_with(Language::Ml, options, "let main = List.nth [1; 2] (-1)");
        assert!(
            matches!(&nth_err, Err(RunError::Runtime(e)) if e.message == "head of empty list"),
            "{options:?}: {nth_err:?}"
        );
        assert_eq!(value(options, "let main = List.nth_opt [1; 2] (-1) = None"), Value::Bool(true), "{options:?}");
        let make_err = run_with(Language::Ml, options, "let main = String.make (-1) 'a'");
        assert!(
            matches!(&make_err, Err(RunError::Runtime(e)) if e.message == "head of empty list"),
            "{options:?}: {make_err:?}"
        );
    }
}
