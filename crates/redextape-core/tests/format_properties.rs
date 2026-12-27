//! Six of the seven properties design §10 holds the formatter to: idempotence, comment preservation,
//! semantics, reparses, width, and anchoring. The remaining one — source-order, the printer's visit
//! order — lives in `printer.rs`'s inline test module, because asserting it needs the printer's own
//! traversal and a second one written here could only disagree with the first.

// Test target: a fixture that fails to parse IS the failure this file reports. The `allow-*-in-tests`
// keys in `clippy.toml` reach `#[test]` functions and `#[cfg(test)]` modules, not the free helpers
// below, so the exemption is stated per target — the same note `tests/common/mod.rs` carries.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fmt::Write as _;

use proptest::prelude::*;
use redextape_core::analysis::{TokenClass, classify_source};
use redextape_core::printer::MAX_WIDTH;
use redextape_core::span::Span;
use redextape_core::ty::Ty;
use redextape_core::value::format_value_capped;
use redextape_core::{format, format_with_width, run};
use redextape_test_support::arb_expr_over;

/// Programs exercising every construct the printer prints, each with trivia in a different place.
const CORPUS: &[&str] = &[
    "1",
    "1 + 2 * 3",
    "(1 + 2) * 3",
    "let x = 1; let y = x + x; y * 3",
    "let mut x = 3; while x > 0 { x = x - 1; } x",
    "fn f(a, b) { a + b } f(1, 2)",
    "fn g(n) { if n == 0 { 0 } else { n + g(n - 1) } } g(3)",
    "[1, 2, 3]",
    "// leading\nlet x = 1; // trailing\nx + 1",
    "let a = 1;\n\n\n// two blanks collapse\nlet b = 2;\na + b",
    "let a = 1;\nlet xs = [\n    1, // first\n    2,\n];\n0",
    "fn h(a) { // brace-trailing\n    // own line\n    a // tail-trailing\n}\nh(1)",
    // §14: a comment after a list's LAST element, before `]` — the exact shape a printer would tear out
    // of its list and reattach to an unrelated `;`, with a blank line the author never wrote appearing
    // beside it.
    //
    // The leading `let a = 1;` is load-bearing here and in the `[{ // c` entry below. A broken list must
    // not count the gap back to the previous statement's end as a blank line under its `[`, and only a
    // second run over the broken list shows whether it did. In a file's FIRST statement that gap holds
    // at most one newline, too few to count.
    "let a = 1;\nlet xs = [1, 2 // last\n];\nxs",
    // The same comment on a line of its own, which the last element's row does not reach.
    "let a = 1;\nlet xs = [\n    1,\n    2\n    // tail\n];\nxs",
    // §14: a comment in the CONNECTOR zone between two method-chain links — the shape a printer would
    // sweep into the next link's own argument list rather than leave between the two calls.
    "fn first(x, y) { x + y } fn second(x, y) { x * y } let a = 1; a.first(2) // step\n    .second(3)",
    // §14's second defect, the BLOCK case: a `{ }` body whose entire content is a comment (no
    // statements, no tail). Hardcoding `first = false` at the two flush calls would leak a blank line
    // just inside the brace for exactly this input class.
    "fn only_comment() {\n    // nothing else in this body\n}\nonly_comment()",
    // §14's second defect, the FILE case: a program whose entire content is a comment. A tail-less
    // block evaluates to `Unit`, so this both parses and runs, before and after formatting alike.
    "// the whole file is this one comment",
    // A comment whose whole construct is a bracket pair with no elements: an empty early return before
    // `must_break` is computed would skip §7's forced break, and the comment would escape its own
    // brackets — depth 1 to depth 0, which is exactly what the anchoring property below measures.
    "let a = 1;\nlet xs = [ // inside\n];\nxs",
    // A block expression as a list element, with a comment just inside its `{`.
    "let a = 1;\nlet xs = [{ // c\nlet b = 2; b }, 2];\nxs",
    // A nested `if` inside an `else` branch, carrying a comment. It stays braced: the printer prints
    // what was written, and a braced else can hold comments and statements beside its `if`.
    "fn classify(n) { if n == 0 { 0 } else {\n    // nested branch\n    if n > 0 { 1 } else { 2 }\n} }\nclassify(5)",
    // An `else if` chain with a comment in one of its branches: printed as `else if`, the comment in
    // its own branch.
    "fn grade(n) { if n > 5 { 2 } else if n > 0 {\n    // positive\n    1\n} else { 0 } }\ngrade(3)",
    // The boolean operators, with a trailing comment and parens the printer must keep.
    "let a = 3;\nlet b = !(a > 5) && a > 1 || a == 0; // mixed\nlet f = || !b;\nf()",
    // A closure returning a closure, its bars run together into one `||` token the parser splits.
    "let k = |x||y| x;\nk(1)(2)",
    // Two nested `for` loops with a comment in the inner body: the body is a braced block like a
    // `while`'s, and the header prints between the keyword and the brace.
    "let mut s = 0;\nfor i in 0..3 {\n    for j in 0..i {\n        // inner\n        s = s + j;\n    }\n}\ns",
    // A list loop around an inclusive range, and a compound assignment, with a comment in the inner body.
    "let mut s = 0;\nfor x in [1, 2] {\n    for i in 1..=x {\n        // inner\n        s += i;\n    }\n}\ns",
    // A `let … else` with a comment after each brace, and one whose `else` rests on the `;` after an `if`.
    "fn f(o) {\n    let Option::Some(x) = o else { // none\n        // leave\n        return 0; // gone\n    }; // some\n    x\n}\nf(Option::Some(3))",
    "fn f(n) {\n    let 1 = n else {\n        return 0; // leaves\n        if n > 2 { n; }; // rests on it\n    };\n    n\n}\n(f(1), f(3))",
    // The `else` on a line of its own: after a chain that breaks at its comment, and after a value that would take it past the width.
    "let xs = [1, 2];\nlet Option::Some(1) = xs // the list\n    .first() else { panic(\"no\"); };\nxs",
    "fn f(n) {\n    let 104 = n + 1000001 + 1000001 + 1000001 + 1000001 + 1000001 + 1000001 + 1000001 + 1000001 + 1000001 + 10000001 else { \
     // over\n        return 0;\n    };\n    n\n}\nf(1)",
    // `?` alone, inside a chain and after a comment.
    "fn ends(xs: List<Int>) -> Option<Int> {\n    // both\n    Option::Some(xs.first()? + xs.skip(1).first()?.abs()) // sum\n}\n(ends([3, 4]), ends([3]))",
    "fn f(o) {\n    Option::Some(o // step\n        ? + 1)\n}\nf(Option::Some(1))",
    // A label on each kind of loop, with an exit that names it.
    "let r = 'a: loop {\n    // inner\n    loop { break 'a 7; } // leaves both\n};\nr",
    "let mut n = 0;\n'a: while n < 9 { // outer\n    n += 1;\n    loop { continue 'a; }\n}\nn",
    "let mut n = 0;\n'a: while let 0 = n {\n    n += 1;\n    for i in 0..3 { break 'a; } // leaves\n}\nn",
    "let mut n = 0;\n// rows\n'a: for i in 0..3 {\n    'b: for x in [1, 2] {\n        // cells\n        if x == i { continue 'a; } // next row\n        n += x;\n    }\n}\nn",
    // Exits and closures in heads, bare and in the parentheses that some of them need.
    "loop {\n    if (break) { // never\n    }\n}\n'a: loop { while break 'a { } } // done\n1",
    "let mut n = 0;\nfor i in 0..3 {\n    n += i;\n    if (continue) { } // next\n}\nn",
    "fn f(x) {\n    // the value\n    if (return x) { 1 } else { 2 } // never\n}\nf(3)",
    "let x = 1;\nlet r = loop { match (break { x } + 1) { // kept\n    _ => 1,\n} };\nr",
    "let x = 1;\nmatch (|| x) {\n    // any\n    _ => match (|| 2) { _ => 3 }, // bare\n}",
];

