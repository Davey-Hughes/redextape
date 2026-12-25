//! rxC `typedef`, declarations of more than one name, and the list helpers added with them: each refused
//! program's message and place, a struct reached through a typedef, a declaration's names and their
//! scopes, and the names a typedef gives navigation and hover. The demos' values on every leg are
//! `three_way_oracle.rs`'s `C_TYPEDEF_STDLIB_DEMOS`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::ast::{Block, Program, Stmt};
use redextape_core::binder;
use redextape_core::hover;
use redextape_core::language::{Language, ParseFor};
use redextape_core::library;
use redextape_core::nav::DefKind;
use redextape_core::value::Value;
use redextape_core::{RunError, analyze_in, run_in};

fn parse(src: &str) -> Program {
    let (prog, diags) = Language::C.parse(src, ParseFor::Run);
    assert_eq!(diags, Vec::new(), "{src}");
    prog.unwrap()
}

/// `src`'s value, or why it has none, with each diagnostic's message.
fn value(src: &str) -> Result<Value, String> {
    run_in(Language::C, src).map_err(|e| match e {
        RunError::Static(diags) => diags.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("; "),
        RunError::Runtime(e) => format!("{e:?}"),
    })
}

/// The body of the function `name`.
fn body<'a>(program: &'a Program, name: &str) -> &'a Block {
    program
        .block
        .stmts
        .iter()
        .find_map(|s| match s {
            Stmt::Fn { name: n, body, .. } if n == name => Some(body),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no function `{name}`"))
}

/// Each refused program, its message, a piece of it found once, and the part of that piece the
/// message is placed at.
fn assert_refusals(cases: &[(&str, &str, &str, &str)]) {
    let mut got = Vec::new();
    let mut want = Vec::new();
    for &(src, message, context, marked) in cases {
        assert_eq!(src.matches(context).count(), 1, "{context:?} in {src}");
        let start = src.find(context).unwrap() + context.find(marked).unwrap();
        let diags = analyze_in(Language::C, src).diagnostics;
        got.push((src, diags.iter().map(|d| (d.message.clone(), d.span.start, d.span.end)).collect::<Vec<_>>()));
        want.push((src, vec![(message.to_string(), start, start + marked.len())]));
    }
    assert_eq!(got, want);
}

#[test]
fn each_typedef_refusal_is_worded_and_placed() {
    assert_refusals(&[
        (
            "nat main() { typedef nat n; return 1; }",
            "a `typedef` is declared at the top level only",
            "typedef nat n",
            "typedef",
        ),
        (
            "typedef nat u64; typedef bool u64; nat main() { return 1; }",
            "the typedef `u64` is declared twice",
            "bool u64",
            "u64",
        ),
        (
            "typedef struct { nat x; } point; nat main() { struct point p = {.x = 1}; return p.x; }",
            "no `struct point` is declared",
            "struct point p",
            "point",
        ),
        ("typedef enum { A } k; nat main() { enum k v = A; return v; }", "no `enum k` is declared", "enum k v", "k"),
        (
            "struct p { nat x; }; typedef nat p; nat main() { return 1; }",
            "`p` is already declared as `struct p`",
            "nat p;",
            "p",
        ),
        (
            "typedef nat u64; nat u64() { return 1; } nat main() { return 1; }",
            "`u64` is a typedef; choose another name",
            "u64()",
            "u64",
        ),
        (
            "typedef nat u64; nat main() { nat u64 = 3; return 1; }",
            "`u64` is a typedef; choose another name",
            "nat u64 =",
            "u64",
        ),
        (
            "typedef nat u64; nat main() { nat a = 1, u64 = a; return 1; }",
            "`u64` is a typedef; choose another name",
            "u64 = a",
            "u64",
        ),
        (
            "typedef nat u64; nat f(nat u64) { return 1; } nat main() { return f(2); }",
            "`u64` is a typedef; choose another name",
            "nat u64)",
            "u64",
        ),
        (
            "typedef nat u64; nat main() { return u64; }",
            "a type cannot stand in an expression: `u64`",
            "return u64",
            "u64",
        ),
        ("typedef nat u64; nat main() { return (u64) 1; }", "a cast is not supported in rxC", "(u64) 1", "u64"),
        (
            "typedef nat a, b; nat main() { return 1; }",
            "declaring more than one typedef at once is not supported in rxC",
            "a, b",
            ",",
        ),
        (
            "struct p { nat x; }; typedef struct { nat y; } p; nat main() { return 1; }",
            "`p` is already declared as `struct p`",
            "} p;",
            "p",
        ),
        (
            "typedef nat p; typedef enum { A } p; nat main() { return 1; }",
            "the typedef `p` is declared twice",
            "} p;",
            "p",
        ),
        ("typedef nat A; enum { A }; nat main() { return 1; }", "`A` is a typedef; choose another name", "{ A }", "A"),
        (
            "enum { A }; typedef nat A; nat main() { return 1; }",
            "`A` is an enumerator of an anonymous `enum`; choose another name",
            "nat A;",
            "A",
        ),
        (
            "typedef enum { A, B } k; nat main() { nat A = 1; return A; }",
            "`A` is an enumerator of `k`; choose another name",
            "nat A =",
            "A",
        ),
        ("typedef nat *p; nat main() { return 1; }", "a pointer is not supported in rxC", "nat *p", "*"),
        ("typedef struct s { nat v; } *p; nat main() { return 1; }", "a pointer is not supported in rxC", "} *p", "*"),
        ("typedef nat a[3]; nat main() { return 1; }", "an array is not supported in rxC", "a[3]", "["),
        ("typedef nat (*p); nat main() { return 1; }", "a pointer is not supported in rxC", "(*p)", "*"),
        ("typedef nat (*p)[3]; nat main() { return 1; }", "a pointer is not supported in rxC", "(*p)", "*"),
        ("typedef void v; nat main() { return 1; }", "`void` is not supported in rxC", "void v", "void"),
    ]);
}

/// Compiled headers spell the built-in types as redextape does, so rxC, whose own are `nat` and `int`, cannot
/// give one of those names to another type.
#[test]
fn a_name_compiled_headers_write_is_reserved_in_every_declaration() {
    for name in redextape_core::ty::HEADER_TYPE_NAMES {
        let message = format!("`{name}` is reserved by compiled headers");
        for decl in [
            format!("struct {name} {{ nat x; }};"),
            format!("enum {name} {{ A, B }};"),
            format!("typedef list<nat> {name};"),
        ] {
            let src = format!("{decl} nat main() {{ return 1; }}");
            assert_refusals(&[(&src, &message, name, name)]);
        }
    }
}

/// A typedef of a function is refused once by name, and the typedef and the functions after it are read,
/// also when its parameters hold a function of their own, whose header is not the next function's, and
/// when what is refused is its return type. Each is marked at the start of the piece beside it.
#[test]
fn a_function_typedef_is_refused_by_name_and_what_follows_is_read() {
    let mut got = Vec::new();
    let mut want = Vec::new();
    for (typedef, what, piece, marked) in [
        ("typedef nat f(nat);", "a function type", "(nat)", "("),
        ("typedef nat f(nat g(nat), nat n);", "a function type", "(nat g", "("),
        ("typedef struct s { nat v; } f(nat);", "a function type", "(nat)", "("),
        ("typedef nat (f)(nat);", "a function type", "(nat)", "("),
        ("typedef nat (f)(nat g(nat));", "a function type", "(nat g", "("),
        ("typedef nat (f);", "a parenthesized name", "(f)", "("),
        ("typedef nat (*f)(nat);", "a function pointer", "*f", "*"),
        ("typedef nat (*f)(nat (*g)(nat), nat h(nat));", "a function pointer", "*f", "*"),
        ("typedef void f(nat);", "`void`", "void", "void"),
        ("typedef void (*f)(nat g(nat));", "`void`", "void", "void"),
        ("typedef list<void> f(nat g(nat));", "`void`", "void", "void"),
        ("typedef nat *f(nat g(nat));", "a pointer", "*f", "*"),
        ("typedef nat **f(nat g(nat));", "a pointer", "**f", "*"),
        ("typedef nat *(*f)(nat g(nat));", "a pointer", "*(", "*"),
        ("typedef struct s { nat v; } *f(nat g(nat));", "a pointer", "*f", "*"),
    ] {
        let src = format!("{typedef} typedef nat u64; u64 two() {{ return 2; }} nat main() {{ return two(); }}");
        let at = src.find(piece).unwrap();
        let diags = analyze_in(Language::C, &src).diagnostics;
        let index = binder::nav(Language::C, &src).unwrap();
        let defined: Vec<String> =
            index.definitions().map(|o| o.name.clone()).filter(|n| *n != "s" && *n != "v").collect();
        got.push((
            typedef,
            diags.iter().map(|d| (d.message.clone(), d.span.start, d.span.end)).collect::<Vec<_>>(),
            defined,
        ));
        want.push((
            typedef,
            vec![(format!("{what} is not supported in rxC"), at, at + marked.len())],
            ["u64", "two", "main"].map(String::from).to_vec(),
        ));
    }
    assert_eq!(got, want);
}

/// A typedef of a struct holds it for every form that needs a struct type: a compound literal, an
/// initializer, and a list of them, whose items' initializers are typed by the list's item.
#[test]
fn a_compound_literal_and_an_initializer_reach_a_struct_through_a_typedef() {
    let point = "typedef struct { nat x; nat y; } point;";
    let cases = [
        (format!("{point} nat main() {{ point p = (point){{.x = 1, .y = 2}}; return p.x + p.y; }}"), 3),
        (format!("{point} nat main() {{ point p = {{.x = 4, .y = 5}}; return p.y; }}"), 5),
        (
            format!(
                "{point} typedef list<point> pts; nat main() {{ pts xs = {{{{.x = 1, .y = 2}}}}; return head(xs).y; }}"
            ),
            2,
        ),
        (format!("{point} point make() {{ return (point){{.x = 6, .y = 0}}; }} nat main() {{ return make().x; }}"), 6),
        ("struct s { nat x; }; typedef struct s s_t; nat main() { s_t v = (s_t){.x = 7}; return v.x; }".to_string(), 7),
        (
            format!(
                "{point} typedef list<point> pts; typedef list<pts> grid; \
                 nat main() {{ grid g = {{{{{{.x = 9, .y = 0}}}}}}; return head(head(g)).x; }}"
            ),
            9,
        ),
        (
            "struct s { nat x; }; typedef list<struct s> row; typedef list<row> grid; \
             nat main() { grid g = {{{.x = 3}}}; return head(head(g)).x; }"
                .to_string(),
            3,
        ),
        (
            format!(
                "{point} typedef struct {{ point a; }} seg; \
                 nat main() {{ seg s = {{.a = {{.x = 4, .y = 0}}}}; return s.a.x; }}"
            ),
            4,
        ),
        (
            format!(
                "{point} typedef struct tag {{ point a; }} seg; \
                 nat main() {{ seg s = {{.a = {{.x = 8, .y = 0}}}}; return s.a.x; }}"
            ),
            8,
        ),
        // The most lists that can stand around a struct's initializer.
        (
            format!(
                "struct s {{ nat x; }}; typedef struct s t0; {} nat main() {{ t21 v = {}{{.x = 5}}{}; return {}v{}.x; }}",
                (1..=21).map(|i| format!("typedef list<t{}> t{i};", i - 1)).collect::<Vec<_>>().join(" "),
                "{".repeat(21),
                "}".repeat(21),
                "head(".repeat(21),
                ")".repeat(21),
            ),
            5,
        ),
    ];
    for (src, want) in cases {
        assert_eq!(value(&src), Ok(Value::Nat(want)), "{src}");
    }
}

/// A struct is found behind far more lists than its initializer can nest: the first `{` opens the list, and `.` starts
/// no item.
#[test]
fn a_struct_is_found_behind_a_long_chain_of_typedefs() {
    let chain = (1..=298).map(|i| format!("typedef list<t{}> t{i}; ", i - 1)).collect::<String>();
    let src =
        format!("struct s {{ nat x; }}; typedef struct s t0; {chain}nat main() {{ t298 v = {{.x = 5}}; return 1; }}");
    assert_eq!(reported(&src), [("expected an expression, found `.`".to_string(), ".".to_string())]);
}

/// How many times `src`'s parse says something is nested too deeply, where it says nothing else.
fn too_deep(src: &str) -> usize {
    let diags = Language::C.parse(src, ParseFor::Run).1;
    assert!(diags.iter().all(|d| d.message.ends_with("nested too deeply")), "{diags:?}");
    diags.len()
}

/// A chain of typedefs, each a list of the one before, is charged the levels its type has written out:
/// each is read at 298 levels in a declaration and refused once at 299. Uncharged, one deeper than
/// the type checker's own limit would be left to inference, and nothing would say so.
#[test]
fn a_typedef_costs_the_levels_of_the_type_it_stands_for() {
    let written =
        |n: usize| format!("int main() {{ {}nat{} x = {{}}; return length(x); }}", "list<".repeat(n), ">".repeat(n));
    let chained = |n: usize| {
        let links: String = (0..n).map(|i| format!("typedef list<t{i}> t{}; ", i + 1)).collect();
        format!("typedef nat t0; {links}int main() {{ t{n} x = {{}}; return length(x); }}")
    };
    for (n, refusals) in [(298, 0), (299, 1)] {
        assert_eq!((too_deep(&written(n)), too_deep(&chained(n))), (refusals, refusals), "{n} levels");
    }
    assert_eq!(value(&chained(298)), Ok(Value::Int(0)));
}

/// The deepest type a typedef can stand for, 299 lists, is told from another that differs only at its innermost item.
/// Left to inference, it would match the other and the mismatch would go unreported. Both uses are parameters, as a
/// local can hold only 298.
#[test]
fn a_typedef_at_the_depth_limit_keeps_its_innermost_type() {
    let chain = |name: &str, innermost: &str| {
        let links: String = (0..299).map(|i| format!("typedef list<{name}{i}> {name}{}; ", i + 1)).collect();
        format!("typedef {innermost} {name}0; {links}")
    };
    let program = |innermost: &str| {
        let chains = chain("t", "nat") + &chain("u", innermost);
        format!(
            "{chains}int f(t299 x) {{ return length(x); }} int g(u299 y) {{ return f(y); }} int main() {{ return 0; }}"
        )
    };
    assert_eq!(value(&program("nat")), Ok(Value::Int(0)));
    let refused = value(&program("bool")).unwrap_err();
    assert!(refused.starts_with("type mismatch: "), "{refused}");
}

/// A typedef of 298 lists is read at each of 1,000 uses, which hold more levels together than all of a redextape
/// program's uses of its aliases may.
#[test]
fn a_deep_typedef_is_read_however_often_it_is_used() {
    let links: String = (0..298).map(|i| format!("typedef list<t{i}> t{}; ", i + 1)).collect();
    let params: String = (0..9).map(|i| format!("t298 p{i}, ")).collect();
    let uses: String = (0..100).map(|i| format!("int f{i}({params}t298 x) {{ return length(x); }} ")).collect();
    let src = format!("typedef nat t0; {links}{uses}int main() {{ return 0; }}");
    assert_eq!(reported(&src), []);
}

/// A chain of typedefs, each a list of the one before by its tag, is checked to an end on a 1 MiB stack, where the
/// file holds a struct. The parser charges a tag that nothing declares no levels, so the type checker is what keeps
/// the chain from nesting a type as deep as the file is long. The file reports its tags, the first hundred by name, and
/// nothing about the depth.
#[test]
fn a_long_chain_of_typedefs_through_undeclared_tags_is_checked_on_a_small_stack() {
    const LINKS: usize = 6000;
    let links: String = (0..LINKS).map(|i| format!("typedef list<struct t{i}> t{}; ", i + 1)).collect();
    let src = format!("struct s {{ struct t{LINKS} m; }}; typedef nat t0; {links}nat main() {{ return 1; }}");
    let last = src.rfind(&format!("t{LINKS};")).unwrap();
    let checked = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
        let index = binder::nav(Language::C, &src).unwrap();
        let title = hover::source(Language::C, &src, last, Some(&index)).map(|answer| answer.title);
        (reported(&src), title)
    });
    let (diags, title) = checked.unwrap().join().unwrap();
    let undeclared = |i: usize| (format!("no `struct t{i}` is declared"), format!("t{i}"));
    let mut want: Vec<_> = std::iter::once(LINKS).chain(0..99).map(undeclared).collect();
    want.push((format!("{} further parse errors not reported", LINKS - 99), String::new()));
    assert_eq!(diags, want);
    assert_eq!(title, Some(format!("typedef list<struct t{}> t{LINKS}", LINKS - 1)));
}

