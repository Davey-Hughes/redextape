//! rxML's built-in `option`, the `Option` and `String` modules, the pipes `|>` and `@@` and `as`
//! patterns through the public entry points: which programs run and what they give, what each refuses
//! and with which words, how a pipe resolves in each currying mode, and what hover and navigation say.
//! The oracles in `three_way_oracle.rs` hold the values to every backend; this file holds the spelling.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::desugar::desugar;
use redextape_core::language::{Currying, Language, Options, ParseFor};
use redextape_core::tm::lower_program;
use redextape_core::typeck::result_type;
use redextape_core::value::MAX_PRINT_NODES;
use redextape_core::{Severity, analyze_with, binder, hover, run_with};

/// Both modes, as `Options`.
fn both_modes() -> [Options; 2] {
    Currying::ALL.map(|currying| Options { currying })
}

const ALL_AT_ONCE: Options = Options { currying: Currying::AllAtOnce };

/// The program's type and value as the rxML front-end spells them, the same in both modes.
fn spelled(src: &str) -> (String, String) {
    let mut seen = Vec::new();
    for options in both_modes() {
        let (program, diags) = Language::Ml.parse_with(src, ParseFor::Run, options);
        assert_eq!(diags, Vec::new(), "{src}");
        let ty = result_type(&program.expect("a program")).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        let value = run_with(Language::Ml, options, src).unwrap_or_else(|e| panic!("{src} ({options:?}): {e:?}"));
        let text = Language::Ml.value_text(&value, &ty, MAX_PRINT_NODES).expect("within the budget");
        seen.push((Language::Ml.type_text(&ty), text));
    }
    assert_eq!(seen[0], seen[1], "the two modes disagree on {src}");
    seen.remove(0)
}

/// The value `src` gives, as rxML spells it, in both modes.
fn value(src: &str) -> String {
    spelled(src).1
}

/// The diagnostics of `severity` that `src` reports under `options`, each with the text it points at.
fn reported(options: Options, src: &str, severity: Severity) -> Vec<(String, String)> {
    analyze_with(Language::Ml, options, src)
        .diagnostics
        .into_iter()
        .filter(|d| d.severity == severity)
        .map(|d| (d.message, src[d.span.start..d.span.end].to_string()))
        .collect()
}

/// The error diagnostics `src` reports, the same in both modes.
fn errors(src: &str) -> Vec<(String, String)> {
    let [curried, all] = both_modes().map(|options| reported(options, src, Severity::Error));
    assert_eq!(curried, all, "the two modes disagree on {src}");
    curried
}

/// Hover at the `nth` (from 0) `needle` in `src`, as its title then each line.
fn hover_at(src: &str, needle: &str, nth: usize) -> Option<String> {
    let offset = src.match_indices(needle).nth(nth).expect("needle in src").0;
    let nav = binder::nav(Language::Ml, src);
    let answer = hover::source(Language::Ml, src, offset, nav.as_ref())?;
    Some(std::iter::once(answer.title).chain(answer.lines).collect::<Vec<_>>().join("\n"))
}

const OWN_OPTION: &str = "type 'a option = None | Some of 'a\n";
const SWAPPED_OPTION: &str = "type 'a option = Some of 'a | None\n";

// --- The built-in `option` ---

#[test]
fn option_and_its_constructors_need_no_declaration() {
    assert_eq!(spelled("let main = Some 3"), ("int option".to_string(), "Some 3".to_string()));
    assert_eq!(
        spelled("let main = [None; Some true]"),
        ("bool option list".to_string(), "[None; Some true]".to_string())
    );
    assert_eq!(value("let f (o : nat option) = match o with None -> 0 | Some n -> n\nlet main = f (Some 4)"), "4");
}

#[test]
fn option_value_runs_with_no_declaration_and_with_the_same_one() {
    for decl in ["", OWN_OPTION] {
        assert_eq!(value(&format!("{decl}let main = Option.value 0 (Some 3)")), "3", "{decl:?}");
    }
}

