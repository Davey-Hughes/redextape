#![cfg_attr(test, allow(clippy::pedantic))]

//! The authority `web/tests/browser/grammar-differential.test.ts` compares against.
//!
//! **THIS CRATE CANNOT RUN IN A BROWSER**, which is why the comparison goes through a file. `build.rs`
//! compiles six generated `parser.c` into this crate through `cc`, so there is no wasm build of it and
//! no `Language::load`. Emitting what it computes and having the browser recompute the same thing from
//! the committed `.wasm` is what turns "the two agree" into something a test can hold. What that then
//! catches is the set of things only the artefact can break: a grammar ABI that moved, a bumped
//! tree-sitter CLI, or a committed `.wasm` that has stopped matching its own `grammar.js`.
//!
//! **OFFSETS ARE UTF-16 CODE UNITS, NOT BYTES.** `Span` is bytes here and tree-sitter hands the browser
//! UTF-16, so one side must convert and it is this one — the browser side is what this test exists to
//! check, and a conversion there would be a second thing that could be wrong. The λ fixture carries a
//! `λ`, which is the only reason the choice is observable at all: over pure ASCII the two units agree
//! and a comparison between them proves nothing about either.
//!
//! **THE GOLDEN IS VERIFIED HERE, NOT ONLY WRITTEN.** `REDEXTAPE_WRITE_GOLDEN=1` writes it; anything
//! else compares against it and fails. CI sets nothing, so a stale fixture reddens there instead of
//! being silently rewritten — a file a test only ever writes is not a gate, it is an output.
//!
//! **THE COLLAPSE IS `Grammar::captures`'S AND THE BROWSER SIDE MATCHES IT — CONTINGENTLY, NOT
//! ABSOLUTELY.** That function keys captures by `(start_byte, end_byte)` into a `BTreeMap`, rejects two
//! captures on one range that disagree, and drains in offset order. A raw capture list is a different
//! sequence, and comparing one against this would be a reconciliation dressed as an equality.
//! `web/src/colour.ts`'s `colourSpans` collapses the same way, deliberately, and the browser test runs
//! that function rather than a second copy of the rule.
//!
//! **THE TWO COLLAPSES AGREE ONLY BECAUSE BOTH SIDES REFUSE THE ONE CASE WHERE THEY COULD DIVERGE.**
//! This crate walks `cursor.matches()`; `colourSpans` walks `query.captures()`. Both then take
//! last-wins into a map, which is order-dependent, and nothing guarantees those two cursor APIs visit
//! several captures on one range in the same order. That is unobservable today only because neither
//! side lets the collapse resolve a disagreement: this crate errors when two captures on one range
//! disagree, and the browser test separately asserts there is none — over the raw captures, before
//! `colourSpans` ever runs — rather than trusting the collapse to settle it. Remove that refusal from
//! either side and the two could legitimately disagree about which capture wins.
//!
//! **ONE ARM OF THE COMPARISON EXISTS ON ONLY ONE SIDE.** This crate also errors when
//! `cursor.did_exceed_match_limit()` is true; the browser test never calls `didExceedMatchLimit()` at
//! all. Unreachable at tree-sitter's default match limit on either side today, so this is not a live
//! divergence — but the Rust arm has no counterpart keeping it that way if the default ever changes.
//!
//! **THE SIX LANGUAGES ARE KEPT APART AND THAT IS LOAD-BEARING.** The six capture tables in
//! `capture_map.rs` disagree by design on `@function`, `@variable.parameter`, `@label.reference` and
//! `@type.builtin`, so a fixture set or a comparison that merged languages would hide exactly the
//! defect the per-language tables exist to prevent. `each_witness_class_stays_with_the_languages_that_own_it`
//! is the guard.

use redextape_core::analysis::{TokenClass, token_class_names};
use redextape_core::tm::MachineKind;
use redextape_core::tm::symbolic::{every_form, print_symbolic_mapped};
use redextape_core::ty::Ty;
use redextape_grammar_check::{C, Grammar, LAMBDA, MINI, ML, RXM, TM, c, lambda, mini, ml, rxm, tm};

/// The golden, relative to this crate rather than to whatever directory the test was run from.
const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../grammars/capture-golden.json");

/// Set this to `1` to rewrite the golden. CI does not set it, which is the whole gate.
const WRITE: &str = "REDEXTAPE_WRITE_GOLDEN";

/// The mini-language program that supplies the lowered λ and rxm fixtures.
///
/// **SMALL ON PURPOSE, AND `3` RATHER THAN `21` FOR ONE CONCRETE REASON**: `printed_term` prints a
/// numeral in Church form, so the λ fixture's length is linear in the literal. It carries a comment, a
/// `fn` with a parameter, an operator and a call, which between them reach `@comment`, `@keyword`,
/// `@function`, `@variable.parameter`, `@operator`, `@number`, `@function.call` and both punctuation
/// captures.
const PROGRAM: &str = "// doubles\nfn double(n) { n * 2 }\ndouble(3)\n";

/// A second mini-language fixture, existing only to reach `TokenClass::Bool`.
///
/// **`PROGRAM` ABOVE NEVER PRODUCES ONE.** It has no `true`/`false`, and none of the three printers
/// lowers to a `Bool`-classified token either, so `("boolean", TokenClass::Bool)` in
/// `capture_map::REDEXTAPE` crosses to the browser in no other test — the one row of the mini-language's
/// table this differential would otherwise never exercise. A single literal reaches it, so
/// this stays one line rather than growing `PROGRAM` itself or joining the three lowered fixtures
/// below at the size those already carry.
const BOOL_PROGRAM: &str = "true\n";