/// Programs whose comments sit in a STATEMENT-INTERIOR position — after `=`, `|params|` or `else`, in a
/// `for` header — or inside a list's LAST ELEMENT. Design §17: with no flush point there, the printer emits
/// such a comment at the next one. It therefore MOVES, which by design fails the anchoring property,
/// `every_comment_keeps_the_construct_it_was_written_against`.
///
/// **SEPARATED RATHER THAN OMITTED, and that is the point.** Dropping these inputs would leave the
/// divergence stated only in prose; listing them here runs every OTHER property over them — they are
/// idempotent, they keep every comment byte for byte, they compute the same value, they reparse — so
/// what is excluded is exactly one property and no more. If a fix ever gives one of these places a
/// flush point, its entries move into `CORPUS` and their exclusion goes away with them.
const RELOCATING_TRIVIA: &[&str] = &[
    "let a = // c\n1;\na",
    "let mut a = 1;\na = // c\n2;\na",
    "let f = |x| // c\nx;\nf(1)",
    "let a = 3;\nlet c = if a > 5 { 2 } else // c\nif a > 0 { 1 } else { 0 };\nc",
    // A comment inside a `for` header moves to just inside the body's `{`.
    "let mut s = 0;\nfor i in 0.. // c\n3 { s = s + i; }\ns",
    // A comment inside a list loop's head moves the same way.
    "let mut s = 0;\nfor x in // c\n[1] { s += x; }\ns",
    // A comment after a compound operator moves past the statement, as one after `=` does.
    "let mut a = 1;\na += // c\n2;\na",
    // Inside grouping parens that end the last element: the parens go, and the comment takes the row below.
    "let a = [(\n    1 + 2\n    // c\n)];\na",
    // Between the last element's operands.
    "let a = [1, 2\n// c\n- 1];\na",
    // Inside a `let … else`, before its value and before its `else`'s brace.
    "let 1 = // c\n1 else { panic(\"no\"); };\n2",
    "let 1 = 1 else // c\n{ panic(\"no\"); };\n2",
    // After the parentheses that a value ending in `}` keeps before an `else`.
    "let 1 = (match 1 { _ => 1 }) // c\nelse { panic(\"no\"); };\n2",
    // Between a `?` and the operator after it.
    "fn f(o) { Option::Some(o? // c\n+ 1) }\nf(Option::Some(1))",
    // After a label, before each kind of loop, and between an exit and the label it names.
    "'a: // c\nloop { break 'a; }\n1",
    "'a: // c\nwhile true { break 'a; }\n1",
    "'a: // c\nwhile let 1 = 1 { break 'a; }\n1",
    "'a: // c\nfor i in 0..3 { break 'a; }\n1",
    "'a: loop { break // c\n'a; }\n1",
    // In a head: before an exit, inside its parentheses and before its value.
    "loop { if // c\nbreak { } }\n1",
    "loop { if (break // c\n) { } }\n1",
    "let x = 1;\nlet r = loop { while (break // c\nx) { } };\nr",
    "match (|| // c\n1) { _ => 2 }",
];