/// A member chain costs the same read from a typedef's parameter, and in a declaration's second value, as
/// from a `struct`'s: the longest each way is the same, and a longer one is refused once.
#[test]
fn a_member_chain_through_a_typedef_or_a_second_name_costs_what_it_did() {
    let read = |ty: &str, k: usize| format!("nat f({ty} p) {{ return p{}.v; }}", ".a".repeat(k));
    let second =
        |ty: &str, k: usize| format!("nat f({ty} p) {{ nat z = 1, y = p{}.v; return y + z; }}", ".a".repeat(k));
    let program = |f: &str| format!("typedef struct s {{ nat v; struct s a; }} t; {f} nat main() {{ return 1; }}");
    for (k, refusals) in [(297, 0), (298, 1), (2000, 1)] {
        for f in [read("struct s", k), read("t", k), second("struct s", k), second("t", k)] {
            assert_eq!(too_deep(&program(&f)), refusals, "{k} members: {}", &f[..20]);
        }
    }
}

/// Each name of a declaration is a `let` of its own in the enclosing block, in order, so a later
/// name reads an earlier one and the names are as mutable as their own assignments make them.
#[test]
fn a_declaration_of_more_than_one_name_binds_each_in_its_block() {
    assert_eq!(value("nat main() { nat a = 1, b = 2; return a + b; }"), Ok(Value::Nat(3)));
    assert_eq!(value("nat main() { nat a = 1, b = a + 2; return b; }"), Ok(Value::Nat(3)));

    let program = parse("nat main() { nat a = 1, b = 2; a++; return a + b; }");
    let lets: Vec<(&str, bool)> = body(&program, "main")
        .stmts
        .iter()
        .filter_map(|s| match s {
            Stmt::Let { name, mutable, .. } => Some((name.as_str(), *mutable)),
            _ => None,
        })
        .collect();
    assert_eq!(lets, vec![("a", true), ("b", false)]);

    let program = parse("nat main() { for (nat i = 0, s = 0; i < 3; i++) { } return 0; }");
    let Some(Stmt::StepLoop { init, .. }) = body(&program, "main").stmts.first() else {
        panic!("the `for` is not a step loop");
    };
    let names: Vec<&str> = init
        .iter()
        .map(|s| match s {
            Stmt::Let { name, .. } => name.as_str(),
            other => panic!("not a `let`: {other:?}"),
        })
        .collect();
    assert_eq!(names, vec!["i", "s"]);

    // Alone as a body, a declaration is read whole: the `if` ends at its `;`.
    let src = "nat main() { if (true) nat a = 1, b = a; return 0; }";
    let span = body(&parse(src), "main").stmts[0].span();
    assert_eq!(&src[span.start..span.end], "if (true) nat a = 1, b = a;");
}