/// A third mini-language fixture, reaching `TokenClass::Str` through both captures, `@string` and
/// `@character`, with an escape and a character outside ASCII in each. `é` is one UTF-16 code unit and
/// two bytes, and `€` one unit and three bytes, so a span the golden got by counting bytes would be
/// past the browser's by one or two units, and the comparison would say so.
const STRING_PROGRAM: &str = "let s = \"h\\té\";\n['€', '\\'']\n";

/// Written types reach `@type` and the two annotation delimiters in the browser's query.
const ANNOTATION_PROGRAM: &str = "fn id<T>(x: T) -> T { x }\nlet id: fn(Nat) -> Nat = id;\nid(3)\n";

/// The open `if` and following tuple can have different tree shapes while sharing highlight spans.
const EXIT_PROGRAM: &str = "fn f(n: Nat) -> Nat {\n    for i in 0..n {\n        if i == 1 { continue; }\n        \
    if i == 2 { break; }\n    }\n    if n == 0 { return 1; }\n    n\n}\nif false {}\n(f(0), f(3))\n";

const LOOP_SUGAR_PROGRAM: &str = "let mut sum: Nat = 0;\nfor x in [1, 2] {\n    for i in 1..=x {\n        \
    if i == 2 { continue; }\n        sum += i;\n    }\n}\nsum -= 1;\nsum *= 2;\nsum /= 2;\nsum %= 2;\nsum\n";

const MATCH_PROGRAM: &str = "\
fn f(xs: List<Nat>) -> Nat {\n\
    for i in 1..=3 {\n\
        match xs {\n\
            [h, t @ ..] if h > i => return h + head(t),\n\
            [] | [_, ..] => continue,\n\
        }\n\
        break;\n\
    }\n\
    0\n\
}\n\
f([3, 4])\n";

/// A `loop` whose `break` carries its value, a `loop` as an argument, and a `return` in an operand.
const LOOP_VALUE_EXIT_PROGRAM: &str = "let mut i = 0;\nlet r = loop {\n    i += 1;\n    if i == 2 { break i * 10; }\n};\n\
    fn f(x: Nat) -> Nat { x + if x == 0 { return 1 } else { 2 } }\nr + f(loop { break 3 })\n";

/// A labelled loop and the exits that name it, beside a character literal of the same letter: the one fixture with
/// a `@label`.
const LABEL_PROGRAM: &str = "'a: for c in ['a', 'b'] {\n    'b: loop { if c == 'a' { continue 'a; } break 'b; }\n}\n\
    'r: loop { while true { break 'r 1; } }\n";

/// A `let … else` whose value has a `?` in it, one whose value is an exit, and a `?` on a call and before a method.
const LET_ELSE_PROGRAM: &str = "fn add_ends(xs: List<Int>) -> Option<Int> {\n    let a @ (1 | 2..=9) = xs.first()? else { return Option::None; };\n    \
    let 0 = (if a == 1 { return Option::Some(0) } else { 0 }) else { panic(\"no\") };\n    \
    Option::Some(a + xs.last()?.abs())\n}\nadd_ends([3, -4])\n";

const STDLIB_PROGRAM: &str = "\
fn copy<T>(xs: List<T>) -> List<T> { xs.map(|x| x) }\n\
let xs: List<Nat> = copy(1..=3);\n\
let mut total = 0;\n\
for i in (0..=2) { if i == 1 { continue; } total += i; }\n\
for n in (0..xs.len()).map(|x| x + 1) { total += n; }\n\
match xs { [h, t @ ..] => h + t.sum() + total, [] => total }\n";

const FAULT_PROGRAM: &str = r#"let xs: List<Nat> = 1..=3;
assert(xs.len() > 0, ("empty; \"list\", é"));
match xs { [] => panic(("empty")), [h, t @ ..] => h + t.sum() }
"#;

const RXM_FAULT_PROGRAM: &str = r#"assert(false, "a, b; \"c\" é"); 5"#;

const ENUM_PROGRAM: &str = "enum Option<T> { None, Some(T) }\nOption::Some(3)\n";
const TM_ENUM_FILE: &str = "tapes 1\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult Option<Nat>\nenum Option<T> { None, Some(T) }\n\nstate s: accept\n";
const RECORD_PROGRAM: &str =
    "struct P<T> { x: Option<T> }\nenum Option<T> { None, Some(T) }\nP { x: Option::Some(3) }\n";
