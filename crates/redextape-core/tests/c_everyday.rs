//! rxC's everyday pieces: character and string literals, the `char` type, `?:`, `do … while` and the
//! small list library. The tree each lowers to, its value on the reference, and each refused program's
//! message. The demos' values on every leg are `three_way_oracle.rs`'s `C_EVERYDAY_DEMOS` and the lists
//! beside it.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::ast::{Block, Expr, Program, Stmt};
use redextape_core::core::Core;
use redextape_core::desugar::desugar;
use redextape_core::language::{Language, Options, ParseFor};
use redextape_core::library::{self, File, Kind, Library, c_sources};
use redextape_core::tm::{DEFAULT_CAPS, RxmRun, lower_program, run_rxm};
use redextape_core::value::Value;
use redextape_core::{RunError, Severity, analyze_in, ty};

fn parse(src: &str) -> Program {
    let (prog, diags) = Language::C.parse(src, ParseFor::Run);
    assert_eq!(diags, Vec::new(), "{src}");
    prog.unwrap()
}

fn run(src: &str) -> Result<Value, RunError> {
    redextape_core::run_in(Language::C, src)
}

fn int(src: &str) -> i64 {
    match run(src) {
        Ok(Value::Int(n)) => n,
        other => panic!("{src}: {other:?}"),
    }
}

fn nat(src: &str) -> u64 {
    match run(src) {
        Ok(Value::Nat(n)) => n,
        other => panic!("{src}: {other:?}"),
    }
}

fn holds(src: &str) -> bool {
    match run(src) {
        Ok(Value::Bool(b)) => b,
        other => panic!("{src}: {other:?}"),
    }
}

/// Every error `src` is refused with, in order, each with the text it marks.
fn errors(src: &str) -> Vec<(String, String)> {
    analyze_in(Language::C, src)
        .diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.message, src[d.span.start..d.span.end].to_string()))
        .collect()
}

/// The first error message `src` is refused with.
fn first_error(src: &str) -> String {
    errors(src).into_iter().next().unwrap_or_else(|| panic!("{src} is accepted")).0
}

/// The tail of `main`'s `return`, the one statement its body holds.
fn returned(program: &Program) -> &Expr {
    let body = program
        .block
        .stmts
        .iter()
        .find_map(|s| match s {
            Stmt::Fn { name, body, .. } if name == "main" => Some(body),
            _ => None,
        })
        .expect("a `main`");
    match body.stmts.last() {
        Some(Stmt::Expr(Expr::Return { value: Some(value), .. })) => value,
        other => panic!("`main` ends in {other:?}"),
    }
}

/// Every `LetRec` and `LetRecGroup` name, and every `Var` and `Let` name, in `core`.
fn core_names(core: &Core) -> Vec<String> {
    let mut out = Vec::new();
    let mut work = vec![core];
    while let Some(node) = work.pop() {
        match node {
            Core::LetRec { name, .. } | Core::Var(_, name) | Core::Let { name, .. } => out.push(name.clone()),
            Core::LetRecGroup(_, bindings, _) => out.extend(bindings.iter().map(|(n, _)| n.clone())),
            _ => {}
        }
        node.for_each_child(&mut |c| work.push(c));
    }
    out
}

// --- Literals ---

#[test]
fn a_character_is_its_code_at_its_spelling() {
    let src = "nat main() { return '\\n'; }";
    let program = parse(src);
    let Expr::Nat { value, span } = returned(&program) else { panic!("{:?}", returned(&program)) };
    assert_eq!((*value, &src[span.start..span.end]), (10, "'\\n'"));
}