/// Every `//` occurrence, in order, with trailing whitespace trimmed — the comparison design §10.2
/// specifies. Counting `//` rather than re-lexing keeps this independent of the lexer under test.
fn comments_of(src: &str) -> Vec<String> {
    src.lines().filter_map(|l| l.find("//").map(|i| l[i..].trim_end().to_string())).collect()
}

#[test]
fn formatting_is_idempotent_on_the_corpus() {
    for src in CORPUS.iter().chain(RELOCATING_TRIVIA) {
        let once = format(src).unwrap_or_else(|d| panic!("{src:?} must parse: {d:?}"));
        let twice = format(&once).unwrap_or_else(|d| panic!("formatted output must reparse: {d:?}"));
        assert_eq!(once, twice, "not idempotent for {src:?}");
    }
}

#[test]
fn every_comment_survives_in_order_and_byte_for_byte() {
    for src in CORPUS.iter().chain(RELOCATING_TRIVIA) {
        let out = format(src).unwrap();
        assert_eq!(comments_of(&out), comments_of(src), "comments changed for {src:?}\n{out}");
    }
}

#[test]
fn formatting_does_not_change_what_a_program_computes() {
    for src in CORPUS.iter().chain(RELOCATING_TRIVIA) {
        let out = format(src).unwrap();
        let before = run(src);
        let after = run(&out);
        match (before, after) {
            (Ok(a), Ok(b)) => assert_eq!(
                format_value_capped(&a, &Ty::Var(0), usize::MAX).unwrap(),
                format_value_capped(&b, &Ty::Var(0), usize::MAX).unwrap(),
                "value changed for {src:?}"
            ),
            (Err(_), Err(_)) => {}
            (a, b) => panic!("outcome changed for {src:?}: {a:?} then {b:?}"),
        }
    }
}