/// A later name and its value are read wherever a declaration of one name stands: in a `for`, where the
/// value may call a function defined below, in a `case`, and alone as a body.
#[test]
fn a_later_name_is_read_wherever_a_declaration_stands() {
    let cases = [
        ("nat main() { for (nat i = 0, s = g(); i < 1; i++) { return s; } return 0; } nat g() { return 5; }", 5),
        ("nat main() { switch (1) { case 1: ; nat a = 1, b = 2; return a + b; default: return 0; } }", 3),
        ("nat main() { for (nat i = 0, s = 0; i < 3; i++) { s += i; if (s == 3) return s; } return 0; }", 3),
    ];
    let got: Vec<_> = cases.iter().map(|(src, _)| (*src, value(src))).collect();
    let want: Vec<_> = cases.iter().map(|(src, n)| (*src, Ok(Value::Nat(*n)))).collect();
    assert_eq!(got, want);
}

#[test]
fn each_declaration_refusal_is_worded_and_placed() {
    assert_refusals(&[
        ("nat main() { nat a = 1, b; return a; }", "a declaration needs an initial value: `T x = e;`", "b;", "b"),
        (
            "nat main() { for (nat i = 0, s = 0; i < 3; i++) s += i; return s; }",
            "unbound variable `s`",
            "return s",
            "s",
        ),
        ("nat main() { nat a = 1, b = 2; return a; }", "unused variable: `b`", "b = 2;", "b = 2;"),
        ("nat main() { for (nat i = 0, s = 1; i < 3; i++) { } return 1; }", "unused variable: `s`", "s = 1;", "s = 1"),
        ("nat main() { if (true) nat a = 1, b = a; return 1; }", "unused variable: `b`", "b = a;", "b = a;"),
        ("nat main() { nat a = 1, *p = 0; return a; }", "a pointer is not supported in rxC", "*p", "*"),
        ("nat main() { nat a = 1, p[2] = 0; return a; }", "an array is not supported in rxC", "p[2]", "["),
        ("struct s { nat a, *p; }; nat main() { return 1; }", "a pointer is not supported in rxC", "*p", "*"),
        ("struct s { nat a, p[2]; }; nat main() { return 1; }", "an array is not supported in rxC", "p[2]", "["),
        ("struct s { nat a, b : 3; }; nat main() { return 1; }", "a bit-field is not supported in rxC", "b : 3", ":"),
        (
            "nat main() { switch (1) { nat a = 1, b = 2; default: return 1; } }",
            "a statement in a `switch` follows a `case` or `default` label",
            "nat a = 1, b = 2;",
            "nat a = 1, b = 2;",
        ),
    ]);
}