const RECORD_CLOSURE_HEAD: &str = "struct P { x: Nat }\nmatch || P { x: 1 } { _ => 0 }\n";
/// Struct patterns as a parameter, a `let`, a `for` element and `match` arms, with a shorthand field, a
/// renamed one and a rest, so the golden holds a field name, a struct name and a binding inside a pattern.
const STRUCT_PATTERN_PROGRAM: &str = "struct Point { x: Nat, y: Nat }\nfn norm(Point { x, y }: Point) -> Nat { x * y }\n\
let Point { x: a, .. } = Point { x: 3, y: 4 };\nlet mut s = 0;\nfor (i, _) in [(1, 2)] { s += i; }\n\
match (Point { x: 0, y: a }) { Point { x: 0, y } => y + s, Point { .. } => norm(Point { x: a, y: 1 }) }\n";
/// A type alias, `type` as a parameter's name, `name @ pattern` in a `let` and in arms, and ranges of numbers,
/// negative ones included, and of characters.
const ALIAS_AT_RANGE_PROGRAM: &str = "type Pair = (Int, Int);\nfn grade(type: Int) -> Int {\n    match type {\n        \
    low @ -9..0 => low,\n        mid @ (0 | 1..=9) => mid,\n        _ => type + 1,\n    }\n}\n\
    let p: Pair = (3, grade(4));\nlet whole @ (a, _) = p;\nmatch 'q' { 'a'..='z' => a + whole.1, _ => 0 }\n";
const TM_RECORD_FILE: &str = "tapes 1\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult P<Nat>\nenum Option<T> { None, Some(T) }\nstruct P<T> { x: Option<T> }\n\nstate s: accept\n";

/// The rxC fixture: `PROGRAM`'s comment, function, parameter, operator and call, as C writes them,
/// plus the type words the C table alone calls `Keyword`.
const C_PROGRAM: &str =
    "// doubles\nnat twice(nat n) {\n    return n * 2;\n}\n\nnat main() {\n    return twice(3);\n}\n";

/// A second rxC fixture: a typedef of each form, a typedef's name as a type, a compound literal through
/// one, and a declaration and members of several names, which `C_PROGRAM` leaves out.
const C_TYPEDEF_PROGRAM: &str = "typedef nat u64;\ntypedef struct { nat x, y; } point;\n\
    typedef enum { A, B = 2 } kind;\nu64 main() {\n    point p = (point){.x = 1, .y = B}, q = p;\n    \
    return q.x + q.y;\n}\n";

/// The rxML fixture: the same program as ML writes it, its parameter annotated so the golden holds a
/// `nat` that is an `Ident` here and a `Keyword` in the rxC fixture.
const ML_PROGRAM: &str = "(* doubles *)\nlet twice (n : nat) = n * 2\n\nlet main = twice 3\n";

/// A second rxML fixture, reaching `TokenClass::Str` through both of rxML's captures, `@string` and
/// `@character`, with an escape and an `é` in each, so a span counted in bytes would land wrong in the
/// browser. It also carries a tuple, `function`, `^`, `/` and `mod`, which is a `Keyword`.
const ML_EVERYDAY_PROGRAM: &str =
    "let f = function (\"é\\n\", c) -> c | _ -> '\\u{e9}'\nlet main = (f (\"a\" ^ \"b\", 'é'), 7 / 2 mod 2)\n";
/// An rxML program naming the `List` module, so the golden holds `@module` and the `.` between.
const ML_LIBRARY_PROGRAM: &str = "let main = List.length (List.filter (fun n -> n > 1) [1; 2; 3])\n";
/// An rxML record type, literal, update and field read, so the golden holds `{`, `}` and a field's `.`.
const ML_RECORD_PROGRAM: &str =
    "type point = { x : nat; y : nat }\nlet move p = { p with x = p.x + 1 }\nlet main = (move { x = 1; y = 2 }).y\n";
/// An rxML program with `|>`, `@@` and an `as` pattern, so the golden holds those operators and the
/// `as` keyword beside the `Option` and `String` modules.
const ML_OPTION_PIPE_AS_PROGRAM: &str = "let first xs = match xs with h :: _ as all -> Some (h, all) | [] -> None\n\
     let main = ([1; 2] |> first, Option.map fst @@ first [3], String.length \"ab\")\n";
/// An rxML program with record patterns, an abbreviation and both forms of an annotated expression, so the
/// golden holds a pattern's field, and an abbreviation's name and `_` as types.
const ML_RECORD_PATTERN_PROGRAM: &str = "type point = { x : int; y : int }\ntype pair = int * int\n\
     let swap { x; y = b } = (b, x : pair)\n\
     let main = let { x = a; _ } = { x = 1; y = 2 } in (swap { x = a; y = 3 } : _ * int)\n";

/// The program the TM fixture is a lowering of, and it is not `PROGRAM`.
///
/// **THE TM FORM IS THE ONE WHERE FIXTURE SIZE IS DECIDED BY THE LOWERING RATHER THAN BY THE SOURCE.**
/// `PROGRAM` lowers to 46,715 bytes of machine, every state of it real and none of it reviewable in a
/// golden. `1` is the smallest program this pipeline has, and still a full header, which is what keeps
/// `@comment`, `@variable` and `@type` reachable at all: a header-less machine has none of the three.
const TM_PROGRAM: &str = "1";

/// A function-valued program, for an rxm `result` line naming a function type. It prints as
/// `List<((Int) -> Int, Bool) -> Int>`: a list of functions with two parameters, the first a function itself.
const RXM_FUNCTION_PROGRAM: &str = "[|f, b| if b { f(1) } else { 0 }]";

/// A TM file whose `result` line names a function type that takes a function and gives one, READ by
/// `parse_tm_full` and PRINTED back by `print_tm_with_mapped`, so its text and classes are still the printer's.
///
/// **NOT A LOWERING, FOR THE REASON `TM_PROGRAM` IS `1`.** A function-valued program's machine
/// carries the states that build its closure, so even the smallest one is a machine no reviewer reads in
/// a golden; a header over one accepting state shows the same `result` line.
const TM_FUNCTION_FILE: &str = "tapes 1\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult List<((Nat) -> Nat, Bool) -> () -> Unit>\n\nstate s: accept\n";

