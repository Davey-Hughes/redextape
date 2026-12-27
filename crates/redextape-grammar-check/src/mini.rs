//! The mini-language's grammar: its generated parser, its highlight queries, its capture table, and
//! the thin wrappers over `analysis::classify_source` that make it the mini-language's authority.

use crate::grammar::{Grammar, compare_classified};
use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn tree_sitter_redextape() -> *const ();
}

/// Hand-written corpus. Covers what `arb_expr_over` cannot reach: `fn`, `while`, `for` over `..`, `..=` and a list,
/// compound assignment, closures, UFCS chains, list literals, comments, `mut`, `else if`, `&&`, `||`, `!`, the `||`
/// closure, closure bars run together into one `||`, type annotations, an `if` without `else`, `break`, `continue`,
/// `return`, `match` with its patterns, ranges as values, and enum declarations with the paths that name their
/// variants, and structs with field access and assignment, variant patterns, `if let` and `while let`, struct
/// patterns in a `match`, a `let`, a `for` and parameters, range patterns, `name @ pattern` in each place a pattern
/// stands, `loop` with `break` values and exits where a value is wanted, loop labels, `let … else` and `?`, exits and
/// closures in heads, and type aliases, with `type` as a name.
pub const CORPUS: &[(&str, &str)] = &[
    ("empty", ""),
    ("tail expression only", "1 + 2 * 3"),
    ("comparison and booleans", "if 1 == 1 { true } else { false }"),
    ("let and mut", "let mut acc = 0;\nacc"),
    ("assignment", "let mut n = 3;\nn = n - 1;\nn"),
    ("function and call", "fn double(n) { n * 2 }\ndouble(21)"),
    ("while loop", "let mut n = 3;\nwhile n > 0 { n = n - 1; }\nn"),
    ("closure", "let add1 = |x| x + 1;\nadd1(1)"),
    ("closure with two parameters", "let add = |a, b| a + b;\nadd(1, 2)"),
    ("ufcs chain", "[3, 1, 2].map(|x| x + 1).fold(0, |a, b| a + b)"),
    ("trailing commas", "fn f(a, b,) { a + b }\nf(1, 2,)"),
    ("comments", "// leading\nlet x = 1; // trailing\nx + 1"),
    ("nested blocks", "let x = { let y = 1; y + 1 };\nx"),
    ("else if chain", "fn sign(n) { if n > 5 { 2 } else if n > 0 { 1 } else { 0 } }\nsign(3)"),
    ("boolean operators", "let a = 3;\nlet t = || !(a > 5) && a > 1 || a == 0;\nt()"),
    (
        "closures returning closures through one `||`",
        "let k = |x||y| x;\nlet j = |x,||y| x;\nlet h = | ||y| y;\nlet g = |x||| x;\n\
         k(1)(2) + j(1)(2) + h()(3) + g(4)()",
    ),
    ("for loop", "let mut s = 0;\nfor i in 0..3 { s = s + i; }\ns"),
    ("for loop over a range in parentheses", "let mut s = 0;\nfor i in (0..3) { s = s + i; }\ns"),
    ("ranges and list methods", "let xs = (1..=3).map(|x| x * 2);\nxs.len() + (0..(match 0 { _ => 2 })).sum()"),
    ("division and remainder", "let q = 17 / 5; // a quotient\nq % 2"),
    ("string and character literals", "let s = \"h\\\"i\\n\\u{e9}€\";\n['a', '\\'', '\\u{21}'].string()"),
    ("an empty string and a conversion", "code('0') + \"\".chars().fold(0, |a, c| a + code(c))"),
    ("tuples and projections", "let t = ((1, 2), [3],);\nlet (a, b,) = t.0;\n(a + b, t.1)"),
    // No `>=` closing a type's arguments: the grammar's module doc says why that one spelling differs.
    (
        "type annotations",
        "fn pick<T, U,>(p: (T, U), f: fn(T) -> U) -> List<U> { [f(p.0), p.1] }\n\
         let xs: List<_> = pick((1, 2), |x: Nat| x);\nlet g: fn() -> (Nat) = || 1;\nxs.head() + g()",
    ),
    (
        "early exits and an if without else",
        "fn f(n) {\n    for i in 0..n {\n        if i == 1 { continue; }\n        if i == 3 { break; }\n    }\n\
         if n > 9 { return; }\n    return n * 2;\n}\nf(4)",
    ),
    ("inclusive range and a list loop", "let mut s = 0;\nfor i in 1..=3 { s += i; }\nfor x in [4, 5] { s += x; }\ns"),
    ("every compound assignment", "let mut a = 9;\na += 1; // ten\na -= 2;\na *= 3;\na /= 4;\na %= 5;\na"),
    (
        "match with patterns, alternatives and guards",
        "fn f(p) {\n    match p {\n        (0 | 1, [h, t @ ..]) if h > 0 => h + f((0, t)),\n        \
         (n, []) => match 'c' { 'c' => n, _ => 0 },\n        (_, [_, ..]) => { 1 }\n    }\n}\nlet (a, (b, _)) = (1, (2, 3));\n\
         let s = match \"ab\" { \"ab\" => 1, _ => 0 };\nf((a, [b])) + s",
    ),
    ("grouped match statement", "(match 0 { _ => {} }) let x = 1; x"),
    (
        "structs, literals, field paths and a called field",
        "struct In { v: Nat }\nstruct Out<T,> { i: In, f: fn(Nat) -> T, }\nlet v = 1;\n\
         let mut o = Out { i: In { v }, f: |n| n };\no.i.v += 2;\nlet p = Out { i: In { v: 3 }, ..o };\n\
         if (In { v: 0 }).v == 0 { (p.f)(o.i.v) } else { p.i.v }",
    ),
    (
        "panic and assert",
        "fn get(xs) { if is_empty(xs) { panic((\"empty\")) } else { head(xs) } }\n\
         assert(get([1]) == 1, (\"first\"));\nassert(true,);\nget([2])",
    ),
    (
        "enums and paths",
        "let x = [1, 2].map(Option::Some); // above its declaration\nenum Option<T> { None, Some(T) }\n\
         enum Void {}\nenum Op<A, B,> {\n    Inc(fn(Nat) -> Nat,),\n    Pair((A, B), List<Option<A>>),\n}\n\
         (x, Op::Inc(|n| n + 1), Option::None)",
    ),
    (
        "variant patterns, if let and while let",
        "enum Option<T> { None, Some(T) }\nfn f(o, a, b) {\n    match o {\n        Option::Some(Option::None | Option::Some(_),) => 1,\n        \
         Option::None => 0,\n    }\n}\nlet mut q = [Option::Some(1)]; // a queue\nwhile let [Option::Some(x), r @ ..] = q { q = r; }\n\
         if let true = (1 > 0 && 2 > 1) { 1 } else if 1 > 2 { 2 } else if let Option::Some(y) = Option::Some(3) { y } else { 0 }",
    ),
    (
        "struct patterns in a match, a let, a for and parameters",
        "struct Point { x: Nat, y: Nat }\nstruct Empty {}\nfn norm(Point { x, y }: Point, (a, _): (Nat, Nat)) -> Nat { x * y + a }\n\
         let Point { x: p, .. } = Point { x: 3, y: 4 };\nlet mut s = 0;\nfor Point { x, y: q, } in [Point { x: 1, y: 2 }] { s += x + q; }\n\
         let f = |Point { x, y }, (i, j)| x + y + i + j;\n\
         match (Point { x: 0, y: p }) {\n    Point { x: 0, y } | Point { x: y, y: 0 } => y,\n    Point { .. } => match (Empty {}) { Empty {} => s },\n}",
    ),
    (
        "loop, break values and exits in value positions",
        "fn first_big(xs: List<Nat>) -> Nat {\n    for x in xs {\n        let v = if x < 5 { continue } else { x };\n        \
         return v + match v { 9 => return 0, n => n };\n    }\n    loop { break 0 }\n}\nlet mut i = 0;\n\
         let r = loop {\n    i += 1;\n    if i == 3 { break i * 10; }\n};\nlet k = match r { 30 => loop { break 1 } _ => 2 };\n\
         r + k + first_big([1, 7])",
    ),
    (
        "labelled loops and the exits that name them",
        "let mut n = 0;\n'outer: for x in [1, 2] {\n    'mid: while n < 9 {\n        n += x;\n        if n == 3 { continue 'outer; }\n        \
         if 'a' == 'b' { break 'mid; }\n    }\n    'w: while let [h, ..] = [n] { n = h; break 'w }\n}\n\
         let r = 'find: loop {\n    loop { break 'find n + 1; }\n    break ('b: loop { break 'b 1 });\n};\n\
         'l: // on its own line\nloop { break 'l }\nr + 'v: loop { break 'v 2 }",
    ),
    (
        "labels beside a let else, a range and a question mark",
        "fn f(xs: List<Option<Char>>) -> Option<Char> {\n    'a: for type in xs {\n        let c @ 'a'..='z' = type? else { continue 'a; };\n        \
         'b: while let n @ ('q' | 'x'..='z') = c { break 'b; }\n        loop { break 'a }\n    }\n    Option::None\n}\nf",
    ),
    (
        "unary minus and negative integer patterns",
        "let x: Int = -5;\nlet y = -x + -5.abs();\nmatch y { -1 | -2 => 0, _ => -9223372036854775808 }",
    ),
    (
        "type aliases",
        "let q: A = (1, true); // above its declaration\ntype A = (B, Bool);\ntype B = Int;\ntype Op = fn(A) -> List<B>;\n\
         type type = Int;\nq.0",
    ),
    (
        "`type` where a name stands",
        "struct type { type: Int }\nenum E { type }\nfn f(type, b: type) -> type { type { type } }\nlet mut type = 1;\n\
         type = 4;\ntype += type::A.type;\nlet type { type: a, .. } = b;\nlet P { type } = P { type: type };\n\
         let type @ (c, _) = d;\nfor type in xs { type.x = 1; }\n\
         match xs { [_, type @ ..] => type(1), type @ [1..=2] => type, type => |type| type + 1 }",
    ),
    (
        "range patterns",
        "fn d(x) { match x { 0..=9 | 50 => 1, 10..20 => 2, -5..=-1 => 3, _ => 4 } } // signed\n\
         fn k(c) { match [c] { ['a'..='z', ..] => 1, ['\\0'..'\\u{21}'] => 2, _ => 3 } }\nd(9) + k('q')",
    ),
    (
        "names bound beside their patterns",
        "struct P { x: Int }\nlet p @ (a, b) = (1, 2);\nlet f = |q @ (c, _)| q.1 + c;\nfn g(r @ P { x }: P, s @ _) { r.x + x + s }\n\
         for e @ (i, j) in [(1, 2)] { e; }\n\
         match [7, 3] {\n    all @ [first @ 5..=9, rest @ ..] => first,\n    [m @ (1 | 2)] | [m @ n @ _, _] => m,\n    _ => 0,\n}",
    ),
    (
        "let else, and a let of any pattern",
        "fn first(xs: List<Int>) -> Int {\n    let Option::Some(x) = xs.get(0) else { return 0; }; // none\n    x\n}\n\
         let (1 | -2) = first([1]) else { panic(\"no\") };\nlet [r @ ..] = [3];\n\
         let \"ab\" = (if true { \"ab\" } else { \"c\" }) else { panic(\"no\") };\nlet a = 1 else { loop {} };\nr",
    ),
    (
        "the question mark",
        "struct P { o: Option<Int> }\nfn f(p: P, q) {\n    if q? { return Option::None; }\n    \
         match p.o? { 0 => q??, _ => { Option::Some(-p.o? + [1].get(0)?.abs()) } }\n}\nf(P { o: Option::None }, q)",
    ),
    (
        "exits and a closure in a head, and exits before an else",
        "fn f(a, o) {\n    'a: while true {\n        if (return) { }\n        while (continue 'a) { }\n        for x in (break { 1 }) { x; }\n        \
         match (break 'a) { _ => 1 }\n        if let 1 = (return 1) { }\n        match (|| a) { g => g() }\n    }\n    \
         let 1 = return else { return; };\n    'b: loop {\n        let 1 = break else { break; };\n        \
         let 1 = break 'b else { break; };\n        let 1 = continue 'b else { continue; };\n    }\n}\nf",
    ),
    (
        "exits in a head up to the body's brace",
        "fn f(a, o) {\n    'a: loop {\n        if break { } else if return a { }\n        while continue 'a { }\n        \
         for x in return { x; }\n        match break 'a -a { _ => 1 }\n        while let 1 = break a || o.x { }\n        \
         if o || break 'a { a }\n        for i in 0..continue { }\n        \
         while return || break 'a true { }\n    }\n}\nf",
    ),
    (
        "let else and the question mark beside the other patterns and aliases",
        "type Found = Option<Int>;\nfn f(o: Found, type) -> Found {\n    let n @ (1 | 5..=9) = o? else { return o; };\n    \
         let type @ Option::Some(_) = type else { return Option::Some(n); };\n    let -3..0 = type? else { return type; };\n    o\n}\nf",
    ),
];