/// A later name of a declaration, or of a `struct`'s members, shares its first name's written type without
/// writing it again: navigation finds one reference at each written `point`, not one for every name.
#[test]
fn a_declaration_of_more_than_one_name_references_its_type_once() {
    let src = "typedef struct { nat x; } point; struct pair { point c, d; }; \
               nat main() { point p = {.x = 1}; point q = {.x = 2}; point a = p, b = q; return a.x + b.x; }";
    let index = binder::nav(Language::C, src).unwrap();
    let def = src.find("point;").unwrap();
    let (i, occurrence) = index.at(def).unwrap();
    assert_eq!(occurrence.def_kind(), Some(DefKind::RecordType));
    let refs: Vec<usize> = index.references_to(i).map(|o| o.span.start).collect();
    let written: Vec<usize> = src.match_indices("point ").map(|(at, _)| at).collect();
    assert_eq!(refs, written);

    // The type's own arguments too.
    let src = "typedef nat u; struct w { list<u> c, d; }; nat main() { list<u> a = {1}, b = a; return length(b); }";
    let index = binder::nav(Language::C, src).unwrap();
    let (i, _) = index.at(src.find("u;").unwrap()).unwrap();
    let refs: Vec<usize> = index.references_to(i).map(|o| o.span.start).collect();
    let written: Vec<usize> = src.match_indices("u>").map(|(at, _)| at).collect();
    assert_eq!(refs, written);
}