#[test]
fn output_always_reparses_with_no_diagnostics() {
    for src in CORPUS.iter().chain(RELOCATING_TRIVIA) {
        let out = format(src).unwrap();
        format(&out).unwrap_or_else(|d| panic!("output of {src:?} did not reparse: {d:?}\n{out}"));
    }
}

#[test]
fn no_line_exceeds_the_budget_except_the_three_documented_constructs() {
    // THE EXCEPTIONS ARE ENUMERATED, NOT WAIVED BY A WILDCARD, and there are THREE (design §17). Each
    // is pinned below by an input that overruns, so a fix that closes one fails here and gets to say so
    // rather than passing silently.
    let breakable = "fn wide(a) { a } wide([1, 2, 3])";
    for line in format(breakable).unwrap().lines() {
        assert!(line.len() <= MAX_WIDTH, "over budget: {line:?}");
    }

    // §6.6, the deliberate divergence: binary expressions never break.
    let binary = format(&vec!["1"; 200].join(" + ")).unwrap();
    assert!(
        binary.lines().any(|l| l.len() > MAX_WIDTH),
        "a long binary chain is a DOCUMENTED exception; if this now fits, §6.6 changed and this test \
         should be updated rather than deleted"
    );

    // §17, first divergence: parameter lists are `Vec<Param>`, printed with
    // `.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")` and no width handling at
    // all, in `Stmt::Fn` and `Expr::Lambda` alike. Measured at 509 and 511 columns.
    let params = (0..30).map(|i| format!("param_number_{i}")).collect::<Vec<_>>().join(", ");
    for src in [format!("fn wide({params}) {{ 1 }}\n0"), format!("let f = |{params}| 1;\n0")] {
        let out = format(&src).unwrap();
        assert!(
            out.lines().any(|l| l.len() > MAX_WIDTH),
            "a parameter list is a DOCUMENTED exception (§17); if this now fits, that changed: {out}"
        );
    }

    // §17, second divergence: indentation. A construct nested d deep indents 4*d columns before its
    // first character, so deep enough nesting exceeds the budget with nothing on the line but spaces
    // and one element. No fill rule closes this one — rustfmt has the same property.
    let mut deep = String::from(
        "[aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb]",
    );
    for _ in 0..40 {
        deep = format!("[{deep}]");
    }
    let out = format(&deep).unwrap();
    assert!(
        out.lines().any(|l| l.len() > MAX_WIDTH),
        "deep nesting is a DOCUMENTED exception (§17); if this now fits, that changed"
    );
}