/// A program's own `option` of another shape may stand, but the library's functions, which read the
/// library's, are refused by name; a function that names no `option` still runs.
#[test]
fn a_differently_shaped_option_refuses_the_library_functions_that_read_it() {
    for name in ["Option.value 0 (Some 3)", "List.find_opt (fun x -> x > 0) [1]"] {
        let src = format!("{SWAPPED_OPTION}let main = {name}");
        let function = name.split(' ').next().unwrap();
        let want = format!("`{function}` uses the library's `option`, and this program declares a different `option`");
        assert_eq!(errors(&src), [(want, function.to_string())], "{src}");
    }
    assert_eq!(value(&format!("{SWAPPED_OPTION}let main = (List.length [1; 2], Some 3)")), "(2, Some 3)");
}

/// A program's own type may name a constructor `None`: its `None` is its own, and the library's
/// `option` still reaches the library's functions.
#[test]
fn a_programs_constructor_shadows_the_built_in_one() {
    let src = "type choice = None | One of nat\n\
               let main = (Option.is_none (List.find_opt (fun x -> x > 9) [1]), None)";
    assert_eq!(spelled(src), ("bool * choice".to_string(), "(true, None)".to_string()));
}

/// The parser seeds `option`'s name and constructors without reading the library, so the seeds must
/// be the library's: every constructor the library declares builds the library's `option`.
#[test]
fn every_library_constructor_builds_the_library_option() {
    let [option] = redextape_core::library::types(Language::Ml) else { panic!("rxML ships one type") };
    assert_eq!(option.name(), "option");
    assert_eq!(spelled("let main = None").0, "'a option");
    assert_eq!(spelled("let main = Some 1").0, "int option");
}

// --- `Option` and `String` ---

#[test]
fn the_option_functions_give_their_values() {
    for (main, want) in [
        ("Option.map (fun x -> x + 1) (Some 4)", "Some 5"),
        ("Option.map (fun x -> x + 1) None", "None"),
        ("Option.bind (Some 3) (fun x -> if x > 2 then Some (x * 2) else None)", "Some 6"),
        ("Option.value 9 None", "9"),
        ("(Option.is_some (Some 1), Option.is_none None, Option.to_list (Some 2))", "(true, true, [2])"),
        ("Option.join (Some (Some 3))", "Some 3"),
    ] {
        assert_eq!(value(&format!("let main = {main}")), want, "{main}");
    }
}

#[test]
fn the_new_list_functions_give_their_values() {
    for (main, want) in [
        ("List.find_opt (fun x -> x > 3) [1; 4; 6]", "Some 4"),
        ("List.find_opt (fun x -> x > 9) [1; 4]", "None"),
        ("(List.nth_opt [5; 6] 1, List.nth_opt [5; 6] 5)", "(Some 6, None)"),
        ("List.combine [1; 2] [3; 4]", "[(1, 3); (2, 4)]"),
        ("List.split [(1, true); (2, false)]", "([1; 2], [true; false])"),
        ("List.partition (fun x -> x > 2) [1; 3; 2; 4]", "([3; 4], [1; 2])"),
        ("List.mapi (fun i x -> i * 10 + x) [4; 5; 6]", "[4; 15; 26]"),
    ] {
        assert_eq!(value(&format!("let main = {main}")), want, "{main}");
    }
}

#[test]
fn the_string_functions_give_their_values() {
    for (main, want) in [
        ("String.length \"hello\"", "5"),
        ("String.cat \"hi\" \"!\"", "\"hi!\""),
        ("String.concat \", \" [\"a\"; \"b\"; \"c\"]", "\"a, b, c\""),
        ("String.concat \"-\" []", "\"\""),
        ("String.make 3 'z'", "\"zzz\""),
    ] {
        assert_eq!(value(&format!("let main = {main}")), want, "{main}");
    }
}

// --- Pipes ---