/// A broken function's signature ends where the next function's header starts, also one whose type is a
/// typedef's name, so that function keeps its definition and the references to it. So does a refused
/// typedef with no name or `;`.
#[test]
fn a_function_returning_a_typedef_is_read_after_a_broken_signature() {
    for broken in ["nat f(nat a", "typedef void", "typedef nat *"] {
        let src = format!("typedef nat u64; {broken}\nu64 g() {{ return 1; }} nat main() {{ return g(); }}");
        let index = binder::nav(Language::C, &src).unwrap();
        let def = src.find("g()").unwrap();
        let (i, occurrence) = index.at(def).unwrap_or_else(|| panic!("no `g` in {src}"));
        assert_eq!(occurrence.def_kind(), Some(DefKind::Fn), "{src}");
        let refs: Vec<usize> = index.references_to(i).map(|o| o.span.start).collect();
        assert_eq!(refs, [src.rfind("g()").unwrap()], "{src}");
    }
}

/// The title and lines hover shows at `offset` of `src`.
fn hovered(src: &str, offset: usize) -> Option<(String, Vec<String>)> {
    let index = binder::nav(Language::C, src).unwrap();
    hover::source(Language::C, src, offset, Some(&index)).map(|h| (h.title, h.lines))
}

/// Every member of a declaration hovers with the type written for it, the later ones too, also where a
/// typedef has its tag's name and only the written `struct` or `enum` tells the two apart.
#[test]
fn a_member_hovers_with_the_type_its_declaration_writes() {
    let src = "typedef nat u; typedef struct pt { nat x; } pt; typedef enum k { A, B } k; typedef struct { nat y; } q; \
               struct w { u a, b; pt c, d; struct pt e, f; k g, h; enum k i, j; list<pt> l, m; q n, o; }; \
               nat main() { return 1; }";
    let lines = [
        "u a",
        "u b",
        "pt c",
        "pt d",
        "struct pt e",
        "struct pt f",
        "k g",
        "k h",
        "enum k i",
        "enum k j",
        "list<pt> l",
        "list<pt> m",
        "q n",
        "q o",
    ];
    let body = src.find("struct w").unwrap();
    let got: Vec<_> = lines
        .iter()
        .map(|line| {
            let name = &line[line.len() - 1..];
            let at = src[body..]
                .match_indices(name)
                .map(|(at, _)| body + at)
                .find(|&at| matches!(&src[at - 1..at], " ") && matches!(&src[at + 1..at + 2], "," | ";"));
            hovered(src, at.unwrap())
        })
        .collect();
    let want: Vec<_> =
        lines.iter().map(|line| Some((line.to_string(), vec!["A member of `struct w`.".to_string()]))).collect();
    assert_eq!(got, want);
    let members: Vec<String> = lines.iter().map(|line| format!("{line};")).collect();
    assert_eq!(hovered(src, body + "struct ".len()), Some(("struct w".to_string(), members)));
}