/// The budget holds at widths other than the default, and each of the four `self.width`
/// comparisons in `printer.rs` is individually load-bearing: reverting any ONE of them to
/// `MAX_WIDTH` fails one of the four fixtures below.
///
/// Each fixture is sized against the specific comparison it exercises.
#[test]
fn reverting_any_single_width_site_fails_one_of_these_fixtures() {
    // `fits_inline_since`, and — jointly, since this fixture cannot tell the two apart — the
    // `bracketed`-close check: a single 150-byte identifier as the lone element of a one-item list,
    // checked at width 200. Printed inline it is 152 bytes: over `MAX_WIDTH` (120) but comfortably
    // under the configured 200, so the only way this can be forced onto more than one line is a
    // check somewhere reading 120 instead of 200. `fits_inline_since` runs once, right after that one
    // item is printed; the close-bracket check runs immediately after that. Either one hard-coded to
    // `MAX_WIDTH` rejects the inline form at 152 > 120. The boundary fixture below isolates the
    // close-bracket check on its own, which is what tells the two apart.
    let long_ident = "a".repeat(150);
    let one_long_element = format!("[{long_ident}]");
    let out = format_with_width(&one_long_element, 200).unwrap();
    assert_eq!(out.lines().count(), 1, "a 152-byte line fits in 200 columns and must stay inline: {out:?}");

    // The `bracketed`-close check, isolated from `fits_inline_since`: two identifiers whose combined
    // inline length — brackets included, the CLOSING bracket excluded — lands exactly on the
    // configured width (60): `1 + 28 + 2 + 29 == 60`. Every per-item check inside the inline loop
    // therefore reads `col() <= 60`, which is `true` whether that comparison is wired to 60 or
    // hard-coded to 120 — the two cannot disagree below 120, so `fits_inline_since` is a bystander
    // here. Only the close-bracket check, evaluated after the loop with the closing `]` already
    // counted, sees the one extra byte that pushes the line to 61: over 60, but still under a
    // hard-coded 120. A correctly wired printer rewinds that attempt and breaks the list onto rows of
    // its own; a `MAX_WIDTH`-wired close check accepts the 61-byte line and returns it inline.
    let (first, second) = ("a".repeat(28), "b".repeat(29));
    let close_bracket_boundary = format!("[{first}, {second}]");
    for line in format_with_width(&close_bracket_boundary, 60).unwrap().lines() {
        assert!(line.len() <= 60, "the bracketed-close check let a 61-byte line through as inline: {line:?}");
    }

    // `fill_rows`: forty 3-digit numbers, every one well under `SHORT_ELEMENT` (10), so the list
    // breaks into fill rows rather than one element per line. Printed on a single row the whole list
    // is roughly 200 bytes — over `MAX_WIDTH` before the width parameter enters the picture at all —
    // so the decision to reject the inline form is the same regardless of which `bracketed` check is
    // wired correctly; only `fill_rows`'s own row-packing loop is what this fixture puts on trial. At
    // the configured width (60) every row must stay near 60 bytes; a `fill_rows` hard-coded to
    // `MAX_WIDTH` packs each row to roughly 118 bytes instead.
    let items = (100..140).map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
    let many_short_elements = format!("[{items}]");
    for line in format_with_width(&many_short_elements, 60).unwrap().lines() {
        assert!(line.len() <= 60, "fill_rows packed a row past the configured width: {line:?}");
    }

    // `let_else_keyword`: the value ends in column 54, so ` else {` after it would end in 61.
    let no_room_for_else = format!("let 1 = {} else {{ return; }};", "a".repeat(46));
    for line in format_with_width(&no_room_for_else, 60).unwrap().lines() {
        assert!(line.len() <= 60, "the `else` of a `let … else` passed the configured width: {line:?}");
    }
}

#[test]
fn the_three_documented_exceptions_are_still_exceptions_at_a_narrow_width() {
    let width = 60;

    // §6.6: binary expressions never break.
    let binary = format_with_width(&vec!["1"; 200].join(" + "), width).unwrap();
    assert!(
        binary.lines().any(|l| l.len() > width),
        "a long binary chain is a DOCUMENTED exception at every width, not only at 120"
    );

    // §17, first divergence: parameter lists have no width handling at all.
    let params = (0..30).map(|i| format!("param_number_{i}")).collect::<Vec<_>>().join(", ");
    let out = format_with_width(&format!("fn wide({params}) {{ 1 }}\n0"), width).unwrap();
    assert!(out.lines().any(|l| l.len() > width), "a parameter list is a DOCUMENTED exception: {out}");

    // §17, second divergence: indentation is 4 columns per level with no fill rule, so a narrower
    // budget reaches the exception with LESS nesting than the default does.
    let mut deep = String::from("[aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb]");
    for _ in 0..40 {
        deep = format!("[{deep}]");
    }
    let out = format_with_width(&deep, width).unwrap();
    assert!(out.lines().any(|l| l.len() > width), "deep nesting is a DOCUMENTED exception");
}

