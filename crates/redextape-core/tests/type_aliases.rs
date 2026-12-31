//! Type aliases end to end: each demo's value and its Core beside the same program with its types written
//! out, `type` as an ordinary name, the order aliases are read in, each refused program's message and place,
//! what an alias costs, and how one formats.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::desugar::desugar_mapped;
use redextape_core::language::Language;
use redextape_core::parser::parse;
use redextape_core::pattern::Sums;
use redextape_core::tm::RxmHeader;
use redextape_core::ty::{Ty, ground, show};
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{Diagnostic, Severity, analyze, analyze_in, format, run};
use std::fmt::Write as _;

/// Each program, the same one with its types written out, and its value as the reference prints it. The
/// programs are `three_way_oracle.rs`'s `TYPE_ALIAS_DEMOS` and then its `TYPE_ALIAS_WIDE_DEMOS`.
const DEMOS: &[(&str, &str, &str)] = &[
    (
        "type Pair = (Int, Int); fn swap(p: Pair) -> Pair { (p.1, p.0) } let p: Pair = (3, 4); swap(p)",
        "fn swap(p: (Int, Int)) -> (Int, Int) { (p.1, p.0) } let p: (Int, Int) = (3, 4); swap(p)",
        "(4, 3)",
    ),
    (
        "type Pair = (Int, Int); type Pairs = List<Pair>; fn total(xs: Pairs) -> Int { let mut s = 0; for (a, b) in xs { s += a * b; } s } total([(1, 2), (3, 4)])",
        "fn total(xs: List<(Int, Int)>) -> Int { let mut s = 0; for (a, b) in xs { s += a * b; } s } total([(1, 2), (3, 4)])",
        "14",
    ),
    ("let q: A = (1, true); type A = (B, Bool); type B = Int; q", "let q: (Int, Bool) = (1, true); q", "(1, true)"),
    (
        "struct Road { len: Metres, lanes: Nat } type Metres = Int; type R = Road; fn longer(r: R) -> R { Road { len: r.len + 5, ..r } } longer(Road { len: 2, lanes: 3 })",
        "struct Road { len: Int, lanes: Nat } fn longer(r: Road) -> Road { Road { len: r.len + 5, ..r } } longer(Road { len: 2, lanes: 3 })",
        "Road { len: 7, lanes: 3 }",
    ),
    (
        "enum Tree { Node(Int, Kids) } type Kids = List<Tree>; fn sum(t: Tree) -> Int { match t { Tree::Node(v, ks) => { let mut s = v; for k in ks { s += sum(k); } s } } } sum(Tree::Node(1, [Tree::Node(2, []), Tree::Node(4, [])]))",
        "enum Tree { Node(Int, List<Tree>) } fn sum(t: Tree) -> Int { match t { Tree::Node(v, ks) => { let mut s = v; for k in ks { s += sum(k); } s } } } sum(Tree::Node(1, [Tree::Node(2, []), Tree::Node(4, [])]))",
        "7",
    ),
    (
        "type Op = fn(Int) -> Int; fn twice(f: Op, x: Int) -> Int { f(f(x)) } twice(|y| y * 3, 2)",
        "fn twice(f: fn(Int) -> Int, x: Int) -> Int { f(f(x)) } twice(|y| y * 3, 2)",
        "18",
    ),
    (
        "type Found = Option<Int>; fn or_nine(x: Found) -> Int { x.unwrap_or(9) } (or_nine(Option::Some(2)), or_nine(Option::None))",
        "fn or_nine(x: Option<Int>) -> Int { x.unwrap_or(9) } (or_nine(Option::Some(2)), or_nine(Option::None))",
        "(2, 9)",
    ),
    ("type Option = Int; let x: Option = 3; x + 1", "let x: Int = 3; x + 1", "4"),
    (
        "type T = Bool; fn id<T>(x: T) -> T { x } let b: T = true; (id(4), b)",
        "fn id<T>(x: T) -> T { x } let b: Bool = true; (id(4), b)",
        "(4, true)",
    ),
    (
        "let mut type = 1; type = type + 2; struct Row { type: Int } let r = Row { type: type }; r.type + type",
        "let mut kind = 1; kind = kind + 2; struct Row { kind: Int } let r = Row { kind: kind }; r.kind + kind",
        "6",
    ),
    (
        "type Name = String; fn hi(n: Name) -> Name { \"a\" + n } hi(\"b\")",
        "fn hi(n: String) -> String { \"a\" + n } hi(\"b\")",
        "\"ab\"",
    ),
];