#[test]
fn pipes_give_their_values() {
    for (src, want) in [
        ("let main = [1; 2; 3] |> List.map (fun x -> x + 1) |> List.length", "3"),
        ("let main = 1 + 2 |> (fun x -> x * 3)", "9"),
        ("let add a b = a + b let main = 1 |> add 2", "3"),
        ("let inc x = x + 1 let dbl x = x * 2 let main = inc @@ dbl @@ 3 + 1", "9"),
        ("let main = List.length @@ List.map (fun x -> x + 1) [1; 2]", "2"),
        ("let main = 2 |> fun n -> n * 5", "10"),
        ("let main = [1; 2] |> List.length = 2", "true"),
        ("let main = (Some 4 |> Option.value 0, None |> Option.value 9)", "(4, 9)"),
        ("let apply (f : nat -> (nat -> nat)) x = x |> f 2 let main = apply (fun a -> fun b -> a * 10 + b) 3", "23"),
    ] {
        assert_eq!(value(src), want, "{src}");
    }
}

/// A pipe's callee starts where the call does, so all at once `1 |> add` is a partial application of
/// `add` that owes the second argument, in both modes.
#[test]
fn a_piped_partial_application_owes_the_rest_in_both_modes() {
    assert_eq!(value("let add a b = a + b let main = (1 |> add) 2"), "3");
}

/// All at once, `xs |> List.map inc` and `List.map inc @@ xs` are each one call of `List.map` with both
/// arguments, not a closure holding `List.map inc`: no lambda in the program, whose `let rec` writes
/// none, and the rxm lowering takes it.
#[test]
fn a_pipe_into_a_partial_library_call_makes_no_closure_all_at_once() {
    let pipe = "let rec inc x = x + 1 let main = [1; 2; 3] |> List.map inc |> List.length";
    let apply = "let rec inc x = x + 1 let main = List.length @@ List.map inc @@ [1; 2]";
    for src in [pipe, apply] {
        let (program, diags) = Language::Ml.parse_with(src, ParseFor::Run, ALL_AT_ONCE);
        assert_eq!(diags, Vec::new());
        let program = program.expect("parses");
        assert!(!format!("{program:?}").contains("Lambda"), "a closure stands between the two calls of {src}");
    }
    let piped = "let main = [1; 2; 3] |> List.map (fun x -> x + 1) |> List.length";
    for src in [pipe, apply, piped] {
        let (program, _) = Language::Ml.parse_with(src, ParseFor::Run, ALL_AT_ONCE);
        let core = desugar(&program.expect("parses"));
        assert!(lower_program(&core).is_ok(), "the rxm lowering refused {src}");
    }
}

/// A pipe's left side runs first: the division faults before `head []`, the function, is evaluated,
/// which would fault with `head of empty list` were the right side run first.
#[test]
fn a_pipe_runs_its_left_side_first() {
    for options in both_modes() {
        let fault = run_with(Language::Ml, options, "let main = (1 / 0) |> head []").unwrap_err();
        assert!(format!("{fault:?}").contains("division by zero"), "{options:?}: {fault:?}");
    }
}

/// Each `|>` nests its left side two levels down, so a 200-step chain is refused before the passes
/// after the parser could run out of stack, with that one error: the `let main` is written, so it is
/// not also reported as lacking. A short chain runs.
#[test]
fn a_long_pipe_chain_is_refused_as_too_deep() {
    let chain = |n: usize| format!("let f x = x\nlet main = 0{}", " |> f".repeat(n));
    assert_eq!(value(&chain(50)), "0");
    let got = errors(&chain(200));
    let messages: Vec<&str> = got.iter().map(|(m, _)| m.as_str()).collect();
    assert_eq!(messages, ["expression nested too deeply"], "{got:?}");
}

