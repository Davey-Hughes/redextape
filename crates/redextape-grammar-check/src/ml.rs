//! rxML's grammar: its generated parser, its highlight queries, its capture table, and
//! the thin wrappers over `analysis::classify(Language::Ml, _)` that make the ML front end its authority.

use crate::grammar::{Grammar, compare_classified};
use redextape_core::language::Language;
use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn tree_sitter_redextape_ml() -> *const ();
}

/// Hand-written corpus. **EVERY ENTRY MUST PARSE UNDER `Language::Ml.parse(_, ParseFor::Run)`**, which
/// `tests/ml.rs` asserts, so nothing here leans on a widening the grammar has and the front end refuses.
///
/// The smallest program, then `three_way_oracle.rs`'s six `ML_DEMOS`, the golden fixture, cases for
/// what those leave out (`;;`, comments, `_`, or-patterns, a leading `|`, every comparison), the six
/// `ML_VARIANT_DEMOS` with their declarations, the eleven `ML_EVERYDAY_DEMOS`, all as written there,
/// a program naming the `List` module, one with a record type, one naming `Option` and `String` with
/// `|>`, `@@` and `as`, and one with record patterns, an abbreviation and annotated expressions. Between
/// them they fire every pattern in `queries/highlights.scm`.
pub const CORPUS: &[(&str, &str)] = &[
    ("the smallest program", "let main = 1"),
    (
        "a let rec head whose body is a call",
        "let rec id x = x let rec pick b = if id b then id 1 else id 2 let main = pick true",
    ),
    (
        "a when guard over cons patterns",
        "let rec dd xs = match xs with x :: y :: r when x = y -> dd (y :: r) | x :: r -> x :: dd r | [] -> [] \
         let main = dd [1; 1; 2; 3; 3]",
    ),
    (
        "and, or, not and not-equal",
        "let rec small xs = match xs with [] -> true | x :: r -> x < 10 && small r \
         let main = small [1; 2] && not (small [1; 20]) || 1 <> 1",
    ),
    (
        "annotated parameters and a written fun",
        "let twice (f : nat -> nat) (x : nat) : nat = f (f x) let main = twice (fun n -> n * 2) 3",
    ),
    (
        "an and group inside a let in",
        "let main = let rec ev n = if n = 0 then true else od (n - 1) and od n = if n = 0 then false else ev (n - 1) \
         in od 7",
    ),
    ("a program that binds cons itself", "let cons a b = b let main = [[1; 2]; 3 :: []] (* nested *)"),
    ("a commented function and its call", "(* doubles *)\nlet twice (n : nat) = n * 2\n\nlet main = twice 3\n"),
    (
        "a list result type, separators and adjacent comments",
        "let f (x : nat) : nat list = [x; x];; let main = f 1 (* a *) (* b *)",
    ),
    (
        "wildcards, or-patterns, a leading bar and every comparison",
        "let rec len (xs : _ list) : nat = match xs with\n  | [] -> 0\n  | _ :: r -> 1 + len r\n\
         let k (b : bool) (g : nat -> bool list) = match 2 with 0 | 1 -> b | n -> n >= 2 || n <= 1 && n > 5 - 1\n\
         let main = len [1; 2; 3;]\n",
    ),
    ("a list of shapes", "type shape = Square of nat | Rect of nat * nat let main = [Square 3; Rect (2, 5)]"),
    (
        "an option with a default",
        "type 'a option = None | Some of 'a let get d o = match o with None -> d | Some x -> x \
         let main = get 0 (Some 3) + get 4 None",
    ),
    (
        "a guarded constructor at a cons head",
        "type 'a option = None | Some of 'a \
         let rec somes xs = match xs with [] -> [] | Some x :: r when x > 1 -> x :: somes r | _ :: r -> somes r \
         let main = somes [Some 1; None; Some 3]",
    ),
    (
        "a tree summed",
        "type tree = Leaf | Node of tree * nat * tree \
         let rec sum t = match t with Leaf -> 0 | Node (l, v, r) -> sum l + v + sum r \
         let main = sum (Node (Node (Leaf, 1, Leaf), 2, Node (Leaf, 3, Leaf)))",
    ),
    (
        "nested constructor patterns",
        "type 'a option = None | Some of 'a \
         let f o = match o with Some (Some x) -> x | Some None -> 1 | None -> 0 \
         let main = f (Some (Some 5)) + f (Some None) + f None",
    ),
    (
        "a list of options of trees",
        "type tree = Leaf | Node of tree * nat * tree type 'a option = None | Some of 'a \
         let main = [Some (Node (Leaf, 1, Leaf)); Some Leaf; None]",
    ),
    (
        "a two-parameter type in an annotation, an and group and an arrow field",
        "type 'a option = None | Some of 'a\ntype ('a, 'b) either =\n  | L of 'a\n  | R of 'b\n\
         type t = A of (nat -> nat) * u and u = B | C of t list\n\
         let f (e : (nat, bool) either) : nat option list = match e with L n -> [Some n] | R _ -> [None]\n\
         let main = f (R true)",
    ),
    ("a function of a pair and its parts", "let main = (fun (a, b) a -> a + b) (1, 2) 5"),
    (
        "a tuple let of partial applications",
        "let rec add a b = a + b let main = let (f, g) = (add 1, add 2) in f 10 + g 20",
    ),
    ("a tuple let that hides a function", "let rec f a b = a + b let main = let (f, _) = ((fun x -> x), 1) in f 3"),
    ("fst and snd, called", "let inc x = x + 1 let main = (fst (1, true), snd (1, true), fst (inc, 0) 3)"),
    (
        "fst and snd as values",
        "let rec map f = function [] -> [] | x :: r -> f x :: map f r let main = (map fst [(1, true)], map snd [(1, true)])",
    ),
    ("a user fst after the built-in one", "let a = fst (1, 2) let rec fst x = x + 10 let main = fst a"),
    (
        "one tuple field and two fields",
        "type t = P of (nat * nat) | Q of nat * nat let f t = match t with P (a, b) -> a + b | Q (a, b) -> a * b \
         let main = (P (1, 2), f (P (1, 2)), f (Q (3, 4)))",
    ),
    (
        "a recursive function and a function of tuples",
        "let rec len = function [] -> 0 | _ :: r -> 1 + len r \
         let main = len [4; 5; 6] + (function (0, _) | (_, 0) -> 0 | (a, b) -> a * b) (3, 4)",
    ),
    ("division and a remainder", "let main = (17 / 5, 17 mod 5, 2 * 7 / 4 mod 3, 10 - 7 mod 4)"),
    (
        "strings and characters compared and joined",
        "let main = [\"12\" < \"2\"; '1' < '2'; \"1\" ^ \"2\" = \"12\"; (1, '2') = (1, '2')]",
    ),
    (
        "string patterns and a character",
        "let f s = match s with \"0\" -> 0 | \"12\" -> 1 | _ -> 2 let main = (f \"12\", f \"1\", '3')",
    ),
    (
        "annotated tuple and text types, escapes and patterned parameters",
        "let swap ((a, b) : nat * string) (_ : char) : string * nat = (b ^ \"\\n\", a)\n\
         let (x, (y, _)) = (1, (\"\\u{e9}t\\u{e9}\", 'é'))\n\
         let main = swap (x, y) '\\t'\n",
    ),
    (
        "the List module named as a function, a value and an argument",
        "let add a b = a + b
let g = List.rev
         let main = List.fold_left add 0 (List.map (add 1) [3; 1; 2]) + List.length (g [List . hd [4]])
",
    ),
    (
        "a record type, a literal, an update, shorthand and field reads",
        "type point = { x : nat; y : nat }\n\
         let move (p : point) dx = { p with x = p.x + dx; }\n\
         let main = let y = 2 in (move { x = 1; y } 3).x + List.length (List.map (fun p -> p.y) [])\n",
    ),
    (
        "the Option and String modules, pipes and as patterns",
        "let rec double x = x * 2\n\
         let first xs = match xs with h :: _ as all -> Some (h, all) | [] -> None\n\
         let main = ([1; 2] |> List.map double |> first, Option.map fst @@ first [3], String.length \"ab\")\n",
    ),
    (
        "record patterns, an abbreviation and annotated expressions",
        "type point = { x : int; y : int }\ntype pair = int * int\n\
         let swap { x; y = b } = (b, x : pair)\n\
         let main = let { x = a; _ } = { x = 1; y = 2 } in (swap { x = a; y = 3 } : _ * int)\n",
    ),
];