fn ty_of(src: &str) -> Ty {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors in {src:?}: {ds:?}");
    result_type(&prog.unwrap()).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"))
}

fn printed(src: &str) -> String {
    let v = run(src).unwrap_or_else(|e| panic!("{src} did not run: {e:?}"));
    format_value_capped(&v, &ty_of(src), MAX_PRINT_NODES).unwrap()
}

fn errors(src: &str) -> Vec<Diagnostic> {
    analyze(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect()
}

fn messages(src: &str) -> Vec<String> {
    errors(src).into_iter().map(|d| d.message).collect()
}

/// `type T0 = (Int, Int);` and `n - 1` more, each a pair of the one before.
fn doublings(n: usize) -> String {
    let mut src = "type T0 = (Int, Int);".to_string();
    for i in 1..n {
        let _ = write!(src, " type T{i} = (T{0}, T{0});", i - 1);
    }
    src
}

#[test]
fn each_demo_has_its_value() {
    for (src, written_out, value) in DEMOS {
        assert_eq!(analyze(src).diagnostics, vec![], "{src}");
        assert_eq!(printed(src), *value, "{src}");
        assert_eq!(show(&ground(ty_of(src))), show(&ground(ty_of(written_out))), "{src}");
    }
}

/// An alias lowers to nothing: the Core, node ids included, is the program's with the types written out.
/// Statements lower last to first, so an alias below another statement would shift that statement's ids if it
/// took one.
#[test]
fn an_alias_changes_no_core() {
    for (src, written_out, _) in DEMOS {
        let ids = |src: &str| format!("{:?}", desugar_mapped(&parse(src).0.unwrap()).0);
        assert_eq!(ids(src), ids(written_out).replace("\"kind\"", "\"type\""), "{src}");
    }
}

/// `type` is the keyword only before a name, so every place that takes a name still takes it.
#[test]
fn type_is_still_a_name() {
    for (src, want) in [
        ("let type = 1; type + 1", "2"),
        ("let mut type = 1; type = 3; type", "3"),
        ("fn type(x) { x + 1 } type(1)", "2"),
        ("fn f(type: Int) -> Int { type * 2 } f(4)", "8"),
        ("struct Row { type: Int } let s = Row { type: 5 }; s.type", "5"),
        ("struct type { x: Int } let t: type = type { x: 1 }; t", "type { x: 1 }"),
        ("struct P { type: Int } let P { type } = P { type: 7 }; type", "7"),
        ("enum type { A, B } match type::B { type::A => 1, type::B => 2 }", "2"),
        ("let xs = [1, 2]; let mut s = 0; for type in xs { s += type; } s", "3"),
        ("match [1, 2] { [_, type @ ..] => type, [] => [] }", "[2]"),
        ("[1, 2].map(|type| type + 1)", "[2, 3]"),
        // An alias may be named `type` too, and a comment may stand between the two words.
        ("type type = Int; let x: type = 4; x", "4"),
        ("type // the length\n Metres = Int; let x: Metres = 4; x", "4"),
    ] {
        assert_eq!(printed(src), want, "{src}");
    }
}

/// An alias stands for its type in a message, a printed value and a compiled header.
#[test]
fn an_alias_is_shown_as_what_it_stands_for() {
    let src = "type Pair = (Int, Int); let p: Pair = (1, true); p";
    let found = errors(src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].message, "type mismatch: expected `Int`, found `Bool`");
    let src = "struct P { at: Spot } type Spot = (Int, Kind); type Kind = List<Bool>; type Q = P; let q: Q = P { at: (1, [true]) }; q";
    assert_eq!(printed(src), "P { at: (1, [true]) }");
    let header = RxmHeader::for_type(&ty_of(src)).expect("a header");
    let out = "struct P { at: (Int, List<Bool>) } let q: P = P { at: (1, [true]) }; q";
    assert_eq!(Some(header), RxmHeader::for_type(&ty_of(out)));
}