/// A pipe puts both its operands two levels down, its left side under every later `|>` too, so each
/// `|>` is charged on top of the height its operands reached: a field chain that fits alone, piped on
/// down a chain, is refused with that one error rather than handed to passes that recurse past the
/// limit, whether it stands on the left or inside a function on the right.
#[test]
fn a_pipe_chain_is_charged_for_its_operands_height() {
    let limit = redextape_core::parser::MAX_PARSE_DEPTH as usize;
    let program = |body: &str| format!("type r = {{ x : r }}\nlet f (q : r) = q\nlet g p = {body}\nlet main = 0");
    let deepest = |body: &dyn Fn(usize) -> String| {
        (1..limit).take_while(|&n| errors(&program(&body(n))).is_empty()).last().expect("one read fits")
    };
    let pipes = " |> f".repeat(20);
    let left = |n: usize| format!("p{}", ".x".repeat(n));
    let right = |n: usize| format!("p |> (fun q -> q{})", ".x".repeat(n));
    for chain in [&left as &dyn Fn(usize) -> String, &right] {
        let n = deepest(chain);
        assert!(n > limit - 20, "{n} reads fit");
        assert!(errors(&program(&format!("{}{}", chain(n - 50), " |> f".repeat(5)))).is_empty());
        let got = errors(&program(&format!("{}{pipes}", chain(n))));
        let messages: Vec<&str> = got.iter().map(|(m, _)| m.as_str()).collect();
        assert_eq!(messages, ["expression nested too deeply"], "{got:?}");
    }
}

/// All at once, `h @@ x` with `h` still owing arguments nests `x` as deep as `h (x)` does, so a chain
/// of `@@` is refused where the same chain written with parentheses is.
#[test]
fn an_apply_chain_is_charged_as_parenthesized_arguments_are() {
    let limit = redextape_core::parser::MAX_PARSE_DEPTH as usize;
    let deepest = |chain: &dyn Fn(usize) -> String| {
        let program = |n: usize| format!("let h g x = g x\nlet main = ({}) 5", chain(n));
        (1..limit).take_while(|&n| errors(&program(n)).is_empty()).last().expect("one call fits")
    };
    let applied = deepest(&|n| format!("{}(fun x -> x)", "h @@ ".repeat(n)));
    let parenthesized = deepest(&|n| format!("{}(fun x -> x){}", "h (".repeat(n), ")".repeat(n)));
    assert!(applied <= parenthesized, "{applied} @@ fit, against {parenthesized} parentheses");
}

// --- `as` patterns ---

#[test]
fn as_patterns_bind_the_whole_value() {
    for (src, want) in [
        ("let main = match [1; 2; 3] with h :: _ as all -> (h, List.length all) | [] -> (0, 0)", "(1, 3)"),
        ("let main = match (2, 5) with (a, _) as p -> a + snd p", "7"),
        ("let main = match Some [3; 4] with Some (h :: _ as xs) -> h + List.length xs | _ -> 0", "5"),
        ("let main = (function 1 | 2 as n -> n * 10 | _ -> 0) 2", "20"),
        ("let main = match [1; 9] with (1 :: _ as xs) | (2 :: _ as xs) -> List.length xs | _ -> 0", "2"),
        ("let main = match (1, 7) with (1, (_ as a)) | (_ as a, 1) -> a | _ -> 0", "7"),
        ("let main = let (a, ((b, _) as q)) = (1, (2, 3)) in a + b + snd q", "6"),
    ] {
        assert_eq!(value(src), want, "{src}");
    }
}