/// A literal in a later name's value is hovered like one in the first's, in a block and in a `for`.
#[test]
fn a_literal_in_a_later_names_value_is_hovered() {
    let src = "nat main() { nat a = 1, b = 11; for (nat i = 0, s = 12; i < b; i++) a += s; return a; }";
    for n in [11, 12] {
        let want = Some(("nat".to_string(), vec![format!("{n}  ·  0x{n:x}  ·  0b{n:b}")]));
        assert_eq!(hovered(src, src.find(&n.to_string()).unwrap()), want, "{n}");
    }
}

/// A typedef's name is a definition its uses refer to, and hover shows it as declared.
#[test]
fn a_typedef_name_navigates_and_hovers() {
    let src = "typedef nat u64; u64 twice(u64 n) { return n + n; } nat main() { u64 a = 1; return twice(a); }";
    let index = binder::nav(Language::C, src).unwrap();
    let (i, occurrence) = index.at(src.find("u64;").unwrap()).unwrap();
    assert_eq!(occurrence.def_kind(), Some(DefKind::TypeAlias));
    assert_eq!(occurrence.extent().map(|e| (e.start, e.end)), Some((0, "typedef nat u64;".len())));
    let refs: Vec<usize> = index.references_to(i).map(|o| o.span.start).collect();
    let written: Vec<usize> = src.match_indices("u64 ").map(|(at, _)| at).collect();
    assert_eq!(refs, written);

    let at = |offset: usize| hover::source(Language::C, src, offset, Some(&index)).map(|h| (h.title, h.lines));
    assert_eq!(at(src.find("u64;").unwrap()), Some(("typedef nat u64".to_string(), Vec::new())));
    assert_eq!(at(src.find("twice(u64").unwrap()).map(|h| h.0), Some("u64 twice(u64 n)".to_string()));

    let src = "typedef struct { nat x; nat y; } point; nat main() { point p = {.x = 1, .y = 2}; return p.x; }";
    let index = binder::nav(Language::C, src).unwrap();
    let answer = hover::source(Language::C, src, src.find("point p").unwrap(), Some(&index)).unwrap();
    assert_eq!(answer.title, "typedef struct { … } point");

    // A typedef named as its tag declares no alias, and a head still reads as it was written.
    let src = "typedef struct pt { nat x; } pt; typedef enum kind { A, B } kind; \
               nat f(pt a, struct pt b, kind k, enum kind j) { return a.x + b.x + k + j; } \
               nat main() { pt p = {.x = 1}; return f(p, p, A, B); }";
    let index = binder::nav(Language::C, src).unwrap();
    let answer = hover::source(Language::C, src, src.find("f(pt").unwrap(), Some(&index)).unwrap();
    assert_eq!(answer.title, "nat f(pt a, struct pt b, kind k, enum kind j)");
    assert!(library::declares_at_top(&parse("typedef nat u64; nat main() { return 1; }"), "u64"));
}