/// One fixture: the grammar that computes its spans, the `languageId` that keys it in the golden, a
/// name a failure can print, and the text itself.
///
/// **THE TEXT IS PRODUCED BY A PRINTER, NOT TYPED HERE** — except the three source languages', whose
/// authority `analysis::classify` is a function FROM TEXT, so authored source is what it is meant to
/// read. For the other three the only authority is a printer that emits text and spans together, so a
/// hand-typed fixture would be text nothing in this project can classify.
struct Fixture {
    language_id: &'static str,
    name: &'static str,
    grammar: &'static Grammar,
    src: String,
}

/// One fixture's computed answer: the same shape the golden stores, already in UTF-16 code units.
struct Computed {
    language_id: &'static str,
    name: &'static str,
    src: String,
    spans: Vec<(usize, usize, &'static str)>,
}

/// The fixtures cover every language, including source-only tokens and function-typed `result`
/// lines for TM and rxm.
///
/// Panics rather than returning `Result` because a printer that stops lowering `PROGRAM` is a defect in
/// the pipeline, not a fixture this test should skip. `clippy.toml` exempts panics inside `#[test]` fns
/// only, so the allow is here rather than at file level.
#[allow(clippy::expect_used)]
fn fixtures() -> Vec<Fixture> {
    let (lambda_text, _) = lambda::printed_term(PROGRAM).expect("the λ printer must lower PROGRAM");
    let (rxm_text, _) = rxm::printed_program_with_header(PROGRAM).expect("the rxm printer must lower PROGRAM");
    let (tm_text, _) =
        tm::printed_machine_with_header(TM_PROGRAM, MachineKind::Unary).expect("the TM printer must lower TM_PROGRAM");
    let (rxm_function_text, _) = rxm::printed_program_with_header(RXM_FUNCTION_PROGRAM)
        .expect("the rxm printer must lower RXM_FUNCTION_PROGRAM");
    let (rxm_fault_text, _) =
        rxm::printed_program_with_header(RXM_FAULT_PROGRAM).expect("the rxm printer must lower RXM_FAULT_PROGRAM");
    let (rxm_enum_text, _) =
        rxm::printed_program_with_header(ENUM_PROGRAM).expect("the rxm printer must lower ENUM_PROGRAM");
    let (tm_function_text, _) = tm_file_printed(TM_FUNCTION_FILE);
    let (tm_enum_text, _) = tm_file_printed(TM_ENUM_FILE);
    let (rxm_record_text, _) =
        rxm::printed_program_with_header(RECORD_PROGRAM).expect("the rxm printer must lower RECORD_PROGRAM");
    let (tm_record_text, _) = tm_file_printed(TM_RECORD_FILE);
    let (tm_symbolic_text, _) = print_symbolic_mapped(&every_form(), &Ty::Int);
    vec![
        Fixture {
            language_id: "redextape",
            name: "a commented function and its call",
            grammar: &MINI,
            src: PROGRAM.to_string(),
        },
        Fixture { language_id: "redextape", name: "a boolean literal", grammar: &MINI, src: BOOL_PROGRAM.to_string() },
        Fixture {
            language_id: "redextape",
            name: "string and character literals with escapes",
            grammar: &MINI,
            src: STRING_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "type annotations and a declared type parameter",
            grammar: &MINI,
            src: ANNOTATION_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "early exits and an open if before a tuple",
            grammar: &MINI,
            src: EXIT_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "list loops, inclusive ranges and compound assignment",
            grammar: &MINI,
            src: LOOP_SUGAR_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "match statement with guards, list rest and early exits",
            grammar: &MINI,
            src: MATCH_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "loop with break values and an exit in an operand",
            grammar: &MINI,
            src: LOOP_VALUE_EXIT_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "labelled loops and the exits that name them",
            grammar: &MINI,
            src: LABEL_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "let else and the question mark",
            grammar: &MINI,
            src: LET_ELSE_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "range expressions and standard library methods",
            grammar: &MINI,
            src: STDLIB_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "grouped fault messages with list methods and match",
            grammar: &MINI,
            src: FAULT_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "a generic enum and qualified constructor",
            grammar: &MINI,
            src: ENUM_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "a generic struct containing an enum",
            grammar: &MINI,
            src: RECORD_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "a struct literal in a closure body inside a match head",
            grammar: &MINI,
            src: RECORD_CLOSURE_HEAD.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "struct patterns in a parameter, a let, a for and match arms",
            grammar: &MINI,
            src: STRUCT_PATTERN_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape",
            name: "a type alias, a name before an @ and range patterns",
            grammar: &MINI,
            src: ALIAS_AT_RANGE_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape_c",
            name: "a commented function and its call",
            grammar: &C,
            src: C_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape_c",
            name: "typedefs and declarations of several names",
            grammar: &C,
            src: C_TYPEDEF_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape_c",
            name: "shapes with structs, enumerators and switch",
            grammar: &C,
            src: include_str!("../../../web/src/examples/shapes.rxc").to_string(),
        },
        Fixture {
            language_id: "redextape_c",
            name: "a string of digits read by a do loop",
            grammar: &C,
            src: include_str!("../../../web/src/examples/parse-digits.rxc").to_string(),
        },
        Fixture {
            language_id: "redextape_ml",
            name: "a commented function and its call",
            grammar: &ML,
            src: ML_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape_ml",
            name: "tuples, strings and characters",
            grammar: &ML,
            src: ML_EVERYDAY_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape_ml",
            name: "a library function and its arguments",
            grammar: &ML,
            src: ML_LIBRARY_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape_ml",
            name: "a record type, an update and a field read",
            grammar: &ML,
            src: ML_RECORD_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape_ml",
            name: "the Option and String modules, pipes and an as pattern",
            grammar: &ML,
            src: ML_OPTION_PIPE_AS_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape_ml",
            name: "record patterns, an abbreviation and annotated expressions",
            grammar: &ML,
            src: ML_RECORD_PATTERN_PROGRAM.to_string(),
        },
        Fixture {
            language_id: "redextape_ml",
            name: "shapes with a variant type",
            grammar: &ML,
            src: include_str!("../../../web/src/examples/shapes.rxml").to_string(),
        },
        Fixture {
            language_id: "redextape_lambda",
            name: "that program, lowered to λ",
            grammar: &LAMBDA,
            src: lambda_text,
        },
        Fixture {
            language_id: "redextape_tm",
            name: "the numeral 1, lowered to a headered machine",
            grammar: &TM,
            src: tm_text,
        },
        Fixture {
            language_id: "redextape_tm",
            name: "a function-typed result line, read and printed back",
            grammar: &TM,
            src: tm_function_text,
        },
        Fixture {
            language_id: "redextape_tm",
            name: "an enum result and its declaration",
            grammar: &TM,
            src: tm_enum_text,
        },
        Fixture {
            language_id: "redextape_tm",
            name: "a struct result with both declaration kinds",
            grammar: &TM,
            src: tm_record_text,
        },
        Fixture {
            language_id: "redextape_tm",
            name: "a symbolic machine with every form its text has",
            grammar: &TM,
            src: tm_symbolic_text,
        },
        Fixture {
            language_id: "redextape_rxm",
            name: "that program, lowered to a headered listing",
            grammar: &RXM,
            src: rxm_text,
        },
        Fixture {
            language_id: "redextape_rxm",
            name: "a function-valued program, lowered to a headered listing",
            grammar: &RXM,
            src: rxm_function_text,
        },
        Fixture {
            language_id: "redextape_rxm",
            name: "fault messages with delimiters, an escaped quote and Unicode",
            grammar: &RXM,
            src: rxm_fault_text,
        },
        Fixture {
            language_id: "redextape_rxm",
            name: "a generic enum lowered to a headered listing",
            grammar: &RXM,
            src: rxm_enum_text,
        },
        Fixture {
            language_id: "redextape_rxm",
            name: "a struct containing an enum lowered to a headered listing",
            grammar: &RXM,
            src: rxm_record_text,
        },
    ]
}

#[allow(clippy::expect_used)]
fn tm_file_printed(src: &str) -> (String, Vec<(redextape_core::Span, TokenClass)>) {
    let doc = redextape_core::tm::parse_tm_full(src);
    assert!(doc.diagnostics.is_empty(), "the TM fixture must parse cleanly, got: {:?}", doc.diagnostics);
    let machine = doc.machine.expect("a file with no diagnostics has a machine");
    let header = doc.header.expect("TM_FUNCTION_FILE carries a header");
    redextape_core::tm::print_tm_with_mapped(&machine, &header)
}

/// Byte offset to UTF-16 code-unit offset, for every char boundary of `src` plus its end.
///
/// A `None` entry is a byte that is not a boundary. Nothing tree-sitter returns should land on one —
/// it advances by codepoint — but a conversion that silently guessed would be a second thing this test
/// could be wrong about, so a non-boundary offset is reported instead.
fn utf16_index(src: &str) -> Vec<Option<usize>> {
    let mut map = vec![None; src.len() + 1];
    let mut units = 0usize;
    for (byte, ch) in src.char_indices() {
        map[byte] = Some(units);
        units += ch.len_utf16();
    }
    map[src.len()] = Some(units);
    map
}

/// `TokenClass`'s name as the wire spells it — the same string `web/src/types.ts`'s union holds,
/// because both come from this one list.
fn class_name(c: TokenClass) -> &'static str {
    token_class_names()[c as usize]
}