#[test]
fn a_string_is_a_list_of_codes_each_at_its_spelling() {
    let src = "list<char> main() { return \"a\\t\" \"b\"; }";
    let program = parse(src);
    let Expr::List { items, span } = returned(&program) else { panic!("{:?}", returned(&program)) };
    let got: Vec<(u64, &str)> = items
        .iter()
        .map(|item| match item {
            Expr::Nat { value, span } => (*value, &src[span.start..span.end]),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(got, [(97, "a"), (9, "\\t"), (98, "b")]);
    assert_eq!(&src[span.start..span.end], "\"a\\t\" \"b\"", "the list spans every joined literal");
}

#[test]
fn strings_and_characters_run_as_lists_of_numbers() {
    assert_eq!(
        run("list<char> main() { return \"hi\"; }").ok(),
        Some(Value::Cons(
            std::rc::Rc::new(Value::Int(104)),
            std::rc::Rc::new(Value::Cons(std::rc::Rc::new(Value::Int(105)), std::rc::Rc::new(Value::Nil))),
        ))
    );
    assert_eq!(run("list<char> main() { return \"\"; }").ok(), Some(Value::list_of_nats(&[])));
    assert!(holds("bool main() { char c = '7'; return c - '0' == 7; }"));
    assert!(holds("bool main() { return \"12\" \"3\" == {'1', 50, '3'}; }"));
    assert!(holds("bool main() { return \"\\a\\b\\f\\v\\\\\\'\\\"\\?\\r\" == {7, 8, 12, 11, 92, 39, 34, 63, 13}; }"));
    assert!(holds("bool main() { char c = 'q'; return c >= 'a' && c <= 'z'; }"));
}

#[test]
fn a_char_holds_a_code_past_255_where_c_would_wrap() {
    assert_eq!(int("int main() { char c = 300; return c; }"), 300);
}

#[test]
fn a_char_is_an_int_in_every_message() {
    assert_eq!(first_error("int main() { char c = true; return c; }"), "type mismatch: expected `int`, found `bool`");
    assert_eq!(
        first_error("bool main() { return \"a\" == 'a'; }"),
        "type mismatch: expected `list<{integer}>`, found `{integer}`"
    );
}

#[test]
fn a_switch_and_an_enum_take_characters() {
    let kind =
        "int kind(char c) { switch (c) { case '+': case '-': return 1; case '0': return 2; default: return 3; } }";
    assert_eq!(int(&format!("{kind} int main() {{ return kind('-') * 10 + kind('9'); }}")), 13);
    assert_eq!(int("enum { PLUS = '+', NEXT }; int main() { return PLUS * 100 + NEXT; }"), 4344);
}

#[test]
fn a_bad_enumerator_value_names_characters() {
    assert_eq!(
        errors("enum { A = true }; nat main() { return 1; }"),
        [("an enumerator's value is a decimal number or a character: `A = 3`".to_string(), "true".to_string())]
    );
}

#[test]
fn a_refused_literal_lowers_to_no_value() {
    for src in ["nat main() { return '\\q'; }", "list<char> main() { return \"a\\x41\"; }"] {
        let (tree, _) = Language::C.parse(src, ParseFor::Nav);
        let tree = tree.expect("a recovered tree");
        assert!(matches!(returned(&tree), Expr::Error { .. }), "{src}");
    }
}

#[test]
fn each_literal_refusal_is_at_its_spelling() {
    for (src, message, at) in [
        (
            "list<char> main() { return \"a\\0\"; }",
            "`\\0` is not supported in rxC: a string has no terminating zero",
            "\\0",
        ),
        (
            "list<char> main() { return \"\\08\"; }",
            "`\\0` is not supported in rxC: a string has no terminating zero",
            "\\0",
        ),
        ("list<char> main() { return \"\\012\"; }", "octal, hex and unicode escapes are not supported in rxC", "\\012"),
        (
            "list<char> main() { return \"\\xffz\"; }",
            "octal, hex and unicode escapes are not supported in rxC",
            "\\xff",
        ),
        (
            "list<char> main() { return \"\\U0001F600\"; }",
            "octal, hex and unicode escapes are not supported in rxC",
            "\\U0001F600",
        ),
        (
            "list<char> main() { return \"caf\u{e9}\"; }",
            "`\u{e9}` is not an ASCII character, so its value in C depends on the compiler",
            "\u{e9}",
        ),
        ("list<char> main() { return \"\\e\"; }", "unknown character escape `\\e`", "\\e"),
        ("list<char> main() { return \"ab; }", "unterminated string literal", "\"ab; }"),
    ] {
        assert_eq!(errors(src).first(), Some(&(message.to_string(), at.to_string())), "{src}");
    }
}

#[test]
fn a_string_type_names_the_list_to_use() {
    for (src, message, at) in [
        (
            "nat f(string s) { return 1; } nat main() { return 1; }",
            "`string` is not supported in rxC: use `list<char>`",
            "string",
        ),
        (
            "nat f(char *s) { return 1; } nat main() { return 1; }",
            "a pointer is not supported in rxC: a string is a `list<char>`",
            "*",
        ),
        (
            "nat f(char s[]) { return 1; } nat main() { return 1; }",
            "an array is not supported in rxC: a string is a `list<char>`",
            "[",
        ),
        ("nat f(nat *s) { return 1; } nat main() { return 1; }", "a pointer is not supported in rxC", "*"),
    ] {
        assert_eq!(errors(src).first(), Some(&(message.to_string(), at.to_string())), "{src}");
    }
}

/// The reference reads a literal of any length; rxm's cap is a list literal's, so 600 characters do
/// not run there.
#[test]
fn a_long_string_runs_on_the_reference_only() {
    let src = format!("int main() {{ return strlen(\"{}\"); }}", "7".repeat(600));
    assert_eq!(int(&src), 600);
    let core = analyze_in(Language::C, &src).core.expect("lowers");
    let ran = lower_program(&core).map(|listing| run_rxm(&listing, DEFAULT_CAPS));
    assert!(!matches!(ran, Ok(RxmRun::Ran(_))), "rxm runs 600 characters");
}

// --- `?:` ---

#[test]
fn a_conditional_is_an_if_of_two_tails() {
    let program = parse("nat main() { return true ? 1 : 2; }");
    let Expr::If { then_blk, else_blk: Some(else_blk), else_if: false, .. } = returned(&program) else {
        panic!("{:?}", returned(&program))
    };
    let tail_only = |b: &Block| b.stmts.is_empty() && b.tail.is_some();
    assert!(tail_only(then_blk) && tail_only(else_blk));
}

#[test]
fn a_conditional_groups_to_the_right_below_or() {
    assert_eq!(nat("nat main() { nat n = 5; return n < 3 ? 1 : n < 6 ? 2 : 3; }"), 2);
    assert_eq!(nat("nat main() { return false || true ? 1 : 2; }"), 1);
    assert_eq!(nat("nat main() { return true ? false ? 1 : 2 : 3; }"), 2);
}

#[test]
fn a_conditional_runs_only_the_chosen_value() {
    assert_eq!(nat("nat main() { nat d = 0; return d == 0 ? 9 : 1 / d; }"), 9);
}

#[test]
fn a_conditional_is_typed_as_an_if() {
    assert_eq!(errors("nat main() { return 1 ? 1 : 2; }").len(), 1);
    assert_eq!(errors("nat main() { return 1 ? 1 : 2; }"), errors("nat main() { if (1) { return 1; } return 2; }"));
    assert_eq!(
        first_error("nat main() { return true ? 1 : false; }"),
        "type mismatch: expected `{integer}`, found `bool`"
    );
}

#[test]
fn a_conditional_without_a_colon_says_so() {
    assert_eq!(
        errors("nat main() { return true ? 1; }"),
        [("expected `:` after the first value of `?:`, found `;`".to_string(), ";".to_string())]
    );
}

fn chained(conditionals: usize) -> String {
    let arms: String = (0..conditionals).map(|i| format!("n < {i} ? {i} : ")).collect();
    format!("nat main() {{ nat n = 500; return {arms}7; }}")
}

#[test]
fn a_chain_of_149_conditionals_is_read_and_150_are_refused() {
    assert_eq!(Language::C.parse(&chained(149), ParseFor::Run).1, Vec::new());
    for n in [150, 200] {
        let (_, diags) = Language::C.parse(&chained(n), ParseFor::Run);
        assert!(diags.iter().any(|d| d.message == "expression nested too deeply"), "{n}: {diags:?}");
    }
}

/// Each `?:` counts two levels, as an `if` and its block do, so what the parse accepts lowers on a small
/// stack. 1 MiB overflows in a debug build.
#[test]
fn a_chain_of_149_conditionals_lowers_on_a_small_stack() {
    let src = chained(149);
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            let analysis = analyze_in(Language::C, &src);
            assert!(analysis.core.is_some(), "{:?}", analysis.diagnostics);
            assert_eq!(run(&src).ok(), Some(Value::Nat(7)));
        })
        .unwrap()
        .join()
        .unwrap();
}