/// rxML's highlight queries, compiled into the binary so the test needs no file I/O.
pub const HIGHLIGHTS: &str = include_str!("../../../grammars/tree-sitter-redextape-ml/queries/highlights.scm");

/// The inputs of `grammars/tree-sitter-redextape-ml/test/corpus/`, the files `tree-sitter test` reads.
///
/// One case there is a comment holding a nested `(*`, which tree-sitter reads to the first `*)` and the
/// ML lexer refuses; `tests/ml.rs` names it and holds every other input to the front end.
pub const TREE_SITTER_CORPUS: &[&str] = &[
    include_str!("../../../grammars/tree-sitter-redextape-ml/test/corpus/programs.txt"),
    include_str!("../../../grammars/tree-sitter-redextape-ml/test/corpus/expressions.txt"),
    include_str!("../../../grammars/tree-sitter-redextape-ml/test/corpus/items.txt"),
    include_str!("../../../grammars/tree-sitter-redextape-ml/test/corpus/variants.txt"),
    include_str!("../../../grammars/tree-sitter-redextape-ml/test/corpus/everyday.txt"),
    include_str!("../../../grammars/tree-sitter-redextape-ml/test/corpus/records.txt"),
];

/// Where the two vocabularies meet, for this language. The same data as
/// `redextape_core::capture_map::REDEXTAPE_ML`, not a copy: see `mini::CAPTURE_CLASSES` for why it
/// lives there.
pub use redextape_core::capture_map::REDEXTAPE_ML as CAPTURE_CLASSES;

/// The rxML grammar as one `Grammar` value, built the way `mini::MINI` is.
pub static ML: Grammar = Grammar {
    name: "ml",
    // SAFETY: `tree_sitter_redextape_ml` is generated by `tree-sitter generate` and returns a pointer to
    // a `'static` `TSLanguage`, which is exactly what `LanguageFn::from_raw` requires. Its ABI is pinned
    // to 15 by `abi_version_is_pinned` below.
    language_fn: unsafe { LanguageFn::from_raw(tree_sitter_redextape_ml) },
    highlights: HIGHLIGHTS,
    capture_classes: CAPTURE_CLASSES,
};

/// Compare the rxML grammar's projected captures against `analysis::classify(Language::Ml, src)`.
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
    let want = redextape_core::analysis::classify(Language::Ml, src);
    compare_classified(&ML, query_src, src, &want)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As `mini`'s: ABI 14 means `tree-sitter.json` was not picked up when the parser was generated.
    #[test]
    fn abi_version_is_pinned() {
        assert_eq!(
            ML.language().abi_version(),
            15,
            "regenerate with the pinned tree-sitter CLI 0.25.10; ABI 14 means tree-sitter.json was not picked up"
        );
    }
}