/// The mini-language's highlight queries, compiled into the binary so the test needs no file I/O and
/// cannot read a stale copy out of a build directory.
pub const HIGHLIGHTS: &str = include_str!("../../../grammars/tree-sitter-redextape/queries/highlights.scm");

/// Where the two vocabularies meet, for this language.
///
/// **THE TABLE LIVES IN `redextape_core::capture_map` AND THIS IS THE SAME DATA, NOT A COPY.** It lives
/// there because the web app needs it and cannot link this crate: `build.rs` compiles six generated
/// `parser.c` into this one, so there is no wasm build of it. What stays here is everything that ties
/// the table to a query — totality over `HIGHLIGHTS`, and the no-unused-row rule — because those are
/// tests about a grammar rather than facts about a naming map.
pub use redextape_core::capture_map::REDEXTAPE as CAPTURE_CLASSES;

/// The mini-language grammar: its generated parser, its highlight queries and its capture table
/// together as one `Grammar` value.
///
/// The parser is loaded from the generated parser this crate compiles, built through
/// `tree_sitter_language::LanguageFn`, the same constructor every generated `bindings/rust/lib.rs`
/// uses (see e.g. `tree-sitter-bash`), rather than `std::mem::transmute`ing the raw symbol into a
/// `tree_sitter::Language` by hand: it is the crate's own sanctioned API for this exact conversion, so
/// the unsafety is confined to the one line `tree-sitter` itself asks callers to justify, not spread
/// across a transmute this crate would have to keep proving is layout-compatible on every
/// `tree-sitter` upgrade.
pub static MINI: Grammar = Grammar {
    name: "mini",
    // SAFETY: `tree_sitter_redextape` is generated by `tree-sitter generate` and returns a pointer to
    // a `'static` `TSLanguage`, which is exactly what `LanguageFn::from_raw` requires. The ABI it was
    // generated at is pinned to 15 and checked by `abi_version_is_pinned` below, so a toolchain bump
    // that changes it fails here by name rather than as an opaque `set_language` error.
    language_fn: unsafe { LanguageFn::from_raw(tree_sitter_redextape) },
    highlights: HIGHLIGHTS,
    capture_classes: CAPTURE_CLASSES,
};