// --- `do … while` ---

#[test]
fn a_do_loop_is_a_step_loop_whose_body_goes_first() {
    let program = parse("nat main() { nat n = 0; do n++; while (n < 3); return n; }");
    let Some(Stmt::Fn { body, .. }) = program.block.stmts.first() else { panic!() };
    assert!(
        matches!(&body.stmts[1], Stmt::StepLoop { init, step: None, cond: Some(_), body_first: true, .. } if init.is_empty()),
        "{:?}",
        body.stmts[1]
    );
}

#[test]
fn a_do_loop_runs_its_body_before_the_first_test() {
    assert_eq!(nat("nat main() { nat n = 5; do { n++; } while (n < 3); return n; }"), 6);
}

#[test]
fn a_continue_in_a_do_loop_goes_to_the_test() {
    assert_eq!(nat("nat main() { nat n = 0; do { n++; if (n < 9) continue; n = 50; } while (false); return n; }"), 1);
}

#[test]
fn a_break_in_a_do_loop_skips_the_test() {
    assert_eq!(nat("nat main() { nat n = 1; do { if (n == 1) break; } while (head({}) == 0); return n; }"), 1);
}

#[test]
fn a_return_in_a_do_loop_skips_the_test() {
    let src = "nat find(list<nat> xs, nat x) { nat i = 0; do { if (head(xs) == x) return i; xs = tail(xs); i++; } \
               while (!is_empty(xs)); return 99; } nat main() { return find({4, 5, 6}, 6); }";
    assert_eq!(nat(src), 2);
}