/// Every fixture's captures, collapsed by `Grammar::captures` and converted to UTF-16 code units.
///
/// # Errors
///
/// Whatever `captures` reports, a span endpoint that is not a char boundary, or an EMPTY span — see
/// below for why that last one is an error here rather than a value to write.
fn computed() -> Result<Vec<Computed>, String> {
    let mut out = Vec::new();
    for f in fixtures() {
        let map = utf16_index(&f.src);
        let mut spans = Vec::new();
        for (s, class) in f.grammar.captures(&f.src)? {
            let at = |byte: usize| {
                map.get(byte).copied().flatten().ok_or_else(|| {
                    format!("{}: `{}`: byte {byte} is not a character boundary of the fixture", f.language_id, f.name)
                })
            };
            let (start, end) = (at(s.start)?, at(s.end)?);
            // **AN EMPTY SPAN CANNOT CROSS TO THE BROWSER AND MUST NOT BE WRITTEN AS IF IT COULD.**
            // `captures_with` keeps a zero-width range; `colourSpans` skips one, because an empty
            // decoration is not a range CodeMirror accepts. The two therefore disagree on such a span
            // by construction, and a golden carrying one could never compare equal however correct
            // both sides were. The shipped queries capture leaves of a cleanly-parsing file, so none
            // occurs; this says so loudly rather than leaving the browser to report a length mismatch
            // with no cause attached.
            if start >= end {
                return Err(format!(
                    "{}: `{}`: a zero-width capture at {start} ({class:?}); the browser's `colourSpans` skips one and this side keeps it, so no golden carrying one can compare equal",
                    f.language_id, f.name
                ));
            }
            spans.push((start, end, class_name(class)));
        }
        out.push(Computed { language_id: f.language_id, name: f.name, src: f.src, spans });
    }
    Ok(out)
}