/// An untagged `enum`'s typedef and its enumerators hover under the typedef's name, as a struct's members do.
#[test]
fn an_untagged_enum_hovers_as_its_typedef() {
    let src = "typedef enum { A, B = 4 } k; nat main() { k v = B; return v; }";
    let lines = ["A = 0".to_string(), "B = 4".to_string()];
    assert_eq!(hovered(src, src.find("k v").unwrap()), Some(("typedef enum { … } k".to_string(), lines.to_vec())));
    let of_k = vec!["An enumerator of `k`.".to_string()];
    assert_eq!(hovered(src, src.rfind('B').unwrap()), Some(("B = 4".to_string(), of_k)));
}

/// A tagged struct's extent is the `struct tag { … }` a typedef of another name holds, and the whole
/// declaration where the two share a name and it is the one definition.
#[test]
fn a_typedefs_struct_spans_what_declares_it() {
    for (src, name, extent) in [
        ("typedef struct s { nat v; } s_t; nat main() { return 1; }", "s", "struct s { nat v; }"),
        ("typedef struct s { nat v; } s_t; nat main() { return 1; }", "s_t", "typedef struct s { nat v; } s_t;"),
        ("typedef struct s { nat v; } s; nat main() { return 1; }", "s", "typedef struct s { nat v; } s;"),
        ("typedef enum k { A } k; nat main() { return 1; }", "k", "typedef enum k { A } k;"),
    ] {
        let index = binder::nav(Language::C, src).unwrap();
        let def = index.definitions().find(|o| o.name == name).unwrap();
        assert_eq!(def.extent().map(|e| &src[e.start..e.end]), Some(extent), "{name} in {src}");
    }
}

/// A tagged `typedef` a broken declaration before it ran past still declares both its names.
#[test]
fn a_typedef_inside_a_broken_declaration_declares_its_tag_and_its_name() {
    let src = "union u\ntypedef struct s { nat v; } s_t; nat main() { s_t a = {.v = 1}; struct s b = a; return b.v; }";
    let index = binder::nav(Language::C, src).unwrap();
    let uses = [src.find("s_t a").unwrap(), src.find("s b").unwrap()];
    let found: Vec<_> = uses
        .iter()
        .map(|&at| index.at(at).and_then(|(i, _)| index.get(index.definition_of(i)?)).map(|o| o.span.start))
        .collect();
    assert_eq!(found, [Some(src.find("s_t;").unwrap()), Some(src.find("s {").unwrap())]);
}

/// A compound literal through a typedef that is not its struct's own name mentions that typedef, so
/// hover, go-to-definition and references find it there as they do at any other use.
#[test]
fn a_compound_literal_through_a_typedef_refers_to_it() {
    let src = "typedef struct s { nat v; } s_t; typedef s_t s2; \
               nat main() { s_t a = (s_t){.v = 1}; s2 b = (s2){.v = 2}; return a.v + b.v; }";
    assert_eq!(value(src), Ok(Value::Nat(3)));
    let index = binder::nav(Language::C, src).unwrap();
    for (alias, title) in [("s_t", "typedef struct s s_t"), ("s2", "typedef s_t s2")] {
        let def = src.find(&format!("{alias};")).unwrap();
        let literal = src.find(&format!("({alias})")).unwrap() + 1;
        let (at, _) = index.at(literal).unwrap();
        let (defined, _) = index.at(def).unwrap();
        assert_eq!(index.definition_of(at), Some(defined), "{alias}");
        let refs: Vec<usize> = index.references_to(defined).map(|o| o.span.start).collect();
        let written: Vec<usize> = src.match_indices(alias).map(|(at, _)| at).filter(|&at| at != def).collect();
        assert_eq!(refs, written, "{alias}");
        let answer = hover::source(Language::C, src, literal, Some(&index)).unwrap();
        assert_eq!(answer.title, title, "{alias}");
    }
}