#[test]
fn a_do_loop_tests_a_call() {
    assert_eq!(
        nat("bool small(nat n) { return n < 3; } nat main() { nat n = 0; do n++; while (small(n)); return n; }"),
        3
    );
}

#[test]
fn do_loops_nest() {
    let src = "nat main() { nat s = 0; nat i = 0; do { nat j = 0; do { s++; j++; } while (j < 3); i++; } while (i < 3); \
               return s; }";
    assert_eq!(nat(src), 9);
}

#[test]
fn the_test_of_a_do_loop_cannot_see_the_body_s_names() {
    assert_eq!(
        errors("nat main() { do { nat d = 1; } while (d > 0); return 0; }"),
        [("unbound variable `d`".to_string(), "d".to_string())]
    );
}

#[test]
fn a_do_loop_that_divides_by_zero_faults() {
    let reference = run("nat main() { nat n = 0; do { n = 0; } while (1 / n > 0); return n; }");
    assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message.contains("division by zero")), "{reference:?}");
}

/// A body that always returns ends the function whatever the test says.
#[test]
fn a_do_loop_whose_body_returns_ends_the_function() {
    assert_eq!(errors("nat f() { do { return 1; } while (false); } nat main() { return f(); }"), Vec::new());
    assert_eq!(nat("nat f() { do { return 1; } while (false); } nat main() { return f(); }"), 1);
}

#[test]
fn a_do_loop_keeps_its_test_in_a_flag() {
    let core = analyze_in(Language::C, "nat main() { nat n = 0; do n++; while (n < 3); return n; }").core.unwrap();
    assert!(core_names(&core).iter().any(|n| n.starts_with("$more")), "no `$more` flag");
}

// --- The library ---

fn c_library_file() -> File {
    File::read_in(c_sources()[0], Language::C, Options::default(), Kind::Functions).unwrap()
}

#[test]
fn the_c_library_builds_clean() {
    assert_eq!(Library::build(vec![c_library_file()]).err(), None);
    let names: Vec<&str> = library::c_library().functions().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["length", "reverse", "append", "sum", "strlen", "min", "max", "take", "skip", "nth", "strcat", "strcmp"]
    );
}

#[test]
fn the_c_library_aliases_and_schemes_are_pinned() {
    let got: Vec<String> = library::c_library()
        .functions()
        .iter()
        .map(|f| format!("{} {} : {}", f.alias, f.name, ty::show(&f.scheme.ty)))
        .collect();
    assert_eq!(
        got,
        [
            "$c_length length : (List<t0>) -> Int",
            "$c_reverse reverse : (List<t0>) -> List<t0>",
            "$c_append append : (List<t0>, List<t0>) -> List<t0>",
            "$c_sum sum : (List<Int>) -> Int",
            "$c_strlen strlen : (List<Int>) -> Int",
            "$c_min min : (Int, Int) -> Int",
            "$c_max max : (Int, Int) -> Int",
            "$c_take take : (List<t0>, Int) -> List<t0>",
            "$c_skip skip : (List<t0>, Int) -> List<t0>",
            "$c_nth nth : (List<t0>, Int) -> t0",
            "$c_strcat strcat : (List<Int>, List<Int>) -> List<Int>",
            "$c_strcmp strcmp : (List<Int>, List<Int>) -> Int",
        ]
    );
}