/// `s` as a JSON string literal.
fn quoted(s: &str) -> Result<String, String> {
    serde_json::to_string(s).map_err(|e| format!("{GOLDEN}: could not encode {s:?} as JSON: {e}"))
}

/// The golden's text: one span per line, languages in fixture order.
///
/// Hand-rolled rather than `serde_json::to_string_pretty`, and the line shape is the reason. Pretty
/// printing expands a `[start, end, "Class"]` triple onto five lines, which would turn the spans this
/// emits into thousands of lines of golden that no reviewer reads. One line per span is what makes
/// a diff of this file say which spans moved.
fn render(computed: &[Computed]) -> Result<String, String> {
    let mut languages: Vec<&'static str> = Vec::new();
    for c in computed {
        if !languages.contains(&c.language_id) {
            languages.push(c.language_id);
        }
    }
    let mut out = String::from("{\n");
    for (li, language) in languages.iter().enumerate() {
        out.push_str(&format!("  {}: {{\n", quoted(language)?));
        let group: Vec<&Computed> = computed.iter().filter(|c| c.language_id == *language).collect();
        for (fi, f) in group.iter().enumerate() {
            out.push_str(&format!("    {}: {{\n", quoted(f.name)?));
            out.push_str(&format!("      \"src\": {},\n", quoted(&f.src)?));
            out.push_str("      \"spans\": [\n");
            for (si, (start, end, class)) in f.spans.iter().enumerate() {
                let tail = if si + 1 == f.spans.len() { "" } else { "," };
                out.push_str(&format!("        [{start}, {end}, {}]{tail}\n", quoted(class)?));
            }
            out.push_str("      ]\n");
            out.push_str(if fi + 1 == group.len() { "    }\n" } else { "    },\n" });
        }
        out.push_str(if li + 1 == languages.len() { "  }\n" } else { "  },\n" });
    }
    out.push_str("}\n");
    Ok(out)
}

/// One golden span as `(start, end, class)`, or a message saying what it was instead.
fn triple(v: &serde_json::Value, language: &str, name: &str, i: usize) -> Result<(usize, usize, String), String> {
    let bad = || format!("{language}: `{name}`: span {i} is {v}, not a `[start, end, \"Class\"]` triple");
    let a = v.as_array().ok_or_else(bad)?;
    if a.len() != 3 {
        return Err(bad());
    }
    let n = |k: usize| -> Result<usize, String> {
        usize::try_from(a.get(k).and_then(serde_json::Value::as_u64).ok_or_else(bad)?).map_err(|_| bad())
    };
    let class = a.get(2).and_then(serde_json::Value::as_str).ok_or_else(bad)?;
    Ok((n(0)?, n(1)?, class.to_string()))
}

/// Hold the committed golden to what this crate computes now.
///
/// # Errors
///
/// A message naming the language and the fixture in every case, and the span index and both offsets
/// whenever a span is what differs.
fn verify(text: &str, computed: &[Computed]) -> Result<(), String> {
    let doc: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("{GOLDEN} is not JSON: {e}; re-run with {WRITE}=1"))?;
    let top = doc.as_object().ok_or_else(|| format!("{GOLDEN}: the top level is not an object"))?;
    for c in computed {
        let language = top
            .get(c.language_id)
            .ok_or_else(|| format!("{GOLDEN}: no entry for `{}`; re-run with {WRITE}=1", c.language_id))?;
        let fixture = language
            .get(c.name)
            .ok_or_else(|| format!("{GOLDEN}: {}: no fixture `{}`; re-run with {WRITE}=1", c.language_id, c.name))?;
        let src = fixture
            .get("src")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("{GOLDEN}: {}: `{}` has no `src` string", c.language_id, c.name))?;
        if src != c.src {
            return Err(format!(
                "{}: `{}`: the golden's text is not what the printer produces now.\n  golden:  {src:?}\n  printer: {:?}\nre-run with {WRITE}=1",
                c.language_id, c.name, c.src
            ));
        }
        let spans = fixture
            .get("spans")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("{GOLDEN}: {}: `{}` has no `spans` array", c.language_id, c.name))?;
        for (i, (start, end, class)) in c.spans.iter().enumerate() {
            let Some(v) = spans.get(i) else {
                return Err(format!(
                    "{}: `{}`: the golden has {} span(s), this crate computes {}; the first missing one is {class} at {start}..{end}",
                    c.language_id,
                    c.name,
                    spans.len(),
                    c.spans.len()
                ));
            };
            let got = triple(v, c.language_id, c.name, i)?;
            if got != (*start, *end, (*class).to_string()) {
                return Err(format!(
                    "{}: `{}`: at span {i}: the golden says {} at {}..{}, this crate computes {class} at {start}..{end}",
                    c.language_id, c.name, got.2, got.0, got.1
                ));
            }
        }
        if spans.len() > c.spans.len() {
            let extra = triple(&spans[c.spans.len()], c.language_id, c.name, c.spans.len())?;
            return Err(format!(
                "{}: `{}`: the golden has {} span(s), this crate computes {}; the first extra one is {} at {}..{}",
                c.language_id,
                c.name,
                spans.len(),
                c.spans.len(),
                extra.2,
                extra.0,
                extra.1
            ));
        }
    }
    // A LANGUAGE OR FIXTURE THE GOLDEN STILL CARRIES AND THIS CRATE NO LONGER COMPUTES is a leftover,
    // and the browser side iterates the FILE — so it would keep checking it against a grammar nothing
    // here holds to anything.
    for (language, fixtures) in top {
        let names: Vec<&str> = computed.iter().filter(|c| c.language_id == language).map(|c| c.name).collect();
        if names.is_empty() {
            return Err(format!(
                "{GOLDEN}: `{language}` is in the golden and no fixture computes it; re-run with {WRITE}=1"
            ));
        }
        let object =
            fixtures.as_object().ok_or_else(|| format!("{GOLDEN}: `{language}` is not an object of fixtures"))?;
        for name in object.keys() {
            if !names.contains(&name.as_str()) {
                return Err(format!(
                    "{GOLDEN}: {language}: `{name}` is in the golden and no fixture computes it; re-run with {WRITE}=1"
                ));
            }
        }
    }
    Ok(())
}