/// `f`'s answer, or a panic where it has none in ten seconds, so a parse that never ends fails its test.
fn in_time<R: Send + 'static>(what: &str, f: impl FnOnce() -> R + Send + 'static) -> R {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(f()));
    receive.recv_timeout(std::time::Duration::from_secs(10)).unwrap_or_else(|e| panic!("{e}: {what}"))
}

/// What a file reports, each message with the text it marks.
fn reported(src: &str) -> Vec<(String, String)> {
    let diags = analyze_in(Language::C, src).diagnostics;
    diags.into_iter().map(|d| (d.message, src[d.span.start..d.span.end].to_string())).collect()
}

/// Where a value starts with `{`, a typedef whose type leads back to its own name is read to an end, and the file
/// reports what is wrong with it. The way back is a tag that nothing declares, or a built-in type's name. Each
/// prefix of the file, as an editor sees it being typed, is read to an end too.
#[test]
fn a_typedef_that_leads_back_to_itself_is_read_to_an_end() {
    let undeclared = |tag: &str| (format!("no `struct {tag}` is declared"), tag.to_string());
    let built_in = |name: &str, ty: &str| {
        let mismatch = format!("type mismatch: expected `{ty}`, found `list<t2>`");
        vec![(format!("`{name}` is reserved by compiled headers"), name.to_string()), (mismatch, "{}".to_string())]
    };
    for (src, want) in [
        ("typedef list<struct t> t; nat main() { t x = {}; return 1; }", vec![undeclared("t")]),
        ("typedef list<struct t> t; typedef list<t> u; nat main() { u x = {}; return 1; }", vec![undeclared("t")]),
        (
            "typedef list<struct t> t; struct p { t m; }; nat main() { struct p v = {.m = {}}; return 1; }",
            vec![undeclared("t")],
        ),
        ("typedef list<struct b> a; typedef list<a> b; nat main() { a x = {}; return 1; }", vec![undeclared("b")]),
        ("typedef list<list<struct t>> t; nat main() { t x = {{}, {{}}}; return 1; }", vec![undeclared("t")]),
        (
            "typedef list<struct t> t; nat main() { t x = {.m = 1}; return 1; }",
            vec![
                undeclared("t"),
                ("this initializer needs its type: write `(struct name){…}`".to_string(), "{.m = 1}".to_string()),
            ],
        ),
        (
            "typedef list<struct t> t; nat main() { t x = {}; return 1; } struct t",
            vec![
                undeclared("t"),
                undeclared("t"),
                ("expected a function name, found the end of the file".to_string(), String::new()),
            ],
        ),
        ("typedef list<nat> Nat; nat main() { nat x = {}; return 1; }", built_in("Nat", "nat")),
        ("typedef list<int> Int; nat main() { int x = {}; return 1; }", built_in("Int", "int")),
        ("typedef list<bool> Bool; nat main() { bool x = {}; return 1; }", built_in("Bool", "bool")),
    ] {
        assert_eq!(in_time(src, move || reported(src)), want, "{src}");
        for (typed, _) in src.char_indices() {
            in_time(&src[..typed], move || {
                let index = binder::nav(Language::C, &src[..typed]);
                (
                    analyze_in(Language::C, &src[..typed]).diagnostics.len(),
                    hover::source(Language::C, &src[..typed], typed.saturating_sub(1), index.as_ref()).is_some(),
                )
            });
        }
    }
}

/// A loop of typedefs is left whatever its length, and however many typedefs lead into it: `t0` leads through the
/// first `entry` of them to a loop of `round` more.
#[test]
fn a_loop_of_typedefs_is_left_whatever_its_length_and_the_way_in() {
    for entry in 0..=32 {
        for round in 1..=33 {
            let last = entry + round - 1;
            let before = (0..last).rev().map(|i| format!("typedef list<t{}> t{i}; ", i + 1)).collect::<String>();
            let src = format!("typedef list<struct t{entry}> t{last}; {before}nat main() {{ t0 x = {{}}; return 1; }}");
            let want = (format!("no `struct t{entry}` is declared"), format!("t{entry}"));
            let parsed = src.clone();
            assert_eq!(in_time(&src, move || reported(&parsed)), [want], "{src}");
        }
    }
}

/// An initializer of a `nat`, `int` or `bool` is read as one of the typedef named `Nat`, `Int` or `Bool`, so the
/// parser's error comes before type checking can refuse the name. `list<…>` is not, so the `List` row writes the
/// typedef's name.
#[test]
fn an_initializer_of_a_built_in_type_is_read_through_a_typedef_of_its_name() {
    for (name, ty) in [("Nat", "nat"), ("Int", "int"), ("Bool", "bool"), ("List", "List")] {
        let src = format!("struct p {{ nat v; }}; typedef struct p {name}; nat main() {{ {ty} x = {{}}; return 1; }}");
        assert_eq!(reported(&src), [("name each member: `{.v = …}`".to_string(), "{}".to_string())], "{src}");
    }
}