#[test]
fn every_c_library_function_has_its_doc_line() {
    let docs: Vec<&str> = library::c_library().functions().iter().map(|f| f.doc.as_str()).collect();
    assert_eq!(
        docs,
        [
            "The number of items in `xs`.",
            "`xs` with its items in the opposite order.",
            "The items of `xs`, then those of `ys`.",
            "The total of the numbers in `xs`.",
            "The number of characters in the string `s`, which has no terminating zero.",
            "The smaller of `a` and `b`.",
            "The larger of `a` and `b`.",
            "The first `n` items of `xs`, or all of them when it has fewer.",
            "`xs` without its first `n` items, or `{}` when it has fewer.",
            "The item of `xs` at index `i`, counting from 0. Negative or past the last item, it faults as `head({})` does.",
            "The string `a`, then the string `b`: a new string, as rxC has no pointer to write into.",
            "Negative when `a` precedes `b`, positive when `b` precedes `a`, and 0 when they are equal.",
        ]
    );
}

#[test]
fn a_c_library_reaches_its_functions_by_name_only() {
    let lib = library::c_library();
    assert_eq!(lib.named("strlen").map(|f| f.alias.as_str()), Some("$c_strlen"));
    assert_eq!(lib.methods("strlen").count(), 0);
    assert!(library::std_library().named("len").is_none(), "a method is never reached by its bare name");
}

#[test]
fn the_library_functions_run() {
    assert!(holds(
        "bool main() { return append(reverse({1, 2}), {length({4, 5, 6}), sum({3, 4}), strlen(\"12\")}) == {2, 1, 3, 7, 2}; }"
    ));
    assert_eq!(int("int main() { return length({{1}, {}}); }"), 2);
}

#[test]
fn a_program_s_own_function_wins_over_the_library_s() {
    assert_eq!(
        int("int length(list<int> xs) { return 7; } int main() { return strlen(\"12\") * 10 + length({1}); }"),
        27
    );
    assert_eq!(
        int("int main() { return strlen(\"12\") * 10 + length({1}); } int length(list<int> xs) { return 7; }"),
        27
    );
}

#[test]
fn a_local_wins_over_the_library_s_function() {
    assert_eq!(nat("nat main() { nat sum = 0; for (nat i = 0; i < 4; i++) sum += i; return sum; }"), 6);
}

/// Each parameter after the first of its name is refused, at the name. `_` is a name like any other in C.
#[test]
fn a_repeated_parameter_name_is_refused() {
    let twice =
        |name: &str| (format!("the name `{name}` is bound more than once in this parameter list"), name.to_string());
    for (params, repeated) in [
        ("nat a, nat a", &["a"][..]),
        ("nat a, int b, list<nat> a, nat a", &["a", "a"]),
        ("nat a, nat b, nat b, nat a", &["b", "a"]),
        ("nat _, nat _", &["_"]),
    ] {
        let src = format!("nat f({params}) {{ return 1; }} nat main() {{ return 2; }}");
        assert_eq!(errors(&src), repeated.iter().map(|name| twice(name)).collect::<Vec<_>>(), "{src}");
    }
    let src = "nat f(nat a, nat a) { return a; } nat main() { return f(1, 2); }";
    assert_eq!(errors(src), [twice("a")]);
    assert_eq!(analyze_in(Language::C, src).diagnostics[0].span.start, src.find("a) {").unwrap());
}

/// Two functions may each have a parameter of one name, and a local still hides a parameter.
#[test]
fn a_parameter_name_may_stand_again_outside_its_list() {
    assert_eq!(nat("nat f(nat a) { return a; } nat g(nat a) { return f(a + 1); } nat main() { return g(1); }"), 2);
    assert_eq!(nat("nat f(nat a) { nat a = 5; return a; } nat main() { return f(1); }"), 5);
}

