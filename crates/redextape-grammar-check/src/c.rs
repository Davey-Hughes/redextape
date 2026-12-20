//! rxC's grammar: its generated parser, its highlight queries, its capture table, and
//! the thin wrappers over `analysis::classify(Language::C, _)` that make the C front end its authority.

use crate::grammar::{Grammar, compare_classified};
use redextape_core::language::Language;
use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn tree_sitter_redextape_c() -> *const ();
}

/// Hand-written corpus. **EVERY ENTRY MUST PARSE UNDER `Language::C.parse(_, ParseFor::Run)`**, which
/// `tests/c.rs` asserts, so nothing here leans on a widening the grammar has and the front end refuses.
///
/// It opens with the smallest program, then the five `C_DEMOS` of
/// `crates/redextape-core/tests/three_way_oracle.rs` as written there, the golden fixture, and the cases
/// that reach what those leave out: both comment forms, a nested list type and list, an empty `for`,
/// every assignment operator, `else if`, a bare `return`, the empty statement, the four
/// `C_STRUCT_DEMOS`, characters, strings, `?:` and `do`, and every form of `typedef` with declarations
/// and members of several names. Between them they fire every pattern in `queries/highlights.scm`.
pub const CORPUS: &[(&str, &str)] = &[
    ("the smallest program", "nat main() { return 1; }"),
    (
        "a for that continues",
        "nat main() { nat s = 0; for (nat i = 0; i < 6; i++) { if (i == 2) continue; s += i; } return s; }",
    ),
    ("a decrement then an increment", "nat main() { nat k = 0; k--; k++; return k; }"),
    ("a for left by break", "nat main() { nat n = 0; for (;;) { n++; if (n == 3) break; } return n; }"),
    (
        "mutual recursion",
        "bool odd(nat n) { if (n == 0) return false; return even(n - 1); } \
         bool even(nat n) { if (n == 0) return true; return odd(n - 1); } bool main() { return even(7); }",
    ),
    (
        "logical and arithmetic operators at their precedences",
        "nat main() { nat a = 17; bool b = a % 5 == 2 && !(a / 5 < 3) || false; \
         if (b) return a / 5 * 10 + a % 5; return 0; }",
    ),
    (
        "a commented function and its call",
        "// doubles\nnat twice(nat n) {\n    return n * 2;\n}\n\nnat main() {\n    return twice(3);\n}\n",
    ),
    (
        "a nested list type, an empty for and both comment forms",
        "/* a */ nat main() { list<list<nat>> xs = {{1}, {}}; for (;;) { break; } return 0; } // b",
    ),
    (
        "every assignment operator, else if, an empty statement and a bare block",
        "nat f(nat a, bool b) {\n    a += 1; a -= 1; a *= 2; a /= 2; a %= 7; a = a;\n    ;\n    { ++a; --a; }\n    \
         if (b) { a = 1; } else if (a != 0 && a <= 3 || a >= 9) { a = 2; } else { a = 3; }\n    \
         while (a > 0) { a--; }\n    return a;\n}\nnat main() { return f(4, true); }",
    ),
    (
        "a for with every clause and a call as a statement",
        "nat g(list<nat> xs) { return 0; }\n\
         nat main() { nat t = 0; for (t = 1; !(t == 4); t += 1) { g({t, t * 2}); } return t; }",
    ),
    (
        "a struct copied on assignment and passed by value",
        "struct point { nat x; nat y; }; nat bump(struct point p) { p.x += 8; return p.x + p.y; } \
         nat main() { struct point a = {.x = 1, .y = 2}; struct point b = a; b.x = 7; return a.x * 10 + b.x + bump(a); }",
    ),
    (
        "a compound literal returned",
        "struct point { nat x; nat y; }; struct point mk(nat n) { return (struct point){.y = n + 1, .x = n}; } \
         struct point main() { struct point p = mk(3); p.y *= 2; return p; }",
    ),
    (
        "a switch over enumerators with default first and stacked labels",
        "enum light { RED, AMBER, GREEN, OFF }; nat main() { nat n = 0; for (nat c = RED; c <= OFF; c++) { \
         switch (c) { case OFF: continue; default: n += 1; break; case AMBER: case GREEN: n += 4; break; } n += 10; } \
         return n; }",
    ),
    ("stacked numeric labels", "nat main() { switch (2) { case 1: case 2: return 4; default: return 0; } return 0; }"),
    (
        "characters as a type, a case label and an enumerator, and adjacent strings with escapes",
        "enum sign { PLUS = '+' }; nat kind(char c) { switch (c) { case '-': return 1; case '0': return 2; \
         default: return 3; } } bool main() { list<char> s = \"1\" \"\\\"\\n\"; \
         return kind('\\'') + PLUS == 46 && s == {'1', '\"', 10}; }",
    ),
    (
        "a do loop, chained conditionals and a library call",
        "nat main() { nat n = 0; do { n++; if (n < 2) continue; } while (n < 3); \
         return n > 2 ? strlen(\"ab\") : n == 0 ? 2 : 3; }",
    ),
    (
        "every form of typedef, a compound literal through one and the list helpers",
        "typedef nat u64; typedef struct { nat x, y; } point; typedef struct box { point lo; } box_t; \
         typedef enum k { A, B = 5 } k_t; typedef list<point> pts; \
         u64 span(pts ps, k_t k) { return max(nth(ps, 0).x, k) - min(head(ps).y, 1); } \
         u64 main() { box_t b = {.lo = (point){.x = 2, .y = 3}}; return span(take({b.lo}, 1), B); }",
    ),
    (
        "declarations of several names in a block and a for",
        "nat main() { nat a = 1, b = a + 2; for (nat i = 0, s = 0; i < 3; i++) s += i; \
         list<char> t = strcat(\"a\", \"b\"), u = skip(t, 1); return a + b + length(u); }",
    ),
];