/// Aliases, enums and structs may be used above their declaration, in any order.
#[test]
fn aliases_resolve_in_any_order() {
    for (src, want) in [
        ("let q: A = (1, true); type A = (B, Bool); type B = Int; q", "(1, true)"),
        // One no code uses is not warned about.
        ("type A = Int; 1", "1"),
        ("type A = List<B>; type B = (C, C); type C = Int; let x: A = [(1, 2)]; x", "[(1, 2)]"),
        ("type C = Int; type B = (C, C); type A = List<B>; let x: A = [(1, 2)]; x", "[(1, 2)]"),
        ("type A = S; struct S { b: B } type B = E; enum E { V(A2) } type A2 = Int; S { b: E::V(3) }", "S { b: V(3) }"),
    ] {
        assert_eq!(analyze(src).diagnostics, vec![], "{src}");
        assert_eq!(printed(src), want, "{src}");
    }

    // One read before an alias its target names would leave that part open, and take a value of any type there.
    let mismatch = "type mismatch: expected `Int`, found `Bool`";
    for src in [
        "type B = Int; type A = (B, Bool); let q: A = (true, true); 1",
        "type A = (B, Bool); type B = Int; let q: A = (true, true); 1",
        "let q: A = (true, true); type A = (B, Bool); type B = Int; 1",
        "struct S { b: A } type A = C; type C = B; type B = Int; S { b: true }",
    ] {
        assert_eq!(messages(src), [mismatch], "{src}");
    }
}

/// rxC reads its typedefs in the order they are written, so a chain through tags that nothing declares nests no
/// type where each names the tag of one below it, and a small stack holds it however long it is.
#[test]
fn a_typedef_does_not_read_the_ones_below_it() {
    let chain: String = (1..=6_000).rev().map(|i| format!("typedef list<struct t{}> t{i}; ", i - 1)).collect();
    let src = format!("struct s {{ struct t6000 m; }}; typedef nat t0; {chain}nat main() {{ return 1; }}");
    let found = std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || analyze_in(Language::C, &src).diagnostics)
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(found[0].message, "no `struct t6000` is declared");
}

/// A set of aliases that reach one another is refused once, at its first, whatever leads into it, and a
/// cycle through an `enum`'s or a `struct`'s fields is none.
#[test]
fn a_cycle_is_one_error() {
    for (src, message, at) in [
        ("type A = List<B>; type B = (A, Int); 1", "the type alias `A` stands for itself: `A` → `B` → `A`", 5),
        ("type A = A; 1", "the type alias `A` stands for itself: `A` → `A`", 5),
        ("type Option = Option<Int>; 1", "the type alias `Option` stands for itself: `Option` → `Option`", 5),
        // `C` leads into the set and is not of it, and neither `A` nor `C` adds a mismatch where it is used.
        (
            "type C = A; type A = List<B>; type B = (A, Int); let c: C = 1; let d: C = true; let a: A = 1; 1",
            "the type alias `A` stands for itself: `A` → `B` → `A`",
            17,
        ),
        // Two ways back: the shortest is shown, and the set is still one error.
        (
            "type A = (B, C); type B = C; type C = fn(A) -> Int; 1",
            "the type alias `A` stands for itself: `A` → `C` → `A`",
            5,
        ),
    ] {
        let found = errors(src);
        assert_eq!(found.len(), 1, "{src}: {found:?}");
        assert_eq!((found[0].message.as_str(), found[0].span.start), (message, at), "{src}");
    }
    let through_types = "enum Tree { Node(Int, Kids) } type Kids = List<Tree>; struct S { next: Next } type Next = List<S>; \
                         (S { next: [] }, Tree::Node(1, []))";
    assert_eq!(analyze(through_types).diagnostics, vec![]);

    // Eight names are written in full, and a ninth ends the message.
    let ring = |n: usize| (0..n).map(|i| format!("type A{i} = A{}; ", (i + 1) % n)).collect::<String>() + "1";
    let eight = "`A0` → `A1` → `A2` → `A3` → `A4` → `A5` → `A6` → `A7` → ";
    assert_eq!(messages(&ring(8)), [format!("the type alias `A0` stands for itself: {eight}`A0`")]);
    assert_eq!(messages(&ring(9)), [format!("the type alias `A0` stands for itself: {eight}…")]);
}