/// `format` and `format_with_width(.., MAX_WIDTH)` are the same function.
///
/// **THE FIRST TWO FIXTURES BELOW ARE WIDTH-INSENSITIVE.** Both stay under budget across nearly the
/// whole realistic width range, so on them alone a mutation of `format` to hard-code
/// `format_with_width(src, 60)` in place of `printer::MAX_WIDTH` would pass undetected.
/// `close_bracket_boundary` covers that gap: built the same way as the fixture of that name in
/// `reverting_any_single_width_site_fails_one_of_these_fixtures` (above), but re-sized for a boundary
/// at `MAX_WIDTH` (120) instead of 60, so it is sensitive to a drift anywhere below 120.
#[test]
fn the_default_entry_point_agrees_with_the_parameterized_one_at_the_default() {
    // `1 + 58 + 2 + 58 + 1 == 120`: brackets, separator, and both identifiers included, this list's
    // printed length lands EXACTLY on `MAX_WIDTH`. The close-bracket check
    // (`self.col() <= self.width`, evaluated once the closing `]` is already counted) reads
    // `120 <= 120` at width 120 and keeps the list on one line; at any width below 120 that same
    // check fails instead and the list breaks into `vertical_rows`, one element per line. A `format`
    // hard-coded to 60, 100, 110, or even 119 therefore prints this fixture differently than
    // `format_with_width(_, MAX_WIDTH)` does.
    let close_bracket_boundary = format!("[{}, {}]", "a".repeat(58), "b".repeat(58));
    for src in ["let x = 1;\nx + 1".to_string(), "fn wide(a) { a } wide([1, 2, 3])".to_string(), close_bracket_boundary]
    {
        assert_eq!(format(&src).unwrap(), format_with_width(&src, MAX_WIDTH).unwrap());
    }
}

/// Where a comment sits, structurally: how deeply nested it is, and the nearest real tokens either
/// side of it.
///
/// Design §14 records two bugs this property catches: a comment touching a bracket torn out of its
/// list and reattached to an unrelated `;`, and a comment trailing one link of a method chain swept
/// into the next link's argument list. A printer making either move can still produce output that
/// reparses, keeps every comment's text and order, and is idempotent, so properties 1 through 4 all
/// pass while the comment sits on the wrong construct.
///
/// **Depth is what catches them.** A comment inside `[ … ]` is at depth 1; moved outside, it is at 0.
/// A comment after a chain link is at 0; swept into the next call's arguments, it is at 1.
///
/// **Punctuation is excluded from the neighbours on purpose.** A construct that breaks vertically
/// gains a trailing comma, so the token immediately before a trailing comment legitimately changes
/// from `2` to `,`. Comparing the nearest NON-punctuation token either side is stable under that while
/// still pinning the comment between the same two real tokens.
fn comment_anchors(src: &str) -> Vec<(usize, String, String, String)> {
    let spans = classify_source(src);
    let text = |s: Span| src[s.start..s.end].to_string();
    let is_open = |t: &str| matches!(t, "[" | "(" | "{");
    let is_close = |t: &str| matches!(t, "]" | ")" | "}");
    let mut out = Vec::new();
    for (i, (span, class)) in spans.iter().enumerate() {
        if *class != TokenClass::Comment {
            continue;
        }
        let depth = spans[..i].iter().filter(|(_, c)| *c == TokenClass::Punct).fold(0i32, |d, (s, _)| {
            let t = text(*s);
            d + i32::from(is_open(&t)) - i32::from(is_close(&t))
        });
        let real = |j: &&(Span, TokenClass)| j.1 != TokenClass::Comment && j.1 != TokenClass::Punct;
        let before = spans[..i].iter().rev().find(real).map_or(String::new(), |(s, _)| text(*s));
        let after = spans[i + 1..].iter().find(real).map_or(String::new(), |(s, _)| text(*s));
        out.push((usize::try_from(depth.max(0)).unwrap_or(0), before, text(*span), after));
    }
    out
}