/// rxC's highlight queries, compiled into the binary so the test needs no file I/O.
pub const HIGHLIGHTS: &str = include_str!("../../../grammars/tree-sitter-redextape-c/queries/highlights.scm");

/// The inputs of `grammars/tree-sitter-redextape-c/test/corpus/`, the files `tree-sitter test` reads.
///
/// Kept here so `tests/c.rs` can hold every input that corpus pins a tree for to the front end too: a
/// tree-sitter corpus case the front end refuses would be a shape the grammar promises and the
/// language does not have.
pub const TREE_SITTER_CORPUS: &[&str] = &[
    include_str!("../../../grammars/tree-sitter-redextape-c/test/corpus/programs.txt"),
    include_str!("../../../grammars/tree-sitter-redextape-c/test/corpus/statements.txt"),
    include_str!("../../../grammars/tree-sitter-redextape-c/test/corpus/expressions.txt"),
    include_str!("../../../grammars/tree-sitter-redextape-c/test/corpus/structs.txt"),
    include_str!("../../../grammars/tree-sitter-redextape-c/test/corpus/everyday.txt"),
    include_str!("../../../grammars/tree-sitter-redextape-c/test/corpus/typedefs.txt"),
];

/// Where the two vocabularies meet, for this language. The same data as
/// `redextape_core::capture_map::REDEXTAPE_C`, not a copy: see `mini::CAPTURE_CLASSES` for why it lives
/// there.
pub use redextape_core::capture_map::REDEXTAPE_C as CAPTURE_CLASSES;

/// The rxC grammar as one `Grammar` value, built the way `mini::MINI` is.
pub static C: Grammar = Grammar {
    name: "c",
    // SAFETY: `tree_sitter_redextape_c` is generated by `tree-sitter generate` and returns a pointer to
    // a `'static` `TSLanguage`, which is exactly what `LanguageFn::from_raw` requires. Its ABI is pinned
    // to 15 by `abi_version_is_pinned` below.
    language_fn: unsafe { LanguageFn::from_raw(tree_sitter_redextape_c) },
    highlights: HIGHLIGHTS,
    capture_classes: CAPTURE_CLASSES,
};

/// Compare the rxC grammar's projected captures against `analysis::classify(Language::C, src)`.
///
/// The classifier is the authority and this function has no opinion of its own, as in `mini::compare`.
///
/// # Errors
///
/// As `compare_classified`.
pub fn compare(src: &str) -> Result<(), String> {
    compare_with(HIGHLIGHTS, src)
}

/// `compare`, over a caller-supplied query, so the comparison can be shown to fail. See
/// `mini::compare_with`.
///
/// # Errors
///
/// As `compare`.
pub fn compare_with(query_src: &str, src: &str) -> Result<(), String> {
    let want = redextape_core::analysis::classify(Language::C, src);
    compare_classified(&C, query_src, src, &want)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As `mini`'s: ABI 14 means `tree-sitter.json` was not picked up when the parser was generated.
    #[test]
    fn abi_version_is_pinned() {
        assert_eq!(
            C.language().abi_version(),
            15,
            "regenerate with the pinned tree-sitter CLI 0.25.10; ABI 14 means tree-sitter.json was not picked up"
        );
    }
}