/// The copies an alias's target makes, and those of its uses, are priced before they are made.
#[test]
fn aliases_are_priced() {
    // `T12` is 16,383 nodes and `T13` would copy it twice. Every alias above it names one that is too large,
    // so it has no error of its own, though each is small beside a `T13` that stands for nothing.
    assert_eq!(messages(&(doublings(13) + " 1")), Vec::<String>::new());
    let hundred = doublings(100) + " 1";
    let found = errors(&hundred);
    assert_eq!(found.len(), 1, "{found:?}");
    let t13 = "the type alias `T13` exceeds the type expansion limit";
    assert_eq!(found[0].message, t13);
    assert_eq!(&hundred[found[0].span.start - 5..found[0].span.end], "type T13");
    // What else is wrong with such an alias is still said, but not that it is too large by itself.
    assert_eq!(messages(&(doublings(14) + " type M = (T13, Foo); 1")), [t13, "unknown type `Foo`"]);
    assert_eq!(messages(&(doublings(14) + " type M = (T13, T12, T12, T12); 1")), [t13]);

    // Uses anywhere else share one budget, of which the twelve targets take 16,354 nodes and thirty of `T11`'s
    // 8,191 just fit the rest. `T11` is within its own limit, so the use past the budget says whose limit it
    // is, and no use after it says so again.
    let uses = |n: usize| " let f = |x: T11| 1;".repeat(n);
    assert_eq!(messages(&(doublings(12) + &uses(30) + " 1")), Vec::<String>::new());
    let limit = "the program's uses of type aliases exceed the type expansion limit";
    let past = doublings(12) + &uses(34) + " 1";
    let found = errors(&past);
    assert_eq!(found.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(), [limit]);
    assert_eq!(found[0].span.start, past.match_indices(": T11").nth(30).unwrap().0 + 2);
    // So do the targets that name one large alias, each of which is within its own limit.
    let targets: String = (0..40).map(|i| format!(" type U{i} = T11;")).collect();
    assert_eq!(messages(&(doublings(12) + &targets + " 1")), [limit]);
    // The program has one budget, so a target that ran past it has said so for the bodies too.
    assert_eq!(messages(&(doublings(12) + &targets + &uses(34) + " 1")), [limit]);
    // Discarded code, which is checked after the rest and by itself, draws on it as well.
    let dead = |live: usize, dead: usize| {
        doublings(12)
            + &uses(live)
            + " fn g() { return 1;"
            + &uses(dead)
            + " } fn h() { return 1;"
            + &uses(dead)
            + " } 1"
    };
    assert_eq!(messages(&dead(10, 10)), Vec::<String>::new());
    assert_eq!(messages(&dead(20, 6)), [limit]);
    assert_eq!(messages(&dead(34, 34)), [limit]);

    // A chain costs its length, not its depth in calls.
    let chain: String = (0..19_000).map(|i| format!("type A{i} = A{}; ", i + 1)).collect();
    let chain = chain + "type A19000 = Int; let x: A0 = 1; x";
    let found = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || (messages(&chain), run(&chain).map(|v| format!("{v:?}")).ok()))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(found, (Vec::new(), Some("Int(1)".to_string())));
}

/// A use may nest an alias as deep as a type may be written out, and no deeper.
#[test]
fn an_alias_nests_as_deep_as_a_written_type() {
    let lists = |n: usize, inner: &str| "List<".repeat(n) + inner + &">".repeat(n);
    let ok = format!("type D = {}; type E = {}; let x: E = []; let y: D = []; 1", lists(140, "Int"), lists(140, "D"));
    assert_eq!(messages(&ok), Vec::<String>::new());
    let at_use = format!("type D = {}; let x: {} = []; 1", lists(160, "Int"), lists(160, "D"));
    assert_eq!(messages(&at_use), ["the type alias `D` exceeds the type expansion limit"]);
    let in_target = format!("type D = {}; type E = {}; 1", lists(160, "Int"), lists(160, "D"));
    assert_eq!(messages(&in_target), ["the type alias `E` exceeds the type expansion limit"]);
    // A tuple is a level too.
    let tuples = |n: usize| "(".repeat(n) + "D" + &", Int)".repeat(n);
    let d = format!("type D = {};", lists(280, "Int"));
    assert_eq!(messages(&format!("{d} let f = |x: {}| 1; 1", tuples(10))), Vec::<String>::new());
    assert_eq!(messages(&format!("{d} type E = {}; 1", tuples(10))), Vec::<String>::new());
    let at_use = format!("{d} let f = |x: {}| 1; 1", tuples(30));
    assert_eq!(messages(&at_use), ["the type alias `D` exceeds the type expansion limit"]);
    let in_target = format!("{d} type E = {}; 1", tuples(30));
    assert_eq!(messages(&in_target), ["the type alias `E` exceeds the type expansion limit"]);
}

#[test]
fn a_nested_alias_is_refused() {
    let top = "a type declaration must be at the top level of the program";
    for src in [
        "{ type A = Int; 1 }",
        "fn f() { type A = Int; 1 } f()",
        "type B = Int; { type A = Int; 1 }",
        "if true { type A = Int; }",
        // Discarded code is checked apart.
        "fn f() { return 1; type A = Int; } f()",
    ] {
        let found = errors(src);
        assert_eq!(found.len(), 1, "{src}: {found:?}");
        assert_eq!(found[0].message, top, "{src}");
        assert_eq!(found[0].span.start, src.find("type A").unwrap() + 5, "{src}");
    }
}