#[test]
fn every_comment_keeps_the_construct_it_was_written_against() {
    for src in CORPUS {
        let out = format(src).unwrap();
        assert_eq!(comment_anchors(&out), comment_anchors(src), "comment moved for {src:?}\n{out}");
    }
}

#[test]
fn comment_anchoring_catches_the_two_defects_it_was_written_for() {
    // NOT A REGRESSION TEST FOR THE BUGS — `printer.rs` already has those. This asserts the PROPERTY
    // itself is capable of failing, by checking it distinguishes the two shapes design §14 records.
    // A property that cannot fail is worth nothing, and these two pass four other properties.
    let torn_from_its_list = ("let xs = [1, 2 // t\n];\nlet y = 3;\ny", "let xs = [1, 2]; // t\n\nlet y = 3;\ny\n");
    let swept_into_next_link =
        ("xs.first(1) // n\n.second(2)", "xs\n    .first(1)\n    .second( // n\n        2,\n    )\n");
    for (src, wrong) in [torn_from_its_list, swept_into_next_link] {
        assert_ne!(
            comment_anchors(wrong),
            comment_anchors(src),
            "the anchoring property cannot tell these apart, so it would not have caught §14: {src:?}"
        );
    }
}

fn arb_leaf() -> impl Strategy<Value = String> {
    (0u64..20).prop_map(|n| n.to_string())
}

/// A list literal carrying comments at the four positions a statement-level generator can never reach:
/// just after the `[`, just after an interior `,`, on the last element's line, and on a line of its own
/// before the `]`. That last one comes with or without a blank line above it, and with or without a
/// comma after the last element.
///
/// The empty-list arm is here because a comment whose entire construct is `[ ]` must still get the
/// forced break. It takes no comma: `[,]` does not parse.
fn arb_list_with_bracket_trivia(element: impl Strategy<Value = String>) -> impl Strategy<Value = String> {
    let before_close = (any::<bool>(), any::<bool>(), any::<bool>());
    (proptest::collection::vec(element, 0..3), any::<bool>(), any::<bool>(), any::<bool>(), before_close).prop_map(
        |(items, lead, mid, trail, (comma, tail, blank)): (Vec<String>, bool, bool, bool, (bool, bool, bool))| {
            let mut s = String::from("[");
            if lead {
                s.push_str(" // lead");
            }
            s.push('\n');
            for (i, e) in items.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                    if mid {
                        s.push_str(" // mid");
                    }
                    s.push('\n');
                }
                s.push_str(e);
            }
            if comma && !items.is_empty() {
                s.push(',');
            }
            if trail && !items.is_empty() {
                s.push_str(" // trail");
            }
            if tail {
                s.push_str(if blank { "\n\n// tail" } else { "\n// tail" });
            }
            s.push_str("\n]");
            s
        },
    )
}

/// A list literal written COMPACTLY: elements joined by `", "` rather than one per line, and no
/// forced newline before `]` unless a trailing comment needs one to keep `//` from running into it.
///
/// `arb_list_with_bracket_trivia` (above) puts one element per line BY CONSTRUCTION — every comma and
/// every `]` gets its own `\n`. This arm generates the shape actual formatter input takes: several
/// constructs sharing one physical source line.
fn arb_compact_list(element: impl Strategy<Value = String>) -> impl Strategy<Value = String> {
    (proptest::collection::vec(element, 1..3), any::<bool>()).prop_map(|(items, trail): (Vec<String>, bool)| {
        let mut s = format!("[{}", items.join(", "));
        if trail {
            s.push_str(" // trail");
        }
        s.push_str(if trail { "\n]" } else { "]" });
        s
    })
}