/// `as` is looser than `|`, `,` and `::`, as in OCaml, so it names the whole of what is written before
/// it at its level: a tuple's parts together, all the alternatives. What it names goes on as the left
/// side of a later `,` or `|`, and parentheses name a single part.
#[test]
fn as_is_looser_than_a_tuples_comma() {
    for (src, want) in [
        ("let main = match (1, 7) with (x, _ as a) -> a", "(1, 7)"),
        ("let main = match (1, 7) with (_ as a, 7) -> a | _ -> 0", "1"),
        ("let main = match (1, 7) with (1, (_ as a)) -> a | _ -> 0", "7"),
        ("let main = match (Some 3, 4) with (Some _ as o, _) -> o | _ -> None", "Some 3"),
        ("let main = let (a, (b, _) as p) = (1, (2, 3)) in (a + b, p)", "(3, (1, (2, 3)))"),
        ("let main = match 2 with 1 as n | n -> n * 10", "20"),
        ("let main = match [1; 2] with h :: t as l -> (h, t, l) | [] -> (0, [], [])", "(1, [2], [1; 2])"),
    ] {
        assert_eq!(value(src), want, "{src}");
    }
    // The first `a` names the pair, the second one part, as OCaml types them.
    let src = "let main = match (1, 7) with (1, _ as a) | (_ as a, 1) -> 0 | _ -> 1";
    let mismatch = "type mismatch: expected `{integer} * {integer}`, found `{integer}`";
    assert_eq!(errors(src), [(mismatch.to_string(), "a".to_string())]);
}

/// The name covers what its pattern covers, no more: `h :: _ as all` leaves `[]` out.
#[test]
fn an_as_pattern_covers_what_its_pattern_covers() {
    let src = "let f xs = match xs with h :: _ as all -> all\nlet main = f [1]";
    assert_eq!(errors(src), [("non-exhaustive match: `[]` is not covered".to_string(), "xs".to_string())]);
}

#[test]
fn an_arm_after_an_as_pattern_covering_it_is_unreachable() {
    let src = "let f xs = match xs with h :: _ as all -> 1 | 1 :: _ -> 2 | [] -> 0\nlet main = f [1]";
    let warnings = reported(Options::default(), src, Severity::Warning);
    let unreachable: Vec<&str> =
        warnings.iter().filter(|(m, _)| m == "unreachable pattern").map(|(_, at)| at.as_str()).collect();
    assert_eq!(unreachable, ["1 :: _"], "{warnings:?}");
}

#[test]
fn an_as_name_may_not_repeat_a_name_its_pattern_binds() {
    let src = "let main = match (1, 2) with (x, _) as x -> 0";
    assert_eq!(errors(src), [("the name `x` is bound more than once in this pattern".to_string(), "x".to_string())]);
}

#[test]
fn alternatives_must_bind_the_same_as_names() {
    let src = "let main = match [1] with (1 :: _ as a) | (2 :: _ as b) -> 0 | _ -> 1";
    let got: Vec<String> = errors(src).into_iter().map(|(message, _)| message).collect();
    assert!(got.contains(&"the name `a` is not bound in every alternative of this pattern".to_string()), "{got:?}");
    assert!(got.contains(&"the name `b` is not bound in every alternative of this pattern".to_string()), "{got:?}");
}

#[test]
fn as_takes_a_name_and_nothing_else() {
    for (rest, found) in [("_", "_"), ("3", "3"), ("(a)", "(")] {
        let src = format!("let main = match 1 with x as {rest} -> 0");
        let want = format!("expected a variable name after `as`, found `{found}`");
        assert_eq!(errors(&src).first().map(|(m, _)| m.clone()), Some(want), "{src}");
    }
}

/// Each `as` is one nesting level, as a parenthesis is: 200 stand, 300 are refused before the passes
/// after the parser could run out of stack.
#[test]
fn a_long_as_chain_is_refused_as_too_deep() {
    let chain = |n: usize| {
        let names: String = (0..n).map(|i| format!(" as a{i}")).collect();
        format!("let main = match 1 with x{names} -> x")
    };
    assert_eq!(value(&chain(200)), "1");
    let got = errors(&chain(300));
    let messages: Vec<&str> = got.iter().map(|(m, _)| m.as_str()).collect();
    assert_eq!(messages, ["pattern nested too deeply"], "{got:?}");
}