/// An alias refused at its declaration says no more where it is used: each use is a type of its own, and a
/// literal, a pattern or a path through it is left alone.
#[test]
fn a_refused_alias_is_one_error() {
    for (src, message) in [
        ("type A = Foo; let x: A = 1; let y: A = true; 1", "unknown type `Foo`"),
        ("type A = (Foo, Int); let x: A = (1, 1); let y: A = (true, 1); 1", "unknown type `Foo`"),
        ("type A = List<Foo>; let x: A = [1]; let y: A = [true]; 1", "unknown type `Foo`"),
        ("type A = Option<Foo>; let x: A = Option::Some(1); let y: A = Option::Some(true); 1", "unknown type `Foo`"),
        ("type A = Foo; type B = (A, A); let x: B = (1, true); let y: B = (true, 1); 1", "unknown type `Foo`"),
        ("type A = Foo; A { x: 1 }", "unknown type `Foo`"),
        ("type A = Foo; A { x: 1 } == A { x: 1 }", "unknown type `Foo`"),
        ("type A = Foo; A::B", "unknown type `Foo`"),
        ("type A = Foo; A::B(1)", "unknown type `Foo`"),
        ("type A = Foo; let A { x } = 1; x", "unknown type `Foo`"),
        ("type A = Foo; match 1 { A { x } => x }", "unknown type `Foo`"),
        ("type A = Foo; match 1 { A::B => 1, A::C(x) => x }", "unknown type `Foo`"),
        (
            "type A = A; let x: A = 1; let y: A = true; match x { A { z } => z }",
            "the type alias `A` stands for itself: `A` → `A`",
        ),
        (
            "type A = List<_>; let x: A = 1; let y: A = true; 1",
            "a type alias must be written out in full: `_` is not allowed here",
        ),
    ] {
        assert_eq!(messages(src), [message], "{src}");
    }
}

/// Each declaration of `_` is refused as what it is: one that was refused has not taken the name.
#[test]
fn every_declaration_of_a_type_named_with_an_underscore_is_refused() {
    let src = "type _ = Int; enum _ { A } struct _ { x: Int } type _ = Nat; 1";
    let (alias, an_enum, a_struct) =
        ("`_` cannot name a type alias", "`_` cannot name an enum", "`_` cannot name a struct");
    assert_eq!(messages(src), [alias, an_enum, a_struct, alias]);
}

/// Each refused program with its one error and the text the error is at.
const REFUSED: &[(&str, &str, &str)] = &[
    ("type Pair<T> = (T, T); 1", "a type alias takes no type parameters", "<T> "),
    ("type A = Int; type A = Nat; 1", "the type `A` is declared twice", "A = Nat"),
    ("type A = Int; struct A { x: Int } 1", "the type `A` is declared twice", "A {"),
    ("type A = Int; enum A { V } 1", "the type `A` is declared twice", "A {"),
    ("struct A { x: Int } type A = Int; 1", "the type `A` is declared twice", "A ="),
    ("enum A { V } type A = Int; 1", "the type `A` is declared twice", "A ="),
    ("type Int = Nat; 1", "`Int` is a built-in type and cannot be declared", "Int ="),
    ("type Unit = Nat; 1", "`Unit` is reserved by compiled headers", "Unit ="),
    ("type _ = Int; 1", "`_` cannot name a type alias", "_ ="),
    ("type U = (); 1", "`()` is not a type: a tuple type needs two or more parts", "()"),
    ("type L = List<_>; 1", "a type alias must be written out in full: `_` is not allowed here", "_>"),
    ("type L = _; 1", "a type alias must be written out in full: `_` is not allowed here", "_;"),
    ("type N = Int; let x: N<Int> = 1; 1", "`N` takes no type arguments", "N<Int>"),
    ("type N = Foo; 1", "unknown type `Foo`", "Foo"),
    ("type A = Int 1", "expected `;`", "1"),
    ("type A Int; 1", "expected `=`", "Int"),
    ("type A = ; 1", "expected a type", "; 1"),
    (
        "struct Point { x: Int } type P = Point; P { x: 1 }",
        "`P` is a type alias and cannot build or match a value; write `Point`",
        "P { x: 1",
    ),
    (
        "struct Point { x: Int } type P = Point; let P { x } = Point { x: 1 }; x",
        "`P` is a type alias and cannot build or match a value; write `Point`",
        "P { x }",
    ),
    (
        "type O = Option<Int>; O::Some(true)",
        "`O` is a type alias and cannot build or match a value; write `Option`",
        "O::Some",
    ),
    (
        "type O = Option<Int>; O::None",
        "`O` is a type alias and cannot build or match a value; write `Option`",
        "O::None",
    ),
    (
        "type O = Option<Int>; match Option::Some(1) { O::Some(x) => x, _ => 0 }",
        "`O` is a type alias and cannot build or match a value; write `Option`",
        "O::Some",
    ),
    ("type P = (Int, Int); P { x: 1 }", "`P` is a type alias and cannot build or match a value", "P { x"),
    (
        "type Option = Int; Option::Some(1)",
        "`Option` is a type alias and cannot build or match a value",
        "Option::Some",
    ),
    (
        "type Option = Int; [1].get(0)",
        "`get` uses the library's `Option`, and this program declares a different `Option`",
        "[1].get(0)",
    ),
    // An alias between two `fn`s ends their run.
    ("fn f() { g() } type A = Int; fn g() { 1 } f()", "unbound variable `g`", "g() }"),
];