/// The golden is what this crate computes — or, under `REDEXTAPE_WRITE_GOLDEN=1`, becomes it.
///
/// **THE WRITE IS FOLLOWED BY THE SAME VERIFY, DELIBERATELY.** A writer that agreed with itself by
/// never reading what it wrote would pass while emitting a file the reader cannot parse, and the
/// reader is the half that runs on CI.
#[test]
fn the_golden_matches_this_crates_captures() {
    let computed = computed().unwrap_or_else(|why| panic!("{why}"));
    if std::env::var(WRITE).is_ok_and(|v| v == "1") {
        let text = render(&computed).unwrap_or_else(|why| panic!("{why}"));
        std::fs::write(GOLDEN, &text).unwrap_or_else(|e| panic!("could not write {GOLDEN}: {e}"));
    }
    let text = std::fs::read_to_string(GOLDEN).unwrap_or_else(|e| {
        panic!(
            "could not read {GOLDEN}: {e}; write it with {WRITE}=1 cargo test -p redextape-grammar-check --test golden"
        )
    });
    if let Err(why) = verify(&text, &computed) {
        panic!("{why}");
    }
}

/// The spans the golden carries are the ones the hand-written front end would put there too.
///
/// **WITHOUT THIS THE GOLDEN WOULD BE "WHATEVER TREE-SITTER SAID", AND THE BROWSER WOULD BE HELD TO
/// THAT.** These fixtures are in no corpus — they are supplied here — so no other test in this
/// crate compares them against an authority. `compare_printed` and `compare` are the same functions the
/// existing differential uses, run over the same text the golden stores.
#[test]
fn every_fixture_agrees_with_its_own_authority() {
    if let Err(why) = mini::compare(PROGRAM) {
        panic!("the mini-language fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(BOOL_PROGRAM) {
        panic!("the boolean-literal fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(STRING_PROGRAM) {
        panic!("the string-literal fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(ANNOTATION_PROGRAM) {
        panic!("the type annotation fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(EXIT_PROGRAM) {
        panic!("the early exit fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(LOOP_SUGAR_PROGRAM) {
        panic!("the loop sugar fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(MATCH_PROGRAM) {
        panic!("the match fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(LOOP_VALUE_EXIT_PROGRAM) {
        panic!("the loop value exit fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(LABEL_PROGRAM) {
        panic!("the loop label fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(LET_ELSE_PROGRAM) {
        panic!("the let else fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(STDLIB_PROGRAM) {
        panic!("the standard library fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(ENUM_PROGRAM) {
        panic!("the enum fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(RECORD_PROGRAM) {
        panic!("the struct fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(RECORD_CLOSURE_HEAD) {
        panic!("the closure head fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(STRUCT_PATTERN_PROGRAM) {
        panic!("the struct pattern fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = mini::compare(ALIAS_AT_RANGE_PROGRAM) {
        panic!("the alias and range pattern fixture diverges from classify_source:\n{why}");
    }
    if let Err(why) = c::compare(C_PROGRAM) {
        panic!("the rxC fixture diverges from the C classifier:\n{why}");
    }
    if let Err(why) = c::compare(C_TYPEDEF_PROGRAM) {
        panic!("the rxC typedef fixture diverges from the C classifier:\n{why}");
    }
    if let Err(why) = ml::compare(ML_PROGRAM) {
        panic!("the rxML fixture diverges from the ML classifier:\n{why}");
    }
    if let Err(why) = ml::compare(ML_EVERYDAY_PROGRAM) {
        panic!("the everyday rxML fixture diverges from the ML classifier:\n{why}");
    }
    if let Err(why) = ml::compare(ML_LIBRARY_PROGRAM) {
        panic!("the rxML library fixture diverges from the ML classifier:\n{why}");
    }
    if let Err(why) = ml::compare(ML_RECORD_PROGRAM) {
        panic!("the rxML record fixture diverges from the ML classifier:\n{why}");
    }
    if let Err(why) = ml::compare(ML_OPTION_PIPE_AS_PROGRAM) {
        panic!("the rxML pipes and as fixture diverges from the ML classifier:\n{why}");
    }
    if let Err(why) = ml::compare(ML_RECORD_PATTERN_PROGRAM) {
        panic!("the rxML record pattern fixture diverges from the ML classifier:\n{why}");
    }
    let (text, want) = lambda::printed_term(PROGRAM).expect("the λ printer must lower PROGRAM");
    if let Err(why) = lambda::compare_printed(&text, &want) {
        panic!("the λ fixture diverges from print_lambda_mapped:\n{why}");
    }
    let (text, want) =
        tm::printed_machine_with_header(TM_PROGRAM, MachineKind::Unary).expect("the TM printer must lower TM_PROGRAM");
    if let Err(why) = tm::compare_printed(&text, &want) {
        panic!("the TM fixture diverges from print_tm_with_mapped:\n{why}");
    }
    let (text, want) = rxm::printed_program_with_header(PROGRAM).expect("the rxm printer must lower PROGRAM");
    if let Err(why) = rxm::compare_printed(&text, &want) {
        panic!("the rxm fixture diverges from print_rxm_with_mapped:\n{why}");
    }
    let (text, want) = tm_file_printed(TM_FUNCTION_FILE);
    if let Err(why) = tm::compare_printed(&text, &want) {
        panic!("the function-typed TM fixture diverges from print_tm_with_mapped:\n{why}");
    }
    let (text, want) = rxm::printed_program_with_header(RXM_FUNCTION_PROGRAM)
        .expect("the rxm printer must lower RXM_FUNCTION_PROGRAM");
    if let Err(why) = rxm::compare_printed(&text, &want) {
        panic!("the function-valued rxm fixture diverges from print_rxm_with_mapped:\n{why}");
    }
    let (text, want) = tm_file_printed(TM_ENUM_FILE);
    if let Err(why) = tm::compare_printed(&text, &want) {
        panic!("the TM enum fixture diverges from print_tm_with_mapped:\n{why}");
    }
    let (text, want) = rxm::printed_program_with_header(ENUM_PROGRAM).expect("the rxm printer must lower ENUM_PROGRAM");
    if let Err(why) = rxm::compare_printed(&text, &want) {
        panic!("the rxm enum fixture diverges from print_rxm_with_mapped:\n{why}");
    }
    let (text, want) = tm_file_printed(TM_RECORD_FILE);
    if let Err(why) = tm::compare_printed(&text, &want) {
        panic!("the TM struct fixture diverges from print_tm_with_mapped:\n{why}");
    }
    let (text, want) = print_symbolic_mapped(&every_form(), &Ty::Int);
    if let Err(why) = tm::compare_printed(&text, &want) {
        panic!("the symbolic TM fixture diverges from print_symbolic_mapped:\n{why}");
    }
    let (text, want) =
        rxm::printed_program_with_header(RECORD_PROGRAM).expect("the rxm printer must lower RECORD_PROGRAM");
    if let Err(why) = rxm::compare_printed(&text, &want) {
        panic!("the rxm struct fixture diverges from print_rxm_with_mapped:\n{why}");
    }
}

/// Each witness class lives on the fixtures of the languages that own it and on no other language's.
///
/// **THE TABLES DISAGREE ON `@function`, `@variable.parameter`, `@label.reference` AND `@type.builtin`,
/// AND A COMPARISON THAT MERGED LANGUAGES WOULD HIDE EXACTLY THAT.** `Mnemonic` comes only from rxm's
/// `@function`, `StateName` only from TM's `@label.reference`, and `Binder` only from λ. `Operator` marks
/// the languages that write expressions rather than one table: the mini-language, C, ML, and TM, whose
/// symbolic rules compute with operators. λ and rxm have none, and no `@operator` row.
///
/// An owner need carry its witness in only ONE fixture, since the mini-language's boolean fixture has
/// no operator; no other language's fixture may carry it at all. So this fails if a fixture is coloured
/// by the wrong grammar or keyed by the wrong language, or if two tables are merged.
#[test]
fn each_witness_class_stays_with_the_languages_that_own_it() {
    let computed = computed().unwrap_or_else(|why| panic!("{why}"));
    let witnesses: [(&str, &[&str]); 4] = [
        ("Operator", &["redextape", "redextape_c", "redextape_ml", "redextape_tm"]),
        ("Binder", &["redextape_lambda"]),
        ("StateName", &["redextape_tm"]),
        ("Mnemonic", &["redextape_rxm"]),
    ];
    for (witness, owners) in witnesses {
        for owner in owners {
            let carries = computed
                .iter()
                .filter(|c| c.language_id == *owner)
                .any(|c| c.spans.iter().any(|(_, _, class)| *class == witness));
            assert!(carries, "{owner}: no fixture produces a {witness} span");
        }
        for c in computed.iter().filter(|c| !owners.contains(&c.language_id)) {
            assert!(
                !c.spans.iter().any(|(_, _, class)| *class == witness),
                "{}: the fixture `{}` produces a {witness} span, which only {owners:?} should: the tables or the grammars have been crossed",
                c.language_id,
                c.name
            );
        }
    }
}