/// `p as x` holds `p` one level down, so each `as` is charged on top of the height its pattern
/// reached: a list pattern sixty deep and two hundred and fifty `as` each fit alone, but together are
/// refused with that one error. The checker's node budget keeps a pattern itself far shallower.
#[test]
fn an_as_chain_is_charged_for_its_patterns_height() {
    let program = |levels: usize, names: usize| {
        let names: String = (0..names).map(|i| format!(" as a{i}")).collect();
        let pattern = format!("{}x{}{names}", "[".repeat(levels), "]".repeat(levels));
        format!("let f xs = match xs with {pattern} -> 0 | _ -> 1\nlet main = 0")
    };
    for (levels, names) in [(60, 0), (0, 250), (60, 100)] {
        assert!(errors(&program(levels, names)).is_empty(), "{levels} levels and {names} names");
    }
    let got = errors(&program(60, 250));
    let messages: Vec<&str> = got.iter().map(|(m, _)| m.as_str()).collect();
    assert_eq!(messages, ["pattern nested too deeply"], "{got:?}");
}

// --- With records ---

/// A record through `Option.map` and `Option.value`, a record named whole by `as`, and field reads on
/// either side of `|>` and `@@`, where a read binds tighter than both.
#[test]
fn records_go_through_pipes_options_and_as() {
    let point = "type point = { x : nat; y : nat }\n";
    for (body, want) in [
        ("let main = Some { x = 3; y = 4 } |> Option.map (fun p -> p.x) |> Option.value 0", "3"),
        ("let main = match { x = 2; y = 5 } with p as q -> p.x + q.y", "7"),
        ("let inc n = n + 1 let main = let p = { x = 4; y = 1 } in (p.x |> inc, inc @@ p.y)", "(5, 2)"),
    ] {
        assert_eq!(value(&format!("{point}{body}")), want, "{body}");
    }
}

/// `(_ as a0, _ as a1, _ …)` nests a tuple in an `as` in a tuple for each name, two levels a name, each
/// charged on top of what came before it: a hundred names stand, and a hundred and fifty are refused with
/// that one error.
#[test]
fn a_pattern_alternating_tuples_and_as_is_charged_at_each_level() {
    let program = |names: usize| {
        let parts: String = (0..names).map(|i| format!("_ as a{i}, ")).collect();
        format!("let f p = match p with ({parts}_) -> 0\nlet main = 0")
    };
    assert_eq!(errors(&program(100)), Vec::new());
    let got = errors(&program(150));
    let messages: Vec<&str> = got.iter().map(|(m, _)| m.as_str()).collect();
    assert_eq!(messages, ["pattern nested too deeply"], "{got:?}");
}

/// A tuple's later parts stand beside its first, not under it, so pairs of pairs seven deep, each leaf
/// `(((_)))`, stand as they do in a tuple's parentheses without `as`.
#[test]
fn a_tuples_later_parts_are_charged_beside_its_first() {
    fn pairs(k: usize) -> String {
        if k == 0 { "(((_)))".to_string() } else { format!("({0}, {0})", pairs(k - 1)) }
    }
    let src = format!("let f p = match p with {} -> 0 | _ -> 1\nlet main = 0", pairs(7));
    assert_eq!(errors(&src), Vec::new());
}

/// A parameter takes an `as` around what it already takes, as `let` and `function` do, in both
/// currying modes: a tuple named whole, a parenthesized tuple named whole, and a name named twice.
#[test]
fn a_parameter_takes_an_as_around_a_name_or_a_tuple() {
    for (src, want) in [
        ("let f (a, b as p) = fst p + b let main = f (1, 2)", "3"),
        ("let main = (fun (a, b as p) -> snd p + a) (1, 2)", "3"),
        ("let f ((a, b) as p) = a + snd p let main = f (4, 5)", "9"),
        ("let f (x as y) = x + y let main = f 3", "6"),
        ("let g (a, b as p) (x as y) c = a + b + fst p + x + y + c let main = g (1, 2) 3 4", "14"),
    ] {
        assert_eq!(value(src), want, "{src}");
    }
}