#[test]
fn each_refused_program_names_what_is_wrong_where() {
    for &(src, message, at) in REFUSED {
        let found = errors(src);
        assert_eq!(found.len(), 1, "{src}: {found:?}");
        assert_eq!(found[0].message, message, "{src}");
        assert_eq!(found[0].span.start, src.rfind(at).unwrap(), "{src}: {:?}", found[0].span);
    }
}

/// The table coverage and desugar read counts an alias's name as taken, as the type checker does, so neither
/// builds a value of a declaration the other refused.
#[test]
fn an_alias_takes_its_name_from_a_later_declaration() {
    let sums = |src: &str| Sums::of(&parse(src).0.unwrap());
    let refused = sums("type A = Int; enum A { V } type B = Int; struct B { x: Int }");
    assert!(refused.get("A").is_none() && refused.record("B").is_none());
    let kept = sums("enum A { V } type A = Int; struct B { x: Int } type B = Int;");
    assert!(kept.get("A").is_some() && kept.record("B").is_some());
    let blank = sums("enum _ { A } struct _ { x: Int } type _ = Int;");
    assert!(blank.get("_").is_none() && blank.record("_").is_none(), "`_` is refused as a type's name");
}

/// Aliases are read after the ones they name, and their errors still come in the order they are written.
#[test]
fn errors_in_aliases_come_in_source_order() {
    assert_eq!(messages("type A = (B, Foo); type B = Bar; 1"), ["unknown type `Foo`", "unknown type `Bar`"]);
}

/// An alias prints on one line with the target as any type prints, and the comments and blank lines around
/// it stay where they are.
#[test]
fn an_alias_formats_and_reads_back() {
    for (src, want) in [
        ("type  A=(Int,Int);1", "type A = (Int, Int);\n1\n"),
        ("type A\n=\nfn( Int,(Bool) )->List< Nat >\n; 1", "type A = fn(Int, Bool) -> List<Nat>;\n1\n"),
        (
            "// first\ntype A = Int; // trailing\n\n\n// before B\ntype B=A;\n// after\n\nlet x: B = 1;\nx",
            "// first\ntype A = Int; // trailing\n\n// before B\ntype B = A;\n// after\n\nlet x: B = 1;\nx\n",
        ),
        (
            "type type=Int;let mut type:type=1;type=type+1;type",
            "type type = Int;\nlet mut type: type = 1;\ntype = type + 1;\ntype\n",
        ),
    ] {
        assert_eq!(format(src).as_deref(), Ok(want), "{src}");
        assert_eq!(format(want).as_deref(), Ok(want), "{want} formats to itself");
    }
    // A comment inside one moves out of it, as it does from any statement, and is kept.
    let inside = format("type // why\nA = // what\nInt;\n1").unwrap();
    assert_eq!(inside.matches("//").count(), 2, "{inside}");
    assert_eq!(format(&inside).as_ref(), Ok(&inside));
    for (src, ..) in DEMOS {
        let formatted = format(src).unwrap();
        assert_eq!(format(&formatted).as_ref(), Ok(&formatted), "{src}");
        assert_eq!(printed(&formatted), printed(src), "{src}");
    }
}