/// Compare the mini-language grammar's projected captures against the hand-written front end's
/// classification.
///
/// **THE DIRECTION MATTERS.** `analysis::classify_source` is the authority; this function has no
/// opinion of its own. A divergence is always a defect in `grammar.js` or `highlights.scm`, never a
/// reason to relax the comparison.
///
/// Parse failure is checked FIRST. A source that produces `ERROR` nodes would otherwise yield a
/// short capture list, and a short list that happens to be a prefix of the truth is the shape of a
/// comparison that passes while covering nothing.
///
/// # Errors
///
/// As `compare_classified`.
pub fn compare(src: &str) -> Result<(), String> {
    compare_with(HIGHLIGHTS, src)
}

/// `compare`, over a caller-supplied query.
///
/// **EXISTS SO THE COMPARISON CAN BE SHOWN TO FAIL.** `compare` delegating to this is the same shape
/// `captures` uses over `captures_with`, and for the same reason: without an entry point that takes a
/// query, neither of `compare_classified`'s two failure blocks — the per-index mismatch loop and the
/// `want.len() != got.len()` extra-spans check — could be driven from a test, since the shipped
/// `HIGHLIGHTS` agrees with `classify_source` everywhere the corpus and the generated tests reach. A
/// check nobody has seen fail is a check nobody has tested.
///
/// # Errors
///
/// As `compare`.
pub fn compare_with(query_src: &str, src: &str) -> Result<(), String> {
    let want = redextape_core::analysis::classify_source(src);
    compare_classified(&MINI, query_src, src, &want)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `tree-sitter` crate loads ABI 14, what the CLI writes when it misses `tree-sitter.json`,
    /// so only this assertion notices that drift. Above the crate's range it names the cause of what
    /// would otherwise be a bare `set_language` failure, which reads like a build error.
    #[test]
    fn abi_version_is_pinned() {
        assert_eq!(
            MINI.language().abi_version(),
            15,
            "regenerate with the pinned tree-sitter CLI 0.25.10; ABI 14 means tree-sitter.json was not picked up"
        );
    }
}