/// A tuple's first `,` costs no level of its own, as its parentheses paid for one, so left-nested
/// tuples reach the parser's limit where a right-nested one does, and `((p, _))` nested 127 deep, the
/// most the coverage check takes, runs through the analysis.
#[test]
fn a_left_nested_tuple_costs_one_level_a_level() {
    fn left(k: usize) -> String {
        if k == 0 { "_".to_string() } else { format!("({}, _)", left(k - 1)) }
    }
    fn doubled(k: usize) -> String {
        if k == 0 { "_".to_string() } else { format!("(({}, _))", doubled(k - 1)) }
    }
    let program = |p: String| format!("let f p = match p with {p} -> 0 | _ -> 1\nlet main = 0");
    for options in both_modes() {
        let (_, diags) = Language::Ml.parse_with(&program(left(298)), ParseFor::Run, options);
        assert_eq!(diags, Vec::new(), "{options:?}");
    }
    assert_eq!(errors(&program(doubled(127))), Vec::new());
}

/// The alternatives after `p as x |` stand beside `p as x`, as alternatives do, so a deep pattern
/// named and a deep alternative after it cost the deeper of the two, not the two stacked.
#[test]
fn alternatives_after_an_as_are_charged_beside_it() {
    let deep = format!("{}_{}", "[".repeat(200), "]".repeat(200));
    let src = format!("let f p = match p with {deep} as a | ({deep} as a) -> 0\nlet main = 0");
    for options in both_modes() {
        let (_, diags) = Language::Ml.parse_with(&src, ParseFor::Run, options);
        assert_eq!(diags, Vec::new(), "{options:?}");
    }
}

/// A `let` that takes its value apart takes an `as` in parentheses around a tuple, a name or `_`, as a
/// parameter does, in a block and at the top level.
#[test]
fn a_let_takes_an_as_around_a_name_or_a_tuple() {
    for (src, want) in [
        ("let main = let (x as y) = 3 in x + y", "6"),
        ("let main = let ((a, b) as p) = (1, 2) in a + snd p", "3"),
        ("let main = let (a, b as p) = (4, 5) in fst p + b", "9"),
        ("let (x as y) = 2 let main = x * y", "4"),
    ] {
        assert_eq!(value(src), want, "{src}");
    }
}

// --- Hover and navigation ---

#[test]
fn the_built_in_option_hovers_as_rxml_writes_it() {
    let src = "let f (o : nat option) = o\nlet main = f (Some 1)";
    assert_eq!(
        hover_at(src, "option", 0).as_deref(),
        Some(
            "type 'a option\n| None\n| Some of 'a\nA value that may be missing: `None`, or `Some` of it.\nstandard library"
        )
    );
    assert_eq!(
        hover_at(src, "Some", 0).as_deref(),
        Some("Some of 'a\nA constructor of `'a option`.\nstandard library")
    );
}

#[test]
fn option_and_string_functions_hover_with_their_types_and_docs() {
    let src = "let main = (Option.map (fun x -> x) (Some 1), String.length \"ab\")";
    let map = hover_at(src, "Option.map", 0).expect("hovers");
    assert!(map.starts_with("Option.map : ('a -> 'b) -> 'a option -> 'b option\n"), "{map}");
    assert!(map.ends_with("\nstandard library"), "{map}");
    let length = hover_at(src, "String.length", 0).expect("hovers");
    assert!(length.starts_with("String.length : string -> int\n"), "{length}");
}

/// `all` after `as` defines the name its arm's body reads.
#[test]
fn an_as_name_is_defined_where_as_names_it() {
    let src = "let main = match [1; 2] with h :: _ as all -> all | [] -> []";
    let index = binder::nav(Language::Ml, src).expect("indexes");
    let (definition, _) = index.at(src.find("all").unwrap()).expect("the `as` name");
    let (usage, _) = index.at(src.rfind("all").unwrap()).expect("the body's `all`");
    assert_eq!(index.definition_of(usage), Some(definition));
    let refs: Vec<usize> = index.references_to(definition).map(|o| o.span.start).collect();
    assert_eq!(refs, [src.rfind("all").unwrap()]);
}