/// Two or three `arb_compact_list`s, comma-joined on ONE source line, as the elements of one outer
/// list.
///
/// Some of these have the shape design §17.7 records: a construct with NO COMMENT OF ITS OWN, forced
/// vertical by something else entirely — `arb_expr_over`'s `if` arms always brace both branches, and a
/// braced block always breaks (see `braced`) — SHARING A LINE with a LATER construct that does carry
/// one. A flush in the first construct that ran past its own close would steal that comment.
fn arb_multi_construct_line() -> impl Strategy<Value = String> {
    proptest::collection::vec(arb_compact_list(arb_expr_over(arb_leaf())), 2..4)
        .prop_map(|parts| format!("[{}]", parts.join(", ")))
}

/// Either a plain generated expression, or one wrapped in a comment-bearing list, two levels of those
/// nested — the shape where a comment forces the INNER list to break and the outer one must then break
/// around it, which is the path `Printer::speculating` aborts through — or several constructs sharing
/// one source line, per `arb_multi_construct_line`.
fn arb_expr_with_trivia() -> impl Strategy<Value = String> {
    prop_oneof![
        arb_expr_over(arb_leaf()),
        arb_list_with_bracket_trivia(arb_expr_over(arb_leaf())),
        arb_list_with_bracket_trivia(arb_list_with_bracket_trivia(arb_expr_over(arb_leaf()))),
        arb_multi_construct_line(),
    ]
}

/// A program with trivia: `let` statements over generated expressions, each optionally preceded by an
/// own-line comment, optionally trailed by one, and optionally separated by a blank line. The
/// expressions themselves may carry comments at their bracket edges — see
/// `arb_list_with_bracket_trivia`.
///
/// `arb_expr_over`'s recursion parameters are NOT touched — its doc records measured rates that other
/// tests depend on. This wraps it rather than varying it.
fn arb_program_with_trivia() -> impl Strategy<Value = String> {
    proptest::collection::vec((arb_expr_with_trivia(), any::<bool>(), any::<bool>(), any::<bool>()), 1..4).prop_map(
        |stmts| {
            let mut out = String::new();
            for (i, (e, lead, trail, blank)) in stmts.iter().enumerate() {
                if *blank && i > 0 {
                    out.push('\n');
                }
                if *lead {
                    out.push_str("// lead\n");
                }
                let _ = write!(out, "let v{i} = {e};");
                if *trail {
                    out.push_str(" // trail");
                }
                out.push('\n');
            }
            out.push_str("v0");
            out
        },
    )
}

proptest! {
    #[test]
    fn idempotent_on_generated_programs(src in arb_program_with_trivia()) {
        let once = format(&src).expect("generated programs parse");
        let twice = format(&once).expect("formatted output reparses");
        prop_assert_eq!(once, twice);
    }

    #[test]
    fn comments_survive_on_generated_programs(src in arb_program_with_trivia()) {
        let out = format(&src).expect("generated programs parse");
        prop_assert_eq!(comments_of(&out), comments_of(&src));
    }

    /// Property 7 over generated programs, not just the hardcoded corpus. Design §14 records that
    /// anchoring is the property whose absence cost two bugs; running it only over inputs someone
    /// wrote by hand means it can only catch shapes someone already thought of.
    #[test]
    fn comments_keep_their_construct_on_generated_programs(src in arb_program_with_trivia()) {
        let out = format(&src).expect("generated programs parse");
        prop_assert_eq!(comment_anchors(&out), comment_anchors(&src));
    }

    #[test]
    fn value_survives_on_generated_programs(src in arb_program_with_trivia()) {
        let out = format(&src).expect("generated programs parse");
        match (run(&src), run(&out)) {
            (Ok(a), Ok(b)) => {
                let (before, after) = (format_value_capped(&a, &Ty::Var(0), usize::MAX), format_value_capped(&b, &Ty::Var(0), usize::MAX));
                prop_assert_eq!(before.unwrap(), after.unwrap());
            }
            (Err(_), Err(_)) => {}
            _ => prop_assert!(false, "outcome changed"),
        }
    }
}