/// Unlike redextape, which refuses `_` as a type's name.
#[test]
fn a_type_may_be_named_with_an_underscore() {
    assert_eq!(int("struct _ { int x; }; int main() { struct _ s = {.x = 3}; return s.x; }"), 3);
    assert_eq!(int("enum _ { A, B }; int main() { enum _ e = B; return e; }"), 1);
    assert_eq!(int("typedef struct { int x; } _; int main() { _ s = {.x = 3}; return s.x; }"), 3);
}

#[test]
fn an_unknown_name_keeps_its_message() {
    assert_eq!(
        errors("nat main() { return lenth({1}); }"),
        [("unbound variable `lenth`".to_string(), "lenth".to_string())]
    );
}

#[test]
fn a_program_that_names_no_library_function_includes_none() {
    let core = analyze_in(Language::C, "nat main() { nat n = 0; do n++; while (n < 3); return n; }").core.unwrap();
    assert!(!core_names(&core).iter().any(|n| n.starts_with("$c_")));
}

#[test]
fn a_library_call_includes_what_it_reaches_and_no_more() {
    let program = parse("nat main() { return strlen(\"ab\"); }");
    let mut bound: Vec<String> = Vec::new();
    let core = desugar(&program);
    let mut work = vec![&core];
    while let Some(node) = work.pop() {
        if let Core::LetRec { name, .. } = node {
            bound.push(name.clone());
        }
        if let Core::LetRecGroup(_, bindings, _) = node {
            bound.extend(bindings.iter().map(|(n, _)| n.clone()));
        }
        node.for_each_child(&mut |c| work.push(c));
    }
    bound.retain(|n| n.starts_with('$'));
    bound.sort();
    assert_eq!(bound, ["$c_length", "$c_strlen"]);
}

#[test]
fn a_program_cannot_write_the_library_s_type_parameter() {
    assert_eq!(first_error("nat f(list<T> xs) { return 1; } nat main() { return 1; }"), "expected a type, found `T`");
}

fn c_refusals(src: &str) -> Vec<String> {
    let file = File::read_in(src, Language::C, Options::default(), Kind::Functions).expect("parses");
    Library::build(vec![file]).err().unwrap_or_default()
}

#[test]
fn a_c_library_loops_with_while_only() {
    let for_loop = "// f\nnat f(list<nat> xs) { nat n = 0; for (; !is_empty(xs); xs = tail(xs)) n++; return n; }\n";
    assert_eq!(c_refusals(for_loop), ["`f` has an rxC `for` loop, which library code may not"]);
    let do_loop = "// f\nnat f(list<nat> xs) { nat n = 0; do n++; while (false); return n; }\n";
    assert_eq!(c_refusals(do_loop), ["`f` has an rxC `do` loop, which library code may not"]);
}

#[test]
fn a_c_library_local_may_not_be_named_like_a_library_function() {
    let src = "// f\nnat f(list<nat> xs) { nat g = 0; return g; }\n// g\nnat g(list<nat> xs) { return 0; }\n";
    assert_eq!(c_refusals(src), ["`f` has a parameter or local named `g`, like a builtin or library function"]);
}

#[test]
fn a_c_library_function_needs_a_doc_line() {
    assert_eq!(c_refusals("nat f(list<nat> xs) { return 0; }\n"), ["`f` has no doc line"]);
}

#[test]
fn strcmp_orders_strings_lexicographically() {
    assert!(holds("bool main() { return strcmp(\"abc\", \"abd\") < 0; }"));
    assert!(holds("bool main() { return strcmp(\"a\", \"a\") == 0; }"));
    assert!(holds("bool main() { return strcmp(\"b\", \"a\") > 0; }"));
    assert!(holds("bool main() { return strcmp(\"ab\", \"a\") > 0; }"));
    assert!(holds("bool main() { return strcmp(\"a\", \"ab\") < 0; }"));
}

#[test]
fn nth_with_negative_index_faults() {
    let got = run("int main() { return nth({1, 2}, -1); }");
    assert!(matches!(&got, Err(RunError::Runtime(e)) if e.message == "head of empty list"), "{got:?}");
}

#[test]
fn c_casts_round_trip_and_fault_on_negative_to_nat() {
    assert!(holds("bool main() { return (int)(nat)5 == 5; }"));
    let got = run("nat main() { return (nat)(-1); }");
    assert!(matches!(&got, Err(RunError::Runtime(_))), "{got:?}");
}
